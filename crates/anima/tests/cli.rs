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
fn ajuda_mostra_arquivo_continuar_e_verificar_atualizacao() {
    let out = anima().arg("--help").output().expect("roda anima --help");
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    for needle in ["--file", "--continue", "--verify-update"] {
        assert!(text.contains(needle), "faltou {needle}: {text}");
    }
}

// ── config isolada por HOME temporário ──────────────────────────────────────

struct Home {
    dir: std::path::PathBuf,
}

impl Home {
    fn new(tag: &str) -> Home {
        let dir = std::env::temp_dir().join(format!(
            "anima-l2-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Home { dir }
    }

    fn mac_config(&self) -> std::path::PathBuf {
        self.dir
            .join("Library/Application Support/anima/config.json")
    }

    fn xdg_config(&self) -> std::path::PathBuf {
        self.dir.join(".config/anima/config.json")
    }

    fn write_config_both(&self, text: &str) {
        for path in [self.mac_config(), self.xdg_config()] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    fn read_config(&self) -> serde_json::Value {
        let path = if self.mac_config().is_file() {
            self.mac_config()
        } else {
            self.xdg_config()
        };
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("config não gravada em {}: {e}", path.display()));
        serde_json::from_str(&text).unwrap()
    }

    fn animate(&self) -> Command {
        let mut cmd = anima();
        cmd.env("HOME", &self.dir)
            .env("XDG_CONFIG_HOME", self.dir.join(".config"));
        cmd
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Um binário de modo falso que grava os argumentos recebidos.
fn modo_falso(home: &Home, nome: &str) -> std::path::PathBuf {
    let script = home.dir.join(nome);
    std::fs::write(
        &script,
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$HOME/mode-args.txt\"\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    script
}

fn args_do_modo(home: &Home, _script: &std::path::Path) -> String {
    // O lançador faz spawn e sai; o modo falso grava o arquivo logo em seguida.
    let file = home.dir.join("mode-args.txt");
    for _ in 0..300 {
        if let Ok(text) = std::fs::read_to_string(&file) {
            if !text.is_empty() {
                return text;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!(
        "o modo falso não gravou os argumentos em {}",
        file.display()
    )
}

fn limpa_args_do_modo(home: &Home) {
    let _ = std::fs::remove_file(home.dir.join("mode-args.txt"));
}

#[test]
fn file_e_continue_abrem_o_arquivo_e_gravam_config_v2() {
    let home = Home::new("continuar");
    let vault = home.dir.join("vault");
    std::fs::create_dir_all(&vault).unwrap();
    let nota = vault.join("nota.md");
    std::fs::write(&nota, "# nota").unwrap();
    let vault = std::fs::canonicalize(&vault).unwrap();
    let nota = std::fs::canonicalize(&nota).unwrap();
    let falso = modo_falso(&home, "ateliet");

    // `anima --open ateliet --vault <v> --file <nota>` passa o arquivo ao modo
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .args(["--open", "ateliet", "--vault"])
        .arg(&vault)
        .arg("--file")
        .arg(&nota)
        .output()
        .expect("roda anima");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("arquivo"), "{stdout}");
    assert_eq!(args_do_modo(&home, &falso).trim(), nota.to_string_lossy());

    let cfg = home.read_config();
    assert_eq!(cfg["version"], 2, "{cfg}");
    assert_eq!(cfg["last_mode"], "ateliet");
    assert_eq!(cfg["last_vault"], vault.to_string_lossy().as_ref());
    assert_eq!(cfg["last_file"], nota.to_string_lossy().as_ref());
    assert_eq!(
        cfg["recent_files"][0]["path"],
        nota.to_string_lossy().as_ref()
    );
    assert_eq!(cfg["recent_files"][0]["mode"], "ateliet");
    assert_eq!(
        cfg["recent_files"][0]["vault"],
        vault.to_string_lossy().as_ref()
    );

    // `--continue` reabre o mesmo arquivo (implícito: último modo = ateliet)
    limpa_args_do_modo(&home);
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .arg("--continue")
        .output()
        .expect("roda anima");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(args_do_modo(&home, &falso).trim(), nota.to_string_lossy());

    // `--open ateliet --continue` também
    limpa_args_do_modo(&home);
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .args(["--open", "ateliet", "--continue"])
        .output()
        .expect("roda anima");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(args_do_modo(&home, &falso).trim(), nota.to_string_lossy());

    // `--file` sem `--open` usa o modo em que o arquivo foi aberto por último
    limpa_args_do_modo(&home);
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .arg("--file")
        .arg(&nota)
        .output()
        .expect("roda anima");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(args_do_modo(&home, &falso).trim(), nota.to_string_lossy());

    // `--list` mostra o "continuar" do modo
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .arg("--list")
        .output()
        .expect("roda anima");
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.lines()
            .any(|l| l.trim_start().starts_with("continuar ateliet") && l.contains("nota.md")),
        "faltou a linha de continuar: {text}"
    );
}

#[test]
fn file_continue_e_verify_tem_erros_de_uso_claros() {
    let home = Home::new("erros");
    let falso = modo_falso(&home, "ateliet");

    // sem arquivo recente: --continue é erro de uso
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .arg("--continue")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("nenhum arquivo recente"), "{err}");

    // arquivo inexistente
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .args(["--open", "ateliet", "--file"])
        .arg(home.dir.join("nao-existe.md"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("arquivo não encontrado"), "{err}");

    // --file e --continue juntos
    let nota = home.dir.join("nota.md");
    std::fs::write(&nota, "x").unwrap();
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .args(["--open", "ateliet", "--continue", "--file"])
        .arg(&nota)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("não os dois"), "{err}");

    // --file / --continue sem valor
    let (code, err) = uso_invalido(&["--file"]);
    assert_eq!(code, 2);
    assert!(err.contains("precisa de"), "{err}");
    let (code, err) = uso_invalido(&["--verify-update"]);
    assert_eq!(code, 2);
    assert!(err.contains("precisa de"), "{err}");

    // --continue com arquivo que sumiu: diz qual arquivo
    home.write_config_both(&format!(
        r#"{{
            "version": 2,
            "last_vault": "{}",
            "last_mode": "ateliet",
            "theme": "dark",
            "stay_open": false,
            "vaults": [],
            "last_file": "{0}/sumiu.md",
            "recent_files": [
                {{"path": "{0}/sumiu.md", "mode": "ateliet", "vault": "{0}", "opened_ms": 1}}
            ],
            "update_key": null
        }}"#,
        home.dir.display()
    ));
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .arg("--continue")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("não existe mais"), "{err}");
    assert!(err.contains("sumiu.md"), "{err}");
}

fn ssh_keygen_ok() -> bool {
    Command::new("ssh-keygen")
        .arg("-V")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[test]
fn verify_update_recusa_sem_assinatura_valida_e_aceita_assinada() {
    if !ssh_keygen_ok() {
        eprintln!("ssh-keygen indisponível; pulando teste de atualização assinada");
        return;
    }
    use anima_core::signed::{sha256_hex, MANIFEST_FILE, SIGNATURE_FILE};

    let home = Home::new("update");
    let key = home.dir.join("release");
    let status = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "teste", "-f"])
        .arg(&key)
        .status()
        .unwrap();
    assert!(status.success());
    let public = std::fs::read_to_string(key.with_extension("pub")).unwrap();

    let dir = home.dir.join("update");
    std::fs::create_dir_all(&dir).unwrap();
    let artifact = b"anima-0.2.0 zip bytes";
    std::fs::write(dir.join("anima-0.2.0.zip"), artifact).unwrap();
    let manifest = format!(
        r#"{{"schema":1,"version":"0.2.0","artifact":{{"name":"anima-0.2.0.zip","sha256":"{}"}}}}"#,
        sha256_hex(artifact)
    );
    std::fs::write(dir.join(MANIFEST_FILE), &manifest).unwrap();

    // config v2 com a chave de teste como update_key (override local da pinned)
    home.write_config_both(&format!(
        r#"{{"version":2,"theme":"dark","update_key":{:?}}}"#,
        public.trim()
    ));

    // sem assinatura: recusa e não imprime aceite
    let out = home
        .animate()
        .arg("--verify-update")
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("atualização recusada"), "{err}");
    assert!(err.contains("assinatura ausente"), "{err}");

