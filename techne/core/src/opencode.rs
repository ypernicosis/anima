//! The 3D modeler asks OpenCode, the coding agent on this machine, to write
//! Forma code. No API key: it drives the same OpenCode CLI/service the user
//! already runs. The CLI prints JSONL events; the text events form the answer.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    /// Explicit CLI path. Empty = detect.
    #[serde(default)]
    pub bin: String,
    /// Optional provider/model for the OpenCode session.
    #[serde(default)]
    pub model: String,
    /// Optional agent name.
    #[serde(default)]
    pub agent: String,
}

impl Default for Config {
    fn default() -> Self {
        Config { bin: String::new(), model: String::new(), agent: String::new() }
    }
}

impl Config {
    pub fn path(root: &Path) -> PathBuf {
        crate::vault::config_dir(root).join("techne").join("opencode.json")
    }

    pub fn load(root: &Path) -> Config {
        std::fs::read_to_string(Self::path(root)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self, root: &Path) -> Result<(), String> {
        let p = Self::path(root);
        if let Some(d) = p.parent() { std::fs::create_dir_all(d).map_err(|e| e.to_string())?; }
        std::fs::write(p, serde_json::to_string_pretty(self).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }

    pub fn binary(&self) -> Option<PathBuf> {
        if !self.bin.trim().is_empty() {
            let p = PathBuf::from(self.bin.trim());
            if p.is_file() { return Some(p); }
        }
        detect()
    }
}

pub fn detect() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("OPENCODE_BIN").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    let mut c = Vec::new();
    c.push(PathBuf::from("/Applications/OpenCode.app/Contents/Resources/opencode-cli"));
    c.push(PathBuf::from("/Applications/OpenCode.app/Contents/MacOS/OpenCode"));
    if let Some(h) = dirs::home_dir() {
        c.push(h.join("Applications/OpenCode.app/Contents/Resources/opencode-cli"));
        let base = h.join("Library/Application Support/ai.opencode.desktop/cli");
        if let Ok(entries) = std::fs::read_dir(&base) {
            let mut bins: Vec<PathBuf> = entries.flatten().map(|e| e.path().join("opencode-cli")).filter(|p| p.is_file()).collect();
            bins.sort();
            if let Some(p) = bins.pop() { c.push(p); }
        }
        if let Some(p) = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).map(|d| d.join("opencode")).collect::<Vec<_>>()).unwrap_or_default().into_iter().find(|p| p.is_file()) {
            c.push(p);
        }
    }
    c.into_iter().find(|p| p.is_file())
}

pub const SYSTEM: &str = "You are the 3D modeler of techne. Write ONE complete Forma script that models the requested object. Use units(\"mm\"), watertight primitives and booleans, name the final part, and keep it under 60 lines. Do not use tools and do not edit files. Answer only with a ```forma code block.";

/// The text of an OpenCode `--format json` run (JSONL events).
pub fn parse_jsonl(stdout: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut error = None;
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() { continue; }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        if v.get("type").and_then(|t| t.as_str()) == Some("text") {
            if let Some(t) = v.pointer("/part/text").and_then(|t| t.as_str()) {
                out.push_str(t);
            }
        }
        if v.get("type").and_then(|t| t.as_str()) == Some("error") {
            error = Some(v.pointer("/part/message").and_then(|m| m.as_str()).or_else(|| v.get("message").and_then(|m| m.as_str())).unwrap_or("erro do OpenCode").to_string());
        }
    }
    if let Some(e) = error { return Err(e); }
    if out.trim().is_empty() { return Err("O OpenCode não devolveu texto.".into()); }
    Ok(sanitize_forma(&extract_code(&out)))
}

/// Forma's parser does not accept non-ASCII comments. The coding agent
/// sometimes adds `// ±45°`; remove comment lines before rendering.
pub fn sanitize_forma(code: &str) -> String {
    let mut out = Vec::new();
    for line in code.lines() {
        let t = line.trim_start();
        if t.starts_with("//") { continue; }
        // remove a trailing // comment only when it is outside quotes
        let mut q = false;
        let mut cut = line.len();
        let bytes: Vec<char> = line.chars().collect();
        for (i, c) in bytes.iter().enumerate() {
            if *c == '"' { q = !q; }
            if !q && *c == '/' && bytes.get(i + 1) == Some(&'/') {
                cut = line.char_indices().nth(i).map(|(b, _)| b).unwrap_or(line.len());
                break;
            }
        }
        out.push(line[..cut].trim_end().to_string());
    }
    out.join("\n").trim().to_string()
}

/// Extracts the first fenced block (or the whole answer).
pub fn extract_code(answer: &str) -> String {
    let mut inside = false;
    let mut out = Vec::new();
    for line in answer.lines() {
        if line.trim().starts_with("```") {
            if inside { break; }
            inside = true;
            continue;
        }
        if inside { out.push(line); }
    }
    if out.is_empty() { answer.trim().to_string() } else { out.join("\n").trim().to_string() }
}

/// Asks OpenCode for a Forma model. Blocking; call from a worker thread.
pub fn generate(config: &Config, prompt: &str) -> Result<String, String> {
    let bin = config.binary().ok_or("OpenCode não encontrado. Defina o caminho do opencode-cli na aba modelagem 3D.")?;
    let message = format!("{SYSTEM}\n\nPedido do usuário: {prompt}\n\nResponda somente com o bloco ```forma.");
    let dir = std::env::temp_dir().join("techne-opencode");
    let _ = std::fs::create_dir_all(&dir);
    let mut cmd = std::process::Command::new(bin);
    cmd.args(["run", "--format", "json", "--title", "techne forma"]).arg(&message).current_dir(&dir);
    cmd.env("NO_COLOR", "1");
    if !config.model.trim().is_empty() { cmd.args(["--model", config.model.trim()]); }
    if !config.agent.trim().is_empty() { cmd.args(["--agent", config.agent.trim()]); }
    let out = cmd.output().map_err(|e| format!("Não consegui rodar o OpenCode: {e}"))?;
    if !out.status.success() && out.stdout.is_empty() {
        return Err(String::from_utf8_lossy(&out.stderr).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("o OpenCode falhou").trim().to_string());
    }
    parse_jsonl(&String::from_utf8_lossy(&out.stdout)).map_err(|e| {
        let err = String::from_utf8_lossy(&out.stderr);
        if err.trim().is_empty() { e } else { format!("{e}: {}", err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim()) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_os_eventos_jsonl_do_opencode() {
        let text = r#"{"type":"step_start"}
{"type":"text","part":{"type":"text","text":"```forma\nunits(\"mm\")\nbox(1,1,1)\n```"}}
{"type":"step_finish"}"#;
        let code = parse_jsonl(text).unwrap();
        assert!(code.contains("box(1,1,1)"), "{code}");
    }

    #[test]
    fn extrai_bloco_sem_cerca() {
        assert_eq!(extract_code("box(1,1,1)"), "box(1,1,1)");
        assert_eq!(sanitize_forma("// Ø 45°\nbox(1,1,1) // fim"), "box(1,1,1)");
    }
}
