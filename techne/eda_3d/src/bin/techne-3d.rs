//! CLI `techne-3d`: render 3D de placas `.kicad_pcb` ou projetos `.teda`.

use std::path::PathBuf;
use std::process::ExitCode;

use techne_eda_3d::{
    render_pcb_3d, render_teda_3d, Board3dBackground, Board3dError, Board3dOptions, Board3dQuality,
    Board3dSide,
};

const USAGE: &str = "\
Uso:
  techne-3d pcb <placa.kicad_pcb> -o <saida.png> [opções]
  techne-3d teda <projeto.teda> -o <saida.png> [opções]

Opções:
  -o, --output <arquivo.png>       PNG de saída (obrigatório)
      --width <N>                  Largura em px (padrão 1200; 16..=8192)
      --height <N>                 Altura em px (padrão 900; 16..=8192)
      --side <lado>                top|bottom|left|right|front|back (padrão top)
      --rotate <X,Y,Z>             Rotação da câmera em graus (padrão 0,0,0)
      --zoom <Z>                   Zoom da câmera (finito, > 0; padrão 1)
      --perspective                Projeção em perspectiva (padrão ortográfica)
      --floor                      Piso, sombras e pós-processamento
      --quality <basic|high>       Qualidade do raytracer (padrão basic)
      --background <default|transparent|opaque>
                                   Fundo (padrão default: transparente em PNG)
      --no-stackup-colors          Não usar as cores da stackup da placa
      --json                       Imprime os metadados (Board3dMeta) em JSON
  -h, --help                       Mostra esta ajuda

Códigos de saída: 0 sucesso; 1 erro de render/arquivo; 2 erro de uso.";

struct CliError {
    code: u8,
    message: String,
}

impl CliError {
    fn usage(message: impl Into<String>) -> Self {
        CliError {
            code: 2,
            message: message.into(),
        }
    }
    fn failure(message: impl Into<String>) -> Self {
        CliError {
            code: 1,
            message: message.into(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Pcb,
    Teda,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if !error.message.is_empty() {
                eprintln!("techne-3d: {}", error.message);
            }
            if error.code == 2 {
                eprintln!("\n{USAGE}");
            }
            ExitCode::from(error.code)
        }
    }
}

fn run(args: &[String]) -> Result<(), CliError> {
    let Some(first) = args.first() else {
        return Err(CliError::usage("modo ausente (use 'pcb' ou 'teda')"));
    };
    if matches!(first.as_str(), "-h" | "--help" | "help") {
        println!("{USAGE}");
        return Ok(());
    }
    let mode = match first.as_str() {
        "pcb" => Mode::Pcb,
        "teda" => Mode::Teda,
        other => {
            return Err(CliError::usage(format!(
                "subcomando desconhecido {other:?} (use 'pcb' ou 'teda')"
            )))
        }
    };

    let mut opts = Board3dOptions::default();
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut json = false;

    let mut i = 1usize;
    while i < args.len() {
        let raw = &args[i];
        if raw == "-h" || raw == "--help" {
            println!("{USAGE}");
            return Ok(());
        }
        let (arg, inline) = match raw.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_string())),
            _ => (raw.as_str(), None),
        };
        let mut take_value = |name: &str| -> Result<String, CliError> {
            if let Some(value) = inline.clone() {
                return Ok(value);
            }
            i += 1;
            args.get(i)
                .cloned()
                .ok_or_else(|| CliError::usage(format!("opção {name} exige um valor")))
        };
        match arg {
            "-o" | "--output" => {
                let value = take_value(arg)?;
                output = Some(PathBuf::from(value));
            }
            "--width" => {
                let value = take_value(arg)?;
                opts.width = value.trim().parse::<u32>().map_err(|_| {
                    CliError::usage(format!("valor inválido para --width: {value:?}"))
                })?;
            }
            "--height" => {
                let value = take_value(arg)?;
                opts.height = value.trim().parse::<u32>().map_err(|_| {
                    CliError::usage(format!("valor inválido para --height: {value:?}"))
                })?;
            }
            "--side" => {
                let value = take_value(arg)?;
                opts.side = Board3dSide::parse(&value).map_err(usage_from)?;
            }
            "--rotate" => {
                let value = take_value(arg)?;
                opts.rotate_deg = parse_rotate(&value)?;
            }
            "--zoom" => {
                let value = take_value(arg)?;
                opts.zoom = value.trim().parse::<f64>().map_err(|_| {
                    CliError::usage(format!("valor inválido para --zoom: {value:?}"))
                })?;
            }
            "--perspective" => {
                reject_inline(arg, inline)?;
                opts.perspective = true;
            }
            "--floor" => {
                reject_inline(arg, inline)?;
                opts.floor = true;
            }
            "--quality" => {
                let value = take_value(arg)?;
                opts.quality = Board3dQuality::parse(&value).map_err(usage_from)?;
            }
            "--background" => {
                let value = take_value(arg)?;
                opts.background = Board3dBackground::parse(&value).map_err(usage_from)?;
            }
            "--no-stackup-colors" => {
                reject_inline(arg, inline)?;
                opts.use_board_stackup_colors = false;
            }
            "--json" => {
                reject_inline(arg, inline)?;
                json = true;
            }
            other if other.starts_with('-') => {
                return Err(CliError::usage(format!("opção desconhecida {other:?}")));
            }
            _ => {
                if input.is_some() {
                    return Err(CliError::usage(format!(
                        "argumento posicional inesperado {:?}",
                        raw
                    )));
                }
                input = Some(PathBuf::from(raw));
            }
        }
        i += 1;
    }

    let input = input.ok_or_else(|| CliError::usage("caminho da placa/projeto ausente"))?;
    let output = output.ok_or_else(|| CliError::usage("saída ausente (use -o <saida.png>)"))?;
    opts.validate().map_err(usage_from)?;

    let result = match mode {
        Mode::Pcb => render_pcb_3d(&input, &opts),
        Mode::Teda => render_teda_3d(&input, &opts),
    };
    let rendered = result.map_err(|error| match error {
        Board3dError::InvalidArgument(message) => CliError::usage(message),
        other => CliError::failure(other.to_string()),
    })?;
    rendered
        .save(&output)
        .map_err(|e| CliError::failure(e.to_string()))?;

    if json {
        let text = serde_json::to_string_pretty(&rendered.meta)
            .map_err(|e| CliError::failure(format!("serializando metadados: {e}")))?;
        println!("{text}");
    } else {
        print_summary(&input, &output, &rendered.meta);
    }
    Ok(())
}

