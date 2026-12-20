//! Entrada tolerante (Postel + Tesler).
//!
//! O CLI aceita o que a pessoa cola do Finder ou digita de memória — aspas
//! externas, `\ `, `~`, caminho relativo, espaços nas pontas — e devolve um
//! caminho absoluto e canônico. `split_input` é puro (não toca no disco); os
//! normalizadores conferem o disco e devolvem [`InputError`] com causa clara.

use crate::Theme;
use std::fmt;
use std::path::{Path, PathBuf};

/// O que impediu a entrada de virar um caminho (ou um tema) utilizável.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputError {
    Vazio,
    NaoExiste,
    NaoEPasta,
    NaoEArquivo,
}

impl fmt::Display for InputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InputError::Vazio => write!(f, "o caminho está vazio"),
            InputError::NaoExiste => write!(f, "o caminho não existe"),
            InputError::NaoEPasta => write!(f, "o caminho existe, mas não é uma pasta"),
            InputError::NaoEArquivo => write!(f, "o caminho existe, mas não é um arquivo"),
        }
    }
}

impl std::error::Error for InputError {}

/// Tira espaços das pontas, um par de aspas externas (`"` ou `'`) e troca
/// `\ ` por espaço. Não expande `~` nem junta com o cwd.
fn clean(raw: &str) -> String {
    let mut s = raw.trim();
    if s.len() >= 2 {
        let b = s.as_bytes();
        let first = b[0];
        let last = b[b.len() - 1];
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            s = &s[1..s.len() - 1];
        }
    }
    s.replace("\\ ", " ")
}

fn expand_tilde(s: &str, home: Option<&Path>) -> PathBuf {
    if let Some(home) = home {
        if s == "~" {
            return home.to_path_buf();
        }
        if let Some(rest) = s.strip_prefix("~/") {
            return home.join(rest);
        }
    }
    PathBuf::from(s)
}

/// Transforma o texto cru em caminho absoluto, sem consultar o disco:
/// trim, aspas externas, `\ ` → espaço, `~`/`~/…` com `home`, e junta com
/// `cwd` quando o resultado é relativo.
pub fn split_input(raw: &str, cwd: &Path, home: Option<&Path>) -> PathBuf {
    let cleaned = clean(raw);
    let expanded = expand_tilde(&cleaned, home);
    if expanded.is_absolute() {
        expanded
    } else {
        cwd.join(expanded)
    }
}

/// Normaliza um vault: precisa existir, ser pasta e é canonicalizado.
pub fn normalize_vault_input(
    raw: &str,
    cwd: &Path,
    home: Option<&Path>,
) -> Result<PathBuf, InputError> {
    if clean(raw).is_empty() {
        return Err(InputError::Vazio);
    }
    let path = split_input(raw, cwd, home);
    if !path.exists() {
        return Err(InputError::NaoExiste);
    }
    if !path.is_dir() {
        return Err(InputError::NaoEPasta);
    }
    Ok(std::fs::canonicalize(&path).unwrap_or(path))
}

/// Normaliza um arquivo: precisa existir, ser arquivo e é canonicalizado.
pub fn normalize_file_input(
    raw: &str,
    cwd: &Path,
    home: Option<&Path>,
) -> Result<PathBuf, InputError> {
    if clean(raw).is_empty() {
        return Err(InputError::Vazio);
    }
    let path = split_input(raw, cwd, home);
    if !path.exists() {
        return Err(InputError::NaoExiste);
    }
    if !path.is_file() {
        return Err(InputError::NaoEArquivo);
    }
    Ok(std::fs::canonicalize(&path).unwrap_or(path))
}

