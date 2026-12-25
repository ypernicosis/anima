//! Erros da ponte Godot <-> Anima.

use std::fmt;

/// Resultado da ponte.
pub type Resultado<T> = Result<T, Erro>;

/// Erro da ponte, com contexto em português.
#[derive(Debug)]
pub enum Erro {
    /// Falha de leitura/escrita no disco.
    Io {
        contexto: String,
        fonte: std::io::Error,
    },
    /// JSON inválido ou com formato inesperado.
    Json {
        contexto: String,
        fonte: serde_json::Error,
    },
    /// Texto ou estrutura que não segue o formato esperado.
    Formato(String),
}

impl Erro {
    pub fn io(contexto: impl Into<String>, fonte: std::io::Error) -> Self {
        Erro::Io {
            contexto: contexto.into(),
            fonte,
        }
    }

    pub fn json(contexto: impl Into<String>, fonte: serde_json::Error) -> Self {
        Erro::Json {
            contexto: contexto.into(),
            fonte,
        }
    }

    pub fn formato(mensagem: impl Into<String>) -> Self {
        Erro::Formato(mensagem.into())
    }
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Erro::Io { contexto, fonte } => write!(f, "{contexto}: {fonte}"),
            Erro::Json { contexto, fonte } => write!(f, "{contexto}: {fonte}"),
            Erro::Formato(mensagem) => f.write_str(mensagem),
        }
    }
}

impl std::error::Error for Erro {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Erro::Io { fonte, .. } => Some(fonte),
            Erro::Json { fonte, .. } => Some(fonte),
            Erro::Formato(_) => None,
        }
    }
}

impl From<std::io::Error> for Erro {
    fn from(fonte: std::io::Error) -> Self {
        Erro::Io {
            contexto: "erro de entrada/saída".to_string(),
            fonte,
        }
    }
}

impl From<serde_json::Error> for Erro {
    fn from(fonte: serde_json::Error) -> Self {
        Erro::Json {
            contexto: "erro de JSON".to_string(),
            fonte,
        }
    }
}
