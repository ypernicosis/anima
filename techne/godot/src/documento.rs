//! Documento genérico do formato de texto do Godot: blocos `[tag attr=valor]`
//! com propriedades `chave = valor` e o texto bruto de cada valor preservado.

use crate::erro::{Erro, Resultado};
use crate::variant::Variant;

/// Uma linha `chave = valor` (ou um atributo de cabeçalho `chave=valor`).
#[derive(Clone, Debug, PartialEq)]
pub struct Campo {
    pub chave: String,
    pub valor: Variant,
    /// Texto original (ou serialização) do valor, sem espaços nas pontas.
    pub bruto: String,
}

impl Campo {
    /// Campo novo; o texto bruto é gerado a partir do valor.
    pub fn novo(chave: impl Into<String>, valor: Variant) -> Self {
        let bruto = valor.to_godot();
        Campo {
            chave: chave.into(),
            valor,
            bruto,
        }
    }

    /// Campo a partir do texto bruto; se o parser não entender, vira `Raw`.
    pub fn com_bruto(chave: impl Into<String>, bruto: impl Into<String>) -> Self {
        let bruto = bruto.into();
        let valor = Variant::analisar(&bruto).unwrap_or_else(|_| Variant::Raw(bruto.clone()));
        Campo {
            chave: chave.into(),
            valor,
            bruto,
        }
    }

    /// Troca o valor e regenera o texto bruto.
    pub fn definir(&mut self, valor: Variant) {
        self.bruto = valor.to_godot();
        self.valor = valor;
    }

    pub fn texto(&self) -> Option<&str> {
        match &self.valor {
            Variant::String(t) | Variant::StringName(t) | Variant::NodePath(t) => Some(t),
            _ => None,
        }
    }

    pub fn booleano(&self) -> Option<bool> {
        self.valor.as_bool()
    }

    pub fn f32(&self) -> Option<f32> {
        self.valor.as_f32()
    }

    pub fn i64(&self) -> Option<i64> {
        self.valor.as_i64()
    }

    pub fn ext_id(&self) -> Option<&str> {
        self.valor.as_ext_id()
    }

    pub fn sub_id(&self) -> Option<&str> {
        self.valor.as_sub_id()
    }
}

/// Bloco `[tag ...]` e suas propriedades.
#[derive(Clone, Debug, PartialEq)]
pub struct Bloco {
    pub tag: String,
    pub atributos: Vec<Campo>,
    pub propriedades: Vec<Campo>,
}

impl Bloco {
    pub fn novo(tag: impl Into<String>) -> Self {
        Bloco {
            tag: tag.into(),
            atributos: Vec::new(),
            propriedades: Vec::new(),
        }
    }

    pub fn com_atributos(tag: impl Into<String>, atributos: Vec<Campo>) -> Self {
        Bloco {
            tag: tag.into(),
            atributos,
            propriedades: Vec::new(),
        }
    }

    pub fn atributo(&self, chave: &str) -> Option<&Campo> {
        self.atributos.iter().find(|c| c.chave == chave)
    }

    pub fn atributo_texto(&self, chave: &str) -> Option<&str> {
        self.atributo(chave).and_then(Campo::texto)
    }

    pub fn propriedade(&self, chave: &str) -> Option<&Campo> {
        self.propriedades.iter().find(|c| c.chave == chave)
    }

    pub fn texto_da_propriedade(&self, chave: &str) -> Option<&str> {
        self.propriedade(chave).and_then(Campo::texto)
    }

    /// Define (ou atualiza) um atributo de cabeçalho a partir do texto bruto.
    pub fn definir_atributo(&mut self, chave: &str, bruto: &str) {
        if let Some(c) = self.atributos.iter_mut().find(|c| c.chave == chave) {
            *c = Campo::com_bruto(chave, bruto);
        } else {
            self.atributos.push(Campo::com_bruto(chave, bruto));
        }
    }

    /// Escreve o bloco em texto Godot (sem linha em branco no fim).
    pub fn escrever(&self) -> String {
        let mut s = String::new();
        s.push('[');
        s.push_str(&self.tag);
        for attr in &self.atributos {
            s.push(' ');
            s.push_str(&attr.chave);
            s.push('=');
            s.push_str(&attr.bruto);
        }
        s.push(']');
        for prop in &self.propriedades {
            s.push('\n');
            s.push_str(&prop.chave);
            s.push_str(" = ");
            s.push_str(&prop.bruto);
        }
        s
    }
}

/// Documento de texto Godot: comentários iniciais + blocos.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Documento {
    pub preambulo: Vec<String>,
    pub blocos: Vec<Bloco>,
}

