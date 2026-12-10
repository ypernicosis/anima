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
    assert!(
        text.lines()
            .any(|line| line.trim_start().starts_with("ateliet")),
        "falta a linha do modo ateliet: {text}"
    );
    assert!(
        text.lines()
            .any(|line| line.trim_start().starts_with("techne")),
        "falta a linha do modo techne: {text}"
    );
}

#[test]
fn ajuda_mostra_o_contrato() {
    let out = anima().arg("--help").output().expect("roda anima --help");
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    for needle in ["--open", "--vault", "--studio", "--list", "enter abrir"] {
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

fn uso_invalido(args: &[&str]) -> (i32, String) {
    let out = anima().args(args).output().expect("roda anima");
    let code = out.status.code().expect("o processo terminou");
    (code, String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn argumento_desconhecido_sai_com_2() {
    let (code, err) = uso_invalido(&["--nao-existe"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("argumento desconhecido"), "{err}");
}

#[test]
fn vault_inexistente_sai_com_2() {
    let path =
        std::env::temp_dir().join(format!("anima-qa-vault-inexistente-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    let vault = path.to_string_lossy().into_owned();
    let (code, err) = uso_invalido(&["--vault", &vault]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("vault não encontrado"), "{err}");
}

#[test]
fn tema_invalido_sai_com_2() {
    let (code, err) = uso_invalido(&["--theme", "roxo"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("tema desconhecido"), "{err}");
}

#[test]
fn opcoes_sem_valor_saem_com_2() {
    for args in [
        &["--open"][..],
        &["--vault"][..],
        &["--theme"][..],
        &["--studio"][..],
    ] {
        let (code, err) = uso_invalido(args);
        assert_eq!(code, 2, "{args:?}: {err}");
        assert!(err.contains("precisa de"), "{args:?}: {err}");
    }
}

#[test]
fn estudio_fora_do_techne_sai_com_2() {
    let (code, err) = uso_invalido(&["--open", "ateliet", "--studio", "cinema"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("só do techne"), "{err}");
}

#[test]
fn valores_vazios_nao_panicam() {
    for (args, needle) in [
        (&["--open", ""][..], "modo desconhecido"),
        (&["--vault", ""][..], "vault não encontrado"),
        (&["--theme", ""][..], "tema desconhecido"),
    ] {
        let (code, err) = uso_invalido(args);
        assert_eq!(code, 2, "{args:?}: {err}");
        assert!(err.contains(needle), "{args:?}: {err}");
    }
}

#[test]
fn list_sobrevive_a_config_corrompida() {
    let home = std::env::temp_dir().join(format!("anima-qa-home-{}", std::process::id()));
    let mac = home.join("Library/Application Support/anima");
    let xdg = home.join(".config/anima");
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&mac).unwrap();
    std::fs::create_dir_all(&xdg).unwrap();
    for dir in [&mac, &xdg] {
        std::fs::write(dir.join("config.json"), "{ nao é json").unwrap();
    }

    let out = anima()
        .arg("--list")
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .output()
        .expect("roda anima --list");
    let _ = std::fs::remove_dir_all(&home);

    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("vault"), "o default deveria aparecer: {text}");
}
