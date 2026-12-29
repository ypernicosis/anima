//! A atualização da suíte: achar a raiz, planejar os passos e executá-los.
//!
//! Tudo aqui é puro o bastante para ser testado sem rede e sem compilar nada:
//! `suite_root` só olha o disco, `plan` só monta comandos e `run_with` aceita
//! um `Runner` falso. `run` é a única função que toca processos de verdade.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;

/// Os três executáveis que formam a suíte. Nenhuma atualização pode instalar
/// um pacote que não traga todos eles: o Anima, o Ateliet e o Techne andam
/// juntos.
pub const SUITE_BINS: [&str; 3] = ["anima", "ateliet", "techne"];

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

/// Procura a suíte a partir de vários pontos (o override, o cwd, o
/// executável, o checkout lembrado). O primeiro que achar vence.
pub fn find_suite_in(start_points: &[PathBuf]) -> Option<Suite> {
    start_points.iter().find_map(|p| suite_root(p))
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

    fn com_args(
        label: impl Into<String>,
        program: impl Into<String>,
        args: Vec<String>,
        dir: &Path,
    ) -> Step {
        Step {
            label: label.into(),
            program: program.into(),
            args,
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

    // O bundle com `--skip-build` reusa estes binários; no Linux ele também
    // precisa do anima-clean e do techne com `audio` (sem features padrão).
    #[cfg(target_os = "linux")]
    let anima_args: &[&str] = &[
        "build",
        "--release",
        "--locked",
        "-p",
        "anima",
        "-p",
        "anima-clean",
    ];
    #[cfg(not(target_os = "linux"))]
    let anima_args: &[&str] = &["build", "--release", "--locked"];
    steps.push(Step::novo("build anima", "cargo", anima_args, &anima));
    for app in ["ateliet", "techne"] {
        let dir = root.join(app);
        if dir.is_dir() {
            #[cfg(target_os = "linux")]
            let args: &[&str] = if app == "techne" {
                &[
                    "build",
                    "--release",
                    "--locked",
                    "--no-default-features",
                    "--features",
                    "audio",
                ]
            } else {
                &["build", "--release", "--locked"]
            };
            #[cfg(not(target_os = "linux"))]
            let args: &[&str] = &["build", "--release", "--locked"];
            steps.push(Step::novo(format!("build {app}"), "cargo", args, &dir));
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
            // Os três binários já foram compilados acima; `--skip-build` evita
            // que o bundle rode `cargo build --release` de novo nos três
            // workspaces (e no Linux evita recompilar techne com outras flags).
            steps.push(Step {
                label: "bundle anima".into(),
                program: "sh".into(),
                args: vec![
                    script.to_string_lossy().into_owned(),
                    "--install".into(),
                    "--skip-build".into(),
                ],
                dir: root.to_path_buf(),
            });
        }
    }
    steps
}

/// Atualização por pacote assinado já pronto: baixa (se preciso), extrai e
/// troca a instalação — sem git pull nem cargo build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtifactInstall {
    /// Onde o pacote mora (ou vai morar) dentro da pasta de atualização.
    pub path: PathBuf,
    /// URL `https://` opcional para baixar o pacote quando `path` não existe.
    pub url: Option<String>,
    /// sha256 esperado (do manifesto assinado).
    pub sha256: String,
    /// Para onde instalar: `anima.app` no macOS, prefixo `~/.local` no Linux.
    pub target: PathBuf,
}

impl ArtifactInstall {
    /// Se o pacote ainda não está local e precisa ser baixado.
    pub fn needs_download(&self) -> bool {
        !self.path.is_file()
    }

    /// Passos que a instalação por pacote executa (baixar?, extrair, instalar).
    pub fn step_count(&self) -> usize {
        2 + usize::from(self.needs_download())
    }
}

/// Como a atualização verificada será aplicada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateMethod {
    /// Pacote pré-compilado assinado (rápido: só baixar/copiar e trocar).
    Artifact(ArtifactInstall),
    /// Fallback de desenvolvimento (`artifact: null`): puxar e compilar.
    Source(Vec<Step>),
}

/// O plano de atualização depois de a assinatura e o artefato (se houver)
/// terem sido conferidos contra a chave pública fixada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedPlan {
    pub update: crate::signed::VerifiedUpdate,
    pub method: UpdateMethod,
}

impl VerifiedPlan {
    /// Quantos passos o modal deve mostrar na barra de progresso.
    pub fn step_count(&self) -> usize {
        match &self.method {
            UpdateMethod::Artifact(install) => install.step_count(),
            UpdateMethod::Source(steps) => steps.len(),
        }
    }

    /// `true` quando será aplicado um pacote pronto (sem compilar).
    pub fn is_artifact(&self) -> bool {
        matches!(self.method, UpdateMethod::Artifact(_))
    }

    /// Passos do fallback por código-fonte (vazio no caminho por artefato).
    pub fn source_steps(&self) -> &[Step] {
        match &self.method {
            UpdateMethod::Source(steps) => steps,
            UpdateMethod::Artifact(_) => &[],
        }
    }
}

/// Onde instalar o pacote na máquina atual.
///
/// No macOS é o próprio `anima.app` de onde o launcher está rodando (ou
/// `/Applications/anima.app` se o binário veio do `target/release`);
/// `ANIMA_INSTALL_APP` sobrescreve. No Linux é o prefixo `~/.local` do
/// `bundle-linux.sh`; `ANIMA_INSTALL_PREFIX` sobrescreve.
pub fn default_install_target() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        if let Some(p) = std::env::var_os("ANIMA_INSTALL_APP") {
            if !p.is_empty() {
                return PathBuf::from(p);
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(app) = app_bundle_of(&exe) {
                return app;
            }
        }
        PathBuf::from("/Applications/anima.app")
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(p) = std::env::var_os("ANIMA_INSTALL_PREFIX") {
            if !p.is_empty() {
                return PathBuf::from(p);
            }
        }
        // Um binário em `<prefixo>/bin/{anima,ateliet,techne}` (o layout do
        // bundle-linux.sh) instala no próprio prefixo; ~/.local é o padrão
        // quando veio de target/ ou de um lugar desconhecido.
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if dir.file_name().and_then(|n| n.to_str()) == Some("bin") {
                    if let Some(prefix) = dir.parent() {
                        if !prefix.as_os_str().is_empty() {
                            return prefix.to_path_buf();
                        }
                    }
                }
            }
        }
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".local")
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        if let Some(p) = std::env::var_os("ANIMA_INSTALL_APP") {
            if !p.is_empty() {
                return PathBuf::from(p);
            }
        }
        PathBuf::from("anima")
    }
}

