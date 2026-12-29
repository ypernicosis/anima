//! Identificadores estáveis (`uid://...`) do motor.
//!
//! O UID é a identidade interna de um arquivo/recurso: renomear ou mover o
//! arquivo no projeto não muda o UID gravado no cabeçalho, então referências
//! por UID continuam resolvendo (via índice/cache do [`crate::resource::ResourceLoader`]).
//! Arquivos antigos sem UID recebem um UID determinístico derivado do tipo e
//! do caminho/nome; a partir daí ele é preservado ao salvar.
//!
//! A geração não usa relógio nem aleatoriedade: é FNV-1a 64 bits duplo
//! (dois seeds independentes) escrito em hexadecimal, para que os arquivos
//! gerados sejam reproduzíveis.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

pub const PREFIX: &str = "uid://";

/// UID textual no formato `uid://<id>`.
///
/// O construtor público valida o formato; `Default` gera um UID
/// determinístico neutro para permitir `serde(default)` em estruturas antigas.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Uid(String);

impl Uid {
    /// Cria um UID a partir de uma string já no formato `uid://...`.
    pub fn parse(s: &str) -> Result<Uid, String> {
        if !Self::is_valid(s) {
            return Err(format!(
                "UID inválido: {s:?} (esperado \"uid://\" seguido de 1 a 64 caracteres [A-Za-z0-9_-])"
            ));
        }
        Ok(Uid(s.to_string()))
    }

    /// Alias de [`Uid::parse`].
    pub fn new(s: &str) -> Result<Uid, String> {
        Self::parse(s)
    }

    /// Valida o formato textual de um UID.
    pub fn is_valid(s: &str) -> bool {
        let Some(rest) = s.strip_prefix(PREFIX) else {
            return false;
        };
        !rest.is_empty()
            && rest.len() <= 64
            && rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    }

    /// Gera um UID determinístico a partir de um tipo e de uma semente.
    ///
    /// `kind` separa os domínios (ex.: `"projeto"`, `"cena"`, `"material"`,
    /// `"script"`, `"import"`) e `seed` costuma ser o caminho/nome do arquivo.
    pub fn from_seed(kind: &str, seed: &str) -> Uid {
        let mut data = Vec::with_capacity(kind.len() + seed.len() + 1);
        data.extend_from_slice(kind.as_bytes());
        data.push(0);
        data.extend_from_slice(seed.as_bytes());
        let a = fnv1a64(&data, 0xcbf2_9ce4_8422_2325);
        let b = fnv1a64(&data, 0x9e37_79b9_7f4a_7c15);
        Uid(format!("{PREFIX}{a:016x}{b:016x}"))
    }

    /// Alias de [`Uid::from_seed`] com nome mais descritivo para arquivos novos.
    pub fn generate(kind: &str, seed: &str) -> Uid {
        Self::from_seed(kind, seed)
    }

    /// Devolve o UID completo (`uid://...`).
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Devolve a parte sem o prefixo `uid://`.
    pub fn key(&self) -> &str {
        self.0.strip_prefix(PREFIX).unwrap_or(&self.0)
    }

    /// Verifica o formato (sempre verdadeiro para UIDs construídos pelas APIs,
    /// mas pode falhar em dados desserializados manualmente no futuro).
    pub fn validate(&self) -> Result<(), String> {
        Self::parse(&self.0).map(|_| ())
    }
}

impl Default for Uid {
    fn default() -> Self {
        Uid::from_seed("default", "default")
    }
}

impl fmt::Display for Uid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::str::FromStr for Uid {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Uid::parse(s)
    }
}

impl Serialize for Uid {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Uid {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Uid::parse(&s).map_err(serde::de::Error::custom)
    }
}

impl AsRef<str> for Uid {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

fn fnv1a64(bytes: &[u8], seed: u64) -> u64 {
    let mut h = seed;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_e_display() {
        let u = Uid::from_seed("cena", "cenas/main.tcena");
        assert!(u.as_str().starts_with("uid://"));
        assert!(Uid::is_valid(u.as_str()));
        assert_eq!(Uid::parse(u.as_str()).unwrap(), u);
        assert_eq!(u.to_string(), u.as_str());
        assert!(Uid::parse("uid://").is_err());
        assert!(Uid::parse("cena").is_err());
        assert!(Uid::parse("uid://com espaço").is_err());
        assert!(Uid::parse(&format!("uid://{}", "a".repeat(65))).is_err());
        assert!(Uid::parse("uid://ok_123-ABC").is_ok());
    }

    #[test]
    fn geracao_deterministica_e_dominios_separados() {
        assert_eq!(
            Uid::from_seed("material", "materiais/parede.tmat"),
            Uid::generate("material", "materiais/parede.tmat")
        );
        assert_ne!(
            Uid::from_seed("material", "a"),
            Uid::from_seed("material", "b")
        );
        assert_ne!(Uid::from_seed("cena", "a"), Uid::from_seed("material", "a"));
    }

    #[test]
    fn serde_como_string() {
        let u = Uid::from_seed("projeto", "jogo");
        let j = serde_json::to_string(&u).unwrap();
        assert_eq!(j, format!("\"{u}\""));
        let back: Uid = serde_json::from_str(&j).unwrap();
        assert_eq!(back, u);
        assert!(serde_json::from_str::<Uid>("\"nao-e-uid\"").is_err());
    }
}
