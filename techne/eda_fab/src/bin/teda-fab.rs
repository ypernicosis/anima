//! CLI `teda-fab`: gera pacotes de fabricação para `.kicad_pcb` ou `.teda`.
//!
//! Códigos de saída: 0 sucesso, 1 erro de exportação, 2 uso inválido.

use std::path::PathBuf;
use std::process::ExitCode;

use techne_eda_fab::{
    export_pcb_fab, export_teda_fab, FabFileKind, FabOptions, FabReport, FabSide,
};

const USAGE: &str = "\
uso:
  teda-fab pcb <placa.kicad_pcb> -o <pasta> [opções]
  teda-fab teda <projeto.teda> -o <pasta> [opções]

opções:
  -o, --output <pasta>    pasta de saída dos artefatos
  --zip <arquivo.zip>     gera ZIP determinístico no caminho informado
  --no-gerbers            não gera Gerber X2
  --no-drill              não gera furos Excellon
  --no-pos                não gera arquivo de posição do engine
  --no-bom                não gera BOM CSV
  --no-cpl                não gera CPL CSV
  --no-svg                não gera SVG
  --pdf                   gera PDF (opcional; pesado)
  --json                  imprime o FabReport em JSON
  --name <nome>           prefixo dos arquivos (default: placa/projeto)
  --variant <nome>        variante aplicada
  --side <both|front|back> filtro de lado para posição/CPL
  --layers <lista>        camadas separadas por vírgula (ex.: F.Cu,B.Cu,Edge.Cuts)
  --keep-timestamps       não normaliza timestamps do engine (quebra determinismo)
  -h, --help              mostra esta ajuda
";

struct Cli {
    input: PathBuf,
    out_dir: PathBuf,
    opts: FabOptions,
    json: bool,
}

enum ParseError {
    Usage(String),
}

fn parse_args(args: &[String]) -> Result<Cli, ParseError> {
    if args.is_empty() {
        return Err(ParseError::Usage("nenhum comando informado".into()));
    }
    if matches!(args[0].as_str(), "-h" | "--help") {
        return Err(ParseError::Usage(String::new()));
    }
    let mode = match args[0].as_str() {
        "pcb" => "pcb",
        "teda" => "teda",
        other => {
            return Err(ParseError::Usage(format!(
                "subcomando desconhecido: {other:?} (use pcb ou teda)"
            )))
        }
    };
    let mut opts = FabOptions::default();
    let mut input: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut json = false;
    let mut i = 1usize;
    while i < args.len() {
        let arg = args[i].as_str();
        let mut take_value = |what: &str| -> Result<String, ParseError> {
            i += 1;
            args.get(i)
                .cloned()
                .ok_or_else(|| ParseError::Usage(format!("faltou valor para {what}")))
        };
        match arg {
            "-h" | "--help" => return Err(ParseError::Usage(String::new())),
            "-o" | "--output" => {
                out_dir = Some(PathBuf::from(take_value(arg)?));
            }
            "--zip" => {
                opts.zip = true;
                opts.zip_path = Some(PathBuf::from(take_value("--zip")?));
            }
            "--json" => json = true,
            "--pdf" => opts.pdf = true,
            "--no-gerbers" => opts.gerbers = false,
            "--no-drill" => opts.drill = false,
            "--no-pos" => opts.pos = false,
            "--no-bom" => opts.bom = false,
            "--no-cpl" => opts.cpl = false,
            "--no-svg" => opts.svg = false,
            "--name" => {
                opts.name = Some(take_value("--name")?);
            }
            "--variant" => {
                opts.variant = take_value("--variant")?;
            }
            "--side" => {
                let value = take_value("--side")?;
                opts.side = match value.as_str() {
                    "both" => FabSide::Both,
                    "front" | "top" => FabSide::Front,
                    "back" | "bottom" => FabSide::Back,
                    _ => {
                        return Err(ParseError::Usage(format!(
                            "lado inválido: {value:?} (use both, front ou back)"
                        )))
                    }
                };
            }
            "--layers" => {
                let value = take_value("--layers")?;
                opts.layers = Some(
                    value
                        .split(',')
                        .map(|layer| layer.trim().to_string())
                        .filter(|layer| !layer.is_empty())
                        .collect(),
                );
            }
            "--keep-timestamps" => opts.normalize_timestamps = false,
            flag if flag.starts_with('-') => {
                return Err(ParseError::Usage(format!("opção desconhecida: {flag}")));
            }
            positional => {
                if input.is_some() {
                    return Err(ParseError::Usage(format!(
                        "argumento posicional inesperado: {positional:?}"
                    )));
                }
                input = Some(PathBuf::from(positional));
            }
        }
        i += 1;
    }
    let input = input.ok_or_else(|| ParseError::Usage("faltou o arquivo de entrada".into()))?;
    let out_dir = out_dir.ok_or_else(|| ParseError::Usage("faltou -o/--output".into()))?;
    if mode == "pcb" && input.extension().map(|e| e != "kicad_pcb").unwrap_or(true) {
        // aceita qualquer nome, apenas avisa não; mantém compatível com fixtures
    }
    Ok(Cli {
        input,
        out_dir,
        opts,
        json,
    })
}

fn kind_name(kind: FabFileKind) -> &'static str {
    match kind {
        FabFileKind::Gerber => "gerber",
        FabFileKind::Drill => "drill",
        FabFileKind::Pos => "pos",
        FabFileKind::Bom => "bom",
        FabFileKind::Cpl => "cpl",
        FabFileKind::Svg => "svg",
        FabFileKind::Pdf => "pdf",
        FabFileKind::Other => "other",
    }
}

fn short_sha(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

fn print_human(report: &FabReport, out_dir: &std::path::Path) {
    println!("fabricação: {}", report.source);
    println!(
        "saída: {} ({} arquivo(s))",
        out_dir.display(),
        report.files.len()
    );
    if let Some(manifest) = &report.manifest_sha256 {
        println!("manifesto sha256: {}", short_sha(manifest));
    }
    match &report.zip {
        Some(zip) => println!("zip: {zip}"),
        None => println!("zip: (não gerado)"),
    }
    for note in &report.notes {
        println!("nota: {note}");
    }
    println!("arquivos:");
    for file in &report.files {
        println!(
            "  {:<6} {:>9} bytes  {}  {}",
            kind_name(file.kind),
            file.bytes,
            short_sha(&file.sha256),
            file.path
        );
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse_args(&args) {
        Ok(cli) => cli,
        Err(ParseError::Usage(message)) => {
            if !message.is_empty() {
                eprintln!("erro de uso: {message}");
            }
            eprint!("{USAGE}");
            return if message.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            };
        }
    };
    let mode = args[0].as_str();
    let result = if mode == "pcb" {
        export_pcb_fab(&cli.input, &cli.out_dir, &cli.opts)
    } else {
        export_teda_fab(&cli.input, &cli.out_dir, &cli.opts)
    };
    match result {
        Ok(report) => {
            if cli.json {
                match serde_json::to_string_pretty(&report) {
                    Ok(text) => println!("{text}"),
                    Err(error) => {
                        eprintln!("erro ao serializar relatório: {error}");
                        return ExitCode::from(1);
                    }
                }
            } else {
                print_human(&report, &cli.out_dir);
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("erro: {error}");
            ExitCode::from(1)
        }
    }
}