impl Documento {
    /// Lê um `.tscn`, `.tres` ou trecho no formato de blocos do Godot.
    pub fn analisar(texto: &str) -> Resultado<Documento> {
        let linhas: Vec<&str> = texto.lines().collect();
        let mut doc = Documento::default();
        let mut i = 0;
        while i < linhas.len() {
            let t = linhas[i].trim();
            if t.starts_with('[') {
                break;
            }
            doc.preambulo.push(linhas[i].trim_end().to_string());
            i += 1;
        }
        // Um preâmbulo só de linhas em branco no começo não precisa renascer.
        while doc.preambulo.first().is_some_and(|l| l.is_empty()) {
            doc.preambulo.remove(0);
        }

        while i < linhas.len() {
            let linha = linhas[i];
            let t = linha.trim();
            if t.is_empty() || t.starts_with(';') {
                i += 1;
                continue;
            }
            if !t.starts_with('[') {
                return Err(Erro::formato(format!(
                    "linha {}: esperava um bloco [..], veio {linha:?}",
                    i + 1
                )));
            }
            let (tag, atributos) = analisar_cabecalho(t, i + 1)?;
            i += 1;
            let mut propriedades = Vec::new();
            while i < linhas.len() {
                let bruta = linhas[i];
                let corte = bruta.trim();
                if corte.starts_with('[') {
                    break;
                }
                if corte.is_empty() || corte.starts_with(';') {
                    i += 1;
                    continue;
                }
                let Some(eq) = bruta.find('=') else {
                    return Err(Erro::formato(format!(
                        "linha {}: propriedade sem '=': {bruta:?}",
                        i + 1
                    )));
                };
                let chave = bruta[..eq].trim().to_string();
                if chave.is_empty() {
                    return Err(Erro::formato(format!("linha {}: chave vazia", i + 1)));
                }
                let mut valor = bruta[eq + 1..].trim().to_string();
                i += 1;
                while !valor_completo(&valor) && i < linhas.len() {
                    valor.push('\n');
                    valor.push_str(linhas[i].trim());
                    i += 1;
                }
                propriedades.push(Campo::com_bruto(chave, valor));
            }
            doc.blocos.push(Bloco {
                tag,
                atributos,
                propriedades,
            });
        }
        Ok(doc)
    }

    /// Escreve o documento de volta em texto Godot.
    pub fn escrever(&self) -> String {
        let mut saida = String::new();
        if !self.preambulo.is_empty() {
            for linha in &self.preambulo {
                saida.push_str(linha);
                saida.push('\n');
            }
            if self.preambulo.last().is_some_and(|l| !l.is_empty()) && !self.blocos.is_empty() {
                saida.push('\n');
            }
        }
        for (i, bloco) in self.blocos.iter().enumerate() {
            if i > 0 {
                saida.push_str("\n\n");
            }
            saida.push_str(&bloco.escrever());
        }
        if !self.blocos.is_empty() {
            saida.push('\n');
        }
        saida
    }

    /// Escreve um único bloco isolado (útil para guardar seções desconhecidas).
    pub fn bloco_de_texto(texto: &str) -> Resultado<Bloco> {
        let doc = Documento::analisar(texto)?;
        doc.blocos
            .into_iter()
            .next()
            .ok_or_else(|| Erro::formato("texto não contém nenhum bloco [..]"))
    }
}

fn analisar_cabecalho(linha: &str, numero_linha: usize) -> Resultado<(String, Vec<Campo>)> {
    let resto = linha
        .strip_prefix('[')
        .ok_or_else(|| Erro::formato(format!("linha {numero_linha}: cabeçalho sem '['")))?;
    let mut p = LeitorCabecalho {
        texto: resto,
        pos: 0,
    };
    p.pular_espacos();
    let tag = p.ler_token();
    if tag.is_empty() {
        return Err(Erro::formato(format!(
            "linha {numero_linha}: bloco sem tag"
        )));
    }
    let mut atributos = Vec::new();
    loop {
        p.pular_espacos();
        match p.espiar() {
            Some(']') => {
                break;
            }
            None => {
                return Err(Erro::formato(format!(
                    "linha {numero_linha}: cabeçalho sem ']' em {linha:?}"
                )));
            }
            Some(_) => {}
        }
        let chave = p.ler_token();
        if chave.is_empty() {
            return Err(Erro::formato(format!(
                "linha {numero_linha}: atributo sem nome em {linha:?}"
            )));
        }
        p.pular_espacos();
        if !p.consumir('=') {
            return Err(Erro::formato(format!(
                "linha {numero_linha}: atributo {chave:?} sem '=' em {linha:?}"
            )));
        }
        p.pular_espacos();
        let inicio = p.pos;
        let (valor, consumido) = Variant::analisar_prefixo(&resto[p.pos..]).map_err(|e| {
            Erro::formato(format!(
                "linha {numero_linha}: valor inválido para {chave:?}: {e}"
            ))
        })?;
        p.pos += consumido;
        let bruto = resto[inicio..p.pos].trim().to_string();
        atributos.push(Campo {
            chave,
            valor,
            bruto,
        });
    }
    Ok((tag, atributos))
}

struct LeitorCabecalho<'a> {
    texto: &'a str,
    pos: usize,
}

