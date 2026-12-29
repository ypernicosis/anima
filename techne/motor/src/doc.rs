//! Documento genérico em seções (`[tipo attr=valor ...]` + `chave = Variant`).
//!
//! É a base dos formatos textuais do motor (`.tanima`, `.tcena`, `.trec`,
//! `.tscript`, `.timport`). O parser preserva a ordem e os campos
//! desconhecidos (`Section`/`Property`) para roundtrip fiel, aceita valores
//! ocupando múltiplas linhas dentro de `[]`/`{}`/`()`/strings e comentários
//! `;`/`#` fora de strings. O formatter reproduz as seções na ordem dada, sem
//! indentação surpresa e com uma linha em branco entre seções.

use serde::{Deserialize, Serialize};
use std::path::Path;

use super::variant::{ParseError, Variant};

/// Uma linha `nome = valor` (ou atributo de cabeçalho `nome=valor`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Property {
    pub name: String,
    pub value: Variant,
}

impl Property {
    pub fn new(name: impl Into<String>, value: Variant) -> Property {
        Property {
            name: name.into(),
            value,
        }
    }

    /// Alias de leitura para `name`.
    pub fn key(&self) -> &str {
        &self.name
    }
}

/// Bloco `[kind attr=valor ...]` e suas propriedades `chave = valor`.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Section {
    pub kind: String,
    pub attrs: Vec<Property>,
    pub properties: Vec<Property>,
}

impl Section {
    pub fn new(kind: impl Into<String>) -> Section {
        Section {
            kind: kind.into(),
            attrs: Vec::new(),
            properties: Vec::new(),
        }
    }

    pub fn with_attrs(kind: impl Into<String>, attrs: Vec<Property>) -> Section {
        Section {
            kind: kind.into(),
            attrs,
            properties: Vec::new(),
        }
    }

    pub fn attr(&self, name: &str) -> Option<&Variant> {
        self.attrs.iter().find(|p| p.name == name).map(|p| &p.value)
    }

    pub fn attr_str(&self, name: &str) -> Option<&str> {
        self.attr(name).and_then(Variant::as_str)
    }

    pub fn attr_i64(&self, name: &str) -> Option<i64> {
        self.attr(name).and_then(Variant::as_i64)
    }

    pub fn attr_bool(&self, name: &str) -> Option<bool> {
        self.attr(name).and_then(Variant::as_bool)
    }

    pub fn set_attr(&mut self, name: impl Into<String>, value: Variant) {
        let name = name.into();
        if let Some(p) = self.attrs.iter_mut().find(|p| p.name == name) {
            p.value = value;
        } else {
            self.attrs.push(Property::new(name, value));
        }
    }

    pub fn property(&self, name: &str) -> Option<&Variant> {
        self.properties
            .iter()
            .find(|p| p.name == name)
            .map(|p| &p.value)
    }

    pub fn property_str(&self, name: &str) -> Option<&str> {
        self.property(name).and_then(Variant::as_str)
    }

    pub fn set_property(&mut self, name: impl Into<String>, value: Variant) {
        let name = name.into();
        if let Some(p) = self.properties.iter_mut().find(|p| p.name == name) {
            p.value = value;
        } else {
            self.properties.push(Property::new(name, value));
        }
    }

    pub fn remove_property(&mut self, name: &str) -> Option<Variant> {
        let idx = self.properties.iter().position(|p| p.name == name)?;
        Some(self.properties.remove(idx).value)
    }
}

/// Documento texto: lista ordenada de seções.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Document {
    pub sections: Vec<Section>,
}

impl Document {
    pub fn parse(text: &str) -> Result<Document, ParseError> {
        let mut p = DocParser::new(text);
        let mut doc = Document::default();
        let mut current: Option<Section> = None;
        loop {
            p.skip_trivia();
            if p.at_end() {
                break;
            }
            if p.peek() == Some('[') {
                if let Some(sec) = current.take() {
                    doc.sections.push(sec);
                }
                current = Some(p.header()?);
            } else {
                let (line, col) = (p.line, p.column);
                let prop = p.property()?;
                match current.as_mut() {
                    Some(sec) => sec.properties.push(prop),
                    None => {
                        return Err(ParseError::new(
                            line,
                            col,
                            "propriedade encontrada antes de qualquer seção [..]",
                        ))
                    }
                }
            }
        }
        if let Some(sec) = current {
            doc.sections.push(sec);
        }
        Ok(doc)
    }

