//! CLI `techne-gerber`: inspeção e render PNG de Gerber X2 e Excellon.
//!
//! Códigos de saída: 0 sucesso, 1 erro de execução, 2 uso inválido.

use std::path::PathBuf;
use std::process::ExitCode;

use techne_eda_gerber::{
    inspect_gerber_inputs, render_gerber_inputs, GerberFormat, GerberInspectReport, GerberMeta,
    GerberRenderOptions, GerberTheme,
};

const USAGE: &str = "\
uso:
  techne-gerber render <entrada...> -o <saida.png> [opções]
  techne-gerber inspect <entrada...> [--json]

entradas:
  arquivo Gerber/Excellon solto, pasta de fabricação ou arquivo .zip
  (uma ou várias entradas; pastas/ZIPs ignoram manifesto, BOM, CPL, CSV, SVG e PDF)

opções de render:
  -o, --out, --output <saida.png>  PNG de saída (obrigatório)
  --width <px>                     largura (padrão 1400, 16..=8192)
  --height <px>                    altura (padrão 1000, 16..=8192)
  --theme dark|light               tema de cores (padrão dark)
  --show-dcodes                    mostra rótulos D-code (LOD do Kelvin)
  --json                           imprime GerberMeta em JSON em vez do resumo

opções de inspect:
  --json                           imprime o relatório GerberInspectReport em JSON

geral:
  -h, --help                       esta ajuda
";

const MIN_SIDE: u32 = 16;
const MAX_SIDE: u32 = 8192;

enum Command {
    Render {
        inputs: Vec<PathBuf>,
        out: PathBuf,
        opts: GerberRenderOptions,
        json: bool,
    },
    Inspect {
        inputs: Vec<PathBuf>,
        json: bool,
    },
}

fn parse_side(value: &str, flag: &str) -> Result<u32, String> {
    let parsed: u32 = value
        .parse()
        .map_err(|_| format!("{flag} inválido: {value:?} (esperado inteiro)"))?;
    if !(MIN_SIDE..=MAX_SIDE).contains(&parsed) {
        return Err(format!(
            "{flag} fora do intervalo {MIN_SIDE}..={MAX_SIDE}: {parsed}"
        ));
    }
    Ok(parsed)
}

fn parse_args(args: &[String]) -> Result<Option<Command>, String> {
    if args.is_empty() {
        return Err("nenhum comando informado".into());
    }
    if matches!(args[0].as_str(), "-h" | "--help") {
        return Ok(None);
    }
    let mode = args[0].as_str();
    if !matches!(mode, "render" | "inspect") {
        return Err(format!(
            "subcomando desconhecido {mode:?} (use render ou inspect)"
        ));
    }
    let mut inputs: Vec<PathBuf> = Vec::new();
    let mut out: Option<PathBuf> = None;
    let mut opts = GerberRenderOptions::default();
    let mut json = false;
    let mut positional_only = false;
    let mut index = 1usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if !positional_only && matches!(arg, "-h" | "--help") {
            return Ok(None);
        }
        if !positional_only && arg == "--" {
            positional_only = true;
            index += 1;
            continue;
        }
        if !positional_only && arg.starts_with('-') && arg != "-" {
            let take_value = |index: &mut usize, what: &str| -> Result<String, String> {
                *index += 1;
                args.get(*index)
                    .cloned()
                    .ok_or_else(|| format!("faltou valor para {what}"))
            };
            match (mode, arg) {
                (_, "--json") => json = true,
                ("render", "-o" | "--out" | "--output") => {
                    out = Some(PathBuf::from(take_value(&mut index, arg)?));
                }
                ("render", "--width") => {
                    let value = take_value(&mut index, arg)?;
                    opts.width = parse_side(&value, arg)?;
                }
                ("render", "--height") => {
                    let value = take_value(&mut index, arg)?;
                    opts.height = parse_side(&value, arg)?;
                }
                ("render", "--theme") => {
                    let value = take_value(&mut index, arg)?;
                    opts.theme = GerberTheme::parse(&value).map_err(|error| error.to_string())?;
                }
                ("render", "--show-dcodes") => opts.show_dcodes = true,
                ("inspect", flag) => {
                    return Err(format!("opção desconhecida {flag:?} (use --help)"));
                }
                ("render", flag) => {
                    return Err(format!("opção desconhecida {flag:?} (use --help)"));
                }
                _ => unreachable!(),
            }
            index += 1;
            continue;
        }
        inputs.push(PathBuf::from(arg));
        index += 1;
    }
    if inputs.is_empty() {
        return Err("informe ao menos uma entrada Gerber/Excellon, pasta ou ZIP".into());
    }
    match mode {
        "render" => {
            let out = out.ok_or_else(|| "informe -o/--out <saida.png>".to_string())?;
            opts.validate().map_err(|error| error.to_string())?;
            Ok(Some(Command::Render {
                inputs,
                out,
                opts,
                json,
            }))
        }
        "inspect" => Ok(Some(Command::Inspect { inputs, json })),
        _ => unreachable!(),
    }
}