fn usage_from(error: Board3dError) -> CliError {
    match error {
        Board3dError::InvalidArgument(message) => CliError::usage(message),
        other => CliError::failure(other.to_string()),
    }
}

fn reject_inline(arg: &str, inline: Option<String>) -> Result<(), CliError> {
    if inline.is_some() {
        Err(CliError::usage(format!("opção {arg} não aceita valor")))
    } else {
        Ok(())
    }
}

fn parse_rotate(value: &str) -> Result<[f64; 3], CliError> {
    let parts: Vec<&str> = value.split(',').collect();
    if parts.len() != 3 {
        return Err(CliError::usage(format!(
            "rotação inválida {value:?} (use X,Y,Z em graus)"
        )));
    }
    let mut out = [0.0f64; 3];
    for (slot, part) in out.iter_mut().zip(parts) {
        *slot = part.trim().parse::<f64>().map_err(|_| {
            CliError::usage(format!("rotação inválida {value:?} (use X,Y,Z em graus)"))
        })?;
    }
    Ok(out)
}

fn short_sha(sha: &str) -> String {
    if sha.len() > 12 {
        format!("{}…", &sha[..12])
    } else {
        sha.to_string()
    }
}

fn print_summary(
    input: &std::path::Path,
    output: &std::path::Path,
    meta: &techne_eda_3d::Board3dMeta,
) {
    println!("render 3D: {}", meta.source);
    println!(
        "  entrada: {} -> saída: {}",
        input.display(),
        output.display()
    );
    println!("  dimensões: {}x{}", meta.width, meta.height);
    println!(
        "  lado: {} | qualidade: {} | fundo: {}",
        meta.side.name(),
        meta.quality.name(),
        meta.background.name()
    );
    println!(
        "  câmera: rotação [{:.1}, {:.1}, {:.1}]° | zoom {} | perspectiva {} | piso {}",
        meta.rotate_deg[0],
        meta.rotate_deg[1],
        meta.rotate_deg[2],
        meta.zoom,
        meta.perspective,
        meta.floor
    );
    println!("  backend: {}", meta.backend);
    println!(
        "  cena: {} triângulo(s) de modelos 3D, {} modelo(s) sintetizado(s)",
        meta.triangles, meta.synthesized_parts
    );
    println!(
        "  tempos: total {:.1} ms (carga {:.1} ms, render {:.1} ms)",
        meta.elapsed_ms, meta.load_ms, meta.render_ms
    );
    println!(
        "  png: {} bytes, sha256 {}",
        meta.png_bytes,
        short_sha(&meta.png_sha256)
    );
    for note in &meta.notes {
        println!("  nota: {note}");
    }
    for warning in &meta.warnings {
        println!("  aviso: {warning}");
    }
}
