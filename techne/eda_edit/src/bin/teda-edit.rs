//! CLI `teda-edit`: aplica edições tipadas a um `.teda`, inspeciona as edições
//! e materializa o texto `.kicad_pcb` atual (origem + edições).

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use techne_eda_edit::teda::{
    apply_edits_to_teda, board_edits_document, current_teda_board_text, edits_from_teda,
    BOARD_EDITS_DOC,
};
use techne_eda_edit::{BoardEdit, EditError, EditReport};
use techne_teda::TedaProject;

fn usage() -> ! {
    eprintln!(
        "Uso:
  teda-edit apply <entrada.teda> <ops.json> [--out <saida.teda>] [--time TEMPO] [--author AUTOR] [--label ROTULO] [--json]
  teda-edit show <arquivo.teda> [--json]
  teda-edit board <arquivo.teda> -o <saida.kicad_pcb> [--json]

ops.json pode ser uma lista JSON de operações ou um objeto {{\"edits\": [...]}}.
Operações: move_footprint, set_footprint_value, remove_footprint,
set_footprint_reference, set_footprint_layer, remove_item, set_track_width,
set_track_net, set_via_size, remove_net, add_net, add_track, add_via
(schema techne.teda.board_edits/1 em {BOARD_EDITS_DOC})."
    );
    std::process::exit(2);
}

fn now_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Conversão civil UTC (algoritmo de Howard Hinnant).
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

struct Parsed {
    positional: Vec<String>,
    out: Option<PathBuf>,
    time: String,
    author: String,
    label: Option<String>,
    json: bool,
}

fn parse(args: &[String]) -> Result<Parsed, String> {
    let mut p = Parsed {
        positional: Vec::new(),
        out: None,
        time: now_iso(),
        author: "teda-edit".into(),
        label: None,
        json: false,
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let mut value = |name: &str| -> Result<String, String> {
            i += 1;
            args.get(i)
                .cloned()
                .ok_or_else(|| format!("{name} exige um valor"))
        };
        match a {
            "-o" | "--out" => p.out = Some(PathBuf::from(value(a)?)),
            "--time" => p.time = value(a)?,
            "--author" => p.author = value(a)?,
            "--label" => p.label = Some(value(a)?),
            "--json" => p.json = true,
            "-h" | "--help" => usage(),
            other if other.starts_with('-') => return Err(format!("opção desconhecida {other:?}")),
            other => p.positional.push(other.to_string()),
        }
        i += 1;
    }
    Ok(p)
}

fn parse_ops(path: &Path) -> Result<Vec<BoardEdit>, EditError> {
    let text =
        fs::read_to_string(path).map_err(|e| EditError::Io(format!("{}: {e}", path.display())))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| EditError::Parse(format!("{}: {e}", path.display())))?;
    if value.is_array() {
        return serde_json::from_value(value)
            .map_err(|e| EditError::InvalidArgument(format!("ops.json inválido: {e}")));
    }
    if let Some(edits) = value.get("edits") {
        if let Some(schema) = value.get("schema").and_then(|v| v.as_str()) {
            if schema != techne_eda_edit::teda::BOARD_EDITS_SCHEMA {
                return Err(EditError::InvalidArgument(format!(
                    "schema inesperado em ops.json: {schema:?}"
                )));
            }
        }
        return serde_json::from_value(edits.clone())
            .map_err(|e| EditError::InvalidArgument(format!("ops.json inválido: {e}")));
    }
    Err(EditError::InvalidArgument(
        "ops.json deve ser uma lista de operações ou um objeto com \"edits\"".into(),
    ))
}

fn print_report(rep: &EditReport, json: bool) {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(rep).unwrap_or_else(|_| "{}".into())
        );
    } else {
        println!(
            "{} edição(ões) aplicada(s) · {} pegadas, {} trilhas, {} vias, {} redes",
            rep.applied.len(),
            rep.footprints,
            rep.tracks,
            rep.vias,
            rep.nets
        );
        for a in &rep.applied {
            println!("  {:>2}. {:16} {}", a.index + 1, a.op, a.detail);
        }
    }
}