fn short_sha(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

fn format_pair(pair: [f64; 2]) -> String {
    format!("{:.3}×{:.3}", pair[0], pair[1])
}

fn print_inspect_human(report: &GerberInspectReport) {
    println!(
        "inspeção: {} ({} imagem(ns), schema {})",
        report.source,
        report.images.len(),
        report.schema
    );
    println!(
        "bounds totais: [{:.3}, {:.3}]..[{:.3}, {:.3}] mm ({} mm)",
        report.bounds_min_mm[0],
        report.bounds_min_mm[1],
        report.bounds_max_mm[0],
        report.bounds_max_mm[1],
        format_pair(report.size_mm)
    );
    for image in &report.images {
        let kind = match image.kind {
            GerberFormat::Gerber => "gerber",
            GerberFormat::Excellon => "excellon",
            GerberFormat::Unknown => "unknown",
        };
        let layer = if image.layers.is_empty() {
            "?".to_string()
        } else {
            image.layers.join(",")
        };
        let mut details = format!("itens {} · aperturas {}", image.items, image.apertures);
        if let Some(holes) = image.holes {
            details.push_str(&format!(" · furos {holes}"));
        }
        if let Some(function) = &image.file_function {
            details.push_str(&format!(" · {function}"));
        }
        println!(
            "  {kind:<8} {name}  [{layer}]  bounds [{:.3}, {:.3}]..[{:.3}, {:.3}] mm · {size} mm · {details}",
            image.bounds_min_mm[0],
            image.bounds_min_mm[1],
            image.bounds_max_mm[0],
            image.bounds_max_mm[1],
            size = format_pair(image.size_mm),
            name = image.name,
        );
        for warning in &image.warnings {
            println!("    aviso: {warning}");
        }
    }
    for note in &report.notes {
        println!("nota: {note}");
    }
}

fn print_meta_human(meta: &GerberMeta, output: &std::path::Path) {
    let total_ms = meta.load_ms + meta.build_ms + meta.draw_ms;
    println!(
        "{} → {} ({}×{}, {} imagem(ns), bounds {:.3}×{:.3} mm, backend {}, {:.0} ms: carga {:.0} + cena {:.0} + desenho {:.0})",
        meta.source,
        output.display(),
        meta.width,
        meta.height,
        meta.image_count,
        meta.size_mm[0],
        meta.size_mm[1],
        meta.backend,
        total_ms,
        meta.load_ms,
        meta.build_ms,
        meta.draw_ms
    );
    println!(
        "PNG {} bytes · sha256 {} · [{:.3}, {:.3}]..[{:.3}, {:.3}] mm · {:.2} px/mm · {} primitivas · tema {}",
        meta.png_bytes,
        short_sha(&meta.png_sha256),
        meta.bounds_min_mm[0],
        meta.bounds_min_mm[1],
        meta.bounds_max_mm[0],
        meta.bounds_max_mm[1],
        meta.output_px_per_mm,
        meta.primitives,
        meta.theme
    );
}

fn run() -> Result<(), (u8, String)> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = match parse_args(&args) {
        Ok(Some(command)) => command,
        Ok(None) => {
            print!("{USAGE}");
            return Ok(());
        }
        Err(message) => return Err((2, message)),
    };
    match command {
        Command::Inspect { inputs, json } => {
            let report = inspect_gerber_inputs(&inputs).map_err(|error| (1, error.to_string()))?;
            if json {
                let text = serde_json::to_string_pretty(&report)
                    .map_err(|error| (1, format!("falha ao serializar relatório: {error}")))?;
                println!("{text}");
            } else {
                print_inspect_human(&report);
            }
            Ok(())
        }
        Command::Render {
            inputs,
            out,
            opts,
            json,
        } => {
            let output =
                render_gerber_inputs(&inputs, &opts).map_err(|error| (1, error.to_string()))?;
            output.save(&out).map_err(|error| (1, error.to_string()))?;
            if json {
                let text = serde_json::to_string_pretty(&output.meta)
                    .map_err(|error| (1, format!("falha ao serializar metadados: {error}")))?;
                println!("{text}");
            } else {
                print_meta_human(&output.meta, &out);
            }
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, message)) => {
            if code == 2 {
                eprintln!("erro de uso: {message}");
                eprint!("{USAGE}");
            } else {
                eprintln!("erro: {message}");
            }
            ExitCode::from(code)
        }
    }
}