/// Ancestral `*.app` que contém `exe` (ex.: `/Applications/anima.app`).
#[cfg(any(target_os = "macos", test))]
fn app_bundle_of(exe: &Path) -> Option<PathBuf> {
    for anc in exe.ancestors() {
        if anc.extension().and_then(|e| e.to_str()) == Some("app")
            && anc.join("Contents").join("Info.plist").is_file()
        {
            return Some(anc.to_path_buf());
        }
    }
    None
}

/// Escolhe a chave pública efetiva: o override local (quando existir e não
/// for vazio) ou a chave fixada da suíte. A mesma regra vale para o Anima,
/// o Ateliet e o Techne.
pub fn resolve_update_key(configured: Option<&str>) -> String {
    configured
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| crate::signed::PINNED_UPDATE_KEY.to_string())
}

/// Lê só `update_key` do `config.json` da anima (sem migrar nem tocar no
/// arquivo). Config ausente, corrompida ou sem chave devolve `None`.
pub fn update_key_from_config_file(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let key = value.get("update_key")?.as_str()?.trim();
    if key.is_empty() {
        None
    } else {
        Some(key.to_string())
    }
}

/// A chave de atualização que todos os apps da suíte devem usar: o
/// `update_key` da config do Anima, se houver; senão a chave fixada.
pub fn default_update_key() -> String {
    resolve_update_key(update_key_from_config_file(&crate::Config::path()).as_deref())
}

/// O fallback `git pull` + `cargo build` só existe em builds de
/// desenvolvimento (ou com `ANIMA_DEV_UPDATE=1`). Em release, toda versão
/// publicada precisa trazer um artefato assinado da suíte inteira; o updater
/// recusa `artifact: null` em vez de recompilar por 30 minutos na máquina do
/// usuário.
pub fn source_fallback_allowed() -> bool {
    cfg!(debug_assertions) || std::env::var("ANIMA_DEV_UPDATE").as_deref() == Ok("1")
}

/// Feed público padrão do manifesto assinado: o asset `manifest.json` da
/// release mais recente do repositório da suíte no GitHub. O workflow de
/// release publica `manifest.json`, `manifest.json.sig` e o zip/tar completo.
/// `ANIMA_UPDATE_MANIFEST_URL` sobrescreve (útil para testes ou servidor
/// próprio).
pub const DEFAULT_UPDATE_MANIFEST_URL: &str =
    "https://github.com/ypernicosis/anima/releases/latest/download/manifest.json";

pub fn remote_manifest_url() -> String {
    std::env::var("ANIMA_UPDATE_MANIFEST_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| s.starts_with("https://") && s.len() > "https://".len())
        .unwrap_or_else(|| DEFAULT_UPDATE_MANIFEST_URL.to_string())
}

/// URL da assinatura destacada que acompanha o manifesto remoto.
pub fn remote_signature_url(manifest_url: &str) -> String {
    format!("{manifest_url}.sig")
}

fn curl_fetch(url: &str, dest: &Path, dir: &Path) -> Result<(), String> {
    let dest_s = dest.to_string_lossy().into_owned();
    let step = Step::novo(
        "baixar manifesto remoto",
        "curl",
        &[
            "-fL",
            "--proto",
            "=https",
            "--tlsv1.2",
            "--connect-timeout",
            "5",
            "--max-time",
            "30",
            "--silent",
            "--show-error",
            "-o",
            &dest_s,
            url,
        ],
        dir,
    );
    let mut runner = ProcessRunner::default();
    let mut saida = String::new();
    runner
        .run(&step, &mut |line| {
            if !line.trim().is_empty() {
                saida.push_str(line);
                saida.push(' ');
            }
        })
        .map_err(|e| {
            let detail = saida.trim();
            if detail.is_empty() {
                format!("não consegui baixar {url}: {e}")
            } else {
                format!("não consegui baixar {url}: {e} ({detail})")
            }
        })
}

fn replace_file(src: &Path, dest: &Path) -> Result<(), String> {
    let name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("arquivo");
    let tmp = dest.with_file_name(format!(".{name}.tmp-{}", unique_stamp()));
    fs::copy(src, &tmp).map_err(|e| format!("não consegui copiar {}: {e}", dest.display()))?;
    if let Err(e) = fs::rename(&tmp, dest) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("não consegui gravar {}: {e}", dest.display()));
    }
    Ok(())
}

/// Baixa o manifesto assinado mais recente do feed remoto, confere chave e
/// assinatura e substitui `manifest.json`/`manifest.json.sig` na pasta de
/// atualização. Se não houver rede ou assinatura válida, o manifesto local
/// existente fica intacto e o erro é devolvido para o chamador apenas avisar.
/// Devolve `Ok(Some(versão))` quando um manifesto remoto válido foi gravado.
pub fn sync_remote_manifest(
    manifest_dir: &Path,
    trusted_key: &str,
    verifier: &dyn crate::signed::Verifier,
) -> Result<Option<String>, String> {
    sync_remote_manifest_from(manifest_dir, &remote_manifest_url(), trusted_key, verifier)
}

fn sync_remote_manifest_from(
    manifest_dir: &Path,
    url: &str,
    trusted_key: &str,
    verifier: &dyn crate::signed::Verifier,
) -> Result<Option<String>, String> {
    if !url.starts_with("https://") || url.len() <= "https://".len() {
        return Err(format!("URL de manifesto remoto inválida: {url}"));
    }
    fs::create_dir_all(manifest_dir)
        .map_err(|e| format!("não consegui criar {}: {e}", manifest_dir.display()))?;
    let stage = manifest_dir.join(format!(".remote-{}", unique_stamp()));
    fs::create_dir_all(&stage)
        .map_err(|e| format!("não consegui criar {}: {e}", stage.display()))?;
    let result = (|| -> Result<Option<String>, String> {
        curl_fetch(url, &stage.join(crate::signed::MANIFEST_FILE), manifest_dir)?;
        curl_fetch(
            &remote_signature_url(url),
            &stage.join(crate::signed::SIGNATURE_FILE),
            manifest_dir,
        )?;
        let verified = crate::signed::verify_update_dir(&stage, trusted_key, verifier)
            .map_err(|e| format!("manifesto remoto recusado: {e}"))?;
        // A assinatura é conferida antes de tocar nos arquivos locais: um
        // feed comprometido/corrompido nunca substitui o último manifesto bom.
        replace_file(
            &stage.join(crate::signed::SIGNATURE_FILE),
            &manifest_dir.join(crate::signed::SIGNATURE_FILE),
        )?;
        replace_file(
            &stage.join(crate::signed::MANIFEST_FILE),
            &manifest_dir.join(crate::signed::MANIFEST_FILE),
        )?;
        Ok(Some(verified.manifest.version))
    })();
    let _ = fs::remove_dir_all(&stage);
    result
}

fn artifact_required_error() -> String {
    "manifesto sem artefato: toda versão publicada precisa trazer o pacote \
     assinado (anima, ateliet e techne); o fallback por código-fonte só existe \
     em desenvolvimento (ANIMA_DEV_UPDATE=1)"
        .to_string()
}

