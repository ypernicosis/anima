//! A atualização da suíte: achar a raiz, planejar os passos e executá-los.
//!
//! Tudo aqui é puro o bastante para ser testado sem rede e sem compilar nada:
//! `suite_root` só olha o disco, `plan` só monta comandos e `run_with` aceita
//! um `Runner` falso. `run` é a única função que toca processos de verdade.

use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;

/// Como a suíte está arrumada no disco.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// Um repositório só: `ateliet/`, `techne/` e `crates/anima/` na raiz.
    Monorepo,
    /// Três repositórios irmãos: `anima/`, `ateliet/` e `techne/` na pasta-mãe.
    Irmaos,
}

impl Layout {
    /// O nome que aparece na interface.
    pub fn label(self) -> &'static str {
        match self {
            Layout::Monorepo => "monorepo",
            Layout::Irmaos => "irmãos",
        }
    }
}

/// A raiz da suíte e o layout em que ela foi encontrada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suite {
    pub layout: Layout,
    pub root: PathBuf,
}

impl Suite {
    /// O diretório do pacote do anima dentro da suíte.
    pub fn anima(&self) -> PathBuf {
        match self.layout {
            Layout::Monorepo => self.root.join("crates").join("anima"),
            Layout::Irmaos => self.root.join("anima"),
        }
    }
}

/// Sobe a partir de `start` procurando a raiz da suíte.
///
/// Aceita os dois layouts da casa:
///
/// - **monorepo**: a raiz tem `ateliet/`, `techne/` e `crates/anima/`;
/// - **irmãos**: a raiz é a pasta-mãe com `anima/`, `ateliet/` e `techne/`.
///
/// `start` pode ser uma pasta ou um arquivo (o executável, por exemplo).
pub fn suite_root(start: &Path) -> Option<Suite> {
    let start = if start.is_file() {
        start.parent()?
    } else {
        start
    };
    for dir in start.ancestors() {
        if let Some(suite) = layout_em(dir) {
            return Some(suite);
        }
    }
    None
}

fn layout_em(dir: &Path) -> Option<Suite> {
    if dir.join("ateliet").is_dir()
        && dir.join("techne").is_dir()
        && dir.join("crates").join("anima").is_dir()
    {
        return Some(Suite {
            layout: Layout::Monorepo,
            root: dir.to_path_buf(),
        });
    }
    if dir.join("anima").is_dir() && dir.join("ateliet").is_dir() && dir.join("techne").is_dir() {
        return Some(Suite {
            layout: Layout::Irmaos,
            root: dir.to_path_buf(),
        });
    }
    None
}

/// Um passo da atualização: um programa, seus argumentos e onde rodá-lo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub label: String,
    pub program: String,
    pub args: Vec<String>,
    pub dir: PathBuf,
}

impl Step {
    fn novo(
        label: impl Into<String>,
        program: impl Into<String>,
        args: &[&str],
        dir: &Path,
    ) -> Step {
        Step {
            label: label.into(),
            program: program.into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            dir: dir.to_path_buf(),
        }
    }

    /// A linha que aparece no log antes de o passo rodar.
    pub fn line(&self) -> String {
        let mut parts = vec![self.program.clone()];
        for arg in &self.args {
            if arg.contains(' ') {
                parts.push(format!("\"{arg}\""));
            } else {
                parts.push(arg.clone());
            }
        }
        parts.join(" ")
    }
}

