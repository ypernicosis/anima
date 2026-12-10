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

struct Tree {
    _tmp: TempDir,
    root: PathBuf,
    log: PathBuf,
}

fn tree() -> Tree {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("home");
    fs::create_dir_all(&root).unwrap();

    write(&root.join("Library/Caches/velho/dados.bin"), 4096);
    age(&root.join("Library/Caches/velho/dados.bin"), 21);
    age(&root.join("Library/Caches/velho"), 21);
    write(&root.join("Library/Caches/novo/dados.bin"), 1024);

    write(&root.join("Library/Logs/antigo.log"), 512);
    age(&root.join("Library/Logs/antigo.log"), 45);
    write(&root.join("Library/Logs/recente.log"), 128);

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
    assert!(stdout.contains("Library/Caches/velho") || stdout.contains("Library/Logs/antigo.log"));
    assert!(tree.root.join("Library/Caches/velho/dados.bin").exists());
    assert!(tree.root.join("Library/Logs/antigo.log").exists());
    let log = fs::read_to_string(&tree.log).unwrap();
    assert!(log.contains("mode=dry-run"), "{log}");

    let now = clean(&tree, &["--now", "--threshold-mb", "999999999"]);
    assert!(now.status.success(), "now falhou: {now:?}");
    let stdout = String::from_utf8_lossy(&now.stdout);
    assert!(stdout.contains("apagados: 2 itens"), "{stdout}");
    assert!(!tree.root.join("Library/Caches/velho").exists());
    assert!(!tree.root.join("Library/Logs/antigo.log").exists());
    assert!(tree.root.join("Library/Caches/novo").exists());
    assert!(tree.root.join("Library/Logs/recente.log").exists());
}

#[test]
fn above_threshold_says_nothing_to_do() {
    let tree = tree();
    let blocked = clean(&tree, &["--now", "--threshold-mb", "0"]);
    assert!(blocked.status.success(), "{blocked:?}");
    let stdout = String::from_utf8_lossy(&blocked.stdout);
    assert!(stdout.contains("nada a fazer"), "{stdout}");
    assert!(tree.root.join("Library/Caches/velho").exists());
    assert!(tree.root.join("Library/Logs/antigo.log").exists());
}

#[test]
fn unknown_argument_is_rejected_before_touching_the_tree() {
    let tree = tree();
    let out = clean(&tree, &["--nao-existe"]);
    assert!(!out.status.success(), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("argumento desconhecido"), "{stderr}");
    assert!(tree.root.join("Library/Caches/velho").exists());
    assert!(tree.root.join("Library/Logs/antigo.log").exists());
}

#[test]
fn dry_run_and_now_are_exclusive() {
    let tree = tree();
    let out = clean(&tree, &["--dry-run", "--now"]);
    assert!(!out.status.success(), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("não podem ser usados juntos"), "{stderr}");
    assert!(tree.root.join("Library/Caches/velho").exists());
    assert!(tree.root.join("Library/Logs/antigo.log").exists());
}