    /// Como [`Document::parse`], mas inclui o nome do arquivo em erros.
    pub fn parse_file(text: &str, file: &str) -> Result<Document, ParseError> {
        Self::parse(text).map_err(|mut e| {
            e.message = format!("{file}: {}", e.message);
            e
        })
    }

    /// Formata de maneira determinística (ordem das seções e propriedades é
    /// preservada; use `BTreeMap`/ordenação nos chamadores para ordem estável).
    pub fn format(&self) -> String {
        let mut out = String::new();
        for (i, sec) in self.sections.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            out.push('[');
            out.push_str(&sec.kind);
            for attr in &sec.attrs {
                out.push(' ');
                out.push_str(&attr.name);
                out.push('=');
                out.push_str(&attr.value.format());
            }
            out.push_str("]\n");
            for prop in &sec.properties {
                out.push_str(&prop.name);
                out.push_str(" = ");
                out.push_str(&prop.value.format());
                out.push('\n');
            }
        }
        out
    }

    pub fn to_text(&self) -> String {
        self.format()
    }

    pub fn section(&self, kind: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.kind == kind)
    }

    pub fn section_mut(&mut self, kind: &str) -> Option<&mut Section> {
        self.sections.iter_mut().find(|s| s.kind == kind)
    }

    pub fn sections_of<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a Section> + 'a {
        self.sections.iter().filter(move |s| s.kind == kind)
    }
}

/// Grava texto de forma atômica (tmp no mesmo diretório + rename).
pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("não consegui criar {}: {e}", dir.display()))?;
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("arquivo");
    let tmp = path.with_file_name(format!(".{file_name}.tmp-{}", std::process::id()));
    if let Err(e) = std::fs::write(&tmp, text) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("não consegui gravar {}: {e}", path.display()));
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("não consegui gravar {}: {e}", path.display()));
    }
    Ok(())
}

struct DocParser {
    chars: Vec<char>,
    pos: usize,
    line: usize,
    column: usize,
}

impl DocParser {
    fn new(text: &str) -> DocParser {
        DocParser {
            chars: text.chars().collect(),
            pos: 0,
            line: 1,
            column: 1,
        }
    }

    fn at_end(&self) -> bool {
        self.pos >= self.chars.len()
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += 1;
        if c == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(c)
    }