/// Planeja a atualização inteira, na ordem: puxar e depois construir.
///
/// Num monorepo um `git pull --ff-only` na raiz basta. No layout de irmãos
/// cada app é um repositório próprio, então cada um é puxado antes dos builds;
/// uma pasta sem `.git` é só construída.
pub fn plan(root: &Path) -> Vec<Step> {
    let monorepo = root.join("crates").join("anima").is_dir()
        && root.join("ateliet").is_dir()
        && root.join("techne").is_dir();
    let anima = if root.join("crates").join("anima").is_dir() {
        root.join("crates").join("anima")
    } else if root.join("anima").is_dir() {
        root.join("anima")
    } else {
        root.to_path_buf()
    };

    let mut steps = Vec::new();
    if monorepo {
        if root.join(".git").exists() {
            steps.push(Step::novo("git pull", "git", &["pull", "--ff-only"], root));
        }
    } else {
        let repos = [
            ("anima", anima.clone()),
            ("ateliet", root.join("ateliet")),
            ("techne", root.join("techne")),
        ];
        for (app, dir) in repos {
            if dir.is_dir() && dir.join(".git").exists() {
                steps.push(Step::novo(
                    format!("git pull {app}"),
                    "git",
                    &["pull", "--ff-only"],
                    &dir,
                ));
            }
        }
    }

    steps.push(Step::novo(
        "build anima",
        "cargo",
        &["build", "--release"],
        &anima,
    ));
    for app in ["ateliet", "techne"] {
        let dir = root.join(app);
        if dir.is_dir() {
            steps.push(Step::novo(
                format!("build {app}"),
                "cargo",
                &["build", "--release"],
                &dir,
            ));
        }
    }
    // The single app: rebuild anima.app with the freshly built mode binaries
    // beside the launcher and install it in /Applications. On Linux the same
    // idea installs the suite into ~/.local (PREFIX overrides) so the three
    // binaries stay side by side.
    let bundle_script = if cfg!(target_os = "macos") {
        Some("bundle-macos.sh")
    } else if cfg!(target_os = "linux") {
        Some("bundle-linux.sh")
    } else {
        None
    };
    if let Some(name) = bundle_script {
        let script = if monorepo {
            root.join("scripts").join(name)
        } else {
            anima.join("scripts").join(name)
        };
        if script.is_file() {
            steps.push(Step {
                label: "bundle anima".into(),
                program: "sh".into(),
                args: vec![script.to_string_lossy().into_owned(), "--install".into()],
                dir: root.to_path_buf(),
            });
        }
    }
    steps
}

/// O plano de atualização depois de a assinatura e o artefato (se houver)
/// terem sido conferidos contra a chave pública fixada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedPlan {
    pub update: crate::signed::VerifiedUpdate,
    pub steps: Vec<Step>,
}

/// Porta de entrada da atualização: só monta o plano se a pasta
/// `manifest_dir` tiver um manifesto com assinatura válida para `trusted_key`
/// e o artefato (quando listado) bater com o sha256. Sem isso, recusa com
/// mensagem clara e nenhum passo roda.
pub fn prepare_verified(
    root: &Path,
    manifest_dir: &Path,
    trusted_key: &str,
    verifier: &dyn crate::signed::Verifier,
) -> Result<VerifiedPlan, String> {
    let update = crate::signed::verify_update_dir(manifest_dir, trusted_key, verifier)
        .map_err(|e| format!("atualização recusada: {e}"))?;
    Ok(VerifiedPlan {
        update,
        steps: plan(root),
    })
}

/// O resultado de uma atualização.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub ok: bool,
    /// Os rótulos dos passos que chegaram a rodar.
    pub steps: Vec<String>,
    /// Toda a saída, linha a linha, inclusive os comandos ecoados.
    pub output: Vec<String>,
    pub error: Option<String>,
}

impl Report {
    pub fn text(&self) -> String {
        self.output.join("\n")
    }
}

/// Quem executa um passo. O `ProcessRunner` chama o processo de verdade; os
/// testes injetam um runner falso.
pub trait Runner {
    fn run(&mut self, step: &Step, line: &mut dyn FnMut(&str)) -> Result<(), String>;
}

/// Executa um plano de verdade, entregando cada linha à medida que sai.
pub fn run<F>(plan: &[Step], line: F) -> Report
where
    F: FnMut(&str),
{
    let mut runner = ProcessRunner::default();
    run_with(plan, &mut runner, line)
}