/// Porta de entrada da atualização da suíte inteira, com o destino padrão da
/// máquina atual (`anima.app` no macOS, prefixo de instalação no Linux), a
/// pasta `signed::manifest_dir()` e a chave efetiva (`default_update_key`).
///
/// Com artefato no manifesto, instala o pacote assinado inteiro (os três
/// executáveis); sem artefato, o fallback é `plan(root)` da suíte inteira.
pub fn prepare_suite_update(
    root: Option<&Path>,
    verifier: &dyn crate::signed::Verifier,
) -> Result<VerifiedPlan, String> {
    prepare_verified(
        root,
        &crate::signed::manifest_dir(),
        &default_update_key(),
        verifier,
    )
}

/// Resultado de conferir o manifesto assinado contra a versão em uso, para
/// os apps da suíte mostrarem "há atualização" sem rodar git fetch.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UpdateCheck {
    pub available: bool,
    pub current: String,
    pub latest: String,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub artifact: Option<String>,
    /// "pacote assinado" ou "código-fonte".
    pub source: String,
    pub key_id: String,
}

/// Confere assinatura (e o sha256 do artefato local, se houver) e compara a
/// versão do manifesto com `current_version`. Não exige repositório nem rede.
pub fn check_signed_update(
    manifest_dir: &Path,
    trusted_key: &str,
    verifier: &dyn crate::signed::Verifier,
    current_version: &str,
) -> Result<UpdateCheck, String> {
    let update = crate::signed::verify_update_dir(manifest_dir, trusted_key, verifier)
        .map_err(|e| format!("atualização recusada: {e}"))?;
    let latest = update.manifest.version.clone();
    let artifact = update.manifest.artifact.as_ref();
    if artifact.is_none() && !source_fallback_allowed() {
        return Err(format!(
            "atualização recusada: {}",
            artifact_required_error()
        ));
    }
    Ok(UpdateCheck {
        available: version_newer(&latest, current_version),
        current: current_version.to_string(),
        latest,
        notes: update.manifest.notes.clone(),
        artifact: artifact.map(|a| a.name.clone()),
        source: if artifact.is_some() {
            "pacote assinado".to_string()
        } else {
            "código-fonte".to_string()
        },
        key_id: update.key_id,
    })
}

/// `true` quando `latest` é uma versão semver mais nova que `current`
/// (`x.y.z` com sufixo `-pre` opcional; pré-release é anterior à final).
pub fn version_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(a), Some(b)) => compare_parsed(&a, &b) == std::cmp::Ordering::Greater,
        _ => !latest.trim().is_empty() && latest != current,
    }
}

type ParsedVersion = (u64, u64, u64, Option<Vec<String>>);

fn parse_version(text: &str) -> Option<ParsedVersion> {
    let text = text.trim();
    let (core, pre) = match text.split_once('-') {
        Some((a, b)) => (a, Some(b)),
        None => (text, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let pre = match pre {
        None => None,
        Some("") => return None,
        Some(p) => Some(p.split('.').map(str::to_string).collect()),
    };
    Some((major, minor, patch, pre))
}

fn compare_parsed(a: &ParsedVersion, b: &ParsedVersion) -> std::cmp::Ordering {
    a.0.cmp(&b.0)
        .then(a.1.cmp(&b.1))
        .then(a.2.cmp(&b.2))
        .then_with(|| compare_prerelease(a.3.as_deref(), b.3.as_deref()))
}

fn compare_prerelease(a: Option<&[String]>, b: Option<&[String]>) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(xs), Some(ys)) => {
            for (x, y) in xs.iter().zip(ys.iter()) {
                let nx = x.parse::<u64>();
                let ny = y.parse::<u64>();
                let ord = match (nx, ny) {
                    (Ok(x), Ok(y)) => x.cmp(&y),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => x.cmp(y),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            xs.len().cmp(&ys.len())
        }
    }
}

/// Porta de entrada da atualização: só monta o plano se a pasta
/// `manifest_dir` tiver um manifesto com assinatura válida para `trusted_key`
/// e o artefato (quando listado) bater com o sha256. Sem isso, recusa com
/// mensagem clara e nenhum passo roda.
///
/// Com um artefato no manifesto, o plano é instalá-lo direto (não exige o
/// repositório no disco). Sem artefato (`artifact: null`), o fallback por
/// código-fonte exige `root`.
pub fn prepare_verified(
    root: Option<&Path>,
    manifest_dir: &Path,
    trusted_key: &str,
    verifier: &dyn crate::signed::Verifier,
) -> Result<VerifiedPlan, String> {
    prepare_verified_at(
        root,
        manifest_dir,
        trusted_key,
        verifier,
        default_install_target(),
    )
}

fn prepare_verified_at(
    root: Option<&Path>,
    manifest_dir: &Path,
    trusted_key: &str,
    verifier: &dyn crate::signed::Verifier,
    install_target: PathBuf,
) -> Result<VerifiedPlan, String> {
    let update = crate::signed::verify_update_dir(manifest_dir, trusted_key, verifier)
        .map_err(|e| format!("atualização recusada: {e}"))?;
    let method = if let Some(artifact) = &update.manifest.artifact {
        UpdateMethod::Artifact(ArtifactInstall {
            path: manifest_dir.join(&artifact.name),
            url: artifact.url.clone(),
            sha256: artifact.sha256.clone(),
            target: install_target,
        })
    } else {
        if !source_fallback_allowed() {
            return Err(format!(
                "atualização recusada: {}",
                artifact_required_error()
            ));
        }
        let root = root.ok_or_else(|| {
            "suíte não encontrada no disco: a atualização por código-fonte precisa do repositório; publique um artefato assinado no manifesto".to_string()
        })?;
        UpdateMethod::Source(plan(root))
    };
    Ok(VerifiedPlan { update, method })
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

/// Executa o plano verificado escolhendo o caminho certo: instala o pacote
/// assinado quando há artefato, ou roda os passos de código-fonte no fallback.
pub fn execute<F>(prepared: &VerifiedPlan, line: F) -> Report
where
    F: FnMut(&str),
{
    match &prepared.method {
        UpdateMethod::Source(steps) => run(steps, line),
        UpdateMethod::Artifact(install) => execute_artifact(install, line),
    }
}

struct StepLog<'a, F: FnMut(&str)> {
    report: Report,
    line: &'a mut F,
}

impl<F: FnMut(&str)> StepLog<'_, F> {
    fn start_step(&mut self, label: &str, command: &str) {
        self.report.steps.push(label.to_string());
        self.emit(command);
    }

    fn emit(&mut self, text: &str) {
        self.report.output.push(text.to_string());
        (self.line)(text);
    }

    fn run_tool(&mut self, step: &Step) -> Result<(), String> {
        let report = &mut self.report;
        let line = &mut *self.line;
        let mut runner = ProcessRunner::default();
        runner.run(step, &mut |texto| {
            report.output.push(texto.to_string());
            line(texto);
        })
    }
}

