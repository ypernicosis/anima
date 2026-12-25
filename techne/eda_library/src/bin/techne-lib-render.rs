//! CLI `techne-lib-render`: PNG headless de pegadas `.kicad_mod` e símbolos
//! `.kicad_sym`, diretos ou preservados em um `.teda`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use techne_eda_library::{
    render_footprint_file, render_symbol_file, render_teda_footprint, render_teda_symbol,
    FootprintRenderOptions, LibPalette, LibRenderError, SymbolRenderOptions, SymbolTheme,
};

fn usage_text() -> &'static str {
    "Uso:
  techne-lib-render footprint <arquivo.kicad_mod|projeto.teda> -o <saida.png> [opções]
  techne-lib-render symbol <arquivo.kicad_sym|projeto.teda> -o <saida.png> [opções]

Opções comuns:
  -o, --out <arquivo.png>   imagem de saída (obrigatória)
  --width <px>              largura (padrão 800, 16..=8192)
  --height <px>             altura (padrão 800, 16..=8192)
  --name <nome>             no .teda: caminho em source/, nome do arquivo,
                            stem, nome do item ou Lib:Item
  --json                    imprimir metadados JSON em vez do resumo
  -h, --help                esta ajuda

Opções de pegada:
  --palette <nome>          kicad (padrão), kelvin, porcelain ou classic

Opções de símbolo:
  --symbol <nome>           símbolo da biblioteca (padrão: o primeiro)
  --unit <N>                unidade (padrão 1; 0 = todas)
  --body-style <N>          estilo de corpo (padrão 1; 2 = De Morgan)
  --theme <nome>            kicad (padrão), kelvin ou kelvin-light

Códigos de saída: 0 sucesso, 1 erro de leitura/parse/renderização, 2 uso inválido.
"
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Footprint,
    Symbol,
}

struct Cli {
    mode: Mode,
    input: PathBuf,
    out: PathBuf,
    width: u32,
    height: u32,
    palette: LibPalette,
    theme: SymbolTheme,
    symbol: Option<String>,
    unit: i32,
    body_style: i32,
    name: Option<String>,
    json: bool,
}

fn parse_args(args: &[String]) -> Result<Cli, String> {
    let Some(mode_arg) = args.first() else {
        return Err("informe o modo: footprint ou symbol".to_string());
    };
    let mode = match mode_arg.as_str() {
        "footprint" => Mode::Footprint,
        "symbol" => Mode::Symbol,
        other => {
            return Err(format!(
                "modo desconhecido {other:?} (use footprint ou symbol)"
            ));
        }
    };
    let Some(input_arg) = args.get(1) else {
        return Err("informe o arquivo de entrada".to_string());
    };
    let input = PathBuf::from(input_arg);
    let mut out: Option<PathBuf> = None;
    let mut width = 800u32;
    let mut height = 800u32;
    let mut palette = LibPalette::Kicad;
    let mut theme = SymbolTheme::Kicad;
    let mut symbol: Option<String> = None;
    let mut unit = 1i32;
    let mut body_style = 1i32;
    let mut name: Option<String> = None;
    let mut json = false;
    let mut palette_given = false;
    let mut symbol_only: Option<&str> = None;

    let mut i = 2;
    while i < args.len() {
        let arg = args[i].as_str();
        let mut value = |flag: &str| -> Result<String, String> {
            i += 1;
            args.get(i)
                .cloned()
                .ok_or_else(|| format!("{flag} exige um valor"))
        };
        match arg {
            "-o" | "--out" => out = Some(PathBuf::from(value(arg)?)),
            "--width" => {
                let v = value(arg)?;
                width = v
                    .parse()
                    .map_err(|_| format!("--width inválido: {v:?} (use inteiro 16..=8192)"))?;
            }
            "--height" => {
                let v = value(arg)?;
                height = v
                    .parse()
                    .map_err(|_| format!("--height inválido: {v:?} (use inteiro 16..=8192)"))?;
            }
            "--name" => name = Some(value(arg)?),
            "--json" => json = true,
            "--palette" => {
                let v = value(arg)?;
                palette = LibPalette::parse(&v).map_err(|e| e.to_string())?;
                palette_given = true;
            }
            "--symbol" => {
                symbol = Some(value(arg)?);
                symbol_only = Some("--symbol");
            }
            "--unit" => {
                let v = value(arg)?;
                unit = v
                    .parse()
                    .map_err(|_| format!("--unit inválido: {v:?} (use inteiro >= 0)"))?;
                symbol_only = Some("--unit");
            }
            "--body-style" => {
                let v = value(arg)?;
                body_style = v
                    .parse()
                    .map_err(|_| format!("--body-style inválido: {v:?} (use inteiro >= 1)"))?;
                symbol_only = Some("--body-style");
            }
            "--theme" => {
                let v = value(arg)?;
                theme = SymbolTheme::parse(&v).map_err(|e| e.to_string())?;
                symbol_only = Some("--theme");
            }
            other => return Err(format!("opção desconhecida {other:?} (use --help)")),
        }
        i += 1;
    }

    let out = out.ok_or_else(|| "informe -o <saida.png>".to_string())?;
    if mode == Mode::Footprint {
        if let Some(flag) = symbol_only {
            return Err(format!("{flag} é opção de símbolo e não vale para pegada"));
        }
    } else if palette_given {
        return Err("--palette é opção de pegada e não vale para símbolo".to_string());
    }
    if name.is_some() && !is_teda(&input) {
        return Err("--name só se aplica a projeto .teda".to_string());
    }
    if mode == Mode::Footprint {
        FootprintRenderOptions {
            width,
            height,
            palette,
        }
        .validate()
        .map_err(|e| e.to_string())?;
    } else {
        SymbolRenderOptions {
            width,
            height,
            symbol: symbol.clone(),
            unit,
            body_style,
            theme,
        }
        .validate()
        .map_err(|e| e.to_string())?;
    }
    Ok(Cli {
        mode,
        input,
        out,
        width,
        height,
        palette,
        theme,
        symbol,
        unit,
        body_style,
        name,
        json,
    })
}

