//! `project.godot`: INI do Godot 4 com seções, chaves e comentários.
//!
//! O modelo guarda a ordem original e o texto bruto de cada linha, então
//! seções/chaves desconhecidas (e comentários) sobrevivem ao roundtrip.

use crate::erro::{Erro, Resultado};
use crate::variant::Variant;
use serde::{Deserialize, Serialize};

/// Linha de uma seção do `project.godot`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum LinhaProjeto {
    /// Comentário, linha em branco ou qualquer texto preservado como está.
    Cru { texto: String },
    /// `chave=valor` (o valor fica no texto bruto do Godot).
    Par { chave: String, valor: String },
}

/// Seção `[nome]`; a seção raiz (antes da primeira `[..]`) tem nome vazio.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SecaoProjeto {
    pub nome: String,
    pub linhas: Vec<LinhaProjeto>,
}

/// Conteúdo de um `project.godot`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjetoGodot {
    pub secoes: Vec<SecaoProjeto>,
}

impl ProjetoGodot {
    /// Projeto mínimo novo, com `config_version=5` e features do Godot 4.
    pub fn padrao() -> Self {
        let mut p = ProjetoGodot::default();
        p.definir_bruto("", "config_version", "5");
        p.definir_bruto(
            "application",
            "config/features",
            "PackedStringArray(\"4.3\", \"Forward Plus\")",
        );
        p
    }

    /// Lê o texto de um `project.godot`.
    pub fn analisar(texto: &str) -> Resultado<ProjetoGodot> {
        let mut projeto = ProjetoGodot::default();
        let mut atual = 0usize;
        // A seção raiz só existe se houver linhas antes da primeira seção.
        let mut tem_raiz = false;

        for (indice, linha_bruta) in texto.lines().enumerate() {
            let sem_fim = linha_bruta.trim_end();
            let t = sem_fim.trim();
            if t.starts_with('[') && t.ends_with(']') && t.len() >= 2 {
                let nome = t[1..t.len() - 1].trim().to_string();
                projeto.secoes.push(SecaoProjeto {
                    nome,
                    linhas: Vec::new(),
                });
                atual = projeto.secoes.len() - 1;
                tem_raiz = true;
                continue;
            }
            if !tem_raiz {
                projeto.secoes.push(SecaoProjeto {
                    nome: String::new(),
                    linhas: Vec::new(),
                });
                tem_raiz = true;
                atual = 0;
            }
            if t.is_empty() || t.starts_with(';') {
                projeto.secoes[atual].linhas.push(LinhaProjeto::Cru {
                    texto: sem_fim.to_string(),
                });
                continue;
            }
            if let Some((chave, valor)) = sem_fim.split_once('=') {
                let chave = chave.trim();
                if chave.is_empty() {
                    return Err(Erro::formato(format!(
                        "project.godot linha {}: chave vazia",
                        indice + 1
                    )));
                }
                projeto.secoes[atual].linhas.push(LinhaProjeto::Par {
                    chave: chave.to_string(),
                    valor: valor.trim().to_string(),
                });
            } else {
                projeto.secoes[atual].linhas.push(LinhaProjeto::Cru {
                    texto: sem_fim.to_string(),
                });
            }
        }
        Ok(projeto)
    }

    /// Escreve o `project.godot` de volta.
    pub fn escrever(&self) -> String {
        let mut saida = String::new();
        for secao in &self.secoes {
            if !secao.nome.is_empty() {
                saida.push('[');
                saida.push_str(&secao.nome);
                saida.push_str("]\n");
            }
            for linha in &secao.linhas {
                match linha {
                    LinhaProjeto::Cru { texto } => {
                        saida.push_str(texto);
                        saida.push('\n');
                    }
                    LinhaProjeto::Par { chave, valor } => {
                        saida.push_str(chave);
                        saida.push('=');
                        saida.push_str(valor);
                        saida.push('\n');
                    }
                }
            }
        }
        saida
    }

    fn indice_secao(&self, nome: &str) -> Option<usize> {
        self.secoes.iter().position(|s| s.nome == nome)
    }