    // assinatura real via ssh-keygen
    let status = Command::new("ssh-keygen")
        .args(["-Y", "sign", "-q", "-f"])
        .arg(&key)
        .args(["-n", "anima-update"])
        .arg(dir.join(MANIFEST_FILE))
        .status()
        .unwrap();
    assert!(status.success());
    assert!(dir.join(SIGNATURE_FILE).is_file());

    let out = home
        .animate()
        .arg("--verify-update")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("0.2.0"), "{stdout}");
    assert!(stdout.contains("artefato confere"), "{stdout}");

    // artefato adulterado: recusa pelo hash
    std::fs::write(dir.join("anima-0.2.0.zip"), b"outro pacote").unwrap();
    let out = home
        .animate()
        .arg("--verify-update")
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("artefato não confere"), "{err}");
    std::fs::write(dir.join("anima-0.2.0.zip"), artifact).unwrap();

    // sem o override, a chave fixada da suíte não confia nesta chave de teste
    home.write_config_both(r#"{"version":2,"theme":"dark","update_key":null}"#);
    let out = home
        .animate()
        .arg("--verify-update")
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("assinatura de atualização inválida"), "{err}");
}

#[test]
fn script_sign_update_gera_manifesto_aceito_pelo_cli() {
    if !ssh_keygen_ok() {
        eprintln!("ssh-keygen indisponível; pulando teste do script de assinatura");
        return;
    }
    let home = Home::new("script");
    let script =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/sign-update.sh");
    let key = home.dir.join("release");
    let out = Command::new("sh")
        .arg(&script)
        .arg("keygen")
        .arg(&key)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let public = std::fs::read_to_string(key.with_extension("pub")).unwrap();
    assert!(public.starts_with("ssh-ed25519 "), "{public}");

    let artifact = home.dir.join("anima-0.3.0.zip");
    std::fs::write(&artifact, b"pacote novo").unwrap();
    let out_dir = home.dir.join("out");
    let out = Command::new("sh")
        .arg(&script)
        .arg("--key")
        .arg(&key)
        .args(["--version", "0.3.0", "--artifact"])
        .arg(&artifact)
        .args([
            "--url",
            "https://exemplo.test/anima-0.3.0.zip",
            "--notes",
            "assinada pelo script",
            "--out",
        ])
        .arg(&out_dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out_dir.join("manifest.json").is_file());
    assert!(out_dir.join("manifest.json.sig").is_file());
    assert!(out_dir.join("anima-0.3.0.zip").is_file());
    let manifest_text = std::fs::read_to_string(out_dir.join("manifest.json")).unwrap();
    assert!(
        manifest_text.contains("\"url\": \"https://exemplo.test/anima-0.3.0.zip\""),
        "{manifest_text}"
    );

    home.write_config_both(&format!(
        r#"{{"version":2,"theme":"dark","update_key":{:?}}}"#,
        public.trim()
    ));
    let out = home
        .animate()
        .arg("--verify-update")
        .arg(&out_dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("0.3.0"), "{stdout}");
    assert!(stdout.contains("artefato confere"), "{stdout}");

    // manifesto alterado depois de assinado não confere mais
    let manifest_path = out_dir.join("manifest.json");
    let text = std::fs::read_to_string(&manifest_path).unwrap();
    std::fs::write(&manifest_path, text.replace("0.3.0", "0.3.1")).unwrap();
    let out = home
        .animate()
        .arg("--verify-update")
        .arg(&out_dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("assinatura de atualização inválida"), "{err}");
}