/// Instala um pacote assinado: baixa (se preciso), confere o sha256, extrai
/// num diretório temporário ao lado do destino e troca a instalação de forma
/// atômica com rollback.
pub fn execute_artifact<F>(install: &ArtifactInstall, line: F) -> Report
where
    F: FnMut(&str),
{
    let mut line = line;
    let mut log = StepLog {
        report: Report {
            ok: true,
            ..Report::default()
        },
        line: &mut line,
    };
    let mut staging: Option<PathBuf> = None;
    let result = run_artifact_inner(install, &mut log, &mut staging);
    if let Some(dir) = &staging {
        remove_any(dir);
    }
    if let Err(erro) = result {
        log.report.ok = false;
        log.report.error = Some(erro);
    }
    log.report
}

fn run_artifact_inner<F: FnMut(&str)>(
    install: &ArtifactInstall,
    log: &mut StepLog<'_, F>,
    staging: &mut Option<PathBuf>,
) -> Result<(), String> {
    // 1. Baixar se ainda não está na pasta de atualização; o arquivo só é
    // aceito depois de o sha256 assinado conferir.
    if install.needs_download() {
        let url = install
            .url
            .as_deref()
            .ok_or_else(|| format!("artefato não encontrado: {}", install.path.display()))?;
        let parent = install.path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)
            .map_err(|e| format!("não consegui criar {}: {e}", parent.display()))?;
        let name = install
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("artefato");
        let tmp = parent.join(format!(".{name}.download-{}", unique_stamp()));
        let cmd = format!(
            "$ curl -fL --proto =https --tlsv1.2 --retry 2 -o {} {}",
            tmp.display(),
            url
        );
        log.start_step("baixar artefato", &cmd);
        let step = Step::com_args(
            "baixar artefato",
            "curl",
            vec![
                "-fL".into(),
                "--proto".into(),
                "=https".into(),
                "--tlsv1.2".into(),
                "--retry".into(),
                "2".into(),
                "--silent".into(),
                "--show-error".into(),
                "-o".into(),
                tmp.display().to_string(),
                url.to_string(),
            ],
            parent,
        );
        if let Err(e) = log.run_tool(&step) {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        if let Err(e) = verify_artifact_hash(&tmp, &install.sha256) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("artefato baixado inválido: {e}"));
        }
        if let Err(e) = fs::rename(&tmp, &install.path) {
            let _ = fs::remove_file(&tmp);
            return Err(format!(
                "não consegui guardar {}: {e}",
                install.path.display()
            ));
        }
        log.emit(&format!(
            "artefato baixado e conferido: {}",
            install.path.display()
        ));
    } else {
        verify_artifact_hash(&install.path, &install.sha256)?;
    }

    // 2. Extrair num staging ao lado do destino (mesmo sistema de arquivos,
    // para a troca ser um rename atômico).
    let parent = install
        .target
        .parent()
        .ok_or_else(|| format!("destino inválido: {}", install.target.display()))?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("não consegui criar {}: {e}", parent.display()))?;
    let target_name = install
        .target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("anima");
    let stage = parent.join(format!(".{target_name}.update-{}", unique_stamp()));
    fs::create_dir_all(&stage)
        .map_err(|e| format!("não consegui criar {}: {e}", stage.display()))?;
    *staging = Some(stage.clone());
    let extract = extraction_step(&install.path, &stage)?;
    let cmd = format!("$ {}  ·  {}", extract.line(), extract.dir.display());
    log.start_step("extrair artefato", &cmd);
    log.run_tool(&extract)?;

    // 3. Validar e trocar a instalação.
    #[cfg(target_os = "macos")]
    {
        let bundle = find_app_bundle(&stage).ok_or_else(|| {
            "pacote inválido: não encontrei anima.app com Contents/Info.plist no arquivo"
                .to_string()
        })?;
        validate_app_bundle(&bundle)?;
        let cmd = format!(
            "$ instalar {} em {}",
            bundle.display(),
            install.target.display()
        );
        log.start_step("instalar anima.app", &cmd);
        swap_app_bundle(&bundle, &install.target)?;
        log.emit(&format!(
            "anima.app instalada em {}",
            install.target.display()
        ));
    }
    #[cfg(not(target_os = "macos"))]
    {
        let package = find_linux_package(&stage)?;
        // Nunca instalar um pacote parcial: os três binários precisam estar
        // no pacote antes de rodar o install.sh.
        validate_linux_package(&package)?;
        let script = package.join("install.sh");
        let prefix = install.target.to_string_lossy().into_owned();
        let script_s = script.to_string_lossy().into_owned();
        let dir = package.clone();
        let cmd = format!("$ PREFIX={prefix} sh {script_s}");
        log.start_step("instalar suíte", &cmd);
        let step = Step::com_args(
            "instalar suíte",
            "sh",
            vec![
                "-c".into(),
                "PREFIX=\"$1\" exec sh \"$2\"".into(),
                "sh".into(),
                prefix,
                script_s,
            ],
            &dir,
        );
        log.run_tool(&step)?;
        for bin in SUITE_BINS {
            let installed = install.target.join("bin").join(bin);
            if !is_executable(&installed) {
                return Err(format!(
                    "instalação incompleta: {} não foi instalado (a suíte precisa de anima, ateliet e techne)",
                    installed.display()
                ));
            }
        }
        log.emit(&format!(
            "suíte instalada em {} (anima, ateliet e techne)",
            install.target.display()
        ));
    }
    Ok(())
}

fn verify_artifact_hash(path: &Path, expected: &str) -> Result<(), String> {
    let actual = crate::signed::sha256_file(path).map_err(|e| e.to_string())?;
    if actual.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(format!(
            "sha256 esperado {expected}, obtido {actual} ({})",
            path.display()
        ))
    }
}

fn unique_stamp() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}-{nanos}", std::process::id())
}

fn extraction_step(artifact: &Path, stage: &Path) -> Result<Step, String> {
    let dir = stage.parent().unwrap_or(stage).to_path_buf();
    let art = artifact.to_string_lossy().into_owned();
    let dest = stage.to_string_lossy().into_owned();
    #[cfg(target_os = "macos")]
    {
        Ok(Step::com_args(
            "extrair artefato",
            "ditto",
            vec!["-x".into(), "-k".into(), art, dest],
            &dir,
        ))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let name = artifact
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
            Ok(Step::com_args(
                "extrair artefato",
                "tar",
                vec!["-xzf".into(), art, "-C".into(), dest],
                &dir,
            ))
        } else if name.ends_with(".zip") {
            Ok(Step::com_args(
                "extrair artefato",
                "unzip",
                vec!["-q".into(), art, "-d".into(), dest],
                &dir,
            ))
        } else {
            Err(format!(
                "formato de pacote não suportado: {} (use .tar.gz ou .zip)",
                artifact.display()
            ))
        }
    }
}

