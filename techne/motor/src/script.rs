//! Script tipado da engine (`.tscript`) — metadados de GDScript-like sem
//! runtime de execução.
//!
//! O `.tscript` guarda `extends`, `class_name`, `signals`, `exports` e
//! `methods` (parâmetros, retorno, corpo e `static`), em texto de seções:
//!
//! ```text
//! [tscript format=1 uid="uid://..."]
//! extends = "Node3D"
//! class_name = "Player"
//! signals = [{"name": "morreu", "params": []}]
//! exports = [{"name": "vida", "type": "int", "default": 100}]
//! [method name="_ready" return_type="void"]
//! params = [{"name": "delta", "type": "float"}]
//! body = "print(\"oi\")"
//! ```
//!
//! `ScriptDoc::load` também aceita `.gd` legado (GDScript puro começa sem
//! `[tscript`): o parser básico lê declarações e corpos por indentação sem
//! executar nada, e ao salvar o arquivo vira `.tscript` textual. O parser não
//! implementa a linguagem GDScript completa — é metadado tipado; a execução
//! de scripts é uma lacuna declarada (ver `docs/TIPAGEM_ARQUIVOS.md`).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

use super::doc::{write_atomic, Document, Property, Section};
use super::resource::{from_res_path, ResourceDoc};
use super::uid::Uid;
use super::variant::{ParseError, Variant};

pub const FORMAT: &str = "anima.script";
pub const VERSION: u32 = 1;

