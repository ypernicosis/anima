//! Atualizações assinadas.
//!
//! Um manifesto JSON versionado (`manifest.json`) descreve a versão e, opcionalmente,
//! o artefato com o sha256. A assinatura destacada (`manifest.json.sig`) é uma
//! assinatura Ed25519 do OpenSSH (`ssh-keygen -Y sign -n anima-update`) sobre os
//! bytes exatos do manifesto. A verificação usa uma chave pública fixada (pinned)
//! — `PINNED_UPDATE_KEY` ou o override local `Config::update_key` — e precisa
//! passar antes de qualquer passo da atualização.
//!
//! A lógica de parse/validação é pura e testável com um `Verifier` injetado. O
//! `SshKeygenVerifier` é o verificador real: chama o `ssh-keygen` do sistema,
//! funciona offline e não adiciona dependência nenhuma.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

/// Nome do manifesto dentro da pasta de atualização.
pub const MANIFEST_FILE: &str = "manifest.json";
/// Nome do arquivo de assinatura destacada.
pub const SIGNATURE_FILE: &str = "manifest.json.sig";
/// Namespace exigido nas assinaturas `ssh-keygen -Y sign`.
pub const UPDATE_NAMESPACE: &str = "anima-update";
/// Principal usado no `allowed_signers` temporário.
pub const UPDATE_PRINCIPAL: &str = "anima";
/// Versão do schema do manifesto que este código entende.
pub const MANIFEST_SCHEMA: u32 = 1;

/// A chave pública fixada da suíte. Substitua por `scripts/sign-update.sh keygen`.
/// A chave privada correspondente NÃO vive no repositório.
pub const PINNED_UPDATE_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIB8x4yOiezFtYNiirefoGzTv03ATR5REtg2bX2CnLZzd anima-release";

/// Onde a anima procura o manifesto assinado da atualização.
pub fn manifest_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("ANIMA_UPDATE_DIR") {
        return PathBuf::from(dir);
    }
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("anima")
        .join("update")
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artifact {
    /// Nome de arquivo simples dentro da pasta de atualização (sem barras).
    pub name: String,
    /// sha256 em hex (64 caracteres).
    pub sha256: String,
    /// URL `https://` opcional para baixar o artefato quando ele ainda não
    /// está na pasta de atualização. O download só é aceito se o sha256 deste
    /// manifesto assinado conferir.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateManifest {
    pub schema: u32,
    pub version: String,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub artifact: Option<Artifact>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub issued_at: Option<String>,
}

/// Chave pública Ed25519 no formato de uma linha `authorized_keys`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrustedKey {
    pub key_type: String,
    pub key_base64: String,
    pub comment: Option<String>,
}

impl TrustedKey {
    /// Aceita só `ssh-ed25519` (nenhum RSA/ECDSA/DSS). Ignora linhas vazias e
    /// comentários iniciados por `#`.
    pub fn parse(text: &str) -> Result<TrustedKey, UpdateError> {
        let line = text
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with('#'))
            .ok_or_else(|| UpdateError::InvalidKey("chave vazia".into()))?;
        let mut parts = line.split_whitespace();
        let key_type = parts
            .next()
            .ok_or_else(|| UpdateError::InvalidKey("sem tipo de chave".into()))?;
        if key_type != "ssh-ed25519" {
            return Err(UpdateError::InvalidKey(format!(
                "tipo não permitido: {key_type} (use ssh-ed25519)"
            )));
        }
        let key_base64 = parts
            .next()
            .ok_or_else(|| UpdateError::InvalidKey("sem chave".into()))?;
        if key_base64.len() != 68
            || !key_base64.starts_with("AAAAC3NzaC1lZDI1NTE5")
            || !key_base64
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/')
        {
            return Err(UpdateError::InvalidKey("chave ed25519 malformada".into()));
        }
        let comment = parts.collect::<Vec<_>>().join(" ");
        Ok(TrustedKey {
            key_type: key_type.to_string(),
            key_base64: key_base64.to_string(),
            comment: if comment.is_empty() {
                None
            } else {
                Some(comment)
            },
        })
    }

    /// Linha canônica `tipo base64` (sem comentário).
    pub fn line(&self) -> String {
        format!("{} {}", self.key_type, self.key_base64)
    }

    /// Linha do arquivo `allowed_signers` do OpenSSH.
    pub fn allowed_signers(&self, principal: &str) -> String {
        format!("{principal} {}\n", self.line())
    }

    /// Identificador curto e estável da chave (16 hex do sha256 da linha).
    pub fn id(&self) -> String {
        sha256_hex(self.line().as_bytes())[..16].to_string()
    }
}