impl LeitorCabecalho<'_> {
    fn espiar(&self) -> Option<char> {
        self.texto[self.pos..].chars().next()
    }

    fn consumir(&mut self, c: char) -> bool {
        if self.espiar() == Some(c) {
            self.pos += c.len_utf8();
            true
        } else {
            false
        }
    }

    fn pular_espacos(&mut self) {
        while let Some(c) = self.espiar() {
            if c.is_whitespace() {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
    }

    fn ler_token(&mut self) -> String {
        let inicio = self.pos;
        while let Some(c) = self.espiar() {
            if c.is_whitespace() || c == '=' || c == ']' || c == '[' {
                break;
            }
            self.pos += c.len_utf8();
        }
        self.texto[inicio..self.pos].to_string()
    }
}

/// Diz se o valor textual tem parênteses/colchetes/chaves e aspas fechados.
pub fn valor_completo(valor: &str) -> bool {
    let mut profundidade = 0i32;
    let mut em_string = false;
    let mut escape = false;
    for c in valor.chars() {
        if em_string {
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                em_string = false;
            }
            continue;
        }
        match c {
            '"' => em_string = true,
            '(' | '[' | '{' => profundidade += 1,
            ')' | ']' | '}' => profundidade -= 1,
            _ => {}
        }
    }
    !em_string && profundidade <= 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analisa_e_escreve_tscn() {
        let texto = r#"[gd_scene load_steps=4 format=3 uid="uid://abc"]

[ext_resource type="Script" path="res://main.gd" id="1_abc"]

[ext_resource type="Texture2D" uid="uid://tex" path="res://a.png" id="2_def"]

[sub_resource type="StandardMaterial3D" id="Mat_1"]
albedo_color = Color(0.8, 0.2, 0.2, 1)
metallic = 0.25

[node name="Root" type="Node3D" groups=["grupo", "outro"]]

[node name="Mesh" type="MeshInstance3D" parent="."]
transform = Transform3D(0.875, 0, 0.48412296, 0, 1, 0, -0.48412296, 0, 0.875, 1, 2, 3)
mesh = ExtResource("2_def")
surface_material_override/0 = SubResource("Mat_1")
metadata/_edit_group_ = true

[connection signal="body_entered" from="Mesh" to="." method="_on_body_entered"]
"#;
        let doc = Documento::analisar(texto).unwrap();
        assert_eq!(doc.blocos.len(), 7);
        assert_eq!(doc.blocos[0].tag, "gd_scene");
        assert_eq!(
            doc.blocos[0].atributo("load_steps").and_then(Campo::i64),
            Some(4)
        );
        assert_eq!(doc.blocos[1].atributo_texto("type"), Some("Script"));
        assert_eq!(doc.blocos[2].atributo_texto("path"), Some("res://a.png"));
        let mat = &doc.blocos[3];
        assert_eq!(mat.tag, "sub_resource");
        assert_eq!(
            mat.propriedade("albedo_color").unwrap().valor.as_color(),
            Some([0.8, 0.2, 0.2, 1.0])
        );
        let mesh = &doc.blocos[5];
        assert_eq!(mesh.atributo_texto("name"), Some("Mesh"));
        assert_eq!(
            mesh.propriedade("mesh").and_then(Campo::ext_id),
            Some("2_def")
        );
        assert_eq!(
            mesh.propriedade("surface_material_override/0")
                .and_then(Campo::sub_id),
            Some("Mat_1")
        );
        let raiz = &doc.blocos[4];
        match &raiz.atributo("groups").unwrap().valor {
            Variant::Array(itens) => {
                let grupos: Vec<&str> = itens.iter().filter_map(Variant::as_str).collect();
                assert_eq!(grupos, ["grupo", "outro"]);
            }
            outro => panic!("esperava Array, veio {outro:?}"),
        }
        assert_eq!(doc.blocos[6].tag, "connection");
        assert_eq!(doc.blocos[6].atributo_texto("signal"), Some("body_entered"));
        assert_eq!(doc.escrever(), texto);
    }

    #[test]
    fn preserva_valor_desconhecido_como_raw() {
        let texto = "[node name=\"X\" type=\"Node\"]\ncoisa = MuitoEstranho(1, 2, \"a: b\")\n";
        let doc = Documento::analisar(texto).unwrap();
        let prop = doc.blocos[0].propriedade("coisa").unwrap();
        assert_eq!(prop.bruto, "MuitoEstranho(1, 2, \"a: b\")");
        assert_eq!(doc.escrever(), texto);
    }

    #[test]
    fn valor_multilinha() {
        let texto = "[node name=\"X\" type=\"Node\"]\narr = [\n1,\n2\n]\n";
        let doc = Documento::analisar(texto).unwrap();
        let prop = doc.blocos[0].propriedade("arr").unwrap();
        assert!(matches!(prop.valor, Variant::Array(_)));
    }
}
