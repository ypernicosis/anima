//! `teda` — utilitário headless do formato nativo Techne EDA.

use std::path::PathBuf;
use techne_teda::{TedaProject, MANIFEST_PATH};

fn usage() -> ! {
    eprintln!(
        "uso:
  teda new <arquivo.teda> [--name NOME] [--generator GEN]
  teda info <arquivo.teda> [--json]
  teda verify <arquivo.teda>
  teda commit <arquivo.teda> --label ROTULO [--author AUTOR] [--time TEMPO]
  teda list <arquivo.teda> [--json]
  teda extract <arquivo.teda> <pasta>
  teda log <arquivo.teda> [--json]
  teda diff <a.teda> <b.teda> [--json]
  teda restore <arquivo.teda> <hash> [--time TEMPO]"
    );
    std::process::exit(2);
}

fn die(msg: impl std::fmt::Display) -> ! {
    eprintln!("teda: {msg}");
    std::process::exit(1);
}

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        usage();
    };
    match cmd {
        "new" => {
            let Some(path) = args.get(1).filter(|a| !a.starts_with("--")) else {
                usage()
            };
            let name = arg_value(&args, "--name").unwrap_or_else(|| {
                PathBuf::from(path)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("projeto")
                    .to_string()
            });
            let generator =
                arg_value(&args, "--generator").unwrap_or_else(|| "techne-eda teda-cli".into());
            let p = TedaProject::new(&name, generator);
            if let Err(e) = p.save_atomic(std::path::Path::new(path)) {
                die(e);
            }
            println!("criado {path} ({name})");
        }
        "info" => {
            let Some(path) = args.get(1) else { usage() };
            let p = match TedaProject::load(std::path::Path::new(path)) {
                Ok(p) => p,
                Err(e) => die(e),
            };
            if args.iter().any(|a| a == "--json") {
                let v = serde_json::json!({
                    "format": p.manifest.format,
                    "version": p.manifest.version,
                    "min_reader": p.manifest.min_reader,
                    "generator": p.manifest.generator,
                    "name": p.name(),
                    "documents": p.documents.keys().collect::<Vec<_>>(),
                    "blobs": p.blobs.keys().collect::<Vec<_>>(),
                    "history": p.history.len(),
                    "last_history": p.history.last().map(|h| serde_json::json!({"hash": h.hash, "label": h.label, "author": h.author, "time": h.time})),
                    "files": p.manifest.files.len(),
                });
                println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            } else {
                println!(
                    "{} {} · {} {} · {} documento(s) · {} blob(s) · {} revisão(ões) · {} arquivo(s)",
                    p.manifest.format,
                    p.manifest.version,
                    p.name(),
                    p.manifest.generator,
                    p.documents.len(),
                    p.blobs.len(),
                    p.history.len(),
                    p.manifest.files.len()
                );
                for (path, v) in &p.documents {
                    println!(
                        "  doc  {path} ({} bytes canônicos)",
                        techne_teda::canonical_json(v).map(|b| b.len()).unwrap_or(0)
                    );
                }
                for path in p.blobs.keys() {
                    println!("  blob {path}");
                }
                if let Some(h) = p.history.last() {
                    println!("  histórico: {} — {} ({})", h.hash, h.label, h.time);
                }
            }
        }
        "verify" => {
            let Some(path) = args.get(1) else { usage() };
            let bytes = match std::fs::read(path) {
                Ok(b) => b,
                Err(e) => die(format!("{path}: {e}")),
            };
            match TedaProject::from_bytes(&bytes) {
                Ok(p) => {
                    println!(
                        "ok · {} arquivo(s) verificado(s) · sha256 e manifesto íntegros",
                        p.manifest.files.len() + 1
                    );
                }
                Err(e) => die(e),
            }
        }
        "commit" => {
            let Some(path) = args.get(1).filter(|a| !a.starts_with("--")) else {
                usage()
            };
            let Some(label) = arg_value(&args, "--label") else {
                usage()
            };
            let author = arg_value(&args, "--author").unwrap_or_else(|| "pessoa".into());
            let time = arg_value(&args, "--time").unwrap_or_else(|| " ".into());
            let mut p = match TedaProject::load(std::path::Path::new(path)) {
                Ok(p) => p,
                Err(e) => die(e),
            };
            let before = p.history.len();
            let hash = match p.commit_history(&label, &author, &time) {
                Ok(h) => h,
                Err(e) => die(e),
            };
            if p.history.len() != before {
                if let Err(e) = p.save_atomic(std::path::Path::new(path)) {
                    die(e);
                }
                println!("revisão {hash} — {label}");
            } else {
                println!("sem mudanças documentais (revisão {hash} já existia)");
            }
        }
        "list" => {
            let Some(path) = args.get(1) else { usage() };
            let p = match TedaProject::load(std::path::Path::new(path)) {
                Ok(p) => p,
                Err(e) => die(e),
            };
            if args.iter().any(|a| a == "--json") {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&p.manifest.files).unwrap_or_default()
                );
            } else {
                for f in &p.manifest.files {
                    println!(
                        "{:<8} {:>9}  {}  {}",
                        f.kind,
                        f.bytes,
                        &f.sha256[..12],
                        f.path
                    );
                }
            }
        }
        "extract" => {
            let Some(path) = args.get(1) else { usage() };
            let Some(dir) = args.get(2) else { usage() };
            let bytes = match std::fs::read(path) {
                Ok(b) => b,
                Err(e) => die(format!("{path}: {e}")),
            };
            let p = match TedaProject::from_bytes(&bytes) {
                Ok(p) => p,
                Err(e) => die(e),
            };
            let out = PathBuf::from(dir);
            if let Err(e) = std::fs::create_dir_all(&out) {
                die(e);
            }
            let manifest = match techne_teda::canonical_json(&p.manifest) {
                Ok(b) => b,
                Err(e) => die(e),
            };
            if let Err(e) = std::fs::write(out.join(MANIFEST_PATH), manifest) {
                die(e);
            }
            for (path, v) in &p.documents {
                let b = techne_teda::canonical_json(v).unwrap_or_default();
                let dst = out.join(path);
                let _ = std::fs::create_dir_all(dst.parent().unwrap_or(&out));
                if let Err(e) = std::fs::write(&dst, b) {
                    die(e);
                }
            }
            for (path, b) in &p.blobs {
                let dst = out.join(path);
                let _ = std::fs::create_dir_all(dst.parent().unwrap_or(&out));
                if let Err(e) = std::fs::write(&dst, b) {
                    die(e);
                }
            }
            for e in &p.history {
                let b = techne_teda::canonical_json(e).unwrap_or_default();
                let dst = out.join(format!("history/{}.json", e.hash));
                let _ = std::fs::create_dir_all(dst.parent().unwrap_or(&out));
                let _ = std::fs::write(dst, b);
            }
            println!("extraído em {}", out.display());
        }
        "log" => {
            let Some(path) = args.get(1) else { usage() };
            let p = match TedaProject::load(std::path::Path::new(path)) {
                Ok(p) => p,
                Err(e) => die(e),
            };
            if args.iter().any(|a| a == "--json") {
                match serde_json::to_string_pretty(&p.history) {
                    Ok(s) => println!("{s}"),
                    Err(e) => die(e),
                }
            } else if p.history.is_empty() {
                println!("sem revisões no histórico");
            } else {
                for (i, e) in p.history.iter().enumerate() {
                    println!(
                        "{:>3}  {}  {}  {}  {}  {}",
                        i + 1,
                        &e.hash[..12],
                        e.time,
                        e.author,
                        e.label,
                        e.parent
                            .as_ref()
                            .map(|h| format!("parent {}", &h[..12]))
                            .unwrap_or_else(|| "raiz".into())
                    );
                }
            }
        }
        "diff" => {
            let (Some(pa), Some(pb)) = (args.get(1), args.get(2)) else {
                usage()
            };
            let a = match TedaProject::load(std::path::Path::new(pa)) {
                Ok(p) => p,
                Err(e) => die(e),
            };
            let b = match TedaProject::load(std::path::Path::new(pb)) {
                Ok(p) => p,
                Err(e) => die(e),
            };
            if args.iter().any(|a| a == "--json") {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&techne_teda::diff_projects(&a, &b))
                        .unwrap_or_default()
                );
            } else {
                print!("{}", techne_teda::diff_text(&a, &b));
            }
        }
        "restore" => {
            let (Some(path), Some(hash)) = (args.get(1), args.get(2)) else {
                usage()
            };
            let time = arg_value(&args, "--time").unwrap_or_default();
            let mut p = match TedaProject::load(std::path::Path::new(path)) {
                Ok(p) => p,
                Err(e) => die(e),
            };
            if p.restore_history(hash).is_none() {
                die(format!("revisão {hash} não encontrada"));
            }
            let label = format!("restore {}", &hash[..hash.len().min(12)]);
            if let Err(e) = p.commit_history(&label, "teda-cli", &time) {
                die(e);
            }
            if let Err(e) = p.save_atomic(std::path::Path::new(path)) {
                die(e);
            }
            println!("restaurado {label} e gravado o projeto");
        }
        _ => usage(),
    }
}