/// Tema em qualquer caixa, com espaços: `dark`/`escuro`, `light`/`claro`.
/// Vazio devolve [`InputError::Vazio`]; desconhecido, [`InputError::NaoExiste`].
pub fn parse_theme_input(raw: &str) -> Result<Theme, InputError> {
    let lowered = raw.trim().to_lowercase();
    match lowered.as_str() {
        "" => Err(InputError::Vazio),
        "dark" | "escuro" => Ok(Theme::Dark),
        "light" | "claro" => Ok(Theme::Light),
        _ => Err(InputError::NaoExiste),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cwd() -> PathBuf {
        PathBuf::from("/base")
    }

    fn home() -> PathBuf {
        PathBuf::from("/Users/ana")
    }

    #[test]
    fn split_input_tabela() {
        let h = home();
        let c = cwd();
        let cases: &[(&str, PathBuf)] = &[
            // espaços nas pontas + aspas externas
            (
                "  \"/Users/ana/Meu Vault\"  ",
                PathBuf::from("/Users/ana/Meu Vault"),
            ),
            (
                "'/Users/ana/Meu Vault'",
                PathBuf::from("/Users/ana/Meu Vault"),
            ),
            // aspas só de um lado não são um par externo: não tira
            ("\"/Users/ana/notas", c.join("\"/Users/ana/notas")),
            // \  vira espaço
            (
                r"/Users/ana/Meu\ Vault/",
                PathBuf::from("/Users/ana/Meu Vault/"),
            ),
            (
                r#""/Users/ana/Meu\ Vault""#,
                PathBuf::from("/Users/ana/Meu Vault"),
            ),
            // ~ e ~/...
            ("~", h.clone()),
            ("~/notas", h.join("notas")),
            ("\"~/Meu Vault/\"", h.join("Meu Vault/")),
            ("~outra", c.join("~outra")),
            // relativo junta com o cwd
            ("notas", c.join("notas")),
            ("./notas", c.join("./notas")),
            ("../notas", c.join("../notas")),
            // absoluto fica
            ("/tmp/notas", PathBuf::from("/tmp/notas")),
            // vazio vira o cwd em split_input (os normalizadores recusam antes)
            ("   ", c.clone()),
        ];
        for (raw, expected) in cases {
            assert_eq!(&split_input(raw, &c, Some(&h)), expected, "raw={raw:?}");
        }
    }

    #[test]
    fn split_input_sem_home_nao_expande_til() {
        assert_eq!(split_input("~/notas", &cwd(), None), cwd().join("~/notas"));
        assert_eq!(split_input("~", &cwd(), None), cwd().join("~"));
    }

    #[test]
    fn normalizadores_recusam_vazio() {
        for raw in ["", "   ", "\"\"", "''"] {
            assert_eq!(
                normalize_vault_input(raw, &cwd(), Some(&home())),
                Err(InputError::Vazio),
                "vault raw={raw:?}"
            );
            assert_eq!(
                normalize_file_input(raw, &cwd(), Some(&home())),
                Err(InputError::Vazio),
                "file raw={raw:?}"
            );
        }
    }

    #[test]
    fn normalizadores_usam_o_disco() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let vault = root.join("Meu Vault");
        std::fs::create_dir_all(&vault).unwrap();
        let nota = vault.join("nota.md");
        std::fs::write(&nota, "oi").unwrap();
        let vault_c = std::fs::canonicalize(&vault).unwrap();
        let nota_c = std::fs::canonicalize(&nota).unwrap();

        // vault: aspas, espaço escapado, relativo, til e caminho absoluto
        assert_eq!(
            normalize_vault_input(&format!("\"{}\"", vault.display()), root, None),
            Ok(vault_c.clone())
        );
        assert_eq!(
            normalize_vault_input("Meu Vault", root, None),
            Ok(vault_c.clone())
        );
        assert_eq!(
            normalize_vault_input(r"Meu\ Vault", root, None),
            Ok(vault_c.clone())
        );
        assert_eq!(
            normalize_vault_input("~/Meu Vault", root, Some(root)),
            Ok(vault_c.clone())
        );

        // arquivo: idem, e pasta não é arquivo
        assert_eq!(
            normalize_file_input(&format!("\"{}\"", nota.display()), root, None),
            Ok(nota_c.clone())
        );
        assert_eq!(
            normalize_file_input("~/Meu Vault/nota.md", root, Some(root)),
            Ok(nota_c)
        );
        assert_eq!(
            normalize_file_input(&vault.to_string_lossy(), root, None),
            Err(InputError::NaoEArquivo)
        );
        assert_eq!(
            normalize_vault_input(&nota.to_string_lossy(), root, None),
            Err(InputError::NaoEPasta)
        );

        // não existe
        assert_eq!(
            normalize_vault_input("nao-existe", root, None),
            Err(InputError::NaoExiste)
        );
        assert_eq!(
            normalize_file_input("nao-existe.md", root, None),
            Err(InputError::NaoExiste)
        );
    }

    #[test]
    fn erros_tem_texto_claro() {
        for (err, needle) in [
            (InputError::Vazio, "vazio"),
            (InputError::NaoExiste, "não existe"),
            (InputError::NaoEPasta, "não é uma pasta"),
            (InputError::NaoEArquivo, "não é um arquivo"),
        ] {
            let text = err.to_string();
            assert!(text.contains(needle), "{text}");
        }
    }

    #[test]
    fn parse_theme_input_tabela() {
        for raw in ["dark", "DARK", "Dark", " escuro ", "ESCURO"] {
            assert_eq!(parse_theme_input(raw), Ok(Theme::Dark), "raw={raw:?}");
        }
        for raw in ["light", "Light", "LIGHT", "  claro ", "Claro"] {
            assert_eq!(parse_theme_input(raw), Ok(Theme::Light), "raw={raw:?}");
        }
        assert_eq!(parse_theme_input(""), Err(InputError::Vazio));
        assert_eq!(parse_theme_input("  "), Err(InputError::Vazio));
        assert_eq!(parse_theme_input("roxo"), Err(InputError::NaoExiste));
    }
}
