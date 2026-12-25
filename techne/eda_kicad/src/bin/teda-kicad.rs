//! CLI do adaptador KiCad ↔ `.teda` (Techne EDA).

use std::path::Path;
use techne_eda_kicad::{
    export_kicad_project, import_kicad_pcb, import_kicad_project, import_kicad_sch, inspect_json,
    load_kicad_mod, load_kicad_pcb, load_kicad_pro, load_kicad_sch, load_kicad_sym,
    roundtrip_normalize, roundtrip_normalize_sch,
};

fn usage() -> ! {
    eprintln!(
        "uso:
  teda-kicad inspect <arquivo.kicad_pcb> [--json]
  teda-kicad normalize <entrada.kicad_pcb> <saida.kicad_pcb>
  teda-kicad import <entrada.kicad_pcb> <saida.teda> [--name NOME] [--time TEMPO]
  teda-kicad inspect-sch <arquivo.kicad_sch> [--json]
  teda-kicad normalize-sch <entrada.kicad_sch> <saida.kicad_sch>
  teda-kicad import-sch <entrada.kicad_sch> <saida.teda> [--name NOME] [--time TEMPO]
  teda-kicad inspect-mod <arquivo.kicad_mod> [--json]
  teda-kicad inspect-sym <arquivo.kicad_sym> [--json]
  teda-kicad inspect-pro <arquivo.kicad_pro> [--json]
  teda-kicad import-project <arquivo.kicad_pro> <saida.teda> [--time TEMPO]
  teda-kicad export-project <entrada.teda> <pasta_saida> [--normalize]"
    );
    std::process::exit(2);
}

