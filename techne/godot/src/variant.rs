//! Valores (Variant) do texto do Godot 4: leitura e escrita.
//!
//! O parser entende os literais que aparecem em `project.godot`, `.tscn` e
//! `.tres`: strings com escapes, números, bool, `Vector2/3/4`, `Color`,
//! `Transform3D`, `NodePath`, `ExtResource("id")`, `SubResource("id")`,
//! `Packed*Array`, arrays, dicionários e chamadas genéricas. O que não for
//! reconhecido vira [`Variant::Raw`] com o texto original, para não perder
//! dados no roundtrip.

use std::fmt::Write as _;

/// Valor tipado do texto do Godot.
#[derive(Clone, Debug, PartialEq)]
pub enum Variant {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
    StringName(String),
    NodePath(String),
    Ident(String),
    Vector2([f32; 2]),
    Vector2i([i32; 2]),
    Vector3([f32; 3]),
    Vector3i([i32; 3]),
    Vector4([f32; 4]),
    Quaternion([f32; 4]),
    Color([f32; 4]),
    Transform3D([f32; 12]),
    Transform2D([f32; 6]),
    Rect2([f32; 4]),
    Aabb([f32; 6]),
    ExtResource(String),
    SubResource(String),
    PackedStringArray(Vec<String>),
    PackedInt32Array(Vec<i64>),
    PackedFloat32Array(Vec<f64>),
    PackedVector3Array(Vec<[f32; 3]>),
    Array(Vec<Variant>),
    Dictionary(Vec<(Variant, Variant)>),
    Call { nome: String, args: Vec<Variant> },
    Raw(String),
}

impl Variant {
    /// Analisa um valor completo; espaços em volta são aceitos.
    pub fn analisar(texto: &str) -> Result<Variant, String> {
        let (valor, consumido) = Self::analisar_prefixo(texto)?;
        if texto[consumido..].trim().is_empty() {
            Ok(valor)
        } else {
            Err(format!(
                "sobrou texto após o valor: {:?}",
                &texto[consumido..]
            ))
        }
    }

    /// Analisa um valor no começo do texto e devolve quantos bytes consumiu.
    pub fn analisar_prefixo(texto: &str) -> Result<(Variant, usize), String> {
        let mut p = Analisador { texto, pos: 0 };
        let valor = p.valor()?;
        Ok((valor, p.pos))
    }

    /// Serializa para o formato de texto do Godot.
    pub fn to_godot(&self) -> String {
        let mut s = String::new();
        self.escrever(&mut s);
        s
    }

