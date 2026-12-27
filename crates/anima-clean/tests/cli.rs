//! Prova de ponta a ponta do binário: `--root` numa árvore temporária,
//! dry-run não apaga, `--now` apaga só o esperado, limiar alto não age.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use tempfile::TempDir;

const DAY: u64 = 86_400;

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![b'x'; bytes]).unwrap();
}

fn age(path: &Path, days: u64) {
    let when = SystemTime::now() - Duration::from_secs(days * DAY + 3600);
    let file = File::open(path).unwrap();
    file.set_times(fs::FileTimes::new().set_modified(when).set_accessed(when))
        .unwrap();
}

fn age_tree(path: &Path, days: u64) {
    let meta = fs::symlink_metadata(path).unwrap();
    if meta.file_type().is_symlink() {
        return;
    }
    if meta.is_dir() {
        for entry in fs::read_dir(path).unwrap().flatten() {
            age_tree(&entry.path(), days);
        }
    }
    age(path, days);
}

/// Layout da plataforma: macOS usa Library/, Linux usa XDG.
#[cfg(target_os = "linux")]
const CACHE_REL: &str = ".cache";
#[cfg(not(target_os = "linux"))]
const CACHE_REL: &str = "Library/Caches";
#[cfg(target_os = "linux")]
const LOG_REL: &str = ".local/state/anima";
#[cfg(not(target_os = "linux"))]
const LOG_REL: &str = "Library/Logs";

struct Tree {
    _tmp: TempDir,
    root: PathBuf,
    log: PathBuf,
}

fn tree() -> Tree {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("home");
    fs::create_dir_all(&root).unwrap();

    write(&root.join(format!("{CACHE_REL}/velho/dados.bin")), 4096);
    age(&root.join(format!("{CACHE_REL}/velho/dados.bin")), 21);
    age(&root.join(format!("{CACHE_REL}/velho")), 21);
    write(&root.join(format!("{CACHE_REL}/novo/dados.bin")), 1024);

    write(&root.join(format!("{LOG_REL}/antigo.log")), 512);
    age(&root.join(format!("{LOG_REL}/antigo.log")), 45);
    write(&root.join(format!("{LOG_REL}/recente.log")), 128);

    Tree {
        log: tmp.path().join("clean.log"),
        _tmp: tmp,
        root,
    }
}

fn clean(tree: &Tree, args: &[&str]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_anima-clean"));
    command
        .arg("--root")
        .arg(&tree.root)
        .arg("--log")
        .arg(&tree.log)
        .args(args);
    command.output().unwrap()
}

#[test]
fn dry_run_then_now_on_a_temp_tree() {
    let tree = tree();

    let dry = clean(&tree, &["--dry-run", "--threshold-mb", "999999999"]);
    assert!(dry.status.success(), "dry-run falhou: {dry:?}");
    let stdout = String::from_utf8_lossy(&dry.stdout);
    assert!(stdout.contains("dry-run"), "{stdout}");
    assert!(stdout.contains("nada foi apagado"), "{stdout}");
    assert!(
        stdout.contains(&format!("{CACHE_REL}/velho"))
            || stdout.contains(&format!("{LOG_REL}/antigo.log"))
    );
    assert!(tree
        .root
        .join(format!("{CACHE_REL}/velho/dados.bin"))
        .exists());
    assert!(tree.root.join(format!("{LOG_REL}/antigo.log")).exists());
    let log = fs::read_to_string(&tree.log).unwrap();
    assert!(log.contains("mode=dry-run"), "{log}");

    let now = clean(&tree, &["--now", "--threshold-mb", "999999999"]);
    assert!(now.status.success(), "now falhou: {now:?}");
    let stdout = String::from_utf8_lossy(&now.stdout);
    assert!(stdout.contains("apagados: 2 itens"), "{stdout}");
    assert!(!tree.root.join(format!("{CACHE_REL}/velho")).exists());
    assert!(!tree.root.join(format!("{LOG_REL}/antigo.log")).exists());
    assert!(tree.root.join(format!("{CACHE_REL}/novo")).exists());
    assert!(tree.root.join(format!("{LOG_REL}/recente.log")).exists());
}