fn default_script_uid() -> Uid {
    Uid::from_seed("script", "script")
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SignalDef {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub params: Vec<(String, Option<String>)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExportDef {
    #[serde(default)]
    pub name: String,
    #[serde(rename = "type", default)]
    pub type_: String,
    #[serde(default)]
    pub default: Option<Variant>,
    #[serde(default)]
    pub hint: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MethodDef {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub params: Vec<(String, Option<String>)>,
    #[serde(default)]
    pub return_type: Option<String>,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub is_static: bool,
}

/// Documento `.tscript`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScriptDoc {
    #[serde(default = "default_script_uid")]
    pub uid: Uid,
    #[serde(default)]
    pub extends: Option<String>,
    #[serde(default)]
    pub class_name: Option<String>,
    #[serde(default)]
    pub signals: Vec<SignalDef>,
    #[serde(default)]
    pub exports: Vec<ExportDef>,
    #[serde(default)]
    pub methods: Vec<MethodDef>,
    /// Propriedades extras preservadas (inclui declarações `var`/`const`
    /// legadas sob chaves `decl:var:<nome>` / `decl:const:<nome>`).
    #[serde(default)]
    pub extra: BTreeMap<String, Variant>,
}

impl Default for ScriptDoc {
    fn default() -> Self {
        ScriptDoc {
            uid: default_script_uid(),
            extends: None,
            class_name: None,
            signals: Vec::new(),
            exports: Vec::new(),
            methods: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}

impl ScriptDoc {
    pub fn new() -> ScriptDoc {
        ScriptDoc::default()
    }

    /// UID determinístico derivado da estrutura do script (estável entre
    /// formatações do mesmo fonte).
    pub fn structural_uid(&self) -> Uid {
        let mut seed = String::new();
        seed.push_str(self.extends.as_deref().unwrap_or(""));
        seed.push('|');
        seed.push_str(self.class_name.as_deref().unwrap_or(""));
        seed.push('|');
        for s in &self.signals {
            seed.push_str(&s.name);
            seed.push(',');
        }
        seed.push('|');
        for e in &self.exports {
            seed.push_str(&e.name);
            seed.push(':');
            seed.push_str(&e.type_);
            seed.push(',');
        }
        seed.push('|');
        for m in &self.methods {
            seed.push_str(&m.name);
            seed.push(':');
            seed.push_str(&format!("{}", m.is_static));
            seed.push(',');
        }
        Uid::from_seed("script", &seed)
    }

    pub fn validate(&self) -> Result<(), String> {
        self.uid.validate()?;
        if let Some(e) = &self.extends {
            if e.trim().is_empty() {
                return Err("extends vazio no script".into());
            }
        }
        if let Some(c) = &self.class_name {
            if !is_identifier(c) {
                return Err(format!("class_name inválido no script: {c:?}"));
            }
        }
        for s in &self.signals {
            if !is_identifier(&s.name) {
                return Err(format!("signal com nome inválido: {:?}", s.name));
            }
            for (p, _) in &s.params {
                if !is_identifier(p) {
                    return Err(format!("parâmetro inválido em signal {}: {p:?}", s.name));
                }
            }
        }
        for e in &self.exports {
            if !is_identifier(&e.name) {
                return Err(format!("export com nome inválido: {:?}", e.name));
            }
            if e.type_.trim().is_empty() {
                return Err(format!("export {} sem tipo", e.name));
            }
            if let Some(v) = &e.default {
                super::resource::validate_variant(v)?;
            }
        }
        for m in &self.methods {
            if !is_identifier(&m.name) {
                return Err(format!("método com nome inválido: {:?}", m.name));
            }
            for (p, _) in &m.params {
                if !is_identifier(p) {
                    return Err(format!("parâmetro inválido em {}: {p:?}", m.name));
                }
            }
            if let Some(r) = &m.return_type {
                if r.trim().is_empty() {
                    return Err(format!("return_type vazio em {}", m.name));
                }
            }
        }
        for (k, v) in &self.extra {
            if k.trim().is_empty() {
                return Err("extra com chave vazia no script".into());
            }
            super::resource::validate_variant(v)?;
        }
        Ok(())
    }

    /// Parser GDScript-like básico (sem executar nada). Devolve erro com
    /// linha/coluna em declarações malformadas.
    pub fn parse_source(source: &str) -> Result<ScriptDoc, ParseError> {
        let linhas: Vec<&str> = source.lines().map(|l| l.trim_end_matches('\r')).collect();
        let mut doc = ScriptDoc::default();
        let mut i = 0usize;
        while i < linhas.len() {
            let raw = linhas[i];
            let line_no = i + 1;
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                i += 1;
                continue;
            }
            if raw.starts_with([' ', '\t']) {
                return Err(ParseError::new(
                    line_no,
                    1,
                    "indentação inesperada fora de função",
                ));
            }
            let code = strip_comment(trimmed).trim_end();
            if code.is_empty() {
                i += 1;
                continue;
            }
            if keyword_rest(code, "extends").is_some() {
                let rest = keyword_rest(code, "extends").unwrap().trim();
                if rest.is_empty() {
                    return Err(ParseError::new(line_no, 1, "extends sem nome de classe"));
                }
                if rest.split_whitespace().count() > 1 {
                    return Err(ParseError::new(
                        line_no,
                        1,
                        format!("extends inválido: {rest:?}"),
                    ));
                }
                doc.extends = Some(rest.to_string());
                i += 1;
                continue;
            }
            if keyword_rest(code, "class_name").is_some() {
                let rest = keyword_rest(code, "class_name").unwrap().trim();
                let nome = rest.split_whitespace().next().unwrap_or("");
                if !is_identifier(nome) {
                    return Err(ParseError::new(
                        line_no,
                        1,
                        format!("class_name inválido: {rest:?}"),
                    ));
                }
                doc.class_name = Some(nome.to_string());
                i += 1;
                continue;
            }
            if keyword_rest(code, "signal").is_some() {
                let rest = keyword_rest(code, "signal").unwrap().trim();
                let (name, params) =
                    parse_call_signature(rest).map_err(|m| ParseError::new(line_no, 1, m))?;
                doc.signals.push(SignalDef { name, params });
                i += 1;
                continue;
            }
            if code == "@tool" || code.starts_with("@icon(") {
                i += 1;
                continue;
            }
            if code.starts_with('@') {
                let export =
                    parse_export_line(code).map_err(|(col, m)| ParseError::new(line_no, col, m))?;
                doc.exports.push(export);
                i += 1;
                continue;
            }
            if keyword_rest(code, "func").is_some() || keyword_rest(code, "static func").is_some() {
                let (is_static, rest) = if let Some(r) = keyword_rest(code, "static func") {
                    (true, r.trim())
                } else {
                    (false, keyword_rest(code, "func").unwrap().trim())
                };
                let (name, params, return_type) =
                    parse_func_signature(rest).map_err(|m| ParseError::new(line_no, 1, m))?;
                // coleta o corpo por indentação até a próxima declaração no
                // nível 0 (linhas em branco no meio são preservadas; no fim, não)
                let mut j = i + 1;
                let mut raw_body: Vec<&str> = Vec::new();
                let mut pending_blank: Vec<&str> = Vec::new();
                while j < linhas.len() {
                    let l = linhas[j];
                    if l.trim().is_empty() {
                        pending_blank.push(l);
                        j += 1;
                        continue;
                    }
                    if l.starts_with([' ', '\t']) {
                        raw_body.extend(pending_blank.drain(..));
                        raw_body.push(l);
                        j += 1;
                        continue;
                    }
                    // linha no nível 0: ou comentário (ignorado, encerra) ou
                    // próxima declaração
                    pending_blank.clear();
                    break;
                }
                let body = dedent_body(&raw_body);
                doc.methods.push(MethodDef {
                    name,
                    params,
                    return_type,
                    body,
                    is_static,
                });
                i = j;
                continue;
            }
            if keyword_rest(code, "var").is_some() || keyword_rest(code, "const").is_some() {
                let kw = if code.starts_with("const") {
                    "const"
                } else {
                    "var"
                };
                let rest = keyword_rest(code, kw).unwrap().trim();
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                if name.is_empty() {
                    return Err(ParseError::new(
                        line_no,
                        1,
                        format!("declaração {kw} sem nome"),
                    ));
                }
                doc.extra.insert(
                    format!("decl:{kw}:{name}"),
                    Variant::String(code.trim().to_string()),
                );
                i += 1;
                continue;
            }
            return Err(ParseError::new(
                line_no,
                1,
                format!("declaração não reconhecida: {code:?}"),
            ));
        }
        doc.uid = doc.structural_uid();
        Ok(doc)
    }

    /// Formata de volta para GDScript-like previsível.
    pub fn to_source(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        if let Some(e) = &self.extends {
            out.push(format!("extends {e}"));
        }
        if let Some(c) = &self.class_name {
            out.push(format!("class_name {c}"));
        }
        if !out.is_empty() {
            out.push(String::new());
        }
        for s in &self.signals {
            out.push(format!(
                "signal {}{}",
                s.name,
                format_params_source(&s.params)
            ));
        }
        if !self.signals.is_empty() {
            out.push(String::new());
        }
        for e in &self.exports {
            let hint = e.hint.as_deref().unwrap_or("@export");
            let mut line = format!("{hint} var {}", e.name);
            if !e.type_.is_empty() && e.type_ != "Variant" {
                line.push_str(": ");
                line.push_str(&e.type_);
            } else if e.default.is_none() {
                // mantém tipo explícito mesmo sendo Variant se foi declarado
                if !e.type_.is_empty() {
                    line.push_str(": ");
                    line.push_str(&e.type_);
                }
            }
            if let Some(v) = &e.default {
                line.push_str(" = ");
                line.push_str(&v.format());
            }
            out.push(line);
        }
        if !self.exports.is_empty() {
            out.push(String::new());
        }
        for (k, v) in &self.extra {
            if let Some(raw) = k
                .strip_prefix("decl:var:")
                .or_else(|| k.strip_prefix("decl:const:"))
            {
                let _ = raw;
                if let Variant::String(s) = v {
                    out.push(s.clone());
                }
            }
        }
        if !self.methods.is_empty() {
            out.push(String::new());
            for (idx, m) in self.methods.iter().enumerate() {
                if idx > 0 {
                    out.push(String::new());
                }
                let head = format!(
                    "{}{}{}{}:",
                    if m.is_static { "static " } else { "" },
                    "func ",
                    m.name,
                    format_params_source(&m.params),
                );
                let head = if let Some(r) = &m.return_type {
                    format!("{} -> {}:", head.trim_end_matches(':'), r)
                } else {
                    head
                };
                out.push(head);
                if !m.body.is_empty() {
                    for l in m.body.lines() {
                        if l.trim().is_empty() {
                            out.push(String::new());
                        } else {
                            out.push(format!("\t{l}"));
                        }
                    }
                }
            }
        }
        let mut text = out.join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        text
    }

    pub fn from_text(text: &str) -> Result<ScriptDoc, String> {
        let doc = Document::parse(text).map_err(|e| format!("script inválido: {e}"))?;
        let Some(main) = doc.sections.first() else {
            return Err("script vazio".into());
        };
        if main.kind != "tscript" {
            return Err(format!(
                "formato de script inválido: esperado [tscript ...], veio [{} ...]",
                main.kind
            ));
        }
        let mut out = ScriptDoc::default();
        if let Some(fmt) = main.attr("format") {
            match fmt {
                Variant::Int(1) => {}
                Variant::Int(i) => {
                    return Err(format!("versão de script não suportada: {i}"));
                }
                Variant::String(s) if s == "1" || s == FORMAT => {}
                outro => {
                    return Err(format!(
                        "atributo format inválido no script ({})",
                        outro.type_name()
                    ))
                }
            }
        }
        if let Some(uid) = main.attr_str("uid") {
            out.uid = Uid::parse(uid)?;
        }
        for prop in &main.properties {
            match prop.name.as_str() {
                "extends" => {
                    out.extends = match &prop.value {
                        Variant::Nil => None,
                        Variant::String(s) => Some(from_res_path(s)),
                        outro => {
                            return Err(format!(
                                "extends deve ser String, veio {}",
                                outro.type_name()
                            ))
                        }
                    };
                }
                "class_name" => {
                    out.class_name = match &prop.value {
                        Variant::Nil => None,
                        Variant::String(s) => Some(s.clone()),
                        outro => {
                            return Err(format!(
                                "class_name deve ser String, veio {}",
                                outro.type_name()
                            ))
                        }
                    };
                }
                "signals" => out.signals = signals_from_variant(&prop.value)?,
                "exports" => out.exports = exports_from_variant(&prop.value)?,
                other => {
                    out.extra.insert(other.to_string(), prop.value.clone());
                }
            }
        }
        for sec in doc.sections.iter().skip(1) {
            match sec.kind.as_str() {
                "method" => {
                    let name = sec
                        .attr_str("name")
                        .ok_or_else(|| "seção [method] sem atributo name".to_string())?
                        .to_string();
                    let is_static = match sec.attr("static") {
                        None => false,
                        Some(Variant::Bool(b)) => *b,
                        Some(outro) => {
                            return Err(format!(
                                "method {name}: static deve ser bool, veio {}",
                                outro.type_name()
                            ))
                        }
                    };
                    let return_type = match sec.attr("return_type").or_else(|| sec.attr("return")) {
                        None | Some(Variant::Nil) => None,
                        Some(Variant::String(s)) => Some(s.clone()),
                        Some(outro) => {
                            return Err(format!(
                                "method {name}: return_type deve ser String, veio {}",
                                outro.type_name()
                            ))
                        }
                    };
                    let params = match sec.property("params") {
                        None | Some(Variant::Nil) => Vec::new(),
                        Some(v) => params_from_variant(v, &format!("method {name}"))?,
                    };
                    let body = match sec.property("body") {
                        None | Some(Variant::Nil) => String::new(),
                        Some(Variant::String(s)) => s.clone(),
                        Some(outro) => {
                            return Err(format!(
                                "method {name}: body deve ser String, veio {}",
                                outro.type_name()
                            ))
                        }
                    };
                    out.methods.push(MethodDef {
                        name,
                        params,
                        return_type,
                        body,
                        is_static,
                    });
                }
                "extra" => {
                    for p in &sec.properties {
                        out.extra.insert(p.name.clone(), p.value.clone());
                    }
                }
                "methods" => {
                    for p in &sec.properties {
                        if p.name == "methods" {
                            if let Variant::Array(items) = &p.value {
                                for item in items {
                                    let d = item.as_dict().ok_or_else(|| {
                                        "methods: cada método deve ser Dictionary".to_string()
                                    })?;
                                    let name = d
                                        .get("name")
                                        .and_then(Variant::as_str)
                                        .ok_or_else(|| "methods: método sem name".to_string())?
                                        .to_string();
                                    let params = match d.get("params") {
                                        None | Some(Variant::Nil) => Vec::new(),
                                        Some(v) => {
                                            params_from_variant(v, &format!("method {name}"))?
                                        }
                                    };
                                    let return_type = d
                                        .get("return_type")
                                        .and_then(Variant::as_str)
                                        .map(str::to_string);
                                    let body = d
                                        .get("body")
                                        .and_then(Variant::as_str)
                                        .unwrap_or("")
                                        .to_string();
                                    let is_static = d
                                        .get("is_static")
                                        .and_then(Variant::as_bool)
                                        .unwrap_or(false);
                                    out.methods.push(MethodDef {
                                        name,
                                        params,
                                        return_type,
                                        body,
                                        is_static,
                                    });
                                }
                            }
                        } else if let Variant::String(body) = &p.value {
                            out.methods.push(MethodDef {
                                name: p.name.clone(),
                                params: Vec::new(),
                                return_type: None,
                                body: body.clone(),
                                is_static: false,
                            });
                        } else if let Some(d) = p.value.as_dict() {
                            let name = p.name.clone();
                            let params = match d.get("params") {
                                None | Some(Variant::Nil) => Vec::new(),
                                Some(v) => params_from_variant(v, &format!("method {name}"))?,
                            };
                            let return_type = d
                                .get("return_type")
                                .and_then(Variant::as_str)
                                .map(str::to_string);
                            let body = d
                                .get("body")
                                .and_then(Variant::as_str)
                                .unwrap_or("")
                                .to_string();
                            let is_static = d
                                .get("is_static")
                                .and_then(Variant::as_bool)
                                .unwrap_or(false);
                            out.methods.push(MethodDef {
                                name,
                                params,
                                return_type,
                                body,
                                is_static,
                            });
                        }
                    }
                }
                other => {
                    return Err(format!("seção desconhecida no script: [{other}]"));
                }
            }
        }
        if main.attr_str("uid").is_none() {
            out.uid = out.structural_uid();
        }
        out.validate()?;
        Ok(out)
    }

    pub fn to_text(&self) -> Result<String, String> {
        self.validate()?;
        let mut doc = Document::default();
        let mut main = Section::with_attrs(
            "tscript",
            vec![
                Property::new("format", Variant::Int(i64::from(VERSION))),
                Property::new("uid", Variant::String(self.uid.to_string())),
            ],
        );
        main.properties.push(Property::new(
            "extends",
            match &self.extends {
                Some(e) => Variant::String(e.clone()),
                None => Variant::Nil,
            },
        ));
        main.properties.push(Property::new(
            "class_name",
            match &self.class_name {
                Some(c) => Variant::String(c.clone()),
                None => Variant::Nil,
            },
        ));
        main.properties
            .push(Property::new("signals", signals_to_variant(&self.signals)));
        main.properties
            .push(Property::new("exports", exports_to_variant(&self.exports)));
        for (k, v) in &self.extra {
            main.properties.push(Property::new(k.clone(), v.clone()));
        }
        doc.sections.push(main);
        for m in &self.methods {
            let mut sec = Section::with_attrs(
                "method",
                vec![Property::new("name", Variant::String(m.name.clone()))],
            );
            if m.is_static {
                sec.attrs.push(Property::new("static", Variant::Bool(true)));
            }
            if let Some(r) = &m.return_type {
                sec.attrs
                    .push(Property::new("return_type", Variant::String(r.clone())));
            }
            sec.properties
                .push(Property::new("params", params_to_variant(&m.params)));
            sec.properties
                .push(Property::new("body", Variant::String(m.body.clone())));
            doc.sections.push(sec);
        }
        Ok(doc.format())
    }

    pub fn load(path: &Path) -> Result<ScriptDoc, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("não consegui ler o script {}: {e}", path.display()))?;
        let trimmed = text.trim_start();
        let doc = if trimmed.starts_with('{') {
            let mut d: ScriptDoc = serde_json::from_str(&text)
                .map_err(|e| format!("script inválido em {}: {e}", path.display()))?;
            if !text.contains("\"uid\"") {
                d.uid = Uid::from_seed("script", &path.to_string_lossy());
            }
            d
        } else if trimmed.starts_with("[tscript") {
            ScriptDoc::from_text(&text)
                .map_err(|e| format!("script inválido em {}: {e}", path.display()))?
        } else if trimmed.starts_with('[') {
            return Err(format!(
                "script inválido em {}: esperado [tscript ...] ou GDScript legado",
                path.display()
            ));
        } else {
            let mut d = ScriptDoc::parse_source(&text)
                .map_err(|e| format!("script inválido em {}: {e}", path.display()))?;
            d.uid = Uid::from_seed("script", &path.to_string_lossy());
            d
        };
        doc.validate()?;
        Ok(doc)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = self.to_text()?;
        write_atomic(path, &text)
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    pub fn from_json(text: &str) -> Result<ScriptDoc, String> {
        let mut d: ScriptDoc =
            serde_json::from_str(text).map_err(|e| format!("script inválido: {e}"))?;
        if !text.contains("\"uid\"") {
            d.uid = d.structural_uid();
        }
        d.validate()?;
        Ok(d)
    }

    /// Interoperabilidade com `ResourceDoc` (tipo `Script`).
    pub fn to_resource_doc(&self) -> ResourceDoc {
        let mut doc = ResourceDoc {
            uid: self.uid.clone(),
            type_: "Script".to_string(),
            ..ResourceDoc::default()
        };
        doc.set("source", Variant::String(self.to_source()));
        if let Some(e) = &self.extends {
            doc.set("extends", Variant::String(e.clone()));
        }
        if let Some(c) = &self.class_name {
            doc.set("class_name", Variant::String(c.clone()));
        }
        doc
    }

    pub fn from_resource_doc(doc: &ResourceDoc) -> Result<ScriptDoc, String> {
        if doc.type_ != "Script" && doc.type_ != "GDScript" {
            return Err(format!("recurso não é um Script (type={:?})", doc.type_));
        }
        let Some(Variant::String(source)) = doc.get("source") else {
            return Err("ResourceDoc Script sem propriedade source".into());
        };
        let mut s = ScriptDoc::parse_source(source).map_err(|e| e.to_string())?;
        s.uid = doc.uid.clone();
        s.validate()?;
        Ok(s)
    }
}

fn is_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn keyword_rest<'a>(line: &'a str, kw: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(kw)?;
    if rest.is_empty() {
        return Some(rest);
    }
    let Some(first) = rest.chars().next() else {
        return Some(rest);
    };
    if first.is_whitespace() || first == '(' || first == ':' {
        Some(rest)
    } else {
        None
    }
}

fn strip_comment(s: &str) -> &str {
    let mut in_str: Option<char> = None;
    let mut esc = false;
    let mut byte_idx = s.len();
    for (i, c) in s.char_indices() {
        if let Some(q) = in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == q {
                in_str = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => in_str = Some(c),
            '#' => {
                byte_idx = i;
                break;
            }
            _ => {}
        }
    }
    &s[..byte_idx]
}

fn split_top_level(s: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut in_str: Option<char> = None;
    let mut esc = false;
    for c in s.chars() {
        if let Some(q) = in_str {
            cur.push(c);
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == q {
                in_str = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => {
                in_str = Some(c);
                cur.push(c);
            }
            '(' | '[' | '{' => {
                depth += 1;
                cur.push(c);
            }
            ')' | ']' | '}' => {
                depth -= 1;
                cur.push(c);
            }
            c if c == sep && depth == 0 => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() || !out.is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

fn split_first_top_level(s: &str, sep: char) -> Option<(&str, &str)> {
    let mut depth = 0i32;
    let mut in_str: Option<char> = None;
    let mut esc = false;
    for (i, c) in s.char_indices() {
        if let Some(q) = in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == q {
                in_str = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => in_str = Some(c),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            c if c == sep && depth == 0 => return Some((&s[..i], &s[i + c.len_utf8()..])),
            _ => {}
        }
    }
    None
}

fn parse_params_list(inner: &str) -> Result<Vec<(String, Option<String>)>, String> {
    let inner = inner.trim();
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for part in split_top_level(inner, ',') {
        if part.trim().is_empty() {
            continue;
        }
        let part = part.trim();
        let left = match split_first_top_level(part, '=') {
            Some((l, _r)) => l.trim(),
            None => part,
        };
        let (name, ty) = match split_first_top_level(left, ':') {
            Some((n, t)) => {
                let n = n.trim();
                let t = t.trim();
                (
                    n.to_string(),
                    if t.is_empty() {
                        None
                    } else {
                        Some(t.to_string())
                    },
                )
            }
            None => (left.trim().to_string(), None),
        };
        if !is_identifier(&name) {
            return Err(format!("parâmetro inválido: {part:?}"));
        }
        out.push((name, ty));
    }
    Ok(out)
}

fn parse_call_signature(s: &str) -> Result<(String, Vec<(String, Option<String>)>), String> {
    let s = s.trim();
    let Some(paren) = s.find('(') else {
        if !is_identifier(s) {
            return Err(format!("assinatura inválida: {s:?}"));
        }
        return Ok((s.to_string(), Vec::new()));
    };
    let name = s[..paren].trim();
    if !is_identifier(name) {
        return Err(format!("nome inválido: {name:?}"));
    }
    let rest = &s[paren + 1..];
    let close = rest
        .find(')')
        .ok_or_else(|| format!("{name}: parêntese ')' ausente"))?;
    let params = parse_params_list(&rest[..close])?;
    Ok((name.to_string(), params))
}

fn parse_func_signature(
    s: &str,
) -> Result<(String, Vec<(String, Option<String>)>, Option<String>), String> {
    let s = s.trim();
    let Some(paren) = s.find('(') else {
        return Err(format!("função sem '(' na assinatura: {s:?}"));
    };
    let name = s[..paren].trim();
    if !is_identifier(name) {
        return Err(format!("nome de função inválido: {name:?}"));
    }
    let mut depth = 0i32;
    let mut in_str: Option<char> = None;
    let mut esc = false;
    let mut close_idx = None;
    for (i, c) in s[paren..].char_indices() {
        let abs = paren + i;
        if let Some(q) = in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == q {
                in_str = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => in_str = Some(c),
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    close_idx = Some(abs);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close_idx.ok_or_else(|| format!("{name}: parêntese ')' ausente"))?;
    let inner = &s[paren + 1..close];
    let params = parse_params_list(inner)?;
    let rest = s[close + 1..].trim();
    let Some(rest) = rest.strip_suffix(':') else {
        return Err(format!("{name}: assinatura de função sem ':' no fim"));
    };
    let rest = rest.trim();
    let return_type = if rest.is_empty() {
        None
    } else if let Some(r) = rest.strip_prefix("->") {
        let r = r.trim();
        if r.is_empty() {
            return Err(format!("{name}: return_type vazio depois de ->"));
        }
        Some(r.to_string())
    } else {
        return Err(format!("{name}: esperava '-> Tipo' ou ':' na assinatura"));
    };
    Ok((name.to_string(), params, return_type))
}

fn parse_export_line(code: &str) -> Result<ExportDef, (usize, String)> {
    // encontra `var` fora de parênteses/strings
    let mut depth = 0i32;
    let mut in_str: Option<char> = None;
    let mut esc = false;
    let mut var_pos = None;
    for (i, c) in code.char_indices() {
        if let Some(q) = in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == q {
                in_str = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => in_str = Some(c),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 && code[i..].starts_with("var") {
            let before_ok = i == 0
                || code[..i]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_whitespace);
            let after = i + 3;
            let after_ok = after >= code.len()
                || code[after..]
                    .chars()
                    .next()
                    .is_some_and(char::is_whitespace);
            if before_ok && after_ok {
                var_pos = Some(i);
                break;
            }
        }
    }
    let Some(pos) = var_pos else {
        return Err((
            1,
            "export espera `var` depois da anotação (ex.: @export var nome: int = 1)".into(),
        ));
    };
    let hint_raw = code[..pos].trim();
    if !hint_raw.starts_with("@export") {
        return Err((1, format!("anotação de export desconhecida: {hint_raw:?}")));
    }
    let hint = if hint_raw == "@export" {
        None
    } else {
        Some(hint_raw.to_string())
    };
    let decl = code[pos + 3..].trim();
    let decl = strip_comment(decl).trim();
    if decl.is_empty() {
        return Err((pos + 1, "export sem nome de variável".into()));
    }
    let name_len = decl
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .map(char::len_utf8)
        .sum::<usize>();
    let name = &decl[..name_len];
    if !is_identifier(name) {
        return Err((pos + 1, format!("nome inválido em export: {decl:?}")));
    }
    let rest = decl[name_len..].trim_start();
    let (type_part, default_part) = match rest.split_once('=') {
        Some((l, r)) => (l.trim(), Some(r.trim())),
        None => (rest.trim(), None),
    };
    let type_ = if type_part.is_empty() {
        "Variant".to_string()
    } else if let Some(t) = type_part.strip_prefix(':') {
        let t = t.trim();
        if t.is_empty() {
            return Err((pos + 1, format!("export {name}: tipo vazio")));
        }
        t.to_string()
    } else {
        return Err((
            pos + 1,
            format!("export {name}: esperava ':' antes do tipo, veio {type_part:?}"),
        ));
    };
    let default = match default_part {
        None => None,
        Some(raw) => {
            if raw.is_empty() {
                return Err((pos + 1, format!("export {name}: valor padrão vazio")));
            }
            let v = Variant::parse(raw).map_err(|e| (pos + 1, format!("export {name}: {e}")))?;
            Some(v)
        }
    };
    Ok(ExportDef {
        name: name.to_string(),
        type_,
        default,
        hint,
    })
}

fn dedent_body(lines: &[&str]) -> String {
    let min_indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.chars().take_while(|c| *c == ' ' || *c == '\t').count())
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|l| {
            if l.trim().is_empty() {
                String::new()
            } else {
                l.chars().skip(min_indent).collect::<String>()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn format_params_source(params: &[(String, Option<String>)]) -> String {
    let inner = params
        .iter()
        .map(|(n, t)| match t {
            Some(t) => format!("{n}: {t}"),
            None => n.clone(),
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("({inner})")
}

fn param_to_variant(p: &(String, Option<String>)) -> Variant {
    let mut map = BTreeMap::new();
    map.insert("name".into(), Variant::String(p.0.clone()));
    if let Some(t) = &p.1 {
        map.insert("type".into(), Variant::String(t.clone()));
    }
    Variant::Dictionary(map)
}

fn params_to_variant(params: &[(String, Option<String>)]) -> Variant {
    Variant::Array(params.iter().map(param_to_variant).collect())
}

fn params_from_variant(v: &Variant, ctx: &str) -> Result<Vec<(String, Option<String>)>, String> {
    let Variant::Array(items) = v else {
        return Err(format!(
            "{ctx}: params deve ser Array, veio {}",
            v.type_name()
        ));
    };
    let mut out = Vec::new();
    for item in items {
        match item {
            Variant::Dictionary(d) => {
                let name = d
                    .get("name")
                    .and_then(Variant::as_str)
                    .ok_or_else(|| format!("{ctx}: parâmetro sem name"))?
                    .to_string();
                let ty = match d.get("type") {
                    None | Some(Variant::Nil) => None,
                    Some(Variant::String(s)) => Some(s.clone()),
                    Some(outro) => {
                        return Err(format!(
                            "{ctx}: type do parâmetro {name} deve ser String, veio {}",
                            outro.type_name()
                        ))
                    }
                };
                out.push((name, ty));
            }
            Variant::Array(pair) if !pair.is_empty() && pair.len() <= 2 => {
                let name = pair[0]
                    .as_str()
                    .ok_or_else(|| format!("{ctx}: parâmetro sem nome string"))?
                    .to_string();
                let ty = pair.get(1).and_then(|v| match v {
                    Variant::Nil => None,
                    Variant::String(s) => Some(s.clone()),
                    _ => None,
                });
                out.push((name, ty));
            }
            Variant::String(s) => {
                let (n, t) = match s.split_once(':') {
                    Some((n, t)) => (n.trim().to_string(), Some(t.trim().to_string())),
                    None => (s.trim().to_string(), None),
                };
                out.push((n, t));
            }
            outro => return Err(format!("{ctx}: parâmetro inválido ({})", outro.type_name())),
        }
    }
    Ok(out)
}

fn signals_to_variant(signals: &[SignalDef]) -> Variant {
    Variant::Array(
        signals
            .iter()
            .map(|s| {
                let mut map = BTreeMap::new();
                map.insert("name".into(), Variant::String(s.name.clone()));
                map.insert("params".into(), params_to_variant(&s.params));
                Variant::Dictionary(map)
            })
            .collect(),
    )
}

fn signals_from_variant(v: &Variant) -> Result<Vec<SignalDef>, String> {
    let Variant::Array(items) = v else {
        return Err(format!("signals deve ser Array, veio {}", v.type_name()));
    };
    let mut out = Vec::new();
    for item in items {
        let d = item
            .as_dict()
            .ok_or_else(|| format!("signal deve ser Dictionary, veio {}", item.type_name()))?;
        let name = d
            .get("name")
            .and_then(Variant::as_str)
            .ok_or_else(|| "signal sem name".to_string())?
            .to_string();
        let params = match d.get("params") {
            None | Some(Variant::Nil) => Vec::new(),
            Some(v) => params_from_variant(v, &format!("signal {name}"))?,
        };
        out.push(SignalDef { name, params });
    }
    Ok(out)
}

fn exports_to_variant(exports: &[ExportDef]) -> Variant {
    Variant::Array(
        exports
            .iter()
            .map(|e| {
                let mut map = BTreeMap::new();
                map.insert("name".into(), Variant::String(e.name.clone()));
                map.insert("type".into(), Variant::String(e.type_.clone()));
                if let Some(d) = &e.default {
                    map.insert("default".into(), d.clone());
                }
                if let Some(h) = &e.hint {
                    map.insert("hint".into(), Variant::String(h.clone()));
                }
                Variant::Dictionary(map)
            })
            .collect(),
    )
}

fn exports_from_variant(v: &Variant) -> Result<Vec<ExportDef>, String> {
    let Variant::Array(items) = v else {
        return Err(format!("exports deve ser Array, veio {}", v.type_name()));
    };
    let mut out = Vec::new();
    for item in items {
        let d = item
            .as_dict()
            .ok_or_else(|| format!("export deve ser Dictionary, veio {}", item.type_name()))?;
        let name = d
            .get("name")
            .and_then(Variant::as_str)
            .ok_or_else(|| "export sem name".to_string())?
            .to_string();
        let type_ = d
            .get("type")
            .and_then(Variant::as_str)
            .unwrap_or("Variant")
            .to_string();
        let default = d.get("default").cloned();
        let hint = match d.get("hint") {
            None | Some(Variant::Nil) => None,
            Some(Variant::String(s)) => Some(s.clone()),
            Some(outro) => {
                return Err(format!(
                    "export {name}: hint deve ser String, veio {}",
                    outro.type_name()
                ))
            }
        };
        out.push(ExportDef {
            name,
            type_,
            default,
            hint,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FONTE: &str = r#"extends Node3D
class_name Player

signal morreu(motivo: String, dano)
@export var vida: int = 100
@export_range(0.0, 10.0) var velocidade: float = 5.5

var extra_legado = 1

func _ready() -> void:
	# comentário do corpo
	print("oi")

func dano(qtd: float) -> int:
	return qtd * 2

static func helper() -> bool:
	return true
"#;

    #[test]
    fn parse_source_completo_e_roundtrip() {
        let doc = ScriptDoc::parse_source(FONTE).unwrap();
        assert_eq!(doc.extends.as_deref(), Some("Node3D"));
        assert_eq!(doc.class_name.as_deref(), Some("Player"));
        assert_eq!(doc.signals.len(), 1);
        assert_eq!(doc.signals[0].name, "morreu");
        assert_eq!(
            doc.signals[0].params,
            vec![
                ("motivo".to_string(), Some("String".to_string())),
                ("dano".to_string(), None),
            ]
        );
        assert_eq!(doc.exports.len(), 2);
        assert_eq!(doc.exports[0].name, "vida");
        assert_eq!(doc.exports[0].type_, "int");
        assert_eq!(doc.exports[0].default, Some(Variant::Int(100)));
        assert_eq!(
            doc.exports[1].hint.as_deref(),
            Some("@export_range(0.0, 10.0)")
        );
        assert_eq!(doc.exports[1].default, Some(Variant::Float(5.5)));
        assert_eq!(doc.methods.len(), 3);
        assert_eq!(doc.methods[0].name, "_ready");
        assert_eq!(doc.methods[0].return_type.as_deref(), Some("void"));
        assert!(doc.methods[0].body.contains("# comentário do corpo"));
        assert_eq!(doc.methods[1].params.len(), 1);
        assert_eq!(doc.methods[1].return_type.as_deref(), Some("int"));
        assert!(doc.methods[2].is_static);
        assert!(doc.extra.contains_key("decl:var:extra_legado"));

        let source2 = doc.to_source();
        let doc2 = ScriptDoc::parse_source(&source2).unwrap();
        assert_eq!(doc2, doc, "fonte:\n{source2}");

        let text = doc.to_text().unwrap();
        assert!(text.starts_with("[tscript format=1 uid=\"uid://"));
        assert!(text.contains("extends = \"Node3D\""));
        assert!(text.contains("class_name = \"Player\""));
        assert!(text.contains("signals = ["));
        assert!(text.contains("exports = ["));
        let back = ScriptDoc::from_text(&text).unwrap();
        assert_eq!(back, doc);
        assert_eq!(back.to_text().unwrap(), text);
    }

    #[test]
    fn erro_de_sintaxe_com_linha() {
        let err = ScriptDoc::parse_source("extends Node3D\nfunc quebrado(\n").unwrap_err();
        assert_eq!(err.line, 2);
        assert!(err.to_string().contains("linha 2"), "{err}");
        let err = ScriptDoc::parse_source("extends\n").unwrap_err();
        assert_eq!(err.line, 1);
        let err = ScriptDoc::parse_source("@export var : int = 1\n").unwrap_err();
        assert_eq!(err.line, 1);
        let err = ScriptDoc::parse_source("coisa estranha\n").unwrap_err();
        assert_eq!(err.line, 1);
        let err = ScriptDoc::parse_source("func f():\n\tprint(1)\nfunc g(:\n").unwrap_err();
        assert_eq!(err.line, 3);
    }

    #[test]
    fn migracao_gd_load_e_save_texto() {
        let d = tempfile::tempdir().unwrap();
        let gd = d.path().join("player.gd");
        std::fs::write(
            &gd,
            "extends CharacterBody3D\n\nfunc _physics_process(delta):\n\tmove()\n",
        )
        .unwrap();
        let doc = ScriptDoc::load(&gd).unwrap();
        assert_eq!(doc.extends.as_deref(), Some("CharacterBody3D"));
        assert_eq!(doc.methods.len(), 1);
        assert_eq!(doc.methods[0].params[0].0, "delta");
        let out = d.path().join("player.tscript");
        doc.save(&out).unwrap();
        let txt = std::fs::read_to_string(&out).unwrap();
        assert!(txt.starts_with("[tscript "));
        let back = ScriptDoc::load(&out).unwrap();
        assert_eq!(back, doc);
    }

    #[test]
    fn interoperabilidade_com_resource_doc() {
        let doc = ScriptDoc::parse_source(FONTE).unwrap();
        let rd = doc.to_resource_doc();
        assert_eq!(rd.type_, "Script");
        assert_eq!(rd.uid, doc.uid);
        let back = ScriptDoc::from_resource_doc(&rd).unwrap();
        assert_eq!(back, doc);
        let mut outro = ResourceDoc::new("Material");
        assert!(ScriptDoc::from_resource_doc(&outro).is_err());
        outro.type_ = "Script".into();
        let _ = from_res_path("x");
        assert!(ScriptDoc::from_resource_doc(&outro).is_err());
    }
}