/// Acha o bundle `.app` extraído (no topo ou dentro de uma pasta do arquivo).
#[cfg(any(target_os = "macos", test))]
fn find_app_bundle(staging: &Path) -> Option<PathBuf> {
    if staging.join("Contents").join("Info.plist").is_file() {
        return Some(staging.to_path_buf());
    }
    let preferred = staging.join("anima.app");
    if preferred.join("Contents").join("Info.plist").is_file() {
        return Some(preferred);
    }
    let mut found: Option<PathBuf> = None;
    for entry in fs::read_dir(staging).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir()
            && path.extension().and_then(|e| e.to_str()) == Some("app")
            && path.join("Contents").join("Info.plist").is_file()
        {
            if found.is_some() {
                return None; // ambíguo
            }
            found = Some(path);
        }
    }
    found
}

/// Confere que o bundle extraído é um `anima.app` com os três executáveis.
pub fn validate_app_bundle(app: &Path) -> Result<(), String> {
    if !app.join("Contents").join("Info.plist").is_file() {
        return Err(format!(
            "pacote inválido: {} não tem Contents/Info.plist",
            app.display()
        ));
    }
    let macos = app.join("Contents").join("MacOS");
    for bin in SUITE_BINS {
        let path = macos.join(bin);
        if !is_executable(&path) {
            return Err(format!(
                "pacote inválido: {} ausente ou sem permissão de execução (o anima.app da suíte precisa de anima, ateliet e techne)",
                path.display()
            ));
        }
    }
    Ok(())
}

/// Troca `staged` por `target` com backup ao lado; se o segundo rename falhar,
/// restaura o app antigo. Devolve erro se o destino for um symlink.
pub fn swap_app_bundle(staged: &Path, target: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(staged)
        .map_err(|e| format!("não consegui ler {}: {e}", staged.display()))?;
    if !meta.is_dir() {
        return Err(format!(
            "pacote inválido: {} não é uma pasta",
            staged.display()
        ));
    }
    if let Ok(meta) = fs::symlink_metadata(target) {
        if meta.file_type().is_symlink() {
            return Err(format!(
                "{} é um link simbólico; recusando substituir",
                target.display()
            ));
        }
    }
    let parent = target
        .parent()
        .ok_or_else(|| format!("destino inválido: {}", target.display()))?;
    let name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("anima.app");
    let backup = parent.join(format!(".{name}.old-{}", unique_stamp()));
    let had_old = fs::symlink_metadata(target).is_ok();
    if had_old {
        fs::rename(target, &backup).map_err(|e| {
            format!(
                "não consegui reservar {}: {e} (sem permissão de escrita em {}?)",
                target.display(),
                parent.display()
            )
        })?;
    }
    if let Err(e) = fs::rename(staged, target) {
        if had_old {
            let _ = fs::rename(&backup, target);
        }
        return Err(format!("não consegui instalar {}: {e}", target.display()));
    }
    if had_old {
        remove_any(&backup);
    }
    Ok(())
}

fn remove_any(path: &Path) {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {
            let _ = fs::remove_dir_all(path);
        }
        Ok(_) => {
            let _ = fs::remove_file(path);
        }
        Err(_) => {}
    }
}

#[cfg(not(target_os = "macos"))]
fn find_linux_package(stage: &Path) -> Result<PathBuf, String> {
    if stage.join("install.sh").is_file() {
        return Ok(stage.to_path_buf());
    }
    if let Ok(rd) = fs::read_dir(stage) {
        for entry in rd.flatten() {
            let candidate = entry.path();
            if candidate.is_dir() && candidate.join("install.sh").is_file() {
                return Ok(candidate);
            }
        }
    }
    Err("pacote inválido: não encontrei install.sh no arquivo".into())
}