#[test]
fn above_threshold_says_nothing_to_do() {
    let tree = tree();
    let blocked = clean(&tree, &["--now", "--threshold-mb", "0"]);
    assert!(blocked.status.success(), "{blocked:?}");
    let stdout = String::from_utf8_lossy(&blocked.stdout);
    assert!(stdout.contains("nada a fazer"), "{stdout}");
    assert!(tree.root.join(format!("{CACHE_REL}/velho")).exists());
    assert!(tree.root.join(format!("{LOG_REL}/antigo.log")).exists());
}

#[test]
fn unknown_argument_is_rejected_before_touching_the_tree() {
    let tree = tree();
    let out = clean(&tree, &["--nao-existe"]);
    assert!(!out.status.success(), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("argumento desconhecido"), "{stderr}");
    assert!(tree.root.join(format!("{CACHE_REL}/velho")).exists());
    assert!(tree.root.join(format!("{LOG_REL}/antigo.log")).exists());
}

#[test]
fn dry_run_and_now_are_exclusive() {
    let tree = tree();
    let out = clean(&tree, &["--dry-run", "--now"]);
    assert!(!out.status.success(), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("não podem ser usados juntos"), "{stderr}");
    assert!(tree.root.join(format!("{CACHE_REL}/velho")).exists());
    assert!(tree.root.join(format!("{LOG_REL}/antigo.log")).exists());
}

fn dev_tree() -> Tree {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("home");
    fs::create_dir_all(&root).unwrap();

    write(&root.join("Documents/proj/src/main.rs"), 128);
    write(&root.join("Documents/proj/dist/velho/app.bin"), 4096);
    age_tree(&root.join("Documents/proj/dist"), 12);
    write(&root.join("Documents/outro/dist/novo/app.bin"), 512);
    write(&root.join("Documents/proj/velho.tmp"), 600);
    age(&root.join("Documents/proj/velho.tmp"), 10);
    write(&root.join("Documents/proj/recente.tmp"), 200);
    write(&root.join("Documents/proj/.DS_Store"), 100);
    write(
        &root.join("Documents/proj/.work/velho-scratch/dados.bin"),
        2048,
    );
    age_tree(&root.join("Documents/proj/.work/velho-scratch"), 10);
    write(
        &root.join("Documents/proj/.work/recente-scratch/dados.bin"),
        1024,
    );
    write(&root.join("Documents/proj/.work/venv/bin/python"), 1024);
    age_tree(&root.join("Documents/proj/.work/venv"), 10);
    write(
        &root.join("Documents/proj/.work/l2/agente-antigo/dados.bin"),
        1024,
    );
    age_tree(&root.join("Documents/proj/.work/l2"), 10);

    Tree {
        log: tmp.path().join("clean.log"),
        _tmp: tmp,
        root,
    }
}