#[test]
fn vault_tolerante_aceita_aspas_espacos_til_e_flag_igual() {
    let home = Home::new("vault-tolerante");
    let vault = home.dir.join("Meu Vault");
    std::fs::create_dir_all(&vault).unwrap();
    let vault_c = std::fs::canonicalize(&vault).unwrap();
    let falso = modo_falso(&home, "ateliet");

    // aspas externas (como vem do "Copiar como nome do caminho" do Finder)
    let citado = format!("\"{}\"", vault.display());
    limpa_args_do_modo(&home);
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .args(["--open", "ateliet", "--vault"])
        .arg(&citado)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        args_do_modo(&home, &falso).trim(),
        vault_c.to_string_lossy()
    );
    assert_eq!(
        home.read_config()["last_vault"],
        vault_c.to_string_lossy().as_ref()
    );

    // ~/Meu Vault/ (til + barra final) com --open=... e --vault=...
    limpa_args_do_modo(&home);
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .args(["--open=ateliet", "--vault=~/Meu Vault/"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        args_do_modo(&home, &falso).trim(),
        vault_c.to_string_lossy()
    );
    assert_eq!(
        home.read_config()["last_vault"],
        vault_c.to_string_lossy().as_ref()
    );

    // barra invertida escapando o espaço
    limpa_args_do_modo(&home);
    let escapado = format!("{}/Meu\\ Vault", home.dir.display());
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .args(["--open", "ateliet", "--vault"])
        .arg(&escapado)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        args_do_modo(&home, &falso).trim(),
        vault_c.to_string_lossy()
    );

    // --file=<caminho com espaço>
    let nota = vault.join("minha nota.md");
    std::fs::write(&nota, "oi").unwrap();
    let nota_c = std::fs::canonicalize(&nota).unwrap();
    limpa_args_do_modo(&home);
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .arg(format!("--file={}", nota.display()))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(args_do_modo(&home, &falso).trim(), nota_c.to_string_lossy());
}

