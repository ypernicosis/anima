use std::path::Path;

use techne_eda_check::{
    check_pcb, check_schematic, check_teda, check_teda_schematic, CheckKind, CheckReport,
};

const USAGE: &str = "uso: teda-check <pcb|teda|sch|teda-sch> <arquivo> [--json]\n  pcb      <arquivo.kicad_pcb>  DRC + conectividade\n  teda     <arquivo.teda>       DRC da placa preservada em source/ (com edits/board.json)\n  sch      <arquivo.kicad_sch>  ERC\n  teda-sch <arquivo.teda>       ERC do esquemático preservado em source/";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        println!("{USAGE}");
        return;
    }

    let mut json = false;
    let mut positional = Vec::new();
    for arg in &args {
        match arg.as_str() {
            "--json" => json = true,
            other if other.starts_with('-') => {
                eprintln!("uso inválido: opção desconhecida {other:?}\n{USAGE}");
                std::process::exit(2);
            }
            _ => positional.push(arg.as_str()),
        }
    }
    if positional.len() != 2 {
        eprintln!("uso inválido: esperado subcomando e arquivo\n{USAGE}");
        std::process::exit(2);
    }
    let (command, path) = (positional[0], Path::new(positional[1]));
    let result = match command {
        "pcb" => check_pcb(path),
        "teda" => check_teda(path),
        "sch" => check_schematic(path),
        "teda-sch" => check_teda_schematic(path),
        other => {
            eprintln!("uso inválido: subcomando desconhecido {other:?}\n{USAGE}");
            std::process::exit(2);
        }
    };
    match result {
        Ok(report) => {
            if json {
                match serde_json::to_string_pretty(&report) {
                    Ok(text) => println!("{text}"),
                    Err(error) => {
                        eprintln!("erro ao serializar relatório: {error}");
                        std::process::exit(1);
                    }
                }
            } else {
                print_human(&report);
            }
        }
        Err(error) => {
            eprintln!("erro: {error}");
            std::process::exit(1);
        }
    }
}

fn print_human(report: &CheckReport) {
    let kind = match report.kind {
        CheckKind::Drc => "DRC",
        CheckKind::Erc => "ERC",
    };
    println!("{kind}: {}", report.source);
    println!("schema: {}", report.schema);
    println!("total: {}", report.violations.len());
    println!("erros: {}", report.errors);
    println!("avisos: {}", report.warnings);
    println!("não-conectados: {}", report.unconnected);
    println!("tempo: {:.2} ms", report.elapsed_ms);

    if !report.counts_by_rule.is_empty() {
        println!("por regra:");
        for (rule, count) in &report.counts_by_rule {
            println!("  {rule}: {count}");
        }
    }

    if !report.violations.is_empty() {
        const SHOWN: usize = 25;
        println!("violações:");
        for violation in report.violations.iter().take(SHOWN) {
            let position = violation
                .at_mm
                .map(|[x, y]| format!(" @({x:.3}, {y:.3}) mm"))
                .unwrap_or_default();
            let refs = if violation.refs.is_empty() {
                String::new()
            } else {
                format!(" [{}]", violation.refs.join(", "))
            };
            println!(
                "  #{:>4} [{}/{}] {}{}: {}",
                violation.index,
                violation.severity,
                violation.rule,
                position,
                refs,
                violation.message
            );
        }
        if report.violations.len() > SHOWN {
            println!("  ... e mais {} violações", report.violations.len() - SHOWN);
        }
    }

    if !report.notes.is_empty() {
        println!("notas:");
        for note in &report.notes {
            println!("  - {note}");
        }
    }
}