#[test]
fn dev_mode_dry_run_then_now_ignores_threshold_and_only_deletes_dev_junk() {
    let tree = dev_tree();

    // Sem --dev, o limiar continua valendo e nada é apagado.
    let blocked = clean(&tree, &["--now", "--threshold-mb", "0"]);
    assert!(blocked.status.success(), "{blocked:?}");
    let stdout = String::from_utf8_lossy(&blocked.stdout);
    assert!(stdout.contains("nada a fazer"), "{stdout}");
    assert!(tree.root.join("Documents/proj/velho.tmp").exists());

    // --dev --dry-run lista e não apaga nada, mesmo com limiar 0.
    let dry = clean(&tree, &["--dev", "--dry-run", "--threshold-mb", "0"]);
    assert!(dry.status.success(), "dry-run dev falhou: {dry:?}");
    let stdout = String::from_utf8_lossy(&dry.stdout);
    assert!(stdout.contains("escopo: dev"), "{stdout}");
    assert!(stdout.contains("nada foi apagado"), "{stdout}");
    assert!(stdout.contains("velho.tmp"), "{stdout}");
    assert!(stdout.contains(".DS_Store"), "{stdout}");
    assert!(stdout.contains("velho-scratch"), "{stdout}");
    assert!(tree.root.join("Documents/proj/velho.tmp").exists());
    assert!(tree
        .root
        .join("Documents/proj/.work/velho-scratch/dados.bin")
        .exists());
    let log = fs::read_to_string(&tree.log).unwrap();
    assert!(log.contains("mode=dry-run dev=true"), "{log}");

    // --dev --now apaga só o lixo de desenvolvimento antigo.
    let now = clean(&tree, &["--dev", "--now", "--threshold-mb", "0"]);
    assert!(now.status.success(), "now dev falhou: {now:?}");
    let stdout = String::from_utf8_lossy(&now.stdout);
    assert!(stdout.contains("apagados: 4 itens"), "{stdout}");
    for gone in [
        "Documents/proj/dist/velho",
        "Documents/proj/velho.tmp",
        "Documents/proj/.DS_Store",
        "Documents/proj/.work/velho-scratch",
    ] {
        assert!(!tree.root.join(gone).exists(), "{gone} ficou para trás");
    }
    assert!(tree.root.join("Documents/proj/src/main.rs").exists());
    assert!(tree.root.join("Documents/outro/dist/novo/app.bin").exists());
    assert!(tree.root.join("Documents/proj/recente.tmp").exists());
    assert!(tree
        .root
        .join("Documents/proj/.work/recente-scratch/dados.bin")
        .exists());
    assert!(tree
        .root
        .join("Documents/proj/.work/venv/bin/python")
        .exists());
    assert!(tree
        .root
        .join("Documents/proj/.work/l2/agente-antigo/dados.bin")
        .exists());
    assert!(stdout.contains("protegido, nunca apagar"), "{stdout}");
    assert!(tree.root.join("Documents/proj/.work").is_dir());
}

#[test]
fn dev_work_age_days_flag_is_honored() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("home");
    fs::create_dir_all(&root).unwrap();
    write(&root.join("Documents/proj/.work/meio/dados.bin"), 1024);
    age_tree(&root.join("Documents/proj/.work/meio"), 6);
    let tree = Tree {
        log: tmp.path().join("clean.log"),
        _tmp: tmp,
        root,
    };

    let strict = clean(
        &tree,
        &[
            "--dev",
            "--now",
            "--threshold-mb",
            "0",
            "--work-age-days",
            "10",
        ],
    );
    assert!(strict.status.success(), "{strict:?}");
    assert!(tree.root.join("Documents/proj/.work/meio").exists());

    let loose = clean(
        &tree,
        &[
            "--dev",
            "--now",
            "--threshold-mb",
            "0",
            "--work-age-days",
            "3",
        ],
    );
    assert!(loose.status.success(), "{loose:?}");
    assert!(!tree.root.join("Documents/proj/.work/meio").exists());
    assert!(tree.root.join("Documents/proj/.work").is_dir());
}

#[test]
fn help_mentions_dev_mode_and_invalid_work_age_is_rejected() {
    let help = Command::new(env!("CARGO_BIN_EXE_anima-clean"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(help.status.success(), "{help:?}");
    let stdout = String::from_utf8_lossy(&help.stdout);
    for flag in ["--dev", "--work-age-days", "--dry-run", "--now"] {
        assert!(stdout.contains(flag), "ajuda sem {flag}: {stdout}");
    }

    let tree = dev_tree();
    let out = clean(&tree, &["--dev", "--now", "--work-age-days", "abc"]);
    assert!(!out.status.success(), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--work-age-days inválido"), "{stderr}");
    assert!(tree.root.join("Documents/proj/velho.tmp").exists());
    assert!(tree
        .root
        .join("Documents/proj/.work/velho-scratch/dados.bin")
        .exists());
}