    fn escrever(&self, s: &mut String) {
        match self {
            Variant::Null => s.push_str("null"),
            Variant::Bool(b) => s.push_str(if *b { "true" } else { "false" }),
            Variant::Int(i) => {
                let _ = write!(s, "{i}");
            }
            Variant::Float(f) => s.push_str(&formatar_f64(*f)),
            Variant::String(t) => escrever_string(s, t),
            Variant::StringName(t) => {
                s.push('&');
                escrever_string(s, t);
            }
            Variant::NodePath(t) => {
                s.push_str("NodePath(");
                escrever_string(s, t);
                s.push(')');
            }
            Variant::Ident(t) => s.push_str(t),
            Variant::Vector2(v) => {
                s.push_str("Vector2(");
                escrever_f32_lista(s, v);
                s.push(')');
            }
            Variant::Vector2i(v) => {
                let _ = write!(s, "Vector2i({}, {})", v[0], v[1]);
            }
            Variant::Vector3(v) => {
                s.push_str("Vector3(");
                escrever_f32_lista(s, v);
                s.push(')');
            }
            Variant::Vector3i(v) => {
                let _ = write!(s, "Vector3i({}, {}, {})", v[0], v[1], v[2]);
            }
            Variant::Vector4(v) => {
                s.push_str("Vector4(");
                escrever_f32_lista(s, v);
                s.push(')');
            }
            Variant::Quaternion(q) => {
                s.push_str("Quaternion(");
                escrever_f32_lista(s, q);
                s.push(')');
            }
            Variant::Color(c) => {
                s.push_str("Color(");
                escrever_f32_lista(s, c);
                s.push(')');
            }
            Variant::Transform3D(t) => {
                s.push_str("Transform3D(");
                escrever_f32_lista(s, t);
                s.push(')');
            }
            Variant::Transform2D(t) => {
                s.push_str("Transform2D(");
                escrever_f32_lista(s, t);
                s.push(')');
            }
            Variant::Rect2(r) => {
                s.push_str("Rect2(");
                escrever_f32_lista(s, r);
                s.push(')');
            }
            Variant::Aabb(a) => {
                s.push_str("AABB(");
                escrever_f32_lista(s, a);
                s.push(')');
            }
            Variant::ExtResource(id) => {
                s.push_str("ExtResource(");
                escrever_string(s, id);
                s.push(')');
            }
            Variant::SubResource(id) => {
                s.push_str("SubResource(");
                escrever_string(s, id);
                s.push(')');
            }
            Variant::PackedStringArray(itens) => {
                s.push_str("PackedStringArray(");
                for (i, item) in itens.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    escrever_string(s, item);
                }
                s.push(')');
            }
            Variant::PackedInt32Array(itens) => {
                s.push_str("PackedInt32Array(");
                for (i, item) in itens.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    let _ = write!(s, "{item}");
                }
                s.push(')');
            }
            Variant::PackedFloat32Array(itens) => {
                s.push_str("PackedFloat32Array(");
                for (i, item) in itens.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    s.push_str(&formatar_f64(*item));
                }
                s.push(')');
            }
            Variant::PackedVector3Array(itens) => {
                s.push_str("PackedVector3Array(");
                for (i, item) in itens.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    s.push_str("Vector3(");
                    escrever_f32_lista(s, item);
                    s.push(')');
                }
                s.push(')');
            }
            Variant::Array(itens) => {
                s.push('[');
                for (i, item) in itens.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    item.escrever(s);
                }
                s.push(']');
            }
            Variant::Dictionary(itens) => {
                s.push('{');
                for (i, (k, v)) in itens.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    k.escrever(s);
                    s.push_str(": ");
                    v.escrever(s);
                }
                s.push('}');
            }
            Variant::Call { nome, args } => {
                s.push_str(nome);
                s.push('(');
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    arg.escrever(s);
                }
                s.push(')');
            }
            Variant::Raw(texto) => s.push_str(texto),
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Variant::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Variant::Int(i) => Some(*i),
            Variant::Float(f) => Some(*f as i64),
            _ => None,
        }
    }

    pub fn as_f32(&self) -> Option<f32> {
        match self {
            Variant::Int(i) => Some(*i as f32),
            Variant::Float(f) => Some(*f as f32),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Variant::Int(i) => Some(*i as f64),
            Variant::Float(f) => Some(*f),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Variant::String(t) | Variant::StringName(t) | Variant::NodePath(t) => Some(t),
            _ => None,
        }
    }

    pub fn as_ext_id(&self) -> Option<&str> {
        match self {
            Variant::ExtResource(id) => Some(id),
            _ => None,
        }
    }

    pub fn as_sub_id(&self) -> Option<&str> {
        match self {
            Variant::SubResource(id) => Some(id),
            _ => None,
        }
    }

    pub fn as_vec2(&self) -> Option<[f32; 2]> {
        match self {
            Variant::Vector2(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_vec3(&self) -> Option<[f32; 3]> {
        match self {
            Variant::Vector3(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_color(&self) -> Option<[f32; 4]> {
        match self {
            Variant::Color(c) => Some(*c),
            _ => None,
        }
    }

    pub fn as_transform3d(&self) -> Option<[f32; 12]> {
        match self {
            Variant::Transform3D(t) => Some(*t),
            _ => None,
        }
    }

    pub fn as_quaternion(&self) -> Option<[f32; 4]> {
        match self {
            Variant::Quaternion(q) => Some(*q),
            _ => None,
        }
    }

    pub fn as_packed_string_array(&self) -> Option<&[String]> {
        match self {
            Variant::PackedStringArray(itens) => Some(itens),
            _ => None,
        }
    }
}

/// Formata um `f32` de forma aceita pelo parser do Godot.
pub fn formatar_f32(v: f32) -> String {
    if v.is_nan() {
        return "nan".to_string();
    }
    if v.is_infinite() {
        return if v.is_sign_negative() {
            "-inf".to_string()
        } else {
            "inf".to_string()
        };
    }
    let mut s = format!("{v}");
    if !s.contains('.') && !s.contains('e') && !s.contains('E') {
        s.push_str(".0");
    }
    s
}

/// Formata um `f64` de forma aceita pelo parser do Godot.
pub fn formatar_f64(v: f64) -> String {
    if v.is_nan() {
        return "nan".to_string();
    }
    if v.is_infinite() {
        return if v.is_sign_negative() {
            "-inf".to_string()
        } else {
            "inf".to_string()
        };
    }
    let mut s = format!("{v}");
    if !s.contains('.') && !s.contains('e') && !s.contains('E') {
        s.push_str(".0");
    }
    s
}

/// Escreve uma string entre aspas com os escapes do Godot.
pub fn escrever_string(saida: &mut String, texto: &str) {
    saida.push('"');
    for c in texto.chars() {
        match c {
            '"' => saida.push_str("\\\""),
            '\\' => saida.push_str("\\\\"),
            '\n' => saida.push_str("\\n"),
            '\r' => saida.push_str("\\r"),
            '\t' => saida.push_str("\\t"),
            '\u{08}' => saida.push_str("\\b"),
            '\u{0c}' => saida.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                let _ = write!(saida, "\\u{:04x}", c as u32);
            }
            c => saida.push(c),
        }
    }
    saida.push('"');
}

/// String já com aspas e escapes do Godot.
pub fn string_godot(texto: &str) -> String {
    let mut s = String::new();
    escrever_string(&mut s, texto);
    s
}

fn escrever_f32_lista(s: &mut String, itens: &[f32]) {
    for (i, item) in itens.iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        s.push_str(&formatar_f32(*item));
    }
}

fn numero_f32(v: &Variant) -> Result<f32, String> {
    v.as_f32()
        .ok_or_else(|| format!("esperava número, veio {v:?}"))
}

fn numero_i64(v: &Variant) -> Result<i64, String> {
    match v {
        Variant::Int(i) => Ok(*i),
        Variant::Float(f) => Ok(*f as i64),
        _ => Err(format!("esperava inteiro, veio {v:?}")),
    }
}

fn texto_de_id(v: &Variant) -> Result<String, String> {
    match v {
        Variant::String(t) | Variant::StringName(t) | Variant::Ident(t) => Ok(t.clone()),
        Variant::Int(i) => Ok(i.to_string()),
        _ => Err(format!("esperava id de recurso, veio {v:?}")),
    }
}

fn texto_simples(v: &Variant) -> Result<String, String> {
    match v {
        Variant::String(t) | Variant::StringName(t) | Variant::Ident(t) => Ok(t.clone()),
        _ => Err(format!("esperava string, veio {v:?}")),
    }
}

struct Analisador<'a> {
    texto: &'a str,
    pos: usize,
}

impl<'a> Analisador<'a> {
    fn resto(&self) -> &'a str {
        &self.texto[self.pos..]
    }

    fn espiar(&self) -> Option<char> {
        self.resto().chars().next()
    }

    fn avancar(&mut self) -> Option<char> {
        let c = self.espiar()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn consumir(&mut self, esperado: char) -> bool {
        if self.espiar() == Some(esperado) {
            self.pos += esperado.len_utf8();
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

    fn valor(&mut self) -> Result<Variant, String> {
        self.pular_espacos();
        let c = self.espiar().ok_or_else(|| "valor vazio".to_string())?;
        match c {
            '"' => Ok(Variant::String(self.ler_string()?)),
            '&' if self.resto().starts_with("&\"") => {
                self.pos += 1;
                Ok(Variant::StringName(self.ler_string()?))
            }
            '^' if self.resto().starts_with("^\"") => {
                self.pos += 1;
                Ok(Variant::NodePath(self.ler_string()?))
            }
            '[' => self.ler_array(),
            '{' => self.ler_dicionario(),
            '-' | '+' | '.' => self.ler_numero(),
            c if c.is_ascii_digit() => self.ler_numero(),
            c if c.is_alphabetic() || c == '_' => self.ler_identificador(),
            outro => Err(format!(
                "caractere inesperado {outro:?} em {:?}",
                self.resto()
            )),
        }
    }

    fn ler_string(&mut self) -> Result<String, String> {
        if !self.consumir('"') {
            return Err("esperava aspas".to_string());
        }
        let mut s = String::new();
        loop {
            let c = self
                .avancar()
                .ok_or_else(|| "string sem fechamento".to_string())?;
            match c {
                '"' => return Ok(s),
                '\\' => {
                    let esc = self
                        .avancar()
                        .ok_or_else(|| "escape sem fechamento".to_string())?;
                    match esc {
                        'n' => s.push('\n'),
                        'r' => s.push('\r'),
                        't' => s.push('\t'),
                        'b' => s.push('\u{08}'),
                        'f' => s.push('\u{0c}'),
                        '"' => s.push('"'),
                        '\\' => s.push('\\'),
                        '/' => s.push('/'),
                        'u' | 'U' => {
                            let mut hex = String::new();
                            for _ in 0..4 {
                                let d = self
                                    .avancar()
                                    .ok_or_else(|| "escape unicode incompleto".to_string())?;
                                hex.push(d);
                            }
                            let codigo = u32::from_str_radix(&hex, 16)
                                .map_err(|_| format!("escape unicode inválido: {hex}"))?;
                            let ch = char::from_u32(codigo)
                                .ok_or_else(|| format!("escape unicode inválido: {hex}"))?;
                            s.push(ch);
                        }
                        outro => s.push(outro),
                    }
                }
                c => s.push(c),
            }
        }
    }

    fn ler_numero(&mut self) -> Result<Variant, String> {
        let inicio = self.pos;
        if self.espiar() == Some('-') || self.espiar() == Some('+') {
            self.avancar();
        }
        let sinal = &self.texto[inicio..self.pos];
        if self.resto().starts_with("inf") {
            self.pos += 3;
            return Ok(Variant::Float(if sinal == "-" {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            }));
        }
        if self.resto().starts_with("nan") {
            self.pos += 3;
            return Ok(Variant::Float(f64::NAN));
        }
        let mut tem_ponto_ou_exp = false;
        let mut anterior = '\0';
        while let Some(c) = self.espiar() {
            let aceita = match c {
                '0'..='9' | '.' => true,
                'e' | 'E' => true,
                '+' | '-' => anterior == 'e' || anterior == 'E',
                _ => false,
            };
            if !aceita {
                break;
            }
            if c == '.' || c == 'e' || c == 'E' {
                tem_ponto_ou_exp = true;
            }
            anterior = c;
            self.avancar();
        }
        let token = &self.texto[inicio..self.pos];
        if token.is_empty() || token == "-" || token == "+" || token == "." {
            return Err(format!("número inválido perto de {:?}", self.resto()));
        }
        if tem_ponto_ou_exp {
            let f: f64 = token
                .parse()
                .map_err(|_| format!("número inválido: {token}"))?;
            Ok(Variant::Float(f))
        } else {
            match token.parse::<i64>() {
                Ok(i) => Ok(Variant::Int(i)),
                Err(_) => {
                    let f: f64 = token
                        .parse()
                        .map_err(|_| format!("número inválido: {token}"))?;
                    Ok(Variant::Float(f))
                }
            }
        }
    }

    fn ler_array(&mut self) -> Result<Variant, String> {
        self.consumir('[');
        let mut itens = Vec::new();
        loop {
            self.pular_espacos();
            if self.consumir(']') {
                break;
            }
            itens.push(self.valor()?);
            self.pular_espacos();
            if self.consumir(',') {
                self.pular_espacos();
                if self.consumir(']') {
                    break;
                }
            } else if self.consumir(']') {
                break;
            } else {
                return Err(format!("esperava ',' ou ']' em {:?}", self.resto()));
            }
        }
        Ok(Variant::Array(itens))
    }

    fn ler_dicionario(&mut self) -> Result<Variant, String> {
        self.consumir('{');
        let mut itens = Vec::new();
        loop {
            self.pular_espacos();
            if self.consumir('}') {
                break;
            }
            let chave = self.valor()?;
            self.pular_espacos();
            if !self.consumir(':') {
                return Err(format!("esperava ':' em {:?}", self.resto()));
            }
            let valor = self.valor()?;
            itens.push((chave, valor));
            self.pular_espacos();
            if self.consumir(',') {
                self.pular_espacos();
                if self.consumir('}') {
                    break;
                }
            } else if self.consumir('}') {
                break;
            } else {
                return Err(format!("esperava ',' ou '}}' em {:?}", self.resto()));
            }
        }
        Ok(Variant::Dictionary(itens))
    }

    fn ler_identificador(&mut self) -> Result<Variant, String> {
        let inicio = self.pos;
        while let Some(c) = self.espiar() {
            if c.is_ascii_alphanumeric() || c == '_' || c == '.' {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
        let nome = self.texto[inicio..self.pos].to_string();
        match nome.as_str() {
            "true" => return Ok(Variant::Bool(true)),
            "false" => return Ok(Variant::Bool(false)),
            "null" | "nil" => return Ok(Variant::Null),
            "inf" => return Ok(Variant::Float(f64::INFINITY)),
            "nan" => return Ok(Variant::Float(f64::NAN)),
            _ => {}
        }
        let mut nome_generico = nome.clone();
        loop {
            let salvo = self.pos;
            self.pular_espacos();
            if self.espiar() == Some('[') {
                let fatia = self.ler_colchetes_brutos()?;
                nome_generico.push_str(&fatia);
            } else {
                self.pos = salvo;
                break;
            }
        }
        let salvo = self.pos;
        self.pular_espacos();
        if self.espiar() == Some('(') {
            self.pos += 1;
            let args = self.ler_argumentos()?;
            return construir_chamada(&nome_generico, args);
        }
        self.pos = salvo;
        if nome_generico == nome {
            Ok(Variant::Ident(nome))
        } else {
            Ok(Variant::Call {
                nome: nome_generico,
                args: Vec::new(),
            })
        }
    }

    fn ler_colchetes_brutos(&mut self) -> Result<String, String> {
        let inicio = self.pos;
        let mut profundidade = 0usize;
        let mut em_string = false;
        let mut escape = false;
        while let Some(c) = self.avancar() {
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
                '[' => profundidade += 1,
                ']' => {
                    profundidade -= 1;
                    if profundidade == 0 {
                        return Ok(self.texto[inicio..self.pos].to_string());
                    }
                }
                _ => {}
            }
        }
        Err("colchete sem fechamento".to_string())
    }

    fn ler_argumentos(&mut self) -> Result<Vec<Variant>, String> {
        let mut args = Vec::new();
        loop {
            self.pular_espacos();
            if self.consumir(')') {
                break;
            }
            args.push(self.valor()?);
            self.pular_espacos();
            if self.consumir(',') {
                self.pular_espacos();
                if self.consumir(')') {
                    break;
                }
            } else if self.consumir(')') {
                break;
            } else {
                return Err(format!("esperava ',' ou ')' em {:?}", self.resto()));
            }
        }
        Ok(args)
    }
}

fn construir_chamada(nome: &str, args: Vec<Variant>) -> Result<Variant, String> {
    let floats =
        |args: &[Variant]| -> Result<Vec<f32>, String> { args.iter().map(numero_f32).collect() };
    let inteiros =
        |args: &[Variant]| -> Result<Vec<i64>, String> { args.iter().map(numero_i64).collect() };
    match nome {
        "ExtResource" => {
            if args.len() != 1 {
                return Err("ExtResource espera 1 argumento".to_string());
            }
            Ok(Variant::ExtResource(texto_de_id(&args[0])?))
        }
        "SubResource" => {
            if args.len() != 1 {
                return Err("SubResource espera 1 argumento".to_string());
            }
            Ok(Variant::SubResource(texto_de_id(&args[0])?))
        }
        "Vector2" => {
            let v = floats(&args)?;
            if v.len() == 2 {
                Ok(Variant::Vector2([v[0], v[1]]))
            } else {
                Err("Vector2 espera 2 argumentos".to_string())
            }
        }
        "Vector2i" => {
            let v = inteiros(&args)?;
            if v.len() == 2 {
                Ok(Variant::Vector2i([v[0] as i32, v[1] as i32]))
            } else {
                Err("Vector2i espera 2 argumentos".to_string())
            }
        }
        "Vector3" => {
            let v = floats(&args)?;
            if v.len() == 3 {
                Ok(Variant::Vector3([v[0], v[1], v[2]]))
            } else {
                Err("Vector3 espera 3 argumentos".to_string())
            }
        }
        "Vector3i" => {
            let v = inteiros(&args)?;
            if v.len() == 3 {
                Ok(Variant::Vector3i([v[0] as i32, v[1] as i32, v[2] as i32]))
            } else {
                Err("Vector3i espera 3 argumentos".to_string())
            }
        }
        "Vector4" => {
            let v = floats(&args)?;
            if v.len() == 4 {
                Ok(Variant::Vector4([v[0], v[1], v[2], v[3]]))
            } else {
                Err("Vector4 espera 4 argumentos".to_string())
            }
        }
        "Quaternion" => {
            let v = floats(&args)?;
            if v.len() == 4 {
                Ok(Variant::Quaternion([v[0], v[1], v[2], v[3]]))
            } else {
                Err("Quaternion espera 4 argumentos".to_string())
            }
        }
        "Color" => {
            let v = floats(&args)?;
            match v.len() {
                3 => Ok(Variant::Color([v[0], v[1], v[2], 1.0])),
                4 => Ok(Variant::Color([v[0], v[1], v[2], v[3]])),
                _ => Err("Color espera 3 ou 4 argumentos".to_string()),
            }
        }
        "Transform3D" => {
            let v = floats(&args)?;
            if v.len() == 12 {
                let mut t = [0.0f32; 12];
                t.copy_from_slice(&v);
                Ok(Variant::Transform3D(t))
            } else {
                Err(format!(
                    "Transform3D espera 12 argumentos, veio {}",
                    v.len()
                ))
            }
        }
        "Transform2D" => {
            let v = floats(&args)?;
            if v.len() == 6 {
                let mut t = [0.0f32; 6];
                t.copy_from_slice(&v);
                Ok(Variant::Transform2D(t))
            } else {
                Err("Transform2D espera 6 argumentos".to_string())
            }
        }
        "Rect2" => {
            let v = floats(&args)?;
            if v.len() == 4 {
                Ok(Variant::Rect2([v[0], v[1], v[2], v[3]]))
            } else {
                Err("Rect2 espera 4 argumentos".to_string())
            }
        }
        "AABB" | "Aabb" => {
            let v = floats(&args)?;
            if v.len() == 6 {
                let mut a = [0.0f32; 6];
                a.copy_from_slice(&v);
                Ok(Variant::Aabb(a))
            } else {
                Err("AABB espera 6 argumentos".to_string())
            }
        }
        "NodePath" => {
            if args.len() == 1 {
                Ok(Variant::NodePath(texto_simples(&args[0])?))
            } else {
                Err("NodePath espera 1 argumento".to_string())
            }
        }
        "StringName" => {
            if args.len() == 1 {
                Ok(Variant::StringName(texto_simples(&args[0])?))
            } else {
                Err("StringName espera 1 argumento".to_string())
            }
        }
        "PackedStringArray" => {
            let mut itens = Vec::with_capacity(args.len());
            for arg in &args {
                itens.push(texto_simples(arg)?);
            }
            Ok(Variant::PackedStringArray(itens))
        }
        "PackedInt32Array" | "PackedInt64Array" => Ok(Variant::PackedInt32Array(inteiros(&args)?)),
        "PackedFloat32Array" | "PackedFloat64Array" => {
            let v = floats(&args)?;
            Ok(Variant::PackedFloat32Array(
                v.iter().map(|f| *f as f64).collect(),
            ))
        }
        "PackedVector3Array" => {
            let mut itens = Vec::with_capacity(args.len());
            for arg in &args {
                let v = arg
                    .as_vec3()
                    .ok_or_else(|| format!("PackedVector3Array esperava Vector3, veio {arg:?}"))?;
                itens.push(v);
            }
            Ok(Variant::PackedVector3Array(itens))
        }
        _ => Ok(Variant::Call {
            nome: nome.to_string(),
            args,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ida_e_volta(texto: &str) -> Variant {
        let v = Variant::analisar(texto).unwrap();
        let escrito = v.to_godot();
        let v2 = Variant::analisar(&escrito)
            .unwrap_or_else(|e| panic!("não reanalisou {escrito:?}: {e}"));
        assert_eq!(v, v2, "roundtrip de {texto:?} via {escrito:?}");
        v
    }

    #[test]
    fn primitivos_e_escapes() {
        assert_eq!(ida_e_volta("true"), Variant::Bool(true));
        assert_eq!(ida_e_volta("false"), Variant::Bool(false));
        assert_eq!(ida_e_volta("null"), Variant::Null);
        assert_eq!(ida_e_volta("42"), Variant::Int(42));
        assert_eq!(ida_e_volta("-7"), Variant::Int(-7));
        assert_eq!(ida_e_volta("2.5"), Variant::Float(2.5));
        assert_eq!(ida_e_volta("1e-05"), Variant::Float(1e-5));
        let s = ida_e_volta(r#""Olá \"mundo\"\nlinha\t\\fim""#);
        assert_eq!(s.as_str(), Some("Olá \"mundo\"\nlinha\t\\fim"));
        assert_eq!(
            ida_e_volta("&\"meu_nome\""),
            Variant::StringName("meu_nome".into())
        );
        assert_eq!(ida_e_volta("^\"A/B\""), Variant::NodePath("A/B".into()));
        assert_eq!(
            ida_e_volta("NodePath(\"../Player\")"),
            Variant::NodePath("../Player".into())
        );
    }

    #[test]
    fn vetores_cores_e_recursos() {
        assert_eq!(ida_e_volta("Vector2(1, 2.5)"), Variant::Vector2([1.0, 2.5]));
        assert_eq!(
            ida_e_volta("Vector3(1, 2, 3)"),
            Variant::Vector3([1.0, 2.0, 3.0])
        );
        assert_eq!(
            ida_e_volta("Vector3i(1, -2, 3)"),
            Variant::Vector3i([1, -2, 3])
        );
        assert_eq!(
            ida_e_volta("Quaternion(0, 0.25, 0, 0.968)"),
            Variant::Quaternion([0.0, 0.25, 0.0, 0.968])
        );
        assert_eq!(
            ida_e_volta("Color(0.2, 0.4, 0.6, 1)"),
            Variant::Color([0.2, 0.4, 0.6, 1.0])
        );
        assert_eq!(
            ida_e_volta("Color(1, 0, 0)"),
            Variant::Color([1.0, 0.0, 0.0, 1.0])
        );
        assert_eq!(
            ida_e_volta("ExtResource(\"1_abc\")"),
            Variant::ExtResource("1_abc".into())
        );
        assert_eq!(
            ida_e_volta("SubResource(\"Box_1\")"),
            Variant::SubResource("Box_1".into())
        );
        let t = ida_e_volta("Transform3D(0, 0, 1, 0, 1, 0, -1, 0, 0, 1, 2, 3)");
        assert_eq!(
            t.as_transform3d(),
            Some([0.0, 0.0, 1.0, 0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 1.0, 2.0, 3.0])
        );
    }

    #[test]
    fn compostos_e_packed() {
        let a = ida_e_volta("PackedStringArray(\"4.7\", \"Forward Plus\")");
        assert_eq!(a.as_packed_string_array().unwrap(), ["4.7", "Forward Plus"]);
        assert_eq!(
            ida_e_volta("[1, 2, 3]"),
            Variant::Array(vec![Variant::Int(1), Variant::Int(2), Variant::Int(3)])
        );
        let d = ida_e_volta("{\"a\": 1, \"b\": [true, false]}");
        match d {
            Variant::Dictionary(itens) => {
                assert_eq!(itens.len(), 2);
                assert_eq!(itens[0].0, Variant::String("a".into()));
            }
            outro => panic!("esperava dicionário, veio {outro:?}"),
        }
        assert_eq!(
            ida_e_volta("PackedInt32Array(1, 2, 3)"),
            Variant::PackedInt32Array(vec![1, 2, 3])
        );
        assert_eq!(
            ida_e_volta("PackedVector3Array(Vector3(1, 0, 0), Vector3(0, 1, 0))"),
            Variant::PackedVector3Array(vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]])
        );
        let c = ida_e_volta("Array[NodePath]([NodePath(\"A\")])");
        match c {
            Variant::Call { nome, args } => {
                assert_eq!(nome, "Array[NodePath]");
                assert_eq!(args.len(), 1);
            }
            outro => panic!("esperava chamada, veio {outro:?}"),
        }
        let obj = ida_e_volta("Object(InputEventKey, 1, true)");
        assert!(matches!(obj, Variant::Call { .. }));
    }

    #[test]
    fn raw_quando_nao_entende() {
        let v = Variant::Raw("AlgumaCoisa(?)".into());
        assert_eq!(v.to_godot(), "AlgumaCoisa(?)");
        assert!(Variant::analisar("Vector3(1, 2)").is_err());
    }
}