#[test]
fn tema_aceita_maiusculas_e_flag_igual() {
    let home = Home::new("tema");
    let falso = modo_falso(&home, "ateliet");
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .args(["--open=ateliet", "--theme=ESCURO"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(home.read_config()["theme"], "dark");

    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .args(["--open", "ateliet", "--theme", " Light "])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(home.read_config()["theme"], "light");
}

#[test]
fn estudio_invalido_sai_com_2_listando_os_valores() {
    for args in [
        &["--open", "techne", "--studio", "typo"][..],
        &["--open", "techne", "--studio=typo"][..],
        &["--open", "techne", "--studio=CINEMA"][..],
        &["--studio", "typo"][..],
    ] {
        let (code, err) = uso_invalido(args);
        assert_eq!(code, 2, "{args:?}: {err}");
        assert!(err.contains("estúdio desconhecido"), "{args:?}: {err}");
        for v in ["letter", "visual", "cinema", "audio", "dev"] {
            assert!(err.contains(v), "{args:?}: faltou {v}: {err}");
        }
    }
}

#[test]
fn estudio_valido_passa_com_igual() {
    let home = Home::new("studio");
    let falso = modo_falso(&home, "techne");
    let out = home
        .animate()
        .env("ANIMA_TECHNE", &falso)
        .args(["--open=techne", "--studio=cinema"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(args_do_modo(&home, &falso).trim(), "--studio=cinema");
}

#[test]
fn verify_update_aceita_igual() {
    let (code, err) = uso_invalido(&["--verify-update=/caminho/que/nao/existe"]);
    assert_eq!(code, 1, "{err}");
    assert!(!err.contains("argumento desconhecido"), "{err}");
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

#[test]
fn studio_sem_open_implica_techne() {
    let home = Home::new("studio-implicito");
    let falso = modo_falso(&home, "techne");
    let out = home
        .animate()
        .env("ANIMA_TECHNE", &falso)
        .args(["--studio", "cinema"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(args_do_modo(&home, &falso).trim(), "--studio=cinema");
    assert_eq!(home.read_config()["last_mode"], "techne");
}

#[test]
fn file_de_outro_cofre_deriva_o_cofre_e_continua_nele() {
    let home = Home::new("file-cofre");
    let vault_a = home.dir.join("cofre-a");
    let vault_b = home.dir.join("cofre-b");
    std::fs::create_dir_all(vault_a.join(anima_core::CONFIG_DIR)).unwrap();
    std::fs::create_dir_all(vault_b.join(anima_core::CONFIG_DIR)).unwrap();
    let sub = vault_b.join("sub").join("notas");
    std::fs::create_dir_all(&sub).unwrap();
    let nota = sub.join("ideia.md");
    std::fs::write(&nota, "# ideia").unwrap();
    let vault_b_c = std::fs::canonicalize(&vault_b).unwrap();
    let nota_c = std::fs::canonicalize(&nota).unwrap();
    let falso = modo_falso(&home, "ateliet");

    // primeiro lembra o cofre A
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .args(["--open", "ateliet", "--vault"])
        .arg(&vault_a)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let vault_a_c = std::fs::canonicalize(&vault_a).unwrap();
    assert_eq!(
        home.read_config()["last_vault"],
        vault_a_c.to_string_lossy().as_ref()
    );
    // espera o processo falso terminar de gravar antes de limpar o arquivo
    assert_eq!(
        args_do_modo(&home, &falso).trim(),
        vault_a_c.to_string_lossy()
    );

    // abre uma nota aninhada do cofre B: o cofre derivado pela pasta de configuração vale
    limpa_args_do_modo(&home);
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .args(["--open", "ateliet", "--file"])
        .arg(&nota)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(args_do_modo(&home, &falso).trim(), nota_c.to_string_lossy());
    let cfg = home.read_config();
    assert_eq!(cfg["last_file"], nota_c.to_string_lossy().as_ref());
    assert_eq!(
        cfg["recent_files"][0]["vault"],
        vault_b_c.to_string_lossy().as_ref(),
        "{cfg}"
    );
    assert_eq!(cfg["last_vault"], vault_b_c.to_string_lossy().as_ref());

    // --continue reabre a nota no cofre B
    limpa_args_do_modo(&home);
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .arg("--continue")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(args_do_modo(&home, &falso).trim(), nota_c.to_string_lossy());
}

#[test]
fn continue_pula_o_arquivo_apagado_e_abre_o_anterior() {
    let home = Home::new("continue-pula");
    let vault = home.dir.join("vault");
    std::fs::create_dir_all(&vault).unwrap();
    let antiga = vault.join("antiga.md");
    std::fs::write(&antiga, "antiga").unwrap();
    let antiga_c = std::fs::canonicalize(&antiga).unwrap();
    let vault_c = std::fs::canonicalize(&vault).unwrap();
    let falso = modo_falso(&home, "ateliet");
    home.write_config_both(&format!(
        r#"{{
            "version": 2,
            "last_vault": "{v}",
            "last_mode": "ateliet",
            "theme": "dark",
            "stay_open": false,
            "vaults": [],
            "last_file": "{sumiu}",
            "recent_files": [
                {{"path": "{sumiu}", "mode": "ateliet", "vault": "{v}", "opened_ms": 2}},
                {{"path": "{antiga}", "mode": "ateliet", "vault": "{v}", "opened_ms": 1}}
            ],
            "update_key": null
        }}"#,
        v = vault_c.display(),
        sumiu = vault_c.join("sumiu.md").display(),
        antiga = antiga_c.display()
    ));

    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .arg("--continue")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        args_do_modo(&home, &falso).trim(),
        antiga_c.to_string_lossy()
    );

    // --list também mostra o anterior ainda existente
    let out = home
        .animate()
        .env("ANIMA_ATELIET", &falso)
        .arg("--list")
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("antiga.md"), "{text}");
}

#[test]
fn ajuda_mostra_update_da_suite() {
    let out = anima().arg("--help").output().expect("roda anima --help");
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    for needle in ["--update", "--update-status", "suíte inteira"] {
        assert!(text.contains(needle), "faltou {needle}: {text}");
    }
}

#[test]
fn update_status_sem_manifesto_e_idle_sem_erro() {
    let home = Home::new("update-status-vazio");
    let dir = home.dir.join("update-vazio");
    let out = home
        .animate()
        .env("ANIMA_UPDATE_DIR", &dir)
        .arg("--update-status")
        .output()
        .expect("roda anima --update-status");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let status: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&out.stdout).trim()).unwrap();
    assert_eq!(status["available"], false, "{status}");
    assert_eq!(status["source"], "sem manifesto assinado");
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn bin_exec(path: &std::path::Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(target_os = "macos")]
fn empacotar_suite(dir: &std::path::Path, nome: &str, bins: &[&str]) -> std::path::PathBuf {
    let app = dir.join("build").join("anima.app");
    let macos = app.join("Contents").join("MacOS");
    let _ = std::fs::remove_dir_all(dir.join("build"));
    std::fs::create_dir_all(&macos).unwrap();
    std::fs::write(app.join("Contents/Info.plist"), "<plist/>").unwrap();
    for bin in bins {
        bin_exec(&macos.join(bin), &format!("novo {bin}"));
    }
    let zip = dir.join(nome);
    let out = Command::new("ditto")
        .args(["-c", "-k", "--keepParent"])
        .arg(&app)
        .arg(&zip)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "ditto: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    zip
}

#[cfg(target_os = "linux")]
fn empacotar_suite(dir: &std::path::Path, nome: &str, bins: &[&str]) -> std::path::PathBuf {
    let root = dir.join("build");
    let pkg = root.join("anima-test");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&pkg).unwrap();
    for bin in bins {
        bin_exec(&pkg.join("bin").join(bin), &format!("novo {bin}"));
    }
    std::fs::write(
        pkg.join("install.sh"),
        "#!/bin/sh\nset -eu\nHERE=$(CDPATH= cd -- \"$(dirname -- \"$0\")\" && pwd)\nPREFIX=\"${PREFIX:-$HOME/.local}\"\nmkdir -p \"$PREFIX/bin\"\nfor b in anima ateliet techne; do\n  if [ -f \"$HERE/bin/$b\" ]; then install -m 0755 \"$HERE/bin/$b\" \"$PREFIX/bin/$b\"; fi\ndone\n",
    )
    .unwrap();
    let archive = dir.join(nome);
    let out = Command::new("tar")
        .args(["-C"])
        .arg(&root)
        .args(["-czf"])
        .arg(&archive)
        .arg("anima-test")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "tar: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    archive
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn preparar_update_assinado(home: &Home, update_dir: &std::path::Path, bins: &[&str]) -> bool {
    if !ssh_keygen_ok() {
        eprintln!("ssh-keygen indisponível; pulando teste de atualização da suíte");
        return false;
    }
    use anima_core::signed::{sha256_hex, MANIFEST_FILE, SIGNATURE_FILE};

    let key = home.dir.join("release");
    let status = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "teste", "-f"])
        .arg(&key)
        .status()
        .unwrap();
    assert!(status.success());
    let public = std::fs::read_to_string(key.with_extension("pub")).unwrap();
    home.write_config_both(&format!(
        r#"{{"version":2,"theme":"dark","update_key":{:?}}}"#,
        public.trim()
    ));

    std::fs::create_dir_all(update_dir).unwrap();
    let work = home.dir.join("pacote");
    std::fs::create_dir_all(&work).unwrap();
    let nome = if cfg!(target_os = "macos") {
        "anima-0.2.0.zip"
    } else {
        "anima-0.2.0-linux.tar.gz"
    };
    let built = empacotar_suite(&work, nome, bins);
    let bytes = std::fs::read(&built).unwrap();
    std::fs::write(update_dir.join(nome), &bytes).unwrap();
    let manifest = format!(
        r#"{{"schema":1,"version":"0.2.0","artifact":{{"name":"{nome}","sha256":"{}"}},"notes":"suíte inteira"}}"#,
        sha256_hex(&bytes)
    );
    std::fs::write(update_dir.join(MANIFEST_FILE), &manifest).unwrap();
    let status = Command::new("ssh-keygen")
        .args(["-Y", "sign", "-q", "-f"])
        .arg(&key)
        .args(["-n", "anima-update"])
        .arg(update_dir.join(MANIFEST_FILE))
        .status()
        .unwrap();
    assert!(status.success());
    assert!(update_dir.join(SIGNATURE_FILE).is_file());
    true
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn falsos_git_e_cargo(home: &Home) {
    // Se o caminho por artefato cair em git/cargo, o marcador aparece (e o
    // comando falso falha com código 99).
    let bin = home.dir.join(".cargo").join("bin");
    for tool in ["cargo", "git"] {
        bin_exec(
            &bin.join(tool),
            &format!("#!/bin/sh\necho {tool} >> \"$HOME/tool-called.txt\"\nexit 99\n"),
        );
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn update_cli_instala_a_suite_inteira_por_artefato_sem_git_nem_cargo() {
    let home = Home::new("suite-update");
    let update_dir = home.dir.join("update");
    if !preparar_update_assinado(&home, &update_dir, &["anima", "ateliet", "techne"]) {
        return;
    }
    falsos_git_e_cargo(&home);

    let mut cmd = home.animate();
    cmd.env("ANIMA_UPDATE_DIR", &update_dir).arg("--update");
    #[cfg(target_os = "macos")]
    let target = {
        let target = home.dir.join("Applications").join("anima.app");
        std::fs::create_dir_all(target.join("Contents")).unwrap();
        std::fs::write(target.join("Contents").join("antigo"), "velho").unwrap();
        cmd.env("ANIMA_INSTALL_APP", &target);
        target
    };
    #[cfg(target_os = "linux")]
    let target = {
        let prefix = home.dir.join("local");
        std::fs::create_dir_all(&prefix).unwrap();
        cmd.env("ANIMA_INSTALL_PREFIX", &prefix);
        prefix
    };

    let out = cmd.output().expect("roda anima --update");
    assert!(
        out.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("suíte atualizada"), "{stdout}");
    assert!(stdout.contains("anima, ateliet e techne"), "{stdout}");
    assert!(!stdout.contains("cargo build"), "{stdout}");
    assert!(
        !home.dir.join("tool-called.txt").exists(),
        "o caminho por artefato não pode chamar git/cargo"
    );

    #[cfg(target_os = "macos")]
    {
        for bin in ["anima", "ateliet", "techne"] {
            assert_eq!(
                std::fs::read_to_string(target.join("Contents/MacOS").join(bin)).unwrap(),
                format!("novo {bin}"),
                "{bin} não foi instalado"
            );
        }
        assert!(!target.join("Contents").join("antigo").exists());
    }
    #[cfg(target_os = "linux")]
    {
        for bin in ["anima", "ateliet", "techne"] {
            assert_eq!(
                std::fs::read_to_string(target.join("bin").join(bin)).unwrap(),
                format!("novo {bin}"),
                "{bin} não foi instalado"
            );
        }
    }

    // --update-status usa o mesmo manifesto assinado e a mesma chave.
    let out = home
        .animate()
        .env("ANIMA_UPDATE_DIR", &update_dir)
        .arg("--update-status")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let status: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&out.stdout).trim()).unwrap();
    assert_eq!(status["available"], true, "{status}");
    assert_eq!(status["latest"], "0.2.0");
    assert_eq!(status["source"], "pacote assinado");
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn update_cli_recusa_artefato_parcial_sem_tocar_nos_binarios_instalados() {
    let home = Home::new("suite-update-parcial");
    let update_dir = home.dir.join("update");
    if !preparar_update_assinado(&home, &update_dir, &["anima"]) {
        return;
    }

    let mut cmd = home.animate();
    cmd.env("ANIMA_UPDATE_DIR", &update_dir).arg("--update");
    #[cfg(target_os = "macos")]
    let marker = {
        let target = home.dir.join("Applications").join("anima.app");
        std::fs::create_dir_all(target.join("Contents")).unwrap();
        let marker = target.join("Contents").join("antigo");
        std::fs::write(&marker, "velho").unwrap();
        cmd.env("ANIMA_INSTALL_APP", &target);
        marker
    };
    #[cfg(target_os = "linux")]
    let marker = {
        let prefix = home.dir.join("local");
        std::fs::create_dir_all(&prefix).unwrap();
        let marker = prefix.join("antigo");
        std::fs::write(&marker, "velho").unwrap();
        cmd.env("ANIMA_INSTALL_PREFIX", &prefix);
        marker
    };

    let out = cmd.output().expect("roda anima --update");
    assert!(!out.status.success(), "artefato parcial não pode instalar");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("pacote inválido"), "{stderr}");
    assert!(
        stderr.contains("ateliet") || stderr.contains("techne"),
        "{stderr}"
    );
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "velho");
}

#[test]
fn config_corrompida_ou_futura_vira_bak_e_avisa_no_stderr() {
    for (tag, texto) in [
        ("corrompida", "{ nao é json"),
        ("futura", r#"{"version": 9, "last_vault": "/tmp/v"}"#),
    ] {
        let home = Home::new(&format!("config-{tag}"));
        home.write_config_both(texto);
        let falso = modo_falso(&home, "ateliet");
        let out = home
            .animate()
            .env("ANIMA_ATELIET", &falso)
            .args(["--open", "ateliet"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{tag}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("aviso"), "{tag}: {err}");
        assert!(err.contains("não foi entendida"), "{tag}: {err}");
        assert!(err.contains(".bak"), "{tag}: {err}");
        // o original está preservado no backup ao lado do config ativo
        let active = if cfg!(target_os = "macos") {
            home.mac_config()
        } else {
            home.xdg_config()
        };
        let bak = active.with_file_name("config.json.bak");
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), texto, "{tag}");
    }
}