fn fail(e: impl std::fmt::Display) -> ! {
    eprintln!("teda-kicad: {e}");
    std::process::exit(1);
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        usage();
    };
    match cmd {
        "inspect" => {
            let Some(path) = args.get(1) else { usage() };
            if args.iter().any(|a| a == "--json") {
                match inspect_json(path) {
                    Ok(s) => println!("{s}"),
                    Err(e) => fail(e),
                }
            } else {
                match load_kicad_pcb(path) {
                    Ok(l) => {
                        let s = &l.summary;
                        println!(
                            "KiCad {} · {} · {} camadas de cobre · {} pegas ({} pads) · {} trilhas · {} arcos · {} vias · {} zonas · {} desenhos",
                            s.file_format_version,
                            s.generator,
                            s.copper_layers.len(),
                            s.footprints.len(),
                            s.pads,
                            s.tracks,
                            s.arcs,
                            s.vias,
                            s.zones,
                            s.drawings
                        );
                        for d in &l.diagnostics {
                            println!("  aviso: {d}");
                        }
                    }
                    Err(e) => fail(e),
                }
            }
        }
        "normalize" => {
            let (Some(input), Some(output)) = (args.get(1), args.get(2)) else {
                usage()
            };
            match roundtrip_normalize(Path::new(input), Path::new(output)) {
                Ok(s) => println!(
                    "ok · roundtrip {} pegas · {} trilhas · {} vias",
                    s.footprints.len(),
                    s.tracks,
                    s.vias
                ),
                Err(e) => fail(e),
            }
        }
        "import" => {
            let (Some(input), Some(output)) = (args.get(1), args.get(2)) else {
                usage()
            };
            let name = flag(&args, "--name");
            let time = flag(&args, "--time").unwrap_or_default();
            match import_kicad_pcb(Path::new(input), Path::new(output), name.as_deref(), &time) {
                Ok(p) => println!(
                    "importado {input} -> {output} · {} pegas · {} nets · histórico {}",
                    p.documents["board.json"]["footprints"]
                        .as_array()
                        .map(|a| a.len())
                        .unwrap_or(0),
                    p.documents["board.json"]["nets"]
                        .as_array()
                        .map(|a| a.len())
                        .unwrap_or(0),
                    p.history.len()
                ),
                Err(e) => fail(e),
            }
        }
        "inspect-sch" => {
            let Some(path) = args.get(1) else { usage() };
            match load_kicad_sch(path) {
                Ok(l) => {
                    if args.iter().any(|a| a == "--json") {
                        match serde_json::to_string_pretty(&l.summary) {
                            Ok(s) => println!("{s}"),
                            Err(e) => fail(e),
                        }
                    } else {
                        let s = &l.summary;
                        println!(
                            "KiCad sch {} · gerador {} · papel {} · {} símbolos · {} fios/buses · {} rótulos · {} folhas · {} junções · {} no-connect · {} textos · {} formas · {} lib_symbols",
                            s.file_version,
                            s.generator_version,
                            s.paper,
                            s.symbols.len(),
                            s.wires.len(),
                            s.labels.len(),
                            s.sheets.len(),
                            s.junctions,
                            s.no_connects,
                            s.texts,
                            s.shapes,
                            s.lib_symbols
                        );
                        for w in &l.warnings {
                            println!("  aviso: {w}");
                        }
                    }
                }
                Err(e) => fail(e),
            }
        }
        "normalize-sch" => {
            let (Some(input), Some(output)) = (args.get(1), args.get(2)) else {
                usage()
            };
            match roundtrip_normalize_sch(Path::new(input), Path::new(output)) {
                Ok(s) => println!(
                    "ok · roundtrip {} símbolos · {} fios · {} rótulos · {} folhas",
                    s.symbols.len(),
                    s.wires.len(),
                    s.labels.len(),
                    s.sheets.len()
                ),
                Err(e) => fail(e),
            }
        }
        "import-sch" => {
            let (Some(input), Some(output)) = (args.get(1), args.get(2)) else {
                usage()
            };
            let name = flag(&args, "--name");
            let time = flag(&args, "--time").unwrap_or_default();
            match import_kicad_sch(Path::new(input), Path::new(output), name.as_deref(), &time) {
                Ok(p) => println!(
                    "importado {input} -> {output} · {} símbolos · {} rótulos · histórico {}",
                    p.documents["schematic.json"]["symbols"]
                        .as_array()
                        .map(|a| a.len())
                        .unwrap_or(0),
                    p.documents["schematic.json"]["labels"]
                        .as_array()
                        .map(|a| a.len())
                        .unwrap_or(0),
                    p.history.len()
                ),
                Err(e) => fail(e),
            }
        }
        "inspect-mod" => {
            let Some(path) = args.get(1) else { usage() };
            match load_kicad_mod(path) {
                Ok(l) => {
                    if args.iter().any(|a| a == "--json") {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&l.summary).unwrap_or_default()
                        );
                    } else {
                        let s = &l.summary;
                        println!(
                            "footprint {}:{} · camada {} · {} pads · {} desenhos · {} modelos · {} zonas · pos ({}, {}) nm · rot {:.2}°",
                            s.library, s.item, s.layer, s.pads.len(), s.sketches, s.models, s.zones, s.x_nm, s.y_nm, s.rotation_deg
                        );
                    }
                }
                Err(e) => fail(e),
            }
        }
        "inspect-sym" => {
            let Some(path) = args.get(1) else { usage() };
            match load_kicad_sym(path) {
                Ok(l) => {
                    if args.iter().any(|a| a == "--json") {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&l.summary).unwrap_or_default()
                        );
                    } else {
                        let s = &l.summary;
                        println!("symbol lib v{} · {} símbolo(s)", s.version, s.symbols.len());
                        for sym in &s.symbols {
                            println!(
                                "  {} · ref {} · valor {} · {} unidade(s) · {} pinos · {} formas",
                                sym.name,
                                sym.reference,
                                sym.value,
                                sym.unit_count,
                                sym.pins.len(),
                                sym.shapes
                            );
                        }
                    }
                }
                Err(e) => fail(e),
            }
        }
        "inspect-pro" => {
            let Some(path) = args.get(1) else { usage() };
            match load_kicad_pro(Path::new(path)) {
                Ok((summary, _)) => {
                    if args.iter().any(|a| a == "--json") {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&summary).unwrap_or_default()
                        );
                    } else {
                        println!(
                            "kicad_pro · {} bytes · {} classes de rede [{}] · {} chaves",
                            summary.bytes,
                            summary.net_classes.len(),
                            summary.net_classes.join(", "),
                            summary.top_keys.len()
                        );
                    }
                }
                Err(e) => fail(e),
            }
        }
        "import-project" => {
            let (Some(input), Some(output)) = (args.get(1), args.get(2)) else {
                usage()
            };
            let time = flag(&args, "--time").unwrap_or_default();
            match import_kicad_project(Path::new(input), Path::new(output), &time) {
                Ok(p) => println!(
                    "projeto importado {input} -> {output} · {} documentos · {} blobs · {} revisão(ões)",
                    p.documents.len(), p.blobs.len(), p.history.len()
                ),
                Err(e) => fail(e),
            }
        }
        "export-project" => {
            let (Some(input), Some(output)) = (args.get(1), args.get(2)) else {
                usage()
            };
            let normalize = args.iter().any(|a| a == "--normalize");
            match export_kicad_project(Path::new(input), Path::new(output), normalize) {
                Ok(rep) => println!(
                    "exportados {} arquivo(s) para {output}{}",
                    rep.files.len(),
                    if rep.had_edits {
                        " (demais arquivos originais; placa gerada do modelo tipado source + edits)"
                    } else if rep.normalized {
                        " (normalizados pelo engine)"
                    } else {
                        " (bytes originais)"
                    }
                ),
                Err(e) => fail(e),
            }
        }
        _ => usage(),
    }
}
