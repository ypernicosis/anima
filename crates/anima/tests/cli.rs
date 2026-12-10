//! The launcher's command line is part of the contract: scripts and the
//! desktop entry use it. These tests do not open a window.

use std::process::Command;

fn anima() -> Command {
    Command::new(env!("CARGO_BIN_EXE_anima"))
}

#[test]
fn lista_os_dois_modos() {
    let out = anima().arg("--list").output().expect("roda anima --list");
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("ateliet"), "{text}");
    assert!(text.contains("techne"), "{text}");
    assert!(text.contains("vault"), "{text}");
}

#[test]
fn ajuda_mostra_o_contrato() {
    let out = anima().arg("--help").output().expect("roda anima --help");
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    for needle in ["--open", "--vault", "--list", "enter abrir"] {
        assert!(text.contains(needle), "faltou {needle}: {text}");
    }
}

#[test]
fn versao_sai_sozinha() {
    let out = anima()
        .arg("--version")
        .output()
        .expect("roda anima --version");
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(text.trim(), format!("anima {}", env!("CARGO_PKG_VERSION")));
}

#[test]
fn modo_desconhecido_e_erro_de_uso() {
    let out = anima()
        .args(["--open", "nao-existe"])
        .output()
        .expect("roda");
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("modo desconhecido"), "{err}");
}