    fn skip_inline_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\r')) {
            self.bump();
        }
    }

    fn skip_comment(&mut self) {
        if matches!(self.peek(), Some(';' | '#')) {
            while let Some(c) = self.bump() {
                if c == '\n' {
                    break;
                }
            }
        }
    }

    fn skip_trivia(&mut self) {
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => {
                    self.bump();
                }
                Some(';') | Some('#') => self.skip_comment(),
                _ => break,
            }
        }
    }

    fn header(&mut self) -> Result<Section, ParseError> {
        let (start_line, start_col) = (self.line, self.column);
        self.bump(); // [
        self.skip_inline_ws();
        let mut kind = String::new();
        while let Some(c) = self.peek() {
            if c.is_whitespace() || c == ']' || c == '=' {
                break;
            }
            kind.push(self.bump().unwrap());
        }
        if kind.is_empty() {
            return Err(ParseError::new(
                start_line,
                start_col,
                "cabeçalho sem tipo de seção",
            ));
        }
        let mut sec = Section::new(kind);
        loop {
            self.skip_inline_ws();
            match self.peek() {
                Some(']') => {
                    self.bump();
                    return Ok(sec);
                }
                Some('\n') => {
                    self.bump();
                }
                Some(';') | Some('#') => self.skip_comment(),
                None => {
                    return Err(ParseError::new(
                        start_line,
                        start_col,
                        "cabeçalho sem ']' de fechamento",
                    ))
                }
                Some(_) => {
                    let (name_line, name_col) = (self.line, self.column);
                    let mut name = String::new();
                    while let Some(c) = self.peek() {
                        if c.is_whitespace() || c == '=' || c == ']' {
                            break;
                        }
                        name.push(self.bump().unwrap());
                    }
                    if name.is_empty() {
                        return Err(ParseError::new(
                            name_line,
                            name_col,
                            "nome de atributo vazio no cabeçalho",
                        ));
                    }
                    self.skip_inline_ws();
                    if self.peek() != Some('=') {
                        return Err(ParseError::new(
                            self.line,
                            self.column,
                            format!("atributo {name:?} sem '=' no cabeçalho"),
                        ));
                    }
                    self.bump();
                    self.skip_inline_ws();
                    let (val_line, val_col) = (self.line, self.column);
                    let raw = self.gather_value(true)?;
                    if raw.trim().is_empty() {
                        return Err(ParseError::new(
                            val_line,
                            val_col,
                            format!("atributo {name:?} sem valor"),
                        ));
                    }
                    let value = parse_variant_at(&raw, val_line, val_col)?;
                    sec.attrs.push(Property::new(name, value));
                }
            }
        }
    }

    fn property(&mut self) -> Result<Property, ParseError> {
        let (name_line, name_col) = (self.line, self.column);
        let mut name = String::new();
        while let Some(c) = self.peek() {
            if c.is_whitespace() || c == '=' || c == ']' || c == '[' || c == '{' || c == '}' {
                break;
            }
            name.push(self.bump().unwrap());
        }
        if name.is_empty() {
            return Err(ParseError::new(
                name_line,
                name_col,
                "nome de propriedade vazio",
            ));
        }
        self.skip_inline_ws();
        if self.peek() != Some('=') {
            return Err(ParseError::new(
                self.line,
                self.column,
                format!("esperava '=' depois de {name:?}"),
            ));
        }
        self.bump();
        self.skip_trivia();
        let (val_line, val_col) = (self.line, self.column);
        let raw = self.gather_value(false)?;
        if raw.trim().is_empty() {
            return Err(ParseError::new(
                val_line,
                val_col,
                format!("propriedade {name:?} sem valor"),
            ));
        }
        let value = parse_variant_at(&raw, val_line, val_col)?;
        Ok(Property::new(name, value))
    }

    /// Coleta o texto de um valor até o delimitador de nível 0 (fim de linha
    /// ou comentário). Em cabeçalhos (`in_header`) para também em espaço e `]`
    /// no nível 0, sem consumir o delimitador.
    fn gather_value(&mut self, in_header: bool) -> Result<String, ParseError> {
        let mut out = String::new();
        let mut stack: Vec<char> = Vec::new();
        let mut in_string = false;
        let mut esc = false;
        loop {
            let Some(c) = self.peek() else {
                break;
            };
            if in_string {
                out.push(self.bump().unwrap());
                if esc {
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == '"' {
                    in_string = false;
                }
                continue;
            }
            match c {
                '"' => {
                    in_string = true;
                    out.push(self.bump().unwrap());
                }
                '(' | '[' | '{' => {
                    stack.push(match c {
                        '(' => ')',
                        '[' => ']',
                        _ => '}',
                    });
                    out.push(self.bump().unwrap());
                }
                ')' | ']' | '}' => {
                    if let Some(expected) = stack.last().copied() {
                        if expected == c {
                            stack.pop();
                            out.push(self.bump().unwrap());
                        } else {
                            return Err(ParseError::new(
                                self.line,
                                self.column,
                                format!("fechamento {c:?} não combina com {expected:?}"),
                            ));
                        }
                    } else if in_header && c == ']' {
                        break;
                    } else {
                        return Err(ParseError::new(
                            self.line,
                            self.column,
                            format!("fechamento {c:?} sem abertura correspondente"),
                        ));
                    }
                }
                '\n' if stack.is_empty() => break,
                ';' | '#' if stack.is_empty() => break,
                c if in_header && stack.is_empty() && c.is_whitespace() => break,
                _ => out.push(self.bump().unwrap()),
            }
        }
        if in_string {
            // O parser de Variant dá o erro exato (inclusive linha relativa);
            // aqui só devolvemos o texto para não perder a posição.
            return Ok(out);
        }
        if !stack.is_empty() {
            // Devolve mesmo assim; Variant::parse apontará o fechamento que falta.
            return Ok(out);
        }
        Ok(out)
    }
}

