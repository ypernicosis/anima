//! CLI da ponte Godot 4 <-> Anima.

use godot_ponte::{exportar_anima, importar_godot, Relatorio};
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

const USO: &str = "\
godot-ponte — ponte de compatibilidade Godot 4 <-> Anima

uso:
  godot-ponte importar <origem_godot> <destino_anima>
  godot-ponte exportar <origem_anima> <destino_godot>
  godot-ponte ajuda | --help | --version
";

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if args.is_empty() {
        eprint!("{USO}");
        return ExitCode::from(2);
    }
    let cmd = args[0].to_string_lossy();
    match cmd.as_ref() {
        "ajuda" | "--help" | "-h" | "help" => {
            print!("{USO}");
            ExitCode::SUCCESS
        }
        "--version" | "-V" => {
            println!("godot-ponte {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        "importar" => executar(&args, true),
        "exportar" => executar(&args, false),
        outro => {
            eprintln!("comando desconhecido: {outro}");
            eprint!("{USO}");
            ExitCode::from(2)
        }
    }
}

fn executar(args: &[OsString], importar: bool) -> ExitCode {
    if args.len() != 3 {
        eprintln!("número de argumentos inválido");
        eprint!("{USO}");
        return ExitCode::from(2);
    }
    let origem = Path::new(&args[1]);
    let destino = Path::new(&args[2]);
    let resultado = if importar {
        importar_godot(origem, destino)
    } else {
        exportar_anima(origem, destino)
    };
    match resultado {
        Ok(relatorio) => {
            imprimir_relatorio(
                if importar {
                    "importação"
                } else {
                    "exportação"
                },
                &relatorio,
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::from(1)
        }
    }
}

fn imprimir_relatorio(operacao: &str, relatorio: &Relatorio) {
    println!("{}", relatorio.resumo(operacao));
    if !relatorio.avisos.is_empty() {
        println!("avisos:");
        for aviso in &relatorio.avisos {
            println!("  - {aviso}");
        }
    }
}
