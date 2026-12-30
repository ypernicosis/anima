//! Caminhos seguros do techne IDE: nada de sair da raiz do projeto/cofre por
//! `..`, caminho absoluto, letra de disco do Windows ou link simbólico.

use std::path::{Path, PathBuf};

/// Normaliza um caminho relativo para o formato do cofre (`/`), recusando
/// qualquer coisa que possa apontar para fora da raiz.
pub fn clean_rel(raw: &str) -> Option<String> {
    let s = raw.trim().replace('\\', "/");
    if s.is_empty() || s.starts_with('/') || s.starts_with('~') || s.contains('\0') {
        return None;
    }
    // `C:/...`, `C:` e caminhos UNC já normalizados começam com `//`.
    if s.len() >= 2 && s.as_bytes()[1] == b':' {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in s.split('/') {
        match part {
            "" | "." => continue,
            ".." => return None,
            p => {
                // `:` cobre drive do Windows e Alternate Data Streams
                // (`nota.txt:stream`) em qualquer componente.
                if p.contains(':') || p.contains('\0') {
                    return None;
                }
                if cfg!(windows) && !windows_component_ok(p) {
                    return None;
                }
                parts.push(p);
            }
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn windows_component_ok(part: &str) -> bool {
    if part.ends_with('.') || part.ends_with(' ') {
        return false;
    }
    let stem = part.split('.').next().unwrap_or(part).trim().to_ascii_uppercase();
    !(matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit()))
}

/// Dois caminhos relativos iguais; em FS case-insensitive (macOS/Windows)
/// também considera a caixa.
pub fn same_rel(a: &str, b: &str) -> bool {
    a == b
        || (cfg!(any(target_os = "macos", target_os = "windows")) && a.eq_ignore_ascii_case(b))
}

/// Resolve `raw` dentro de `root`, garantindo que o resultado (inclusive um
/// arquivo que ainda não existe, pelo ancestral existente mais próximo) fique
/// dentro da raiz real — bloqueando links simbólicos que apontam para fora.
pub fn resolve_under(root: &Path, raw: &str) -> Option<PathBuf> {
    let rel = clean_rel(raw)?;
    let base = std::fs::canonicalize(root).ok()?;
    let candidate = base.join(&rel);
    // Não grava por cima de um symlink final: o rename atômico trocaria o
    // link por um arquivo comum em vez de atualizar o alvo.
    if std::fs::symlink_metadata(&candidate).is_ok_and(|m| m.file_type().is_symlink()) {
        return None;
    }
    if !inside(&base, &candidate) {
        return None;
    }
    Some(candidate)
}

fn inside(root: &Path, candidate: &Path) -> bool {
    let mut probe = candidate.to_path_buf();
    loop {
        if let Ok(real) = std::fs::canonicalize(&probe) {
            return real.starts_with(root);
        }
        if !probe.pop() {
            return false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_rel_rejects_escapes_and_normalizes() {
        assert_eq!(clean_rel("Dev/nota.rs").as_deref(), Some("Dev/nota.rs"));
        assert_eq!(clean_rel("a\\b\\c.rs").as_deref(), Some("a/b/c.rs"));
        assert_eq!(clean_rel("./a//b.rs").as_deref(), Some("a/b.rs"));
        assert!(clean_rel("").is_none());
        assert!(clean_rel("../fora.rs").is_none());
        assert!(clean_rel("a/../../fora.rs").is_none());
        assert!(clean_rel("/etc/passwd").is_none());
        assert!(clean_rel("C:\\Windows\\win.ini").is_none());
        assert!(clean_rel("nota.txt:stream").is_none());
        assert!(clean_rel("~/segredo").is_none());
        assert!(clean_rel("a\0b").is_none());
        assert!(same_rel("Dev/Nota.rs", "dev/nota.rs") == cfg!(any(target_os = "macos", target_os = "windows")));
    }

    #[test]
    fn resolve_under_stays_inside_the_root() {
        let base = std::env::temp_dir().join(format!("techne-ide-safe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("projeto");
        std::fs::create_dir_all(root.join("src")).unwrap();
        let got = resolve_under(&root, "src/novo.rs").unwrap();
        assert!(got.ends_with("src/novo.rs"));
        assert!(got.starts_with(std::fs::canonicalize(&root).unwrap()));
        assert!(resolve_under(&root, "../fora.rs").is_none());
        assert!(resolve_under(&root, "/tmp/fora.rs").is_none());
        #[cfg(unix)]
        {
            let outside = base.join("fora");
            std::fs::create_dir_all(&outside).unwrap();
            std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
            assert!(resolve_under(&root, "link/evil.rs").is_none());
            // symlink interno também é recusado no componente final
            std::fs::create_dir_all(root.join("dentro")).unwrap();
            std::os::unix::fs::symlink(root.join("dentro"), root.join("atalho")).unwrap();
            assert!(resolve_under(&root, "atalho").is_none());
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