/// Resultado de uma assinatura conferida.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedManifest {
    pub manifest: UpdateManifest,
    pub key_id: String,
}

/// Resultado da verificação completa de uma pasta de atualização.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedUpdate {
    pub manifest: UpdateManifest,
    pub key_id: String,
    /// `true` quando o manifesto lista um artefato e o sha256 dele confere.
    pub artifact_verified: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateError {
    MissingManifest(PathBuf),
    MissingSignature(PathBuf),
    Io { path: PathBuf, detail: String },
    Malformed(String),
    UnsupportedSchema(u32),
    InvalidVersion(String),
    InvalidKey(String),
    InvalidSignature(String),
    ArtifactMissing(PathBuf),
    ArtifactMismatch { expected: String, actual: String },
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UpdateError::MissingManifest(path) => {
                write!(f, "manifesto assinado ausente em {}", path.display())
            }
            UpdateError::MissingSignature(path) => write!(
                f,
                "assinatura ausente em {} (manifesto sem assinatura não é aceito)",
                path.display()
            ),
            UpdateError::Io { path, detail } => {
                write!(f, "não consegui ler {}: {detail}", path.display())
            }
            UpdateError::Malformed(msg) => write!(f, "manifesto inválido: {msg}"),
            UpdateError::UnsupportedSchema(v) => write!(
                f,
                "schema de atualização não suportado: {v} (esperado {MANIFEST_SCHEMA})"
            ),
            UpdateError::InvalidVersion(v) => {
                write!(f, "versão inválida no manifesto: {v:?}")
            }
            UpdateError::InvalidKey(msg) => {
                write!(f, "chave pública de atualização inválida: {msg}")
            }
            UpdateError::InvalidSignature(msg) => {
                write!(f, "assinatura de atualização inválida: {msg}")
            }
            UpdateError::ArtifactMissing(path) => {
                write!(f, "artefato não encontrado: {}", path.display())
            }
            UpdateError::ArtifactMismatch { expected, actual } => write!(
                f,
                "artefato não confere: sha256 esperado {expected}, obtido {actual}"
            ),
        }
    }
}

impl std::error::Error for UpdateError {}