/// Executa um plano com um runner injetado, parando no primeiro erro.
pub fn run_with<R, F>(plan: &[Step], runner: &mut R, mut line: F) -> Report
where
    R: Runner,
    F: FnMut(&str),
{
    let mut report = Report {
        ok: true,
        ..Report::default()
    };
    for step in plan {
        report.steps.push(step.label.clone());
        let comando = format!("$ {}  ·  {}", step.line(), step.dir.display());
        report.output.push(comando.clone());
        line(&comando);

        let mut saida = Vec::new();
        let resultado = runner.run(step, &mut |texto| {
            saida.push(texto.to_string());
            line(texto);
        });
        report.output.extend(saida);

        if let Err(erro) = resultado {
            report.ok = false;
            report.error = Some(erro);
            break;
        }
    }
    report
}

/// Roda um processo, lê stdout e stderr ao mesmo tempo e espera terminar.
pub struct ProcessRunner {
    /// O PATH aumentado que os filhos recebem (inclui `~/.cargo/bin`).
    path: OsString,
}

impl Default for ProcessRunner {
    fn default() -> Self {
        let path = tool_path(
            std::env::var_os("PATH").as_deref(),
            dirs::home_dir().as_deref(),
        );
        ProcessRunner { path }
    }
}

impl ProcessRunner {
    /// Runner com um PATH explícito, para os testes não dependerem do ambiente.
    pub fn with_tool_path(path: OsString) -> Self {
        ProcessRunner { path }
    }
}

/// O PATH que os filhos da atualização devem enxergar.
///
/// Um app aberto pelo Finder/LaunchServices herda só
/// `/usr/bin:/bin:/usr/sbin:/sbin`; o `cargo` e o `rustc` do rustup moram em
/// `~/.cargo/bin`, então `Command::new("cargo")` falhava com
/// `No such file or directory (os error 2)`. Aqui `~/.cargo/bin` e os
/// diretórios de ferramentas do sistema entram antes do PATH herdado.
pub fn tool_path(base: Option<&OsStr>, home: Option<&Path>) -> OsString {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(home) = home {
        dirs.push(home.join(".cargo").join("bin"));
    }
    for dir in ["/opt/homebrew/bin", "/usr/local/bin"] {
        dirs.push(PathBuf::from(dir));
    }
    if let Some(base) = base {
        for dir in std::env::split_paths(base) {
            if !dir.as_os_str().is_empty() {
                dirs.push(dir);
            }
        }
    }
    for dir in ["/usr/bin", "/bin", "/usr/sbin", "/sbin"] {
        dirs.push(PathBuf::from(dir));
    }
    let mut unique: Vec<PathBuf> = Vec::new();
    for dir in dirs {
        if !unique.iter().any(|d| d == &dir) {
            unique.push(dir);
        }
    }
    std::env::join_paths(unique).unwrap_or_else(|_| OsString::from("/usr/bin:/bin:/usr/sbin:/sbin"))
}