    /// Texto bruto do valor de `secao/chave`, se existir.
    pub fn obter(&self, secao: &str, chave: &str) -> Option<&str> {
        let idx = self.indice_secao(secao)?;
        self.secoes[idx]
            .linhas
            .iter()
            .find_map(|linha| match linha {
                LinhaProjeto::Par { chave: c, valor } if c == chave => Some(valor.as_str()),
                _ => None,
            })
    }

    /// Define uma chave com o valor bruto já formatado para o Godot.
    pub fn definir_bruto(&mut self, secao: &str, chave: &str, valor: &str) {
        if let Some(idx) = self.indice_secao(secao) {
            if let Some(linha) = self.secoes[idx]
                .linhas
                .iter_mut()
                .find_map(|linha| match linha {
                    LinhaProjeto::Par { chave: c, .. } if c == chave => Some(linha),
                    _ => None,
                })
            {
                if let LinhaProjeto::Par { valor: v, .. } = linha {
                    *v = valor.to_string();
                }
                return;
            }
            self.secoes[idx].linhas.push(LinhaProjeto::Par {
                chave: chave.to_string(),
                valor: valor.to_string(),
            });
            return;
        }
        // Seção nova: separa da anterior com uma linha em branco, se preciso.
        if let Some(ultima) = self.secoes.last_mut() {
            let termina_em_branco = matches!(
                ultima.linhas.last(),
                Some(LinhaProjeto::Cru { texto }) if texto.trim().is_empty()
            );
            if !ultima.linhas.is_empty() && !termina_em_branco {
                ultima.linhas.push(LinhaProjeto::Cru {
                    texto: String::new(),
                });
            }
        }
        self.secoes.push(SecaoProjeto {
            nome: secao.to_string(),
            linhas: vec![LinhaProjeto::Par {
                chave: chave.to_string(),
                valor: valor.to_string(),
            }],
        });
    }

    /// Remove uma chave, se existir.
    pub fn remover(&mut self, secao: &str, chave: &str) -> bool {
        let Some(idx) = self.indice_secao(secao) else {
            return false;
        };
        let antes = self.secoes[idx].linhas.len();
        self.secoes[idx]
            .linhas
            .retain(|linha| !matches!(linha, LinhaProjeto::Par { chave: c, .. } if c == chave));
        self.secoes[idx].linhas.len() != antes
    }

    fn valor_variant(&self, secao: &str, chave: &str) -> Option<Variant> {
        let bruto = self.obter(secao, chave)?;
        Variant::analisar(bruto).ok()
    }

    pub fn obter_string(&self, secao: &str, chave: &str) -> Option<String> {
        match self.valor_variant(secao, chave)? {
            Variant::String(s) | Variant::StringName(s) | Variant::NodePath(s) => Some(s),
            _ => None,
        }
    }

    pub fn definir_string(&mut self, secao: &str, chave: &str, valor: &str) {
        self.definir_bruto(secao, chave, &Variant::String(valor.to_string()).to_godot());
    }

    pub fn obter_bool(&self, secao: &str, chave: &str) -> Option<bool> {
        self.valor_variant(secao, chave)?.as_bool()
    }

    pub fn definir_bool(&mut self, secao: &str, chave: &str, valor: bool) {
        self.definir_bruto(secao, chave, if valor { "true" } else { "false" });
    }

    pub fn obter_f64(&self, secao: &str, chave: &str) -> Option<f64> {
        self.valor_variant(secao, chave)?.as_f64()
    }

    pub fn definir_f64(&mut self, secao: &str, chave: &str, valor: f64) {
        self.definir_bruto(secao, chave, &crate::variant::formatar_f64(valor));
    }

    pub fn obter_packed_string_array(&self, secao: &str, chave: &str) -> Option<Vec<String>> {
        self.valor_variant(secao, chave)?
            .as_packed_string_array()
            .map(|v| v.to_vec())
    }

    pub fn definir_packed_string_array(&mut self, secao: &str, chave: &str, valores: &[&str]) {
        let v = Variant::PackedStringArray(valores.iter().map(|s| (*s).to_string()).collect());
        self.definir_bruto(secao, chave, &v.to_godot());
    }