/// Valida a versão: `maior.menor.patch` com sufixo opcional `-pre`.
fn versao_valida(version: &str) -> bool {
    let (core, pre) = match version.split_once('-') {
        Some((a, b)) => (a, Some(b)),
        None => (version, None),
    };
    if let Some(pre) = pre {
        if pre.is_empty()
            || !pre
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        {
            return false;
        }
    }
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// Nome de artefato seguro: um único componente, sem `.`/`..`, sem barra.
fn nome_artefato_valido(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.starts_with('.')
        && !name.contains('/')
        && !name.contains('\\')
        && !name.chars().any(|c| c.is_control())
}

/// URL de artefato: só `https://` (sem espaços/controle). O conteúdo baixado
/// continua sendo conferido contra o sha256 assinado antes de qualquer uso.
fn url_artefato_valida(url: &str) -> bool {
    url.starts_with("https://")
        && url.len() > "https://".len()
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Faz o parse e valida o manifesto (sem tocar em assinatura).
pub fn parse_manifest(text: &str) -> Result<UpdateManifest, UpdateError> {
    let mut manifest: UpdateManifest =
        serde_json::from_str(text).map_err(|e| UpdateError::Malformed(e.to_string()))?;
    if manifest.schema != MANIFEST_SCHEMA {
        return Err(UpdateError::UnsupportedSchema(manifest.schema));
    }
    if !versao_valida(&manifest.version) {
        return Err(UpdateError::InvalidVersion(manifest.version));
    }
    if let Some(artifact) = &mut manifest.artifact {
        if !nome_artefato_valido(&artifact.name) {
            return Err(UpdateError::Malformed(format!(
                "nome de artefato inválido: {:?}",
                artifact.name
            )));
        }
        let digest = artifact.sha256.trim().to_ascii_lowercase();
        if digest.len() != 64 || !digest.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(UpdateError::Malformed(format!(
                "sha256 do artefato inválido: {:?}",
                artifact.sha256
            )));
        }
        artifact.sha256 = digest;
        if let Some(url) = &artifact.url {
            if !url_artefato_valida(url) {
                return Err(UpdateError::Malformed(format!(
                    "url do artefato inválida: {url:?} (use https://)"
                )));
            }
        }
    }
    Ok(manifest)
}

/// Quem confere a assinatura. Os testes injetam um verificador falso; a
/// produção usa `SshKeygenVerifier`.
pub trait Verifier {
    fn verify(
        &self,
        key: &TrustedKey,
        namespace: &str,
        message: &[u8],
        signature: &str,
    ) -> Result<(), String>;
}

impl<F> Verifier for F
where
    F: Fn(&TrustedKey, &str, &[u8], &str) -> Result<(), String>,
{
    fn verify(
        &self,
        key: &TrustedKey,
        namespace: &str,
        message: &[u8],
        signature: &str,
    ) -> Result<(), String> {
        self(key, namespace, message, signature)
    }
}

/// Verifica a assinatura destacada sobre os bytes exatos do manifesto.
/// Função pura em relação ao disco: só parseia e delega ao verificador.
pub fn verify_manifest_text(
    manifest_text: &str,
    signature_text: &str,
    key_text: &str,
    verifier: &dyn Verifier,
) -> Result<VerifiedManifest, UpdateError> {
    let key = TrustedKey::parse(key_text)?;
    let manifest = parse_manifest(manifest_text)?;
    if signature_text.trim().is_empty() {
        return Err(UpdateError::InvalidSignature(
            "arquivo de assinatura vazio".into(),
        ));
    }
    verifier
        .verify(
            &key,
            UPDATE_NAMESPACE,
            manifest_text.as_bytes(),
            signature_text,
        )
        .map_err(UpdateError::InvalidSignature)?;
    Ok(VerifiedManifest {
        manifest,
        key_id: key.id(),
    })
}

/// Verifica um diretório de atualização: manifesto + assinatura + artefato
/// (quando o manifesto lista um e o arquivo já está na pasta; com `url`, o
/// download é conferido contra o sha256 assinado antes de aplicar).
pub fn verify_update_dir(
    dir: &Path,
    key_text: &str,
    verifier: &dyn Verifier,
) -> Result<VerifiedUpdate, UpdateError> {
    let manifest_path = dir.join(MANIFEST_FILE);
    if !manifest_path.is_file() {
        return Err(UpdateError::MissingManifest(manifest_path));
    }
    let manifest_text = std::fs::read_to_string(&manifest_path).map_err(|e| UpdateError::Io {
        path: manifest_path.clone(),
        detail: e.to_string(),
    })?;

    let sig_path = dir.join(SIGNATURE_FILE);
    if !sig_path.is_file() {
        return Err(UpdateError::MissingSignature(sig_path));
    }
    let signature_text = std::fs::read_to_string(&sig_path).map_err(|e| UpdateError::Io {
        path: sig_path.clone(),
        detail: e.to_string(),
    })?;

    let verified = verify_manifest_text(&manifest_text, &signature_text, key_text, verifier)?;

    let mut artifact_verified = false;
    if let Some(artifact) = &verified.manifest.artifact {
        let artifact_path = dir.join(&artifact.name);
        if artifact_path.is_file() {
            let actual = sha256_file(&artifact_path)?;
            if !actual.eq_ignore_ascii_case(&artifact.sha256) {
                return Err(UpdateError::ArtifactMismatch {
                    expected: artifact.sha256.clone(),
                    actual,
                });
            }
            artifact_verified = true;
        } else if artifact.url.is_none() {
            return Err(UpdateError::ArtifactMissing(artifact_path));
        }
        // Com url no manifesto assinado, o download acontece depois; o sha256
        // assinado é conferido no arquivo baixado antes de extrair/instalar.
    }

    Ok(VerifiedUpdate {
        manifest: verified.manifest,
        key_id: verified.key_id,
        artifact_verified,
    })
}

/// Verificador real: chama `ssh-keygen -Y verify` do sistema.
pub struct SshKeygenVerifier;

static VERIFY_SEQ: AtomicU64 = AtomicU64::new(0);

impl Verifier for SshKeygenVerifier {
    fn verify(
        &self,
        key: &TrustedKey,
        namespace: &str,
        message: &[u8],
        signature: &str,
    ) -> Result<(), String> {
        let seq = VERIFY_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("anima-update-verify-{}-{seq}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("não consegui criar pasta temporária: {e}"))?;

        let result = (|| -> Result<(), String> {
            let allowed = dir.join("allowed_signers");
            std::fs::write(&allowed, key.allowed_signers(UPDATE_PRINCIPAL))
                .map_err(|e| format!("não consegui escrever allowed_signers: {e}"))?;
            let sig_path = dir.join("manifest.sig");
            std::fs::write(&sig_path, signature)
                .map_err(|e| format!("não consegui escrever a assinatura temporária: {e}"))?;

            let mut child = Command::new("ssh-keygen")
                .args([
                    "-Y",
                    "verify",
                    "-f",
                    &allowed.to_string_lossy(),
                    "-I",
                    UPDATE_PRINCIPAL,
                    "-n",
                    namespace,
                    "-s",
                    &sig_path.to_string_lossy(),
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| format!("não consegui rodar ssh-keygen: {e}"))?;
            if let Some(mut stdin) = child.stdin.take() {
                stdin
                    .write_all(message)
                    .map_err(|e| format!("não consegui entregar o manifesto ao ssh-keygen: {e}"))?;
            }
            let out = child
                .wait_with_output()
                .map_err(|e| format!("ssh-keygen falhou: {e}"))?;
            if out.status.success() {
                Ok(())
            } else {
                let stderr = String::from_utf8_lossy(&out.stderr);
                let detail = stderr
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or("assinatura recusada");
                Err(format!("ssh-keygen recusou a assinatura: {detail}"))
            }
        })();

        let _ = std::fs::remove_dir_all(&dir);
        result
    }
}

// ── sha256 (puro, sem dependência) ──────────────────────────────────────────

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// sha256 em bytes.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// sha256 em hex minúsculo.
pub fn sha256_hex(data: &[u8]) -> String {
    sha256(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// sha256 de um arquivo em hex minúsculo.
pub fn sha256_file(path: &Path) -> Result<String, UpdateError> {
    let bytes = std::fs::read(path).map_err(|e| UpdateError::Io {
        path: path.to_path_buf(),
        detail: e.to_string(),
    })?;
    Ok(sha256_hex(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RFC_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINOO5jsnsRg8FT0s38nierw4wD6oIKbVP25dHNMyO44N anima-release";

    fn chave_falsa() -> TrustedKey {
        TrustedKey::parse(RFC_KEY).unwrap()
    }

    #[test]
    fn sha256_bate_com_vetores_conhecidos() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn chave_fixada_e_parseavel() {
        let key = TrustedKey::parse(PINNED_UPDATE_KEY).unwrap();
        assert_eq!(key.key_type, "ssh-ed25519");
        assert_eq!(key.comment.as_deref(), Some("anima-release"));
        assert_eq!(key.id().len(), 16);
        assert!(key
            .allowed_signers("anima")
            .starts_with("anima ssh-ed25519 AAAAC3"));
    }

    #[test]
    fn chave_recusa_rsa_e_lixo() {
        assert!(TrustedKey::parse("").is_err());
        assert!(TrustedKey::parse("# comentário").is_err());
        assert!(TrustedKey::parse("ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQ== x").is_err());
        assert!(TrustedKey::parse("ssh-ed25519 curtA demais").is_err());
        assert!(TrustedKey::parse("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA").is_err());
    }

    #[test]
    fn manifesto_valido_passa() {
        let text = r#"{
            "schema": 1,
            "version": "0.2.0",
            "channel": "stable",
            "artifact": {"name": "anima-0.2.0.zip", "sha256": "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"},
            "notes": "correções"
        }"#;
        let m = parse_manifest(text).unwrap();
        assert_eq!(m.version, "0.2.0");
        let a = m.artifact.unwrap();
        assert_eq!(a.name, "anima-0.2.0.zip");
        assert_eq!(a.sha256, a.sha256.to_ascii_lowercase());
        assert_eq!(a.sha256.len(), 64);
        assert_eq!(m.notes.as_deref(), Some("correções"));
    }

    #[test]
    fn manifesto_sem_artefato_e_valido() {
        let m = parse_manifest(r#"{"schema":1,"version":"1.0.0-rc1","artifact":null}"#).unwrap();
        assert!(m.artifact.is_none());
        assert_eq!(m.version, "1.0.0-rc1");
    }

    #[test]
    fn manifesto_recusa_schema_versao_e_artefato_invalidos() {
        assert!(matches!(
            parse_manifest(r#"{"schema":2,"version":"0.2.0"}"#),
            Err(UpdateError::UnsupportedSchema(2))
        ));
        for bad in ["", "1.2", "v1.2.3", "1.2.x", "1..3", "1.2.3-"] {
            let text = format!(r#"{{"schema":1,"version":"{bad}"}}"#);
            assert!(parse_manifest(&text).is_err(), "aceitou versão {bad:?}");
        }
        for bad in ["../x.zip", "a/b.zip", "..", ".oculto", ""] {
            let text = format!(
                r#"{{"schema":1,"version":"0.2.0","artifact":{{"name":"{bad}","sha256":"{}"}}}}"#,
                "0".repeat(64)
            );
            assert!(parse_manifest(&text).is_err(), "aceitou artefato {bad:?}");
        }
        let text = r#"{"schema":1,"version":"0.2.0","artifact":{"name":"a.zip","sha256":"abc"}}"#;
        assert!(parse_manifest(text).is_err());
        assert!(parse_manifest("não é json").is_err());

        // url opcional: só https:// sem espaços/controle
        let digest = "a".repeat(64);
        let ok = format!(
            r#"{{"schema":1,"version":"0.2.0","artifact":{{"name":"a.zip","sha256":"{digest}","url":"https://exemplo.test/a.zip"}}}}"#
        );
        assert_eq!(
            parse_manifest(&ok)
                .unwrap()
                .artifact
                .unwrap()
                .url
                .as_deref(),
            Some("https://exemplo.test/a.zip")
        );
        for bad_url in [
            "http://exemplo.test/a.zip",
            "https://",
            "https://exemplo.test/a b.zip",
            "file:///tmp/a.zip",
        ] {
            let text = format!(
                r#"{{"schema":1,"version":"0.2.0","artifact":{{"name":"a.zip","sha256":"{digest}","url":"{bad_url}"}}}}"#
            );
            assert!(parse_manifest(&text).is_err(), "aceitou url {bad_url:?}");
        }
    }

    #[test]
    fn assinatura_valida_com_verificador_injetado() {
        let manifest_text = r#"{"schema":1,"version":"0.2.0"}"#;
        let verifier = |key: &TrustedKey, ns: &str, msg: &[u8], sig: &str| {
            if key != &chave_falsa() || ns != UPDATE_NAMESPACE {
                return Err("chave ou namespace errado".into());
            }
            if msg != manifest_text.as_bytes() {
                return Err("assinatura não cobre estes bytes".into());
            }
            if sig.trim() == "assinatura-boa" {
                Ok(())
            } else {
                Err("assinatura não confere".into())
            }
        };
        let ok =
            verify_manifest_text(manifest_text, "assinatura-boa\n", RFC_KEY, &verifier).unwrap();
        assert_eq!(ok.manifest.version, "0.2.0");
        assert_eq!(ok.key_id, chave_falsa().id());

        let bad = verify_manifest_text(manifest_text, "assinatura-ma", RFC_KEY, &verifier);
        assert!(matches!(bad, Err(UpdateError::InvalidSignature(_))));

        // manifesto alterado depois de assinar invalida (o verificador vê outros bytes)
        let changed = r#"{"schema":1,"version":"9.9.9"}"#;
        let tampered = verify_manifest_text(changed, "assinatura-boa", RFC_KEY, &verifier);
        assert!(tampered.is_err());

        // assinatura vazia nem chega ao verificador
        assert!(verify_manifest_text(manifest_text, "  \n", RFC_KEY, &verifier).is_err());

        // chave errada/formato inválido é recusada antes do verificador
        assert!(matches!(
            verify_manifest_text(manifest_text, "assinatura-boa", "ssh-rsa x", &verifier),
            Err(UpdateError::InvalidKey(_))
        ));
    }

    #[test]
    fn pasta_de_atualizacao_verifica_assinatura_e_artefato() {
        let dir = tempfile::tempdir().unwrap();
        let artifact = b"conteudo do pacote";
        let digest = sha256_hex(artifact);
        std::fs::write(dir.path().join("anima-0.2.0.zip"), artifact).unwrap();
        let manifest_text = format!(
            r#"{{"schema":1,"version":"0.2.0","artifact":{{"name":"anima-0.2.0.zip","sha256":"{digest}"}}}}"#
        );
        std::fs::write(dir.path().join(MANIFEST_FILE), &manifest_text).unwrap();
        let verifier = |_k: &TrustedKey, _n: &str, msg: &[u8], sig: &str| {
            if sig.trim() == "ok" && msg == manifest_text.as_bytes() {
                Ok(())
            } else {
                Err("não confere".into())
            }
        };

        // sem assinatura: recusa
        let missing = verify_update_dir(dir.path(), RFC_KEY, &verifier).unwrap_err();
        assert!(matches!(missing, UpdateError::MissingSignature(_)));
        assert!(missing.to_string().contains("assinatura ausente"));

        std::fs::write(dir.path().join(SIGNATURE_FILE), "ok\n").unwrap();
        let ok = verify_update_dir(dir.path(), RFC_KEY, &verifier).unwrap();
        assert!(ok.artifact_verified);
        assert_eq!(ok.manifest.version, "0.2.0");

        // artefato adulterado: recusa
        std::fs::write(dir.path().join("anima-0.2.0.zip"), b"outro conteudo").unwrap();
        let mismatch = verify_update_dir(dir.path(), RFC_KEY, &verifier).unwrap_err();
        assert!(matches!(mismatch, UpdateError::ArtifactMismatch { .. }));

        // artefato sumiu: recusa
        std::fs::remove_file(dir.path().join("anima-0.2.0.zip")).unwrap();
        let gone = verify_update_dir(dir.path(), RFC_KEY, &verifier).unwrap_err();
        assert!(matches!(gone, UpdateError::ArtifactMissing(_)));

        // manifesto ausente: recusa
        let empty = tempfile::tempdir().unwrap();
        let none = verify_update_dir(empty.path(), RFC_KEY, &verifier).unwrap_err();
        assert!(matches!(none, UpdateError::MissingManifest(_)));
    }

    #[test]
    fn artefato_com_url_pode_ser_baixado_depois() {
        let dir = tempfile::tempdir().unwrap();
        let digest = sha256_hex(b"pacote remoto");
        let manifest_text = format!(
            r#"{{"schema":1,"version":"0.2.0","artifact":{{"name":"anima-0.2.0.zip","sha256":"{digest}","url":"https://exemplo.test/anima-0.2.0.zip"}}}}"#
        );
        std::fs::write(dir.path().join(MANIFEST_FILE), &manifest_text).unwrap();
        std::fs::write(dir.path().join(SIGNATURE_FILE), "ok\n").unwrap();
        let verifier = |_k: &TrustedKey, _n: &str, msg: &[u8], sig: &str| {
            if sig.trim() == "ok" && msg == manifest_text.as_bytes() {
                Ok(())
            } else {
                Err("não confere".into())
            }
        };

        // ainda sem o arquivo local: assinatura válida, hash conferido no download
        let pendente = verify_update_dir(dir.path(), RFC_KEY, &verifier).unwrap();
        assert!(!pendente.artifact_verified);
        assert_eq!(
            pendente.manifest.artifact.as_ref().unwrap().url.as_deref(),
            Some("https://exemplo.test/anima-0.2.0.zip")
        );

        // se o arquivo existir, o hash local precisa bater
        std::fs::write(dir.path().join("anima-0.2.0.zip"), b"pacote remoto").unwrap();
        let ok = verify_update_dir(dir.path(), RFC_KEY, &verifier).unwrap();
        assert!(ok.artifact_verified);
    }

    #[test]
    fn ssh_keygen_verifica_assinatura_real_se_disponivel() {
        let keygen_ok = Command::new("ssh-keygen")
            .arg("-V")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if !keygen_ok {
            eprintln!("ssh-keygen indisponível; pulando teste de assinatura real");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let key_path = dir.path().join("release");
        let status = Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-C", "teste", "-f"])
            .arg(&key_path)
            .status()
            .unwrap();
        assert!(status.success());
        let public = std::fs::read_to_string(key_path.with_extension("pub")).unwrap();

        let manifest_text = r#"{"schema":1,"version":"0.3.0","artifact":null}"#;
        let manifest_path = dir.path().join(MANIFEST_FILE);
        std::fs::write(&manifest_path, manifest_text).unwrap();
        let sign = Command::new("ssh-keygen")
            .args(["-Y", "sign", "-q", "-f"])
            .arg(&key_path)
            .args(["-n", UPDATE_NAMESPACE])
            .arg(&manifest_path)
            .status()
            .unwrap();
        assert!(sign.success());
        let sig_path = dir.path().join(SIGNATURE_FILE);
        assert!(
            sig_path.is_file(),
            "ssh-keygen deveria gerar {SIGNATURE_FILE}"
        );

        let verified = verify_update_dir(dir.path(), &public, &SshKeygenVerifier).unwrap();
        assert_eq!(verified.manifest.version, "0.3.0");
        assert!(!verified.artifact_verified);

        // outra chave (a fixada) não valida a assinatura deste manifesto
        let wrong =
            verify_update_dir(dir.path(), PINNED_UPDATE_KEY, &SshKeygenVerifier).unwrap_err();
        assert!(matches!(wrong, UpdateError::InvalidSignature(_)));

        // assinatura alterada não valida
        let sig = std::fs::read_to_string(&sig_path).unwrap();
        let mut lines: Vec<String> = sig.lines().map(str::to_string).collect();
        let payload = lines
            .iter_mut()
            .find(|l| !l.starts_with("-----") && !l.trim().is_empty())
            .expect("linha base64 da assinatura");
        let primeiro = payload.remove(0);
        let trocado = if primeiro == 'U' { 'A' } else { 'U' };
        payload.insert(0, trocado);
        std::fs::write(&sig_path, lines.join("\n")).unwrap();
        let bad = verify_update_dir(dir.path(), &public, &SshKeygenVerifier).unwrap_err();
        assert!(matches!(bad, UpdateError::InvalidSignature(_)));
    }
}