/// Procura `program` nos diretórios de `path` (ou usa o caminho dado, se tiver
/// barra). Devolve o caminho executável, ou `None` se não existir.
pub fn find_program(program: &str, path: &OsStr) -> Option<PathBuf> {
    if program.contains('/') || program.contains('\\') {
        let candidate = PathBuf::from(program);
        return is_executable(&candidate).then_some(candidate);
    }
    for dir in std::env::split_paths(path) {
        let candidate = dir.join(program);
        if is_executable(&candidate) {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            for ext in ["exe", "cmd", "bat"] {
                let candidate = dir.join(format!("{program}.{ext}"));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

impl Runner for ProcessRunner {
    fn run(&mut self, step: &Step, line: &mut dyn FnMut(&str)) -> Result<(), String> {
        let Some(program) = find_program(&step.program, &self.path) else {
            return Err(format!(
                "{} não encontrado — instale Rust (rustup) ou abra o anima pelo terminal",
                step.program
            ));
        };
        let mut child = Command::new(&program)
            .args(&step.args)
            .current_dir(&step.dir)
            // O cargo/rustc do rustup e o sh do bundle precisam do PATH completo.
            .env("PATH", &self.path)
            // Sem tty, um prompt de credencial do git travaria a atualização.
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("CARGO_TERM_COLOR", "never")
            .env("NO_COLOR", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{}: {e}", step.program))?;

        let (tx, rx) = mpsc::channel::<String>();
        let mut leitores = Vec::new();
        if let Some(out) = child.stdout.take() {
            leitores.push(ler_em_thread(out, tx.clone()));
        }
        if let Some(err) = child.stderr.take() {
            leitores.push(ler_em_thread(err, tx.clone()));
        }
        drop(tx);

        for texto in rx {
            line(&texto);
        }
        for leitor in leitores {
            let _ = leitor.join();
        }

        let status = child.wait().map_err(|e| format!("{}: {e}", step.label))?;
        if status.success() {
            Ok(())
        } else {
            Err(match status.code() {
                Some(codigo) => format!("{} falhou (código {codigo})", step.label),
                None => format!("{} falhou", step.label),
            })
        }
    }
}

fn ler_em_thread<R>(reader: R, tx: mpsc::Sender<String>) -> thread::JoinHandle<()>
where
    R: Read + Send + 'static,
{
    thread::spawn(move || {
        let mut reader = BufReader::new(reader);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf) {
                Ok(0) => break,
                Ok(_) => {
                    let texto = String::from_utf8_lossy(&buf);
                    let texto = texto.trim_end_matches(['\r', '\n']).to_string();
                    if tx.send(texto).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pastas(dir: &Path, filhos: &[&str]) {
        for filho in filhos {
            std::fs::create_dir_all(dir.join(filho)).unwrap();
        }
    }

    fn passos(rotulos: &[&str]) -> Vec<Step> {
        rotulos
            .iter()
            .map(|rotulo| Step {
                label: rotulo.to_string(),
                program: "eco".into(),
                args: vec![],
                dir: PathBuf::from("."),
            })
            .collect()
    }

    struct Falso {
        falhar_no: Option<usize>,
        chamadas: Vec<String>,
    }

    impl Runner for Falso {
        fn run(&mut self, step: &Step, line: &mut dyn FnMut(&str)) -> Result<(), String> {
            self.chamadas.push(step.label.clone());
            line(&format!("saída: {}", step.label));
            if self.falhar_no == Some(self.chamadas.len() - 1) {
                Err(format!("{} falhou de propósito", step.label))
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn raiz_de_monorepo_e_reconhecida_de_dentro() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("suite");
        pastas(&root, &["ateliet", "techne", "crates/anima/src"]);
        let arquivo = root.join("crates/anima/src/main.rs");
        std::fs::write(&arquivo, "").unwrap();

        let suite = suite_root(&arquivo).expect("arquivo dentro do monorepo");
        assert_eq!(suite.layout, Layout::Monorepo);
        assert_eq!(suite.root, root);
        assert_eq!(suite.anima(), root.join("crates/anima"));
    }

    #[test]
    fn raiz_de_irmaos_e_reconhecida_de_dentro() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("projeto padrão");
        pastas(&root, &["anima/src", "ateliet", "techne"]);

        let suite = suite_root(&root.join("anima/src")).expect("dentro do anima");
        assert_eq!(suite.layout, Layout::Irmaos);
        assert_eq!(suite.root, root);
        assert_eq!(suite.anima(), root.join("anima"));
    }

    #[test]
    fn sem_suite_devolve_none() {
        let tmp = tempfile::tempdir().unwrap();
        pastas(tmp.path(), &["anima"]);
        assert!(suite_root(&tmp.path().join("anima")).is_none());
    }

    fn com_bundle(mut rotulos: Vec<&'static str>) -> Vec<&'static str> {
        if cfg!(any(target_os = "macos", target_os = "linux")) {
            rotulos.push("bundle anima");
        }
        rotulos
    }

    fn bundle_script() -> &'static str {
        if cfg!(target_os = "linux") {
            "bundle-linux.sh"
        } else {
            "bundle-macos.sh"
        }
    }

    #[test]
    fn plan_de_irmaos_puxa_cada_repo_antes_dos_builds() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        pastas(root, &["anima/src", "anima/scripts", "ateliet", "techne"]);
        std::fs::write(root.join("anima/scripts").join(bundle_script()), "").unwrap();
        for app in ["anima", "ateliet", "techne"] {
            std::fs::create_dir_all(root.join(app).join(".git")).unwrap();
        }

        let passos = plan(root);
        let rotulos: Vec<&str> = passos.iter().map(|p| p.label.as_str()).collect();
        assert_eq!(
            rotulos,
            com_bundle(vec![
                "git pull anima",
                "git pull ateliet",
                "git pull techne",
                "build anima",
                "build ateliet",
                "build techne",
            ])
        );

        assert_eq!(passos[0].program, "git");
        assert_eq!(passos[0].args, ["pull", "--ff-only"]);
        assert_eq!(passos[0].dir, root.join("anima"));

        let build = &passos[3];
        assert_eq!(build.program, "cargo");
        assert_eq!(build.args, ["build", "--release"]);
        assert_eq!(build.dir, root.join("anima"));

        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            let bundle = &passos[6];
            assert_eq!(bundle.program, "sh");
            assert_eq!(
                bundle.args,
                [
                    root.join("anima/scripts")
                        .join(bundle_script())
                        .to_string_lossy()
                        .into_owned(),
                    "--install".into()
                ]
            );
        }
    }

    #[test]
    fn plan_de_monorepo_puxa_uma_vez_na_raiz() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        pastas(
            root,
            &[".git", "scripts", "ateliet", "techne", "crates/anima/src"],
        );
        std::fs::write(root.join("scripts").join(bundle_script()), "").unwrap();

        let passos = plan(root);
        let rotulos: Vec<&str> = passos.iter().map(|p| p.label.as_str()).collect();
        assert_eq!(
            rotulos,
            com_bundle(vec![
                "git pull",
                "build anima",
                "build ateliet",
                "build techne"
            ])
        );
        assert_eq!(passos[0].dir, root);
        assert_eq!(passos[1].dir, root.join("crates/anima"));
        assert_eq!(passos[2].dir, root.join("ateliet"));
        assert_eq!(passos[3].dir, root.join("techne"));
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            let bundle = &passos[4];
            assert_eq!(
                bundle.args[0],
                root.join("scripts").join(bundle_script()).to_string_lossy()
            );
            assert_eq!(bundle.args[1], "--install");
        }
    }

    #[test]
    fn plan_pula_apps_ausentes() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        pastas(root, &["anima/src"]);
        std::fs::create_dir_all(root.join("anima/.git")).unwrap();

        let rotulos: Vec<String> = plan(root).into_iter().map(|p| p.label).collect();
        assert_eq!(rotulos, ["git pull anima", "build anima"]);
    }

    #[test]
    fn run_devolve_relatorio_com_saida_acumulada() {
        let mut falso = Falso {
            falhar_no: None,
            chamadas: Vec::new(),
        };
        let mut vistos = Vec::new();
        let report = run_with(&passos(&["um", "dois"]), &mut falso, |linha| {
            vistos.push(linha.to_string())
        });

        assert!(report.ok);
        assert_eq!(report.steps, ["um", "dois"]);
        assert_eq!(falso.chamadas, ["um", "dois"]);
        assert_eq!(report.error, None);
        assert!(report.output.iter().any(|l| l.starts_with("$ eco")));
        assert!(report.output.iter().any(|l| l == "saída: dois"));
        assert!(report.text().contains("saída: um"));
        assert!(vistos.iter().any(|l| l == "saída: dois"));
    }

    #[test]
    fn run_para_no_primeiro_erro() {
        let mut falso = Falso {
            falhar_no: Some(1),
            chamadas: Vec::new(),
        };
        let mut vistos = Vec::new();
        let report = run_with(&passos(&["um", "dois", "três"]), &mut falso, |linha| {
            vistos.push(linha.to_string())
        });

        assert!(!report.ok);
        assert_eq!(report.steps, ["um", "dois"]);
        assert_eq!(falso.chamadas, ["um", "dois"]);
        assert!(report.error.unwrap().contains("dois"));
        assert!(!report.output.iter().any(|l| l.contains("três")));
        assert!(!vistos.iter().any(|l| l.contains("três")));
    }

    #[test]
    fn run_sem_passos_e_ok() {
        let mut falso = Falso {
            falhar_no: None,
            chamadas: Vec::new(),
        };
        let report = run_with(&[], &mut falso, |_| {});
        assert!(report.ok);
        assert!(report.steps.is_empty());
        assert!(report.output.is_empty());
    }

    #[test]
    fn tool_path_inclui_cargo_do_rustup_mesmo_com_path_do_finder() {
        let home = Path::new("/Users/ana");
        let path = tool_path(
            Some(OsStr::new("/usr/bin:/bin:/usr/sbin:/sbin")),
            Some(home),
        );
        let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
        assert_eq!(dirs[0], home.join(".cargo").join("bin"));
        assert!(dirs.contains(&PathBuf::from("/opt/homebrew/bin")));
        assert!(dirs.contains(&PathBuf::from("/usr/bin")));
        let mut unicos = dirs.clone();
        unicos.sort();
        unicos.dedup();
        assert_eq!(unicos.len(), dirs.len(), "PATH sem duplicatas: {dirs:?}");
    }

    #[cfg(unix)]
    #[test]
    fn process_runner_encontra_cargo_fora_do_path_do_finder() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join(".cargo").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let cargo = bin.join("cargo");
        std::fs::write(&cargo, "#!/bin/sh\necho \"cargo falso $1\"\n").unwrap();
        std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();

        // O PATH que o Finder dá ao app não tem ~/.cargo/bin; o runner tem de achar.
        let path = tool_path(
            Some(OsStr::new("/usr/bin:/bin:/usr/sbin:/sbin")),
            Some(tmp.path()),
        );
        let mut runner = ProcessRunner::with_tool_path(path);
        let step = Step::novo("build anima", "cargo", &["--version"], tmp.path());
        let mut vistos = Vec::new();
        let report = run_with(&[step], &mut runner, |linha| vistos.push(linha.to_string()));
        assert!(report.ok, "{:?}", report.error);
        assert!(
            vistos.iter().any(|l| l == "cargo falso --version"),
            "{vistos:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn cargo_real_e_encontrado_com_o_path_minimo_do_finder() {
        let home = dirs::home_dir().unwrap();
        if !home.join(".cargo").join("bin").join("cargo").is_file() {
            return;
        }
        // O PATH exato que um app aberto pelo Finder recebe no macOS.
        let path = tool_path(
            Some(OsStr::new("/usr/bin:/bin:/usr/sbin:/sbin")),
            Some(&home),
        );
        let mut runner = ProcessRunner::with_tool_path(path);
        let step = Step::novo("cargo --version", "cargo", &["--version"], Path::new("."));
        let mut vistos = Vec::new();
        let report = run_with(&[step], &mut runner, |linha| vistos.push(linha.to_string()));
        assert!(report.ok, "{:?} {vistos:?}", report.error);
        assert!(vistos.iter().any(|l| l.starts_with("cargo ")), "{vistos:?}");
    }

    #[cfg(unix)]
    #[test]
    fn ferramenta_ausente_gera_erro_claro_em_vez_de_enoent() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tool_path(None, Some(tmp.path()));
        let mut runner = ProcessRunner::with_tool_path(path);
        let step = Step::novo("build", "nao-existe-tool-xyz", &[], tmp.path());
        let report = run_with(&[step], &mut runner, |_| {});
        assert!(!report.ok);
        let err = report.error.unwrap();
        assert!(err.contains("nao-existe-tool-xyz"), "{err}");
        assert!(err.contains("não encontrado"), "{err}");
    }

    fn raiz_de_monorepo(tmp: &Path) -> PathBuf {
        let root = tmp.join("suite");
        pastas(
            &root,
            &[".git", "scripts", "ateliet", "techne", "crates/anima/src"],
        );
        std::fs::write(root.join("scripts").join(bundle_script()), "").unwrap();
        root
    }

    #[test]
    fn prepare_verified_recusa_sem_assinatura_valida() {
        let tmp = tempfile::tempdir().unwrap();
        let root = raiz_de_monorepo(tmp.path());
        let update_dir = tmp.path().join("update");
        std::fs::create_dir_all(&update_dir).unwrap();
        let verifier = |_k: &crate::signed::TrustedKey, _n: &str, _m: &[u8], sig: &str| {
            if sig.trim() == "boa" {
                Ok(())
            } else {
                Err("assinatura não confere".into())
            }
        };
        let key = crate::signed::PINNED_UPDATE_KEY;

        // sem manifesto: recusa e não monta passos
        let err = prepare_verified(&root, &update_dir, key, &verifier).unwrap_err();
        assert!(err.starts_with("atualização recusada:"), "{err}");
        assert!(err.contains("manifesto assinado ausente"), "{err}");

        std::fs::write(
            update_dir.join(crate::signed::MANIFEST_FILE),
            r#"{"schema":1,"version":"0.2.0"}"#,
        )
        .unwrap();
        // sem assinatura: recusa
        let err = prepare_verified(&root, &update_dir, key, &verifier).unwrap_err();
        assert!(err.contains("assinatura ausente"), "{err}");

        // assinatura inválida: recusa
        std::fs::write(update_dir.join(crate::signed::SIGNATURE_FILE), "má").unwrap();
        let err = prepare_verified(&root, &update_dir, key, &verifier).unwrap_err();
        assert!(err.contains("assinatura de atualização inválida"), "{err}");
    }

    #[test]
    fn prepare_verified_aceita_assinatura_e_devolve_plano() {
        let tmp = tempfile::tempdir().unwrap();
        let root = raiz_de_monorepo(tmp.path());
        let update_dir = tmp.path().join("update");
        std::fs::create_dir_all(&update_dir).unwrap();
        std::fs::write(
            update_dir.join(crate::signed::MANIFEST_FILE),
            r#"{"schema":1,"version":"0.2.0","artifact":null}"#,
        )
        .unwrap();
        std::fs::write(update_dir.join(crate::signed::SIGNATURE_FILE), "boa").unwrap();
        let verifier = |_k: &crate::signed::TrustedKey, n: &str, _m: &[u8], sig: &str| {
            if n == crate::signed::UPDATE_NAMESPACE && sig.trim() == "boa" {
                Ok(())
            } else {
                Err("não confere".into())
            }
        };
        let prepared = prepare_verified(
            &root,
            &update_dir,
            crate::signed::PINNED_UPDATE_KEY,
            &verifier,
        )
        .unwrap();
        assert_eq!(prepared.update.manifest.version, "0.2.0");
        assert!(!prepared.update.artifact_verified);
        let labels: Vec<&str> = prepared.steps.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(
            labels,
            com_bundle(vec![
                "git pull",
                "build anima",
                "build ateliet",
                "build techne"
            ])
        );
    }
}