fn write_file(out: &Path, text: &str) -> Result<(), EditError> {
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| EditError::Io(format!("{}: {e}", parent.display())))?;
        }
    }
    let tmp = out.with_extension(format!("teda-edit-{}.tmp", std::process::id()));
    {
        let mut f =
            fs::File::create(&tmp).map_err(|e| EditError::Io(format!("{}: {e}", tmp.display())))?;
        f.write_all(text.as_bytes())
            .and_then(|_| f.sync_all())
            .map_err(|e| EditError::Io(format!("{}: {e}", tmp.display())))?;
    }
    if let Err(e) = fs::rename(&tmp, out) {
        let _ = fs::remove_file(&tmp);
        return Err(EditError::Io(format!("{}: {e}", out.display())));
    }
    Ok(())
}

fn run() -> Result<(), EditError> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        usage();
    }
    let mode = args[0].as_str();
    if !matches!(mode, "apply" | "show" | "board") {
        return Err(EditError::InvalidArgument(format!(
            "modo desconhecido {mode:?} (use apply, show ou board)"
        )));
    }
    let p = parse(&args[1..]).map_err(EditError::InvalidArgument)?;
    match mode {
        "apply" => {
            let (Some(input), Some(ops_path)) = (p.positional.first(), p.positional.get(1)) else {
                usage()
            };
            if p.positional.len() > 2 {
                return Err(EditError::InvalidArgument(
                    "argumentos demais para apply".into(),
                ));
            }
            let mut proj =
                TedaProject::load(Path::new(input)).map_err(|e| EditError::Io(e.to_string()))?;
            let ops = parse_ops(Path::new(ops_path))?;
            if ops.is_empty() {
                return Err(EditError::InvalidArgument(
                    "ops.json não contém nenhuma operação".into(),
                ));
            }
            let rep = apply_edits_to_teda(&mut proj, &ops)?;
            let label = p
                .label
                .unwrap_or_else(|| format!("edição: {} operação(ões)", ops.len()));
            proj.commit_history(&label, &p.author, &p.time)
                .map_err(|e| EditError::Write(format!("histórico: {e}")))?;
            let dest = p.out.unwrap_or_else(|| PathBuf::from(input));
            proj.save_atomic(&dest)
                .map_err(|e| EditError::Io(format!("{}: {e}", dest.display())))?;
            if p.json {
                print_report(&rep, true);
            } else {
                print_report(&rep, false);
                println!(
                    "gravado {}{}",
                    dest.display(),
                    if dest == Path::new(input) {
                        " (no lugar)"
                    } else {
                        ""
                    }
                );
            }
        }
        "show" => {
            let Some(input) = p.positional.first() else {
                usage()
            };
            let proj =
                TedaProject::load(Path::new(input)).map_err(|e| EditError::Io(e.to_string()))?;
            let edits = edits_from_teda(&proj)?;
            if p.json {
                let doc = board_edits_document(&edits);
                println!(
                    "{}",
                    serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".into())
                );
            } else if edits.is_empty() {
                println!("sem edições (placa original preservada)");
            } else {
                println!("{} edição(ões) sobre a placa preservada:", edits.len());
                for (i, e) in edits.iter().enumerate() {
                    println!("  {:>3}. {e:?}", i + 1);
                }
            }
        }
        "board" => {
            let Some(input) = p.positional.first() else {
                usage()
            };
            let Some(out) = p.out else {
                return Err(EditError::InvalidArgument(
                    "board exige -o <saida.kicad_pcb>".into(),
                ));
            };
            let proj =
                TedaProject::load(Path::new(input)).map_err(|e| EditError::Io(e.to_string()))?;
            let (text, rep) = current_teda_board_text(&proj)?;
            write_file(&out, &text)?;
            if p.json {
                print_report(&rep, true);
            } else {
                print_report(&rep, false);
                println!("gravado {} ({} bytes)", out.display(), text.len());
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::FAILURE
        }
    }
}