fn parse_variant_at(raw: &str, start_line: usize, start_col: usize) -> Result<Variant, ParseError> {
    let trimmed_end = raw.trim_end();
    if trimmed_end.is_empty() {
        return Err(ParseError::new(
            start_line,
            start_col,
            "valor esperado depois de '='",
        ));
    }
    Variant::parse(trimmed_end).map_err(|e| {
        let line = start_line + e.line.saturating_sub(1);
        let column = if e.line <= 1 {
            start_col + e.column.saturating_sub(1)
        } else {
            e.column
        };
        ParseError::new(line, column, e.message)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_format_roundtrip_e_multilinha() {
        let text = r#"; documento de teste
[tanima format=2 uid="uid://abc"]
[application]
config/name = "Jogo"
config/features = PackedStringArray("a", "b")
[input]
pular = {
    "deadzone": 0.5,
    "events": [
        Object("InputEventKey", "keycode", 32),
    ],
} ; comentário no fim
[desconhecida foo=Vector2(1, 2)]
x = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 1, 2, 3)
"#;
        let doc = Document::parse(text).unwrap();
        assert_eq!(doc.sections.len(), 4);
        assert_eq!(doc.sections[0].kind, "tanima");
        assert_eq!(doc.sections[0].attr_i64("format"), Some(2));
        assert_eq!(doc.sections[0].attr_str("uid"), Some("uid://abc"));
        let app = doc.section("application").unwrap();
        assert_eq!(app.property_str("config/name"), Some("Jogo"));
        let input = doc.section("input").unwrap();
        let dict = input.property("pular").unwrap().as_dict().unwrap();
        assert_eq!(dict.get("deadzone").unwrap().as_f64(), Some(0.5));
        assert_eq!(dict.get("events").unwrap().as_array().unwrap().len(), 1);
        let unknown = doc.section("desconhecida").unwrap();
        assert_eq!(unknown.attr("foo"), Some(&Variant::Vector2([1.0, 2.0])));
        let formatted = doc.format();
        let reparsed = Document::parse(&formatted).unwrap();
        assert_eq!(reparsed, doc);
        assert_eq!(reparsed.format(), formatted);
    }

    #[test]
    fn erro_com_linha_e_coluna() {
        let e = Document::parse("chave = 1\n").unwrap_err();
        assert_eq!(e.line, 1);
        assert!(e.message.contains("antes de qualquer seção"), "{e}");
        let e = Document::parse("[node]\ntransform = Vector3(1, 2)\n").unwrap_err();
        assert_eq!(e.line, 2);
        assert!(e.column > 10, "{e}");
        let e = Document::parse("[node name=\"x\"\nvisible = true").unwrap_err();
        assert!(e.message.contains(']'), "{e}");
        let e = Document::parse_file("[x]\na = @\n", "cena.tcena").unwrap_err();
        assert!(e.message.contains("cena.tcena"));
        assert_eq!(e.line, 2);
    }

    #[test]
    fn campos_desconhecidos_preservados_e_formatador_estavel() {
        let mut doc = Document::default();
        let mut sec = Section::new("custom");
        sec.set_attr("z", Variant::Int(2));
        sec.set_attr("a", Variant::String("x y".into()));
        sec.set_property("b", Variant::Bool(true));
        sec.set_property("a", Variant::Array(vec![Variant::Int(1)]));
        doc.sections.push(sec);
        let txt = doc.format();
        assert_eq!(txt, "[custom z=2 a=\"x y\"]\nb = true\na = [1]\n");
        let back = Document::parse(&txt).unwrap();
        assert_eq!(back, doc);
    }

    #[test]
    fn write_atomic_grava_e_substitui() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("sub/arquivo.txt");
        write_atomic(&path, "um").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "um");
        write_atomic(&path, "dois").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "dois");
        let sobras: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(sobras.is_empty());
    }
}
