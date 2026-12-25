//! O histórico unificado de desfazer/refazer, como contrato entre o techne
//! (que escreve) e a anima (que consulta e limpa).
//!
//! As pilhas vivas pertencem aos estúdios do techne: cada um guarda seus
//! próprios retratos. O que atravessa o processo é o diário das entradas —
//! estúdio, origem, ação e alvo — em `.anima/techne/history.json` dentro
//! do cofre. A anima lê e limpa esse diário sem abrir janela.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Onde o diário mora, relativo à raiz do cofre.
pub const REL_PATH: &str = ".anima/techne/history.json";

/// Uma ação registrada no histórico unificado.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// O estúdio: `cinema`, `visual`, `audio` ou `dev`.
    pub studio: String,
    /// A pilha local que aplica/desfaz: `cinema`, `audio`, `jogo`, `placa`,
    /// `codigo`, `model` ou `board`.
    pub origin: String,
    /// O rótulo da ação, em minúsculas (ex.: `editar composição`).
    pub action: String,
    /// Alvo dentro do estúdio (o arquivo do buffer em `codigo`; vazio nos
    /// demais).
    #[serde(default)]
    pub key: String,
}

/// A fotografia do histórico unificado num instante.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Log {
    #[serde(default = "one")]
    pub version: u32,
    #[serde(default)]
    pub updated_ms: u64,
    /// Pilha de desfazer, mais antiga primeiro; a última é a próxima.
    #[serde(default)]
    pub undo: Vec<Entry>,
    /// Pilha de refazer, mais antiga primeiro; a última é a próxima.
    #[serde(default)]
    pub redo: Vec<Entry>,
}

fn one() -> u32 {
    1
}

impl Default for Log {
    fn default() -> Log {
        Log {
            version: 1,
            updated_ms: 0,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }
}

impl Log {
    pub fn is_empty(&self) -> bool {
        self.undo.is_empty() && self.redo.is_empty()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// A próxima entrada que `desfazer` tira.
    pub fn next_undo(&self) -> Option<&Entry> {
        self.undo.last()
    }

    /// A próxima entrada que `refazer` tira.
    pub fn next_redo(&self) -> Option<&Entry> {
        self.redo.last()
    }

    pub fn total(&self) -> usize {
        self.undo.len() + self.redo.len()
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// O caminho do diário para a raiz do cofre.
pub fn path(root: &Path) -> PathBuf {
    crate::config_dir(root).join("techne").join("history.json")
}

/// Lê o diário. Ausente ou corrompido vira um diário vazio: histórico não é
/// fonte da verdade de nada, só um espelho.
pub fn load(root: &Path) -> Log {
    load_from(&path(root))
}

pub fn load_from(file: &Path) -> Log {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Log::default();
    };
    let Ok(mut log) = serde_json::from_str::<Log>(&text) else {
        return Log::default();
    };
    log.version = 1;
    log
}

/// Grava o diário no cofre, carimbando `updated_ms` e a versão do contrato.
pub fn save(root: &Path, log: &Log) -> Result<(), String> {
    let file = path(root);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut out = log.clone();
    out.version = 1;
    out.updated_ms = now_ms();
    let text = serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?;
    std::fs::write(&file, text).map_err(|e| e.to_string())
}

/// Limpa o diário (remove o arquivo). Ausente já é limpo.
pub fn clear(root: &Path) -> Result<(), String> {
    match std::fs::remove_file(path(root)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// O texto que `anima --history` imprime: o próximo desfazer no topo.
pub fn describe(log: &Log) -> String {
    if log.is_empty() {
        return "histórico unificado vazio".to_string();
    }
    let mut out = format!(
        "histórico unificado · {} para desfazer · {} para refazer",
        log.undo.len(),
        log.redo.len()
    );
    for (i, e) in log.undo.iter().rev().enumerate() {
        let mark = if i == 0 { "próximo" } else { "       " };
        out.push_str(&format!("\n  desfazer {mark}  {} · {}", e.origin, e.action));
    }
    for (i, e) in log.redo.iter().rev().enumerate() {
        let mark = if i == 0 { "próximo" } else { "       " };
        out.push_str(&format!("\n  refazer  {mark}  {} · {}", e.origin, e.action));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(origin: &str, action: &str) -> Entry {
        Entry {
            studio: "cinema".into(),
            origin: origin.into(),
            action: action.into(),
            key: String::new(),
        }
    }

    #[test]
    fn o_diario_vai_e_volta_pelo_cofre() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(crate::config_dir(d.path())).unwrap();
        let log = Log {
            version: 1,
            updated_ms: 0,
            undo: vec![
                entry("cinema", "editar composição"),
                entry("audio", "editar sessão"),
            ],
            redo: vec![entry("model", "adicionar cubo")],
        };
        save(d.path(), &log).unwrap();
        assert!(path(d.path()).is_file());
        let back = load(d.path());
        assert_eq!(back.undo.len(), 2);
        assert_eq!(back.redo.len(), 1);
        assert_eq!(back.next_undo().unwrap().action, "editar sessão");
        assert_eq!(back.next_redo().unwrap().action, "adicionar cubo");
        assert!(back.updated_ms > 0, "save carimba o instante");
        assert!(back.can_undo() && back.can_redo());
        assert_eq!(back.total(), 3);
    }

    #[test]
    fn limpar_apaga_o_diario_e_ausente_ou_corrompido_e_vazio() {
        let d = tempfile::tempdir().unwrap();
        assert!(load(d.path()).is_empty(), "sem arquivo é vazio");
        let mut log = Log::default();
        log.undo.push(entry("cinema", "editar composição"));
        save(d.path(), &log).unwrap();
        clear(d.path()).unwrap();
        assert!(load(d.path()).is_empty());
        assert!(!path(d.path()).exists());
        clear(d.path()).unwrap(); // limpar de novo não é erro

        std::fs::create_dir_all(crate::config_dir(d.path()).join("techne")).unwrap();
        std::fs::write(path(d.path()), "{ não é json").unwrap();
        assert!(load(d.path()).is_empty(), "corrompido não derruba a anima");
    }

    #[test]
    fn describe_mostra_o_proximo_passo_de_cada_pilha() {
        let mut log = Log::default();
        assert!(describe(&log).contains("vazio"));
        log.undo.push(entry("cinema", "editar composição"));
        log.undo.push(entry("audio", "editar sessão"));
        log.redo.push(entry("model", "adicionar cubo"));
        let text = describe(&log);
        assert!(text.contains("2 para desfazer"), "{text}");
        assert!(text.contains("1 para refazer"), "{text}");
        let next = text.find("próximo").unwrap();
        assert!(text[next..].contains("audio · editar sessão"), "{text}");
        assert!(text.contains("model · adicionar cubo"), "{text}");
    }
}