    // Atalhos para os campos mais usados de um projeto Godot.
    pub fn nome(&self) -> Option<String> {
        self.obter_string("application", "config/name")
    }

    pub fn definir_nome(&mut self, nome: &str) {
        self.definir_string("application", "config/name", nome);
    }

    pub fn cena_principal(&self) -> Option<String> {
        self.obter_string("application", "run/main_scene")
    }

    pub fn definir_cena_principal(&mut self, caminho_res: &str) {
        self.definir_string("application", "run/main_scene", caminho_res);
    }

    pub fn features(&self) -> Option<Vec<String>> {
        self.obter_packed_string_array("application", "config/features")
    }

    pub fn gravidade(&self) -> Option<f64> {
        self.obter_f64("physics", "3d/default_gravity")
    }

    pub fn definir_gravidade(&mut self, gravidade: f64) {
        self.definir_f64("physics", "3d/default_gravity", gravidade);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXEMPLO: &str = r#"; Engine configuration file.
; Editado à mão.

config_version=5

[application]

config/name="Lady of Steel — Godot"
run/main_scene="res://main.tscn"
config/features=PackedStringArray("4.7", "Forward Plus")

[physics]

3d/default_gravity=9.8

[rendering]

anti_aliasing/quality/msaa_3d=2
environment/volumetric_fog/volume_size=64

[secao_desconhecida]

chave/estranha=Vector3(1, 2, 3)
"#;

    #[test]
    fn roundtrip_preserva_comentarios_e_desconhecidos() {
        let p = ProjetoGodot::analisar(EXEMPLO).unwrap();
        assert_eq!(p.escrever(), EXEMPLO);
        assert_eq!(p.nome().as_deref(), Some("Lady of Steel — Godot"));
        assert_eq!(p.cena_principal().as_deref(), Some("res://main.tscn"));
        assert_eq!(p.features().unwrap(), ["4.7", "Forward Plus"]);
        assert_eq!(p.gravidade(), Some(9.8));
        assert_eq!(
            p.obter("secao_desconhecida", "chave/estranha"),
            Some("Vector3(1, 2, 3)")
        );
    }

    #[test]
    fn editar_chaves_preserva_o_resto() {
        let mut p = ProjetoGodot::analisar(EXEMPLO).unwrap();
        p.definir_nome("Outro Nome");
        p.definir_cena_principal("res://cenas/outra.tscn");
        p.definir_gravidade(12.5);
        p.definir_bruto("secao_nova", "flag", "true");
        let texto = p.escrever();
        let p2 = ProjetoGodot::analisar(&texto).unwrap();
        assert_eq!(p2.nome().as_deref(), Some("Outro Nome"));
        assert_eq!(
            p2.cena_principal().as_deref(),
            Some("res://cenas/outra.tscn")
        );
        assert_eq!(p2.gravidade(), Some(12.5));
        assert_eq!(
            p2.obter("rendering", "anti_aliasing/quality/msaa_3d"),
            Some("2")
        );
        assert_eq!(
            p2.obter("secao_desconhecida", "chave/estranha"),
            Some("Vector3(1, 2, 3)")
        );
        assert_eq!(p2.obter("secao_nova", "flag"), Some("true"));
        assert!(texto.contains("; Editado à mão."));
        assert!(texto.contains("[secao_desconhecida]"));
    }

    #[test]
    fn projeto_padrao_e_tipos() {
        let mut p = ProjetoGodot::padrao();
        p.definir_nome("Jogo");
        p.definir_cena_principal("res://main.tscn");
        p.definir_gravidade(9.8);
        p.definir_bool("display", "window/vsync", true);
        let texto = p.escrever();
        let p2 = ProjetoGodot::analisar(&texto).unwrap();
        assert_eq!(p2.nome().as_deref(), Some("Jogo"));
        assert_eq!(p2.cena_principal().as_deref(), Some("res://main.tscn"));
        assert_eq!(p2.gravidade(), Some(9.8));
        assert_eq!(p2.obter_bool("display", "window/vsync"), Some(true));
        assert_eq!(p2.features().unwrap(), ["4.3", "Forward Plus"]);
        assert_eq!(p2.obter("", "config_version"), Some("5"));
    }
}