fn is_teda(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("teda"))
}

fn lib_error_exit(err: LibRenderError) -> (u8, String) {
    let code = if matches!(err, LibRenderError::InvalidArgument(_)) {
        2
    } else {
        1
    };
    (code, err.to_string())
}

fn print_json<T: serde::Serialize>(value: &T) -> Result<(), (u8, String)> {
    let text = serde_json::to_string_pretty(value).map_err(|e| {
        (
            1u8,
            format!("não foi possível serializar metadados JSON: {e}"),
        )
    })?;
    println!("{text}");
    Ok(())
}

fn run(cli: &Cli) -> Result<(), (u8, String)> {
    let teda = is_teda(&cli.input);
    match cli.mode {
        Mode::Footprint => {
            let opts = FootprintRenderOptions {
                width: cli.width,
                height: cli.height,
                palette: cli.palette,
            };
            let output = if teda {
                render_teda_footprint(&cli.input, cli.name.as_deref(), &opts)
            } else {
                render_footprint_file(&cli.input, &opts)
            }
            .map_err(lib_error_exit)?;
            output.save(&cli.out).map_err(lib_error_exit)?;
            if cli.json {
                print_json(&output.meta)?;
            } else {
                let m = &output.meta;
                let name = m
                    .footprint
                    .as_deref()
                    .map(|n| format!(", pegada {n}"))
                    .unwrap_or_default();
                println!(
                    "{} → {} ({}×{}{}, {} pads, {} desenhos, paleta {}, backend {}, {} primitivas, {:.1} ms)",
                    m.source,
                    cli.out.display(),
                    m.width,
                    m.height,
                    name,
                    m.pads,
                    m.drawings,
                    m.palette.name(),
                    m.backend,
                    m.primitives,
                    m.elapsed_ms
                );
                println!(
                    "PNG {} bytes · sha256 {}",
                    m.png_bytes,
                    &m.png_sha256[..16.min(m.png_sha256.len())]
                );
                for warning in &m.warnings {
                    eprintln!("aviso: {warning}");
                }
            }
        }
        Mode::Symbol => {
            let opts = SymbolRenderOptions {
                width: cli.width,
                height: cli.height,
                symbol: cli.symbol.clone(),
                unit: cli.unit,
                body_style: cli.body_style,
                theme: cli.theme,
            };
            let output = if teda {
                render_teda_symbol(&cli.input, cli.name.as_deref(), &opts)
            } else {
                render_symbol_file(&cli.input, &opts)
            }
            .map_err(lib_error_exit)?;
            output.save(&cli.out).map_err(lib_error_exit)?;
            if cli.json {
                print_json(&output.meta)?;
            } else {
                let m = &output.meta;
                println!(
                    "{} → {} ({}×{}, símbolo {}, unidade {}/{}, estilo de corpo {}, {} pinos, {} desenhos, tema {}, backend {}, {} primitivas, {:.1} ms)",
                    m.source,
                    cli.out.display(),
                    m.width,
                    m.height,
                    m.symbol,
                    m.unit,
                    m.unit_count,
                    m.body_style,
                    m.pins,
                    m.drawings,
                    m.theme.name(),
                    m.backend,
                    m.primitives,
                    m.elapsed_ms
                );
                println!(
                    "PNG {} bytes · sha256 {}",
                    m.png_bytes,
                    &m.png_sha256[..16.min(m.png_sha256.len())]
                );
                for warning in &m.warnings {
                    eprintln!("aviso: {warning}");
                }
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{}", usage_text());
        return ExitCode::SUCCESS;
    }
    let cli = match parse_args(&args) {
        Ok(cli) => cli,
        Err(message) => {
            eprintln!("erro de uso: {message}\n");
            eprint!("{}", usage_text());
            return ExitCode::from(2);
        }
    };
    match run(&cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, message)) => {
            eprintln!("erro: {message}");
            ExitCode::from(code)
        }
    }
}