/// Confere o layout do pacote Linux (`bundle-linux.sh`): `install.sh` na
/// raiz e `bin/{anima,ateliet,techne}` executáveis. Recusa pacotes parciais.
pub fn validate_linux_package(root: &Path) -> Result<(), String> {
    if !root.join("install.sh").is_file() {
        return Err(format!(
            "pacote inválido: {} não tem install.sh",
            root.display()
        ));
    }
    for bin in SUITE_BINS {
        let path = root.join("bin").join(bin);
        if !is_executable(&path) {
            return Err(format!(
                "pacote inválido: {} ausente ou sem permissão de execução (a suíte precisa de anima, ateliet e techne)",
                path.display()
            ));
        }
    }
    Ok(())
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
        #[cfg(target_os = "linux")]
        assert_eq!(
            build.args,
            [
                "build",
                "--release",
                "--locked",
                "-p",
                "anima",
                "-p",
                "anima-clean"
            ]
        );
        #[cfg(not(target_os = "linux"))]
        assert_eq!(build.args, ["build", "--release", "--locked"]);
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
                    "--install".into(),
                    "--skip-build".into()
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
            assert_eq!(bundle.args[2], "--skip-build");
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
        let err = prepare_verified(Some(&root), &update_dir, key, &verifier).unwrap_err();
        assert!(err.starts_with("atualização recusada:"), "{err}");
        assert!(err.contains("manifesto assinado ausente"), "{err}");

        std::fs::write(
            update_dir.join(crate::signed::MANIFEST_FILE),
            r#"{"schema":1,"version":"0.2.0"}"#,
        )
        .unwrap();
        // sem assinatura: recusa
        let err = prepare_verified(Some(&root), &update_dir, key, &verifier).unwrap_err();
        assert!(err.contains("assinatura ausente"), "{err}");

        // assinatura inválida: recusa
        std::fs::write(update_dir.join(crate::signed::SIGNATURE_FILE), "má").unwrap();
        let err = prepare_verified(Some(&root), &update_dir, key, &verifier).unwrap_err();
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
            Some(&root),
            &update_dir,
            crate::signed::PINNED_UPDATE_KEY,
            &verifier,
        )
        .unwrap();
        assert_eq!(prepared.update.manifest.version, "0.2.0");
        assert!(!prepared.update.artifact_verified);
        assert!(!prepared.is_artifact());
        assert_eq!(prepared.step_count(), prepared.source_steps().len());
        let labels: Vec<&str> = prepared
            .source_steps()
            .iter()
            .map(|s| s.label.as_str())
            .collect();
        assert_eq!(
            labels,
            com_bundle(vec![
                "git pull",
                "build anima",
                "build ateliet",
                "build techne"
            ])
        );
        // O fallback compila os três uma vez e o bundle reusa os binários.
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            let bundle = prepared.source_steps().last().unwrap();
            assert_eq!(bundle.program, "sh");
            assert_eq!(bundle.args[1], "--install");
            assert_eq!(bundle.args[2], "--skip-build");
        }
    }

    fn manifesto_com_artefato(update_dir: &Path, artifact: &str, body: &[u8], url: Option<&str>) {
        let digest = crate::signed::sha256_hex(body);
        let artifact_json = match url {
            Some(url) => format!(r#"{{"name":"{artifact}","sha256":"{digest}","url":"{url}"}}"#),
            None => format!(r#"{{"name":"{artifact}","sha256":"{digest}"}}"#),
        };
        let manifest = format!(r#"{{"schema":1,"version":"0.2.0","artifact":{artifact_json}}}"#);
        std::fs::write(update_dir.join(crate::signed::MANIFEST_FILE), &manifest).unwrap();
        std::fs::write(update_dir.join(crate::signed::SIGNATURE_FILE), "boa").unwrap();
    }

    fn verificador_de_teste(
    ) -> impl Fn(&crate::signed::TrustedKey, &str, &[u8], &str) -> Result<(), String> {
        |_k, n, _m, sig| {
            if n == crate::signed::UPDATE_NAMESPACE && sig.trim() == "boa" {
                Ok(())
            } else {
                Err("não confere".into())
            }
        }
    }

    #[test]
    fn artefato_assinado_no_disco_instala_sem_compilar() {
        let tmp = tempfile::tempdir().unwrap();
        let update_dir = tmp.path().join("update");
        std::fs::create_dir_all(&update_dir).unwrap();
        let body = b"zip qualquer";
        std::fs::write(update_dir.join("anima-0.2.0.zip"), body).unwrap();
        manifesto_com_artefato(&update_dir, "anima-0.2.0.zip", body, None);

        let target = tmp.path().join("Applications").join("anima.app");
        let prepared = prepare_verified_at(
            None, // sem repositório: pacote assinado não precisa dele
            &update_dir,
            crate::signed::PINNED_UPDATE_KEY,
            &verificador_de_teste(),
            target.clone(),
        )
        .unwrap();
        assert!(prepared.is_artifact());
        assert!(prepared.update.artifact_verified);
        assert_eq!(prepared.step_count(), 2);
        assert!(
            prepared.source_steps().is_empty(),
            "artefato não pode montar passos de git/cargo"
        );
        match &prepared.method {
            UpdateMethod::Artifact(install) => {
                assert_eq!(install.path, update_dir.join("anima-0.2.0.zip"));
                assert_eq!(install.target, target);
                assert!(!install.needs_download());
            }
            other => panic!("esperava artefato, veio {other:?}"),
        }
    }

    #[test]
    fn manifesto_com_artefato_nunca_cai_em_git_ou_cargo_mesmo_com_suite() {
        let tmp = tempfile::tempdir().unwrap();
        let root = raiz_de_monorepo(tmp.path());
        let update_dir = tmp.path().join("update");
        std::fs::create_dir_all(&update_dir).unwrap();
        let body = b"zip com a suite inteira";
        std::fs::write(update_dir.join("anima-0.2.0.zip"), body).unwrap();
        manifesto_com_artefato(&update_dir, "anima-0.2.0.zip", body, None);

        let target = tmp.path().join("Applications").join("anima.app");
        let prepared = prepare_verified_at(
            Some(&root),
            &update_dir,
            crate::signed::PINNED_UPDATE_KEY,
            &verificador_de_teste(),
            target.clone(),
        )
        .unwrap();
        assert!(prepared.is_artifact());
        assert_eq!(prepared.source_steps().len(), 0);
        assert_eq!(prepared.step_count(), 2);
    }

    #[test]
    fn artefato_com_url_planeja_download_quando_arquivo_falta() {
        let tmp = tempfile::tempdir().unwrap();
        let update_dir = tmp.path().join("update");
        std::fs::create_dir_all(&update_dir).unwrap();
        let url = "https://exemplo.test/anima-0.2.0.zip";
        manifesto_com_artefato(&update_dir, "anima-0.2.0.zip", b"zip remoto", Some(url));

        let target = tmp.path().join("Applications").join("anima.app");
        let prepared = prepare_verified_at(
            None,
            &update_dir,
            crate::signed::PINNED_UPDATE_KEY,
            &verificador_de_teste(),
            target.clone(),
        )
        .unwrap();
        assert!(prepared.is_artifact());
        assert!(!prepared.update.artifact_verified);
        assert_eq!(prepared.step_count(), 3); // baixar + extrair + instalar
        match &prepared.method {
            UpdateMethod::Artifact(install) => {
                assert!(install.needs_download());
                assert_eq!(install.url.as_deref(), Some(url));
            }
            other => panic!("esperava artefato, veio {other:?}"),
        }
    }

    #[test]
    fn artefato_sem_repositorio_nao_precisa_de_suite() {
        let tmp = tempfile::tempdir().unwrap();
        let update_dir = tmp.path().join("update");
        std::fs::create_dir_all(&update_dir).unwrap();
        let body = b"zip";
        std::fs::write(update_dir.join("anima-0.2.0.zip"), body).unwrap();
        manifesto_com_artefato(&update_dir, "anima-0.2.0.zip", body, None);

        // Sem artefato, a atualização por código exige a raiz da suíte e
        // explica isso em vez de estourar.
        let src_dir = tmp.path().join("src-update");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::write(
            src_dir.join(crate::signed::MANIFEST_FILE),
            r#"{"schema":1,"version":"0.2.0","artifact":null}"#,
        )
        .unwrap();
        std::fs::write(src_dir.join(crate::signed::SIGNATURE_FILE), "boa").unwrap();
        let err = prepare_verified_at(
            None,
            &src_dir,
            crate::signed::PINNED_UPDATE_KEY,
            &verificador_de_teste(),
            tmp.path().join("anima.app"),
        )
        .unwrap_err();
        assert!(err.contains("suíte não encontrada"), "{err}");
    }

    #[test]
    fn valida_e_troca_bundle_com_backup() {
        let tmp = tempfile::tempdir().unwrap();
        let stage = tmp.path().join("stage");
        let app = stage.join("anima.app");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let macos = app.join("Contents").join("MacOS");
            std::fs::create_dir_all(&macos).unwrap();
            std::fs::write(app.join("Contents").join("Info.plist"), "<plist/>").unwrap();
            for bin in ["anima", "ateliet", "techne"] {
                let p = macos.join(bin);
                std::fs::write(&p, bin).unwrap();
                std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        #[cfg(not(unix))]
        {
            let macos = app.join("Contents").join("MacOS");
            std::fs::create_dir_all(&macos).unwrap();
            std::fs::write(app.join("Contents").join("Info.plist"), "<plist/>").unwrap();
            for bin in ["anima", "ateliet", "techne"] {
                std::fs::write(macos.join(bin), bin).unwrap();
            }
        }
        validate_app_bundle(&app).unwrap();
        assert!(find_app_bundle(&stage).is_some());

        let target = tmp.path().join("Applications").join("anima.app");
        std::fs::create_dir_all(target.join("Contents")).unwrap();
        std::fs::write(target.join("Contents").join("antigo"), "velho").unwrap();

        swap_app_bundle(&app, &target).unwrap();
        assert!(target.join("Contents").join("Info.plist").is_file());
        assert!(!target.join("Contents").join("antigo").exists());
        // não sobrou backup ao lado do destino
        let leftovers: Vec<_> = std::fs::read_dir(target.parent().unwrap())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".old-"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");

        // pacote sem os três binários é recusado
        let bad = tmp.path().join("bad").join("anima.app");
        std::fs::create_dir_all(bad.join("Contents").join("MacOS")).unwrap();
        std::fs::write(bad.join("Contents").join("Info.plist"), "<plist/>").unwrap();
        let err = validate_app_bundle(&bad).unwrap_err();
        assert!(err.contains("pacote inválido"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn bundle_parcial_so_com_o_launcher_e_recusado() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let app = tmp.path().join("anima.app");
        let macos = app.join("Contents").join("MacOS");
        std::fs::create_dir_all(&macos).unwrap();
        std::fs::write(app.join("Contents").join("Info.plist"), "<plist/>").unwrap();
        let anima = macos.join("anima");
        std::fs::write(&anima, "anima").unwrap();
        std::fs::set_permissions(&anima, std::fs::Permissions::from_mode(0o755)).unwrap();

        // só o launcher: falta ateliet (e techne)
        let err = validate_app_bundle(&app).unwrap_err();
        assert!(err.contains("pacote inválido"), "{err}");
        assert!(err.contains("ateliet"), "{err}");

        // launcher + ateliet, sem techne
        let ateliet = macos.join("ateliet");
        std::fs::write(&ateliet, "ateliet").unwrap();
        std::fs::set_permissions(&ateliet, std::fs::Permissions::from_mode(0o755)).unwrap();
        let err = validate_app_bundle(&app).unwrap_err();
        assert!(err.contains("techne"), "{err}");

        // os três: aceito
        let techne = macos.join("techne");
        std::fs::write(&techne, "techne").unwrap();
        std::fs::set_permissions(&techne, std::fs::Permissions::from_mode(0o755)).unwrap();
        validate_app_bundle(&app).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn pacote_linux_parcial_e_recusado_e_completo_e_aceito() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let pkg = tmp.path().join("anima-0.2.0-linux-x86_64");
        let bin = pkg.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(pkg.join("install.sh"), "#!/bin/sh\n").unwrap();
        let make = |name: &str| {
            let p = bin.join(name);
            std::fs::write(&p, name).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        make("anima");

        // só anima: recusa nomeando ateliet
        let err = validate_linux_package(&pkg).unwrap_err();
        assert!(err.contains("pacote inválido"), "{err}");
        assert!(err.contains("ateliet"), "{err}");

        // anima + ateliet, sem techne: recusa nomeando techne
        make("ateliet");
        let err = validate_linux_package(&pkg).unwrap_err();
        assert!(err.contains("techne"), "{err}");

        // sem install.sh: recusa
        make("techne");
        std::fs::remove_file(pkg.join("install.sh")).unwrap();
        let err = validate_linux_package(&pkg).unwrap_err();
        assert!(err.contains("install.sh"), "{err}");

        // pacote completo: aceito
        std::fs::write(pkg.join("install.sh"), "#!/bin/sh\n").unwrap();
        validate_linux_package(&pkg).unwrap();
    }

    #[test]
    fn url_remota_do_manifesto_e_da_assinatura() {
        let url = "https://github.com/ypernicosis/anima/releases/latest/download/manifest.json";
        assert_eq!(
            remote_signature_url(url),
            "https://github.com/ypernicosis/anima/releases/latest/download/manifest.json.sig"
        );
        let tmp = tempfile::tempdir().unwrap();
        let err = sync_remote_manifest_from(
            tmp.path(),
            "http://inseguro.test/manifest.json",
            crate::signed::PINNED_UPDATE_KEY,
            &verificador_de_teste(),
        )
        .unwrap_err();
        assert!(err.contains("inválida"), "{err}");
    }

    #[test]
    fn artefato_local_adulterado_e_recusado_ao_executar() {
        let tmp = tempfile::tempdir().unwrap();
        let artifact = tmp.path().join("anima-0.2.0.zip");
        std::fs::write(&artifact, b"bytes diferentes").unwrap();
        let install = ArtifactInstall {
            path: artifact,
            url: None,
            sha256: crate::signed::sha256_hex(b"esperado"),
            target: tmp.path().join("anima.app"),
        };
        let mut linhas = Vec::new();
        let report = execute_artifact(&install, |l| linhas.push(l.to_string()));
        assert!(!report.ok);
        assert!(
            report.error.as_deref().unwrap_or("").contains("sha256"),
            "{:?}",
            report.error
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn execute_artifact_extrai_e_instala_bundle_de_verdade() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let app = tmp.path().join("build").join("anima.app");
        let macos = app.join("Contents").join("MacOS");
        std::fs::create_dir_all(&macos).unwrap();
        std::fs::write(app.join("Contents").join("Info.plist"), "<plist/>").unwrap();
        for bin in ["anima", "ateliet", "techne"] {
            let p = macos.join(bin);
            std::fs::write(&p, format!("novo {bin}")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let zip = tmp.path().join("anima-0.2.0.zip");
        let status = Command::new("ditto")
            .args(["-c", "-k", "--keepParent"])
            .arg(&app)
            .arg(&zip)
            .status()
            .unwrap();
        assert!(status.success(), "ditto não gerou o zip");
        let digest = crate::signed::sha256_hex(&std::fs::read(&zip).unwrap());

        let applications = tmp.path().join("Applications");
        let target = applications.join("anima.app");
        std::fs::create_dir_all(target.join("Contents")).unwrap();
        std::fs::write(target.join("Contents").join("antigo"), "velho").unwrap();

        let install = ArtifactInstall {
            path: zip,
            url: None,
            sha256: digest,
            target: target.clone(),
        };
        let mut linhas = Vec::new();
        let report = execute_artifact(&install, |l| linhas.push(l.to_string()));
        assert!(report.ok, "{:?}\n{}", report.error, report.text());
        assert_eq!(report.steps, ["extrair artefato", "instalar anima.app"]);
        assert!(linhas.iter().any(|l| l.starts_with("$ ditto -x -k")));
        assert!(target.join("Contents").join("Info.plist").is_file());
        assert!(!target.join("Contents").join("antigo").exists());
        // os três executáveis da suíte foram trocados juntos
        for bin in SUITE_BINS {
            let installed = target.join("Contents/MacOS").join(bin);
            assert_eq!(
                std::fs::read_to_string(&installed).unwrap(),
                format!("novo {bin}"),
                "{bin} não foi instalado"
            );
            assert!(
                std::fs::metadata(&installed).unwrap().permissions().mode() & 0o111 != 0,
                "{bin} sem permissão de execução"
            );
        }
        // não sobrou staging nem backup ao lado do app instalado
        let leftovers: Vec<_> = std::fs::read_dir(&applications)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n != "anima.app")
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn execute_artifact_recusa_bundle_parcial_sem_tocar_no_alvo() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let app = tmp.path().join("build").join("anima.app");
        let macos = app.join("Contents").join("MacOS");
        std::fs::create_dir_all(&macos).unwrap();
        std::fs::write(app.join("Contents").join("Info.plist"), "<plist/>").unwrap();
        // só o launcher, sem ateliet nem techne
        let anima = macos.join("anima");
        std::fs::write(&anima, "parcial").unwrap();
        std::fs::set_permissions(&anima, std::fs::Permissions::from_mode(0o755)).unwrap();
        let zip = tmp.path().join("parcial.zip");
        let status = Command::new("ditto")
            .args(["-c", "-k", "--keepParent"])
            .arg(&app)
            .arg(&zip)
            .status()
            .unwrap();
        assert!(status.success(), "ditto não gerou o zip");
        let digest = crate::signed::sha256_hex(&std::fs::read(&zip).unwrap());

        let target = tmp.path().join("Applications").join("anima.app");
        std::fs::create_dir_all(target.join("Contents").join("MacOS")).unwrap();
        std::fs::write(target.join("Contents").join("antigo"), "velho").unwrap();

        let install = ArtifactInstall {
            path: zip,
            url: None,
            sha256: digest,
            target: target.clone(),
        };
        let report = execute_artifact(&install, |_| {});
        assert!(!report.ok);
        let err = report.error.unwrap_or_default();
        assert!(err.contains("pacote inválido"), "{err}");
        assert!(err.contains("ateliet") || err.contains("techne"), "{err}");
        // o app antigo ficou intacto
        assert_eq!(
            std::fs::read_to_string(target.join("Contents").join("antigo")).unwrap(),
            "velho"
        );
        assert!(!target.join("Contents/MacOS/anima").exists());
    }

    #[test]
    fn chave_efetiva_prefere_override_nao_vazio_e_senao_usa_a_fixada() {
        assert_eq!(resolve_update_key(None), crate::signed::PINNED_UPDATE_KEY);
        assert_eq!(
            resolve_update_key(Some("   ")),
            crate::signed::PINNED_UPDATE_KEY
        );
        let custom = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINOO5jsnsRg8FT0s38nierw4wD6oIKbVP25dHNMyO44N teste";
        assert_eq!(resolve_update_key(Some(custom)), custom);

        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.json");
        assert_eq!(update_key_from_config_file(&path), None);
        std::fs::write(&path, r#"{"version":2,"update_key":null}"#).unwrap();
        assert_eq!(update_key_from_config_file(&path), None);
        std::fs::write(&path, r#"{"version":2,"update_key":"  "}"#).unwrap();
        assert_eq!(update_key_from_config_file(&path), None);
        std::fs::write(&path, "não é json").unwrap();
        assert_eq!(update_key_from_config_file(&path), None);
        std::fs::write(&path, format!(r#"{{"version":2,"update_key":"{custom}"}}"#)).unwrap();
        assert_eq!(update_key_from_config_file(&path).as_deref(), Some(custom));
    }

    #[test]
    fn comparacao_de_versoes_semver() {
        assert!(version_newer("0.2.0", "0.1.0"));
        assert!(version_newer("0.10.0", "0.9.9"));
        assert!(version_newer("1.0.0", "0.99.99"));
        assert!(version_newer("0.2.0", "0.2.0-rc1"));
        assert!(version_newer("0.2.0-rc2", "0.2.0-rc1"));
        assert!(version_newer("0.2.0-rc.10", "0.2.0-rc.2"));
        assert!(!version_newer("0.2.0", "0.2.0"));
        assert!(!version_newer("0.2.0-rc1", "0.2.0"));
        assert!(!version_newer("0.1.0", "0.2.0"));
    }

    #[test]
    fn check_signed_update_compara_versao_e_descreve_metodo() {
        let tmp = tempfile::tempdir().unwrap();
        let update_dir = tmp.path().join("update");
        std::fs::create_dir_all(&update_dir).unwrap();
        let body = b"zip";
        std::fs::write(update_dir.join("anima-0.2.0.zip"), body).unwrap();
        manifesto_com_artefato(&update_dir, "anima-0.2.0.zip", body, None);

        let check = check_signed_update(
            &update_dir,
            crate::signed::PINNED_UPDATE_KEY,
            &verificador_de_teste(),
            "0.1.0",
        )
        .unwrap();
        assert!(check.available);
        assert_eq!(check.current, "0.1.0");
        assert_eq!(check.latest, "0.2.0");
        assert_eq!(check.artifact.as_deref(), Some("anima-0.2.0.zip"));
        assert_eq!(check.source, "pacote assinado");

        // já na versão do manifesto: não anuncia atualização
        let same = check_signed_update(
            &update_dir,
            crate::signed::PINNED_UPDATE_KEY,
            &verificador_de_teste(),
            "0.2.0",
        )
        .unwrap();
        assert!(!same.available);

        // manifesto sem artefato: fonte
        let src_dir = tmp.path().join("src");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::write(
            src_dir.join(crate::signed::MANIFEST_FILE),
            r#"{"schema":1,"version":"0.3.0","artifact":null,"notes":"notas"}"#,
        )
        .unwrap();
        std::fs::write(src_dir.join(crate::signed::SIGNATURE_FILE), "boa").unwrap();
        let src = check_signed_update(
            &src_dir,
            crate::signed::PINNED_UPDATE_KEY,
            &verificador_de_teste(),
            "0.2.0",
        )
        .unwrap();
        assert!(src.available);
        assert_eq!(src.artifact, None);
        assert_eq!(src.source, "código-fonte");
        assert_eq!(src.notes.as_deref(), Some("notas"));

        // assinatura inválida: recusa
        std::fs::write(src_dir.join(crate::signed::SIGNATURE_FILE), "má").unwrap();
        let err = check_signed_update(
            &src_dir,
            crate::signed::PINNED_UPDATE_KEY,
            &verificador_de_teste(),
            "0.2.0",
        )
        .unwrap_err();
        assert!(err.starts_with("atualização recusada:"), "{err}");
    }
}
