//! `Variant` tipado do motor e parser/formatter determinístico em sintaxe
//! estilo Godot (`Vector3(1, 2, 3)`, `Transform3D(...)`, `ExtResource("id")`,
//! dicionários, arrays e packed arrays).
//!
//! O texto é determinístico: pontos flutuantes sempre saem com ponto ou
//! expoente, dicionários são ordenados por chave (`BTreeMap`), strings usam
//! escapes estáveis. O parser devolve erros com linha e coluna (nunca panic) e
//! aceita comentários `;` e `#` fora de strings, números negativos,
//! científicos e com `_` opcional, e escapes `\n`, `\t`, `\"`, `\\`, `\u{...}`
//! (e `\uXXXX`).

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::fmt;

/// Transformação 3D no formato do texto Godot: base 3×3 em linhas e origem.
///
/// `Transform3D(m00, m01, m02, m10, m11, m12, m20, m21, m22, ox, oy, oz)`.
/// A base já inclui a escala (`R * S`); `to_trs` separa translação, quaternion
/// `xyzw` e escala como no resto do motor.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform3D {
    pub basis: [[f32; 3]; 3],
    pub origin: [f32; 3],
}

impl Default for Transform3D {
    fn default() -> Self {
        Self::identity()
    }
}

impl Transform3D {
    pub fn identity() -> Transform3D {
        Transform3D {
            basis: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            origin: [0.0, 0.0, 0.0],
        }
    }

    pub fn from_flat(t: [f32; 12]) -> Transform3D {
        Transform3D {
            basis: [[t[0], t[1], t[2]], [t[3], t[4], t[5]], [t[6], t[7], t[8]]],
            origin: [t[9], t[10], t[11]],
        }
    }

    pub fn to_flat(&self) -> [f32; 12] {
        [
            self.basis[0][0],
            self.basis[0][1],
            self.basis[0][2],
            self.basis[1][0],
            self.basis[1][1],
            self.basis[1][2],
            self.basis[2][0],
            self.basis[2][1],
            self.basis[2][2],
            self.origin[0],
            self.origin[1],
            self.origin[2],
        ]
    }

    /// Compõe a transformação a partir de translação, quaternion `[x,y,z,w]` e
    /// escala (mesma convenção de `cena::Transform`).
    pub fn from_trs(translation: [f32; 3], rotation: [f32; 4], scale: [f32; 3]) -> Transform3D {
        let r = matrix_from_quat(rotation);
        Transform3D {
            basis: [
                [r[0][0] * scale[0], r[0][1] * scale[1], r[0][2] * scale[2]],
                [r[1][0] * scale[0], r[1][1] * scale[1], r[1][2] * scale[2]],
                [r[2][0] * scale[0], r[2][1] * scale[1], r[2][2] * scale[2]],
            ],
            origin: translation,
        }
    }

    /// Separa a transformação em translação, quaternion `xyzw` e escala.
    pub fn to_trs(&self) -> ([f32; 3], [f32; 4], [f32; 3]) {
        let t = self.to_flat();
        let mut c0 = [t[0], t[3], t[6]];
        let c1 = [t[1], t[4], t[7]];
        let c2 = [t[2], t[5], t[8]];
        let mut sx = norm3(c0);
        let sy = norm3(c1);
        let sz = norm3(c2);
        let cross = cross3(c1, c2);
        let det = c0[0] * cross[0] + c0[1] * cross[1] + c0[2] * cross[2];
        if det < 0.0 {
            sx = -sx;
            c0 = [-c0[0], -c0[1], -c0[2]];
        }
        let n0 = normalize3(c0, sx);
        let n1 = normalize3(c1, sy);
        let n2 = normalize3(c2, sz);
        let m = [
            [n0[0], n1[0], n2[0]],
            [n0[1], n1[1], n2[1]],
            [n0[2], n1[2], n2[2]],
        ];
        let q = quat_from_matrix(m);
        (self.origin, q, [sx, sy, sz])
    }
}

fn norm3(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn normalize3(v: [f32; 3], escala: f32) -> [f32; 3] {
    let n = norm3(v);
    let d = if n.abs() > 1e-12 {
        n * escala.signum()
    } else {
        1.0
    };
    [v[0] / d, v[1] / d, v[2] / d]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn matrix_from_quat(q: [f32; 4]) -> [[f32; 3]; 3] {
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    let (x, y, z, w) = if n > 1e-12 {
        (q[0] / n, q[1] / n, q[2] / n, q[3] / n)
    } else {
        (0.0, 0.0, 0.0, 1.0)
    };
    let (xx, yy, zz) = (x * x, y * y, z * z);
    let (xy, xz, yz) = (x * y, x * z, y * z);
    let (wx, wy, wz) = (w * x, w * y, w * z);
    [
        [1.0 - 2.0 * (yy + zz), 2.0 * (xy - wz), 2.0 * (xz + wy)],
        [2.0 * (xy + wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz - wx)],
        [2.0 * (xz - wy), 2.0 * (yz + wx), 1.0 - 2.0 * (xx + yy)],
    ]
}

fn quat_from_matrix(m: [[f32; 3]; 3]) -> [f32; 4] {
    let traco = m[0][0] + m[1][1] + m[2][2];
    let (x, y, z, w) = if traco > 0.0 {
        let s = (traco + 1.0).sqrt() * 2.0;
        (
            (m[2][1] - m[1][2]) / s,
            (m[0][2] - m[2][0]) / s,
            (m[1][0] - m[0][1]) / s,
            0.25 * s,
        )
    } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
        let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
        (
            0.25 * s,
            (m[0][1] + m[1][0]) / s,
            (m[0][2] + m[2][0]) / s,
            (m[2][1] - m[1][2]) / s,
        )
    } else if m[1][1] > m[2][2] {
        let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
        (
            (m[0][1] + m[1][0]) / s,
            0.25 * s,
            (m[1][2] + m[2][1]) / s,
            (m[0][2] - m[2][0]) / s,
        )
    } else {
        let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
        (
            (m[0][2] + m[2][0]) / s,
            (m[1][2] + m[2][1]) / s,
            0.25 * s,
            (m[1][0] - m[0][1]) / s,
        )
    };
    let mut q = [x, y, z, w];
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if n > 1e-12 {
        for v in &mut q {
            *v /= n;
        }
    } else {
        q = [0.0, 0.0, 0.0, 1.0];
    }
    let primeiro = q.iter().copied().find(|v| v.abs() > 1e-9).unwrap_or(0.0);
    let negativo = q[3] < -1e-9 || (q[3].abs() <= 1e-9 && primeiro < 0.0);
    if negativo {
        for v in &mut q {
            *v = -*v;
        }
    }
    q
}

/// Caixa alinhada aos eixos (equivalente ao `AABB` do Godot).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Aabb {
    pub position: [f32; 3],
    pub size: [f32; 3],
}

impl Aabb {
    pub fn new(position: [f32; 3], size: [f32; 3]) -> Aabb {
        Aabb { position, size }
    }
}

/// Alias com a grafia do Godot.
pub type AABB = Aabb;

/// Retângulo 2D posição + tamanho.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect2 {
    pub position: [f32; 2],
    pub size: [f32; 2],
}

impl Rect2 {
    pub fn new(position: [f32; 2], size: [f32; 2]) -> Rect2 {
        Rect2 { position, size }
    }
}

/// Valor tipado do motor (igual ao conjunto essencial de Variant do Godot).
#[derive(Clone, Debug, PartialEq)]
pub enum Variant {
    Nil,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
    NodePath(String),
    Vector2([f32; 2]),
    Vector3([f32; 3]),
    Vector4([f32; 4]),
    Color([f32; 4]),
    Quaternion([f32; 4]),
    Transform3D(Transform3D),
    Aabb(Aabb),
    Rect2(Rect2),
    Array(Vec<Variant>),
    Dictionary(BTreeMap<String, Variant>),
    PackedByteArray(Vec<u8>),
    PackedInt32Array(Vec<i32>),
    PackedInt64Array(Vec<i64>),
    PackedFloat32Array(Vec<f32>),
    PackedFloat64Array(Vec<f64>),
    PackedStringArray(Vec<String>),
    PackedVector2Array(Vec<[f32; 2]>),
    PackedVector3Array(Vec<[f32; 3]>),
    PackedColorArray(Vec<[f32; 4]>),
    ExtResource(String),
    SubResource(String),
    /// `Object("Tipo", "prop", valor, ...)` — objeto genérico do texto.
    Object(String, Vec<(String, Variant)>),
}

/// Erro de leitura de texto com posição 1-based.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl ParseError {
    pub fn new(line: usize, column: usize, message: impl Into<String>) -> ParseError {
        ParseError {
            line: line.max(1),
            column: column.max(1),
            message: message.into(),
        }
    }

    /// Formata incluindo um nome de arquivo quando o chamador o conhece.
    pub fn display_with_file(&self, file: &str) -> String {
        format!("{file}:{}:{}: {}", self.line, self.column, self.message)
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "linha {}, coluna {}: {}",
            self.line, self.column, self.message
        )
    }
}

impl std::error::Error for ParseError {}

impl Variant {
    /// Analisa um valor completo (com espaços/comentários nas pontas).
    pub fn parse(text: &str) -> Result<Variant, ParseError> {
        let mut p = Parser::new(text);
        let v = p.value()?;
        p.skip_ws_comments();
        if !p.at_end() {
            return Err(p.err(format!(
                "texto sobrando após o valor: {:?}",
                p.rest_preview()
            )));
        }
        Ok(v)
    }

    /// Serializa em texto determinístico.
    pub fn format(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }

    /// Alias de [`Variant::format`].
    pub fn to_text(&self) -> String {
        self.format()
    }

    fn write(&self, out: &mut String) {
        match self {
            Variant::Nil => out.push_str("null"),
            Variant::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Variant::Int(i) => {
                use std::fmt::Write as _;
                let _ = write!(out, "{i}");
            }
            Variant::Float(f) => out.push_str(&format_f64(*f)),
            Variant::String(s) => write_quoted(out, s),
            Variant::NodePath(s) => {
                out.push_str("NodePath(");
                write_quoted(out, s);
                out.push(')');
            }
            Variant::Vector2(v) => write_f32_ctor(out, "Vector2", v),
            Variant::Vector3(v) => write_f32_ctor(out, "Vector3", v),
            Variant::Vector4(v) => write_f32_ctor(out, "Vector4", v),
            Variant::Color(v) => write_f32_ctor(out, "Color", v),
            Variant::Quaternion(v) => write_f32_ctor(out, "Quaternion", v),
            Variant::Transform3D(t) => {
                out.push_str("Transform3D(");
                for (i, v) in t.to_flat().iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&format_f32(*v));
                }
                out.push(')');
            }
            Variant::Aabb(a) => {
                out.push_str("AABB(");
                let vals = [
                    a.position[0],
                    a.position[1],
                    a.position[2],
                    a.size[0],
                    a.size[1],
                    a.size[2],
                ];
                for (i, v) in vals.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&format_f32(*v));
                }
                out.push(')');
            }
            Variant::Rect2(r) => {
                out.push_str("Rect2(");
                let vals = [r.position[0], r.position[1], r.size[0], r.size[1]];
                for (i, v) in vals.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&format_f32(*v));
                }
                out.push(')');
            }
            Variant::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    item.write(out);
                }
                out.push(']');
            }
            Variant::Dictionary(map) => {
                out.push('{');
                for (i, (k, v)) in map.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write_quoted(out, k);
                    out.push_str(": ");
                    v.write(out);
                }
                out.push('}');
            }
            Variant::PackedByteArray(items) => {
                out.push_str("PackedByteArray(");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    use std::fmt::Write as _;
                    let _ = write!(out, "{item}");
                }
                out.push(')');
            }
            Variant::PackedInt32Array(items) => {
                out.push_str("PackedInt32Array(");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    use std::fmt::Write as _;
                    let _ = write!(out, "{item}");
                }
                out.push(')');
            }
            Variant::PackedInt64Array(items) => {
                out.push_str("PackedInt64Array(");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    use std::fmt::Write as _;
                    let _ = write!(out, "{item}");
                }
                out.push(')');
            }
            Variant::PackedFloat32Array(items) => {
                out.push_str("PackedFloat32Array(");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&format_f32(*item));
                }
                out.push(')');
            }
            Variant::PackedFloat64Array(items) => {
                out.push_str("PackedFloat64Array(");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&format_f64(*item));
                }
                out.push(')');
            }
            Variant::PackedStringArray(items) => {
                out.push_str("PackedStringArray(");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write_quoted(out, item);
                }
                out.push(')');
            }
            Variant::PackedVector2Array(items) => {
                out.push_str("PackedVector2Array(");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write_f32_ctor(out, "Vector2", item);
                }
                out.push(')');
            }
            Variant::PackedVector3Array(items) => {
                out.push_str("PackedVector3Array(");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write_f32_ctor(out, "Vector3", item);
                }
                out.push(')');
            }
            Variant::PackedColorArray(items) => {
                out.push_str("PackedColorArray(");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write_f32_ctor(out, "Color", item);
                }
                out.push(')');
            }
            Variant::ExtResource(id) => {
                out.push_str("ExtResource(");
                write_quoted(out, id);
                out.push(')');
            }
            Variant::SubResource(id) => {
                out.push_str("SubResource(");
                write_quoted(out, id);
                out.push(')');
            }
            Variant::Object(type_name, props) => {
                out.push_str("Object(");
                write_quoted(out, type_name);
                for (k, v) in props {
                    out.push_str(", ");
                    write_quoted(out, k);
                    out.push_str(", ");
                    v.write(out);
                }
                out.push(')');
            }
        }
    }

    /// Converte JSON livre (como o `meta` legado) em `Variant`.
    pub fn from_json<T: AsJsonValue>(value: T) -> Variant {
        use serde_json::Value;
        let value = value.as_json_value();
        match value {
            Value::Null => Variant::Nil,
            Value::Bool(b) => Variant::Bool(*b),
            Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    Variant::Int(i)
                } else if let Some(u) = n.as_u64() {
                    if let Ok(i) = i64::try_from(u) {
                        Variant::Int(i)
                    } else {
                        Variant::Float(u as f64)
                    }
                } else {
                    Variant::Float(n.as_f64().unwrap_or(0.0))
                }
            }
            Value::String(s) => Variant::String(s.clone()),
            Value::Array(items) => {
                Variant::Array(items.iter().map(|v| Variant::from_json(v)).collect())
            }
            Value::Object(map) => {
                let mut out = BTreeMap::new();
                for (k, v) in map {
                    out.insert(k.clone(), Variant::from_json(v));
                }
                Variant::Dictionary(out)
            }
        }
    }

    /// Converte para JSON (para preservar `meta` legado).
    pub fn to_json(&self) -> serde_json::Value {
        use serde_json::{json, Map, Value};
        let f = |v: f32| -> Value {
            if v.is_finite() {
                serde_json::Number::from_f64(f64::from(v))
                    .map(Value::Number)
                    .unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        };
        let d = |v: f64| -> Value {
            serde_json::Number::from_f64(v)
                .map(Value::Number)
                .unwrap_or(Value::Null)
        };
        match self {
            Variant::Nil => Value::Null,
            Variant::Bool(b) => Value::Bool(*b),
            Variant::Int(i) => json!(i),
            Variant::Float(x) => d(*x),
            Variant::String(s) | Variant::NodePath(s) => Value::String(s.clone()),
            Variant::Vector2(v) => json!([f(v[0]), f(v[1])]),
            Variant::Vector3(v) => json!([f(v[0]), f(v[1]), f(v[2])]),
            Variant::Vector4(v) | Variant::Color(v) | Variant::Quaternion(v) => {
                json!([f(v[0]), f(v[1]), f(v[2]), f(v[3])])
            }
            Variant::Transform3D(t) => json!({
                "basis": [
                    [f(t.basis[0][0]), f(t.basis[0][1]), f(t.basis[0][2])],
                    [f(t.basis[1][0]), f(t.basis[1][1]), f(t.basis[1][2])],
                    [f(t.basis[2][0]), f(t.basis[2][1]), f(t.basis[2][2])],
                ],
                "origin": [f(t.origin[0]), f(t.origin[1]), f(t.origin[2])],
            }),
            Variant::Aabb(a) => json!({
                "position": [f(a.position[0]), f(a.position[1]), f(a.position[2])],
                "size": [f(a.size[0]), f(a.size[1]), f(a.size[2])],
            }),
            Variant::Rect2(r) => json!({
                "position": [f(r.position[0]), f(r.position[1])],
                "size": [f(r.size[0]), f(r.size[1])],
            }),
            Variant::Array(items) => Value::Array(items.iter().map(Variant::to_json).collect()),
            Variant::Dictionary(map) => {
                let mut obj = Map::new();
                for (k, v) in map {
                    obj.insert(k.clone(), v.to_json());
                }
                Value::Object(obj)
            }
            Variant::PackedByteArray(items) => {
                Value::Array(items.iter().map(|v| json!(v)).collect())
            }
            Variant::PackedInt32Array(items) => {
                Value::Array(items.iter().map(|v| json!(v)).collect())
            }
            Variant::PackedInt64Array(items) => {
                Value::Array(items.iter().map(|v| json!(v)).collect())
            }
            Variant::PackedFloat32Array(items) => {
                Value::Array(items.iter().map(|v| f(*v)).collect())
            }
            Variant::PackedFloat64Array(items) => {
                Value::Array(items.iter().map(|v| d(*v)).collect())
            }
            Variant::PackedStringArray(items) => {
                Value::Array(items.iter().cloned().map(Value::String).collect())
            }
            Variant::PackedVector2Array(items) => {
                Value::Array(items.iter().map(|v| json!([f(v[0]), f(v[1])])).collect())
            }
            Variant::PackedVector3Array(items) => Value::Array(
                items
                    .iter()
                    .map(|v| json!([f(v[0]), f(v[1]), f(v[2])]))
                    .collect(),
            ),
            Variant::PackedColorArray(items) => Value::Array(
                items
                    .iter()
                    .map(|v| json!([f(v[0]), f(v[1]), f(v[2]), f(v[3])]))
                    .collect(),
            ),
            Variant::ExtResource(id) => json!({"ext_resource": id}),
            Variant::SubResource(id) => json!({"sub_resource": id}),
            Variant::Object(type_name, props) => {
                let mut obj = Map::new();
                obj.insert("type".into(), Value::String(type_name.clone()));
                let mut p = Map::new();
                for (k, v) in props {
                    p.insert(k.clone(), v.to_json());
                }
                obj.insert("properties".into(), Value::Object(p));
                Value::Object(obj)
            }
        }
    }

    pub fn is_nil(&self) -> bool {
        matches!(self, Variant::Nil)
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

    pub fn as_f32(&self) -> Option<f32> {
        self.as_f64().map(|v| v as f32)
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Variant::String(s) | Variant::NodePath(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Variant]> {
        match self {
            Variant::Array(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_dict(&self) -> Option<&BTreeMap<String, Variant>> {
        match self {
            Variant::Dictionary(m) => Some(m),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&Variant> {
        self.as_dict().and_then(|m| m.get(key))
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Variant::Nil => "Nil",
            Variant::Bool(_) => "Bool",
            Variant::Int(_) => "Int",
            Variant::Float(_) => "Float",
            Variant::String(_) => "String",
            Variant::NodePath(_) => "NodePath",
            Variant::Vector2(_) => "Vector2",
            Variant::Vector3(_) => "Vector3",
            Variant::Vector4(_) => "Vector4",
            Variant::Color(_) => "Color",
            Variant::Quaternion(_) => "Quaternion",
            Variant::Transform3D(_) => "Transform3D",
            Variant::Aabb(_) => "AABB",
            Variant::Rect2(_) => "Rect2",
            Variant::Array(_) => "Array",
            Variant::Dictionary(_) => "Dictionary",
            Variant::PackedByteArray(_) => "PackedByteArray",
            Variant::PackedInt32Array(_) => "PackedInt32Array",
            Variant::PackedInt64Array(_) => "PackedInt64Array",
            Variant::PackedFloat32Array(_) => "PackedFloat32Array",
            Variant::PackedFloat64Array(_) => "PackedFloat64Array",
            Variant::PackedStringArray(_) => "PackedStringArray",
            Variant::PackedVector2Array(_) => "PackedVector2Array",
            Variant::PackedVector3Array(_) => "PackedVector3Array",
            Variant::PackedColorArray(_) => "PackedColorArray",
            Variant::ExtResource(_) => "ExtResource",
            Variant::SubResource(_) => "SubResource",
            Variant::Object(_, _) => "Object",
        }
    }
}

/// Aceita tanto `serde_json::Value` quanto `&serde_json::Value` em
/// [`Variant::from_json`].
pub trait AsJsonValue {
    fn as_json_value(&self) -> &serde_json::Value;
}

impl AsJsonValue for serde_json::Value {
    fn as_json_value(&self) -> &serde_json::Value {
        self
    }
}

impl AsJsonValue for &serde_json::Value {
    fn as_json_value(&self) -> &serde_json::Value {
        self
    }
}

impl Serialize for Variant {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_json().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Variant {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        Ok(Variant::from_json(&value))
    }
}

impl From<bool> for Variant {
    fn from(v: bool) -> Self {
        Variant::Bool(v)
    }
}
impl From<i64> for Variant {
    fn from(v: i64) -> Self {
        Variant::Int(v)
    }
}
impl From<f32> for Variant {
    fn from(v: f32) -> Self {
        Variant::Float(f64::from(v))
    }
}
impl From<f64> for Variant {
    fn from(v: f64) -> Self {
        Variant::Float(v)
    }
}
impl From<String> for Variant {
    fn from(v: String) -> Self {
        Variant::String(v)
    }
}
impl From<&str> for Variant {
    fn from(v: &str) -> Self {
        Variant::String(v.to_string())
    }
}

/// Converte um `f32` para o `f64` decimal mais curto que, ao voltar para
/// `f32`, reproduz os mesmos bits (ex.: `9.8f32` -> `9.8f64`, não
/// `9.800000190734863`). Use ao colocar campos `f32` do motor em
/// `Variant::Float` para que o texto saia legível e o roundtrip para `f32`
/// continue exato.
pub fn f64_from_f32(value: f32) -> f64 {
    if value.is_finite() {
        format!("{value:?}")
            .parse::<f64>()
            .unwrap_or(f64::from(value))
    } else {
        f64::from(value)
    }
}

/// Formata um `f64` garantindo ponto/expoente e roundtrip exato de `f64`.
pub fn format_f64(v: f64) -> String {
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
    let base = format!("{v:?}");
    if base.contains('.') || base.contains('e') || base.contains('E') {
        base
    } else {
        format!("{base}.0")
    }
}

pub fn format_f32(v: f32) -> String {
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
    let base = format!("{v:?}");
    if base.contains('.') || base.contains('e') || base.contains('E') {
        base
    } else {
        format!("{base}.0")
    }
}

fn write_f32_ctor(out: &mut String, name: &str, v: &[f32]) {
    out.push_str(name);
    out.push('(');
    for (i, x) in v.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&format_f32(*x));
    }
    out.push(')');
}

fn write_quoted(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
    line: usize,
    column: usize,
}

impl Parser {
    fn new(text: &str) -> Parser {
        Parser {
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

    fn err(&self, msg: impl Into<String>) -> ParseError {
        ParseError::new(self.line, self.column, msg)
    }

    fn rest_preview(&self) -> String {
        let rest: String = self.chars[self.pos..].iter().take(24).collect();
        rest
    }

    fn skip_ws_comments(&mut self) {
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => {
                    self.bump();
                }
                Some(';') | Some('#') => {
                    while let Some(c) = self.peek() {
                        self.bump();
                        if c == '\n' {
                            break;
                        }
                    }
                }
                _ => break,
            }
        }
    }

    fn skip_inline_ws(&mut self) {
        while matches!(self.peek(), Some(c) if c.is_whitespace()) {
            self.bump();
        }
    }

    fn value(&mut self) -> Result<Variant, ParseError> {
        self.skip_ws_comments();
        let Some(c) = self.peek() else {
            return Err(self.err("valor esperado, encontrei o fim do texto"));
        };
        match c {
            '"' => Ok(Variant::String(self.string()?)),
            '[' => self.array(),
            '{' => self.dictionary(),
            '(' => Err(self.err("'(' inesperado (esperava um valor)")),
            ']' | '}' | ',' | ':' | ')' => {
                Err(self.err(format!("caractere inesperado {c:?} no lugar de um valor")))
            }
            '-' | '+' => {
                let line = self.line;
                let col = self.column;
                self.bump();
                if matches!(self.peek(), Some('i' | 'I')) {
                    self.ident_after_sign(line, col, true)
                } else if matches!(self.peek(), Some('n' | 'N')) {
                    self.ident_after_sign(line, col, false)
                } else {
                    self.number(Some(c), line, col)
                }
            }
            '.' => self.number(None, self.line, self.column),
            c if c.is_ascii_digit() => self.number(None, self.line, self.column),
            c if c.is_ascii_alphabetic() || c == '_' => self.ident_value(),
            outro => Err(self.err(format!("valor inesperado começando em {outro:?}"))),
        }
    }

    fn ident_after_sign(
        &mut self,
        line: usize,
        col: usize,
        inf: bool,
    ) -> Result<Variant, ParseError> {
        let mut name = String::new();
        while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == '_') {
            name.push(self.bump().unwrap());
        }
        let low = name.to_ascii_lowercase();
        if inf && low == "inf" {
            let neg = self.chars[self.pos - name.len() - 1] == '-';
            return Ok(Variant::Float(if neg {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            }));
        }
        if !inf && low == "nan" {
            return Ok(Variant::Float(f64::NAN));
        }
        Err(ParseError::new(
            line,
            col,
            format!(
                "número inválido: {:?}",
                format!("{}{}", self.chars[self.pos - name.len() - 1], name)
            ),
        ))
    }

    fn number(
        &mut self,
        sign_consumed: Option<char>,
        line: usize,
        col: usize,
    ) -> Result<Variant, ParseError> {
        let mut s = String::new();
        if let Some(sign) = sign_consumed {
            s.push(sign);
        }
        let mut had_int_digits = false;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                had_int_digits = true;
                s.push(self.bump().unwrap());
            } else if c == '_' {
                s.push(self.bump().unwrap());
            } else {
                break;
            }
        }
        let mut is_float = false;
        if self.peek() == Some('.') {
            is_float = true;
            s.push(self.bump().unwrap());
            let mut frac = false;
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() {
                    frac = true;
                    s.push(self.bump().unwrap());
                } else if c == '_' {
                    s.push(self.bump().unwrap());
                } else {
                    break;
                }
            }
            if !frac {
                return Err(ParseError::new(
                    line,
                    col,
                    format!("número inválido: {s:?} (falta parte decimal)"),
                ));
            }
        }
        if !had_int_digits && !is_float {
            return Err(ParseError::new(line, col, "número inválido"));
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            is_float = true;
            s.push(self.bump().unwrap());
            if matches!(self.peek(), Some('+' | '-')) {
                s.push(self.bump().unwrap());
            }
            let mut exp = false;
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() {
                    exp = true;
                    s.push(self.bump().unwrap());
                } else {
                    break;
                }
            }
            if !exp {
                return Err(ParseError::new(
                    line,
                    col,
                    format!("número inválido: {s:?} (expoente incompleto)"),
                ));
            }
        }
        if matches!(self.peek(), Some(c) if c.is_ascii_alphabetic() || c == '_') {
            return Err(ParseError::new(
                line,
                col,
                format!(
                    "número inválido: {:?}",
                    format!("{}{}", s, self.peek().unwrap())
                ),
            ));
        }
        let clean: String = s.chars().filter(|c| *c != '_').collect();
        if is_float {
            let f: f64 = clean
                .parse()
                .map_err(|_| ParseError::new(line, col, format!("número inválido: {s:?}")))?;
            Ok(Variant::Float(f))
        } else {
            let i: i64 = clean.parse().map_err(|_| {
                ParseError::new(
                    line,
                    col,
                    format!("inteiro fora do intervalo de i64: {s:?}"),
                )
            })?;
            Ok(Variant::Int(i))
        }
    }

    fn string(&mut self) -> Result<String, ParseError> {
        let line = self.line;
        let col = self.column;
        self.bump(); // "
        let mut out = String::new();
        loop {
            let Some(c) = self.bump() else {
                return Err(ParseError::new(line, col, "string não fechada"));
            };
            match c {
                '"' => return Ok(out),
                '\n' => out.push('\n'),
                '\\' => {
                    let Some(esc) = self.bump() else {
                        return Err(ParseError::new(line, col, "escape incompleto"));
                    };
                    match esc {
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'b' => out.push('\u{0008}'),
                        'f' => out.push('\u{000c}'),
                        '0' => out.push('\0'),
                        '"' => out.push('"'),
                        '\'' => out.push('\''),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'u' => {
                            let ch = self
                                .unicode_escape()
                                .map_err(|msg| ParseError::new(self.line, self.column, msg))?;
                            out.push(ch);
                        }
                        outro => {
                            return Err(ParseError::new(
                                self.line,
                                self.column,
                                format!("escape inválido \\{outro}"),
                            ))
                        }
                    }
                }
                c => out.push(c),
            }
        }
    }

    fn unicode_escape(&mut self) -> Result<char, String> {
        if self.peek() == Some('{') {
            self.bump();
            let mut hex = String::new();
            loop {
                match self.peek() {
                    Some('}') => {
                        self.bump();
                        break;
                    }
                    Some(c) if c.is_ascii_hexdigit() => {
                        hex.push(self.bump().unwrap());
                        if hex.len() > 6 {
                            return Err("escape unicode longo demais".into());
                        }
                    }
                    Some(c) => return Err(format!("escape unicode inválido: {c:?}")),
                    None => return Err("escape unicode sem '}'".into()),
                }
            }
            let code = u32::from_str_radix(&hex, 16)
                .map_err(|_| format!("escape unicode inválido: \\u{{{hex}}}"))?;
            char::from_u32(code).ok_or_else(|| format!("code point inválido: U+{code:X}"))
        } else {
            let mut hex = String::new();
            for _ in 0..4 {
                let Some(c) = self.bump() else {
                    return Err("escape unicode incompleto".into());
                };
                if !c.is_ascii_hexdigit() {
                    return Err(format!("escape unicode inválido: {c:?}"));
                }
                hex.push(c);
            }
            let code = u32::from_str_radix(&hex, 16).map_err(|_| "escape unicode inválido")?;
            char::from_u32(code).ok_or_else(|| format!("code point inválido: U+{code:X}"))
        }
    }

    fn ident_value(&mut self) -> Result<Variant, ParseError> {
        let line = self.line;
        let col = self.column;
        let mut name = String::new();
        while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == '_') {
            name.push(self.bump().unwrap());
        }
        match name.as_str() {
            "null" | "nil" => Ok(Variant::Nil),
            "true" => Ok(Variant::Bool(true)),
            "false" => Ok(Variant::Bool(false)),
            "inf" => Ok(Variant::Float(f64::INFINITY)),
            "nan" => Ok(Variant::Float(f64::NAN)),
            _ => {
                self.skip_inline_ws();
                if self.peek() == Some('(') {
                    self.bump();
                    self.constructor(&name, line, col)
                } else {
                    Err(ParseError::new(
                        line,
                        col,
                        format!("identificador desconhecido: {name:?}"),
                    ))
                }
            }
        }
    }

    fn args(&mut self) -> Result<Vec<Variant>, ParseError> {
        let mut out = Vec::new();
        loop {
            self.skip_ws_comments();
            if self.peek() == Some(')') {
                self.bump();
                return Ok(out);
            }
            let v = self.value()?;
            out.push(v);
            self.skip_ws_comments();
            match self.peek() {
                Some(',') => {
                    self.bump();
                }
                Some(')') => {
                    self.bump();
                    return Ok(out);
                }
                Some(c) => {
                    return Err(self.err(format!("esperava ',' ou ')' na chamada, encontrei {c:?}")))
                }
                None => return Err(self.err("chamada sem ')' de fechamento")),
            }
        }
    }

    fn numeric_args(&self, name: &str, args: &[Variant], n: usize) -> Result<Vec<f32>, ParseError> {
        if args.len() != n {
            return Err(self.err(format!("{name} espera {n} número(s), veio {}", args.len())));
        }
        args.iter()
            .map(|a| match a {
                Variant::Int(i) => Ok(*i as f32),
                Variant::Float(f) => Ok(*f as f32),
                outro => {
                    Err(self.err(format!("{name} espera números, veio {}", outro.type_name())))
                }
            })
            .collect()
    }

    fn constructor(&mut self, name: &str, line: usize, col: usize) -> Result<Variant, ParseError> {
        match name {
            "Object" => {
                // Object("Tipo", "prop", valor, ...) — aceita também Tipo sem aspas.
                let mut type_name = String::new();
                self.skip_ws_comments();
                if self.peek() == Some('"') {
                    type_name = self.string()?;
                } else {
                    while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == '_') {
                        type_name.push(self.bump().unwrap());
                    }
                    if type_name.is_empty() {
                        return Err(self.err("Object espera um nome de tipo"));
                    }
                }
                let mut props = Vec::new();
                loop {
                    self.skip_ws_comments();
                    match self.peek() {
                        Some(')') => {
                            self.bump();
                            return Ok(Variant::Object(type_name, props));
                        }
                        Some(',') => {
                            self.bump();
                            self.skip_ws_comments();
                            if self.peek() == Some(')') {
                                self.bump();
                                return Ok(Variant::Object(type_name, props));
                            }
                            let key = match self.value()? {
                                Variant::String(s) => s,
                                outro => {
                                    return Err(self.err(format!(
                                        "Object espera chave string, veio {}",
                                        outro.type_name()
                                    )))
                                }
                            };
                            self.skip_ws_comments();
                            if self.peek() != Some(',') {
                                return Err(self.err("Object espera ',' entre chave e valor"));
                            }
                            self.bump();
                            let value = self.value()?;
                            props.push((key, value));
                        }
                        Some(c) => {
                            return Err(self.err(format!("Object: esperava ',' ou ')', veio {c:?}")))
                        }
                        None => return Err(self.err("Object sem ')' de fechamento")),
                    }
                }
            }
            _ => {
                let args = self.args()?;
                self.convert_constructor(name, args, line, col)
            }
        }
    }

    fn convert_constructor(
        &self,
        name: &str,
        args: Vec<Variant>,
        line: usize,
        col: usize,
    ) -> Result<Variant, ParseError> {
        let err_at = |msg: String| ParseError::new(line, col, msg);
        match name {
            "Vector2" => {
                let v = self.numeric_args(name, &args, 2)?;
                Ok(Variant::Vector2([v[0], v[1]]))
            }
            "Vector3" => {
                let v = self.numeric_args(name, &args, 3)?;
                Ok(Variant::Vector3([v[0], v[1], v[2]]))
            }
            "Vector4" => {
                let v = self.numeric_args(name, &args, 4)?;
                Ok(Variant::Vector4([v[0], v[1], v[2], v[3]]))
            }
            "Color" => {
                let v = self.numeric_args(name, &args, 4)?;
                Ok(Variant::Color([v[0], v[1], v[2], v[3]]))
            }
            "Quaternion" => {
                let v = self.numeric_args(name, &args, 4)?;
                Ok(Variant::Quaternion([v[0], v[1], v[2], v[3]]))
            }
            "Transform3D" => {
                let v = self.numeric_args(name, &args, 12)?;
                let mut t = [0.0f32; 12];
                t.copy_from_slice(&v);
                Ok(Variant::Transform3D(Transform3D::from_flat(t)))
            }
            "AABB" | "Aabb" => {
                let v = self.numeric_args(name, &args, 6)?;
                Ok(Variant::Aabb(Aabb {
                    position: [v[0], v[1], v[2]],
                    size: [v[3], v[4], v[5]],
                }))
            }
            "Rect2" => {
                let v = self.numeric_args(name, &args, 4)?;
                Ok(Variant::Rect2(Rect2 {
                    position: [v[0], v[1]],
                    size: [v[2], v[3]],
                }))
            }
            "NodePath" => match args.as_slice() {
                [Variant::String(s)] => Ok(Variant::NodePath(s.clone())),
                _ => Err(err_at("NodePath espera uma string".into())),
            },
            "ExtResource" => match args.as_slice() {
                [Variant::String(s)] => Ok(Variant::ExtResource(s.clone())),
                _ => Err(err_at("ExtResource espera uma string (id)".into())),
            },
            "SubResource" => match args.as_slice() {
                [Variant::String(s)] => Ok(Variant::SubResource(s.clone())),
                _ => Err(err_at("SubResource espera uma string (id)".into())),
            },
            "PackedByteArray" => {
                let mut out = Vec::with_capacity(args.len());
                for a in args {
                    let Some(i) = a.as_i64() else {
                        return Err(err_at(format!(
                            "PackedByteArray espera inteiros, veio {}",
                            a.type_name()
                        )));
                    };
                    let b = u8::try_from(i).map_err(|_| {
                        err_at(format!("PackedByteArray: valor fora de 0..=255: {i}"))
                    })?;
                    out.push(b);
                }
                Ok(Variant::PackedByteArray(out))
            }
            "PackedInt32Array" => {
                let mut out = Vec::with_capacity(args.len());
                for a in args {
                    let Some(i) = a.as_i64() else {
                        return Err(err_at(format!(
                            "PackedInt32Array espera inteiros, veio {}",
                            a.type_name()
                        )));
                    };
                    let n = i32::try_from(i)
                        .map_err(|_| err_at(format!("PackedInt32Array: valor fora de i32: {i}")))?;
                    out.push(n);
                }
                Ok(Variant::PackedInt32Array(out))
            }
            "PackedInt64Array" => {
                let mut out = Vec::with_capacity(args.len());
                for a in args {
                    let Some(i) = a.as_i64() else {
                        return Err(err_at(format!(
                            "PackedInt64Array espera inteiros, veio {}",
                            a.type_name()
                        )));
                    };
                    out.push(i);
                }
                Ok(Variant::PackedInt64Array(out))
            }
            "PackedFloat32Array" => {
                let mut out = Vec::with_capacity(args.len());
                for a in args {
                    let Some(f) = a.as_f64() else {
                        return Err(err_at(format!(
                            "PackedFloat32Array espera números, veio {}",
                            a.type_name()
                        )));
                    };
                    out.push(f as f32);
                }
                Ok(Variant::PackedFloat32Array(out))
            }
            "PackedFloat64Array" => {
                let mut out = Vec::with_capacity(args.len());
                for a in args {
                    let Some(f) = a.as_f64() else {
                        return Err(err_at(format!(
                            "PackedFloat64Array espera números, veio {}",
                            a.type_name()
                        )));
                    };
                    out.push(f);
                }
                Ok(Variant::PackedFloat64Array(out))
            }
            "PackedStringArray" => {
                let mut out = Vec::with_capacity(args.len());
                for a in args {
                    match a {
                        Variant::String(s) => out.push(s),
                        outro => {
                            return Err(err_at(format!(
                                "PackedStringArray espera strings, veio {}",
                                outro.type_name()
                            )))
                        }
                    }
                }
                Ok(Variant::PackedStringArray(out))
            }
            "PackedVector2Array" => {
                if args.iter().all(|a| matches!(a, Variant::Vector2(_))) {
                    let out = args
                        .into_iter()
                        .filter_map(|a| match a {
                            Variant::Vector2(v) => Some(v),
                            _ => None,
                        })
                        .collect();
                    Ok(Variant::PackedVector2Array(out))
                } else {
                    let nums = numeric_list(&args).map_err(&err_at)?;
                    if nums.len() % 2 != 0 {
                        return Err(err_at("PackedVector2Array espera pares de números".into()));
                    }
                    let out = nums.chunks(2).map(|c| [c[0], c[1]]).collect();
                    Ok(Variant::PackedVector2Array(out))
                }
            }
            "PackedVector3Array" => {
                if args.iter().all(|a| matches!(a, Variant::Vector3(_))) {
                    let out = args
                        .into_iter()
                        .filter_map(|a| match a {
                            Variant::Vector3(v) => Some(v),
                            _ => None,
                        })
                        .collect();
                    Ok(Variant::PackedVector3Array(out))
                } else {
                    let nums = numeric_list(&args).map_err(&err_at)?;
                    if nums.len() % 3 != 0 {
                        return Err(err_at("PackedVector3Array espera trios de números".into()));
                    }
                    let out = nums.chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
                    Ok(Variant::PackedVector3Array(out))
                }
            }
            "PackedColorArray" => {
                if args.iter().all(|a| matches!(a, Variant::Color(_))) {
                    let out = args
                        .into_iter()
                        .filter_map(|a| match a {
                            Variant::Color(v) => Some(v),
                            _ => None,
                        })
                        .collect();
                    Ok(Variant::PackedColorArray(out))
                } else {
                    let nums = numeric_list(&args).map_err(&err_at)?;
                    if nums.len() % 4 != 0 {
                        return Err(err_at(
                            "PackedColorArray espera quartetos de números".into(),
                        ));
                    }
                    let out = nums.chunks(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
                    Ok(Variant::PackedColorArray(out))
                }
            }
            outro => Err(err_at(format!("tipo de valor desconhecido: {outro:?}"))),
        }
    }

    fn array(&mut self) -> Result<Variant, ParseError> {
        self.bump(); // [
        let mut out = Vec::new();
        loop {
            self.skip_ws_comments();
            if self.peek() == Some(']') {
                self.bump();
                return Ok(Variant::Array(out));
            }
            let v = self.value()?;
            out.push(v);
            self.skip_ws_comments();
            match self.peek() {
                Some(',') => {
                    self.bump();
                }
                Some(']') => {
                    self.bump();
                    return Ok(Variant::Array(out));
                }
                Some(c) => {
                    return Err(self.err(format!("esperava ',' ou ']' no array, encontrei {c:?}")))
                }
                None => return Err(self.err("array sem ']' de fechamento")),
            }
        }
    }

    fn dictionary(&mut self) -> Result<Variant, ParseError> {
        self.bump(); // {
        let mut out = BTreeMap::new();
        loop {
            self.skip_ws_comments();
            if self.peek() == Some('}') {
                self.bump();
                return Ok(Variant::Dictionary(out));
            }
            let key = match self.peek() {
                Some('"') => self.string()?,
                Some(c) => {
                    return Err(self.err(format!(
                        "chave de dicionário deve ser string entre aspas, veio {c:?}"
                    )))
                }
                None => return Err(self.err("dicionário sem '}' de fechamento")),
            };
            self.skip_ws_comments();
            if self.peek() != Some(':') {
                return Err(self.err("esperava ':' depois da chave do dicionário"));
            }
            self.bump();
            let value = self.value()?;
            out.insert(key, value);
            self.skip_ws_comments();
            match self.peek() {
                Some(',') => {
                    self.bump();
                }
                Some('}') => {
                    self.bump();
                    return Ok(Variant::Dictionary(out));
                }
                Some(c) => {
                    return Err(self.err(format!(
                        "esperava ',' ou '}}' no dicionário, encontrei {c:?}"
                    )))
                }
                None => return Err(self.err("dicionário sem '}' de fechamento")),
            }
        }
    }
}

fn numeric_list(args: &[Variant]) -> Result<Vec<f32>, String> {
    let mut out = Vec::with_capacity(args.len());
    for a in args {
        match a {
            Variant::Int(i) => out.push(*i as f32),
            Variant::Float(f) => out.push(*f as f32),
            outro => {
                return Err(format!(
                    "Packed*Array espera números ou vetores, veio {}",
                    outro.type_name()
                ))
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn roundtrip(v: Variant) {
        let text = v.format();
        let back = Variant::parse(&text).unwrap_or_else(|e| panic!("{text:?}: {e}"));
        assert_eq!(back, v, "texto={text:?}");
        assert_eq!(back.format(), text);
    }

    #[test]
    fn roundtrip_todos_os_tipos() {
        roundtrip(Variant::Nil);
        roundtrip(Variant::Bool(true));
        roundtrip(Variant::Bool(false));
        roundtrip(Variant::Int(-42));
        roundtrip(Variant::Int(i64::MAX));
        roundtrip(Variant::Float(0.0));
        roundtrip(Variant::Float(-0.0));
        roundtrip(Variant::Float(3.141592653589793));
        roundtrip(Variant::Float(1e-300));
        roundtrip(Variant::Float(1.5e20));
        roundtrip(Variant::String("oi \"mundo\"\n\t\\ fim".into()));
        roundtrip(Variant::String("ação 🌍".into()));
        roundtrip(Variant::NodePath("../Pai/Filho".into()));
        roundtrip(Variant::Vector2([1.0, -2.5]));
        roundtrip(Variant::Vector3([1.0, 2.0, 3.5]));
        roundtrip(Variant::Vector4([0.0, 0.25, 0.5, 1.0]));
        roundtrip(Variant::Color([0.2, 0.4, 0.6, 1.0]));
        roundtrip(Variant::Quaternion([0.0, 0.25, 0.0, 0.9682458]));
        roundtrip(Variant::Transform3D(Transform3D::from_trs(
            [1.0, 2.0, 3.0],
            [0.0, 0.0, 0.38268343, 0.9238795],
            [2.0, 1.0, 1.0],
        )));
        roundtrip(Variant::Aabb(Aabb::new([-1.0, 0.0, -2.0], [2.0, 3.0, 4.0])));
        roundtrip(Variant::Rect2(Rect2::new([1.0, 2.0], [3.0, 4.0])));
        roundtrip(Variant::Array(vec![
            Variant::Int(1),
            Variant::Array(vec![Variant::String("a".into()), Variant::Nil]),
            Variant::Dictionary(BTreeMap::from([("k".to_string(), Variant::Bool(true))])),
        ]));
        roundtrip(Variant::Dictionary(BTreeMap::from([
            ("z".to_string(), Variant::Int(1)),
            ("a".to_string(), Variant::Vector3([1.0, 2.0, 3.0])),
        ])));
        roundtrip(Variant::PackedByteArray(vec![0, 1, 255]));
        roundtrip(Variant::PackedInt32Array(vec![-1, 0, i32::MAX]));
        roundtrip(Variant::PackedInt64Array(vec![i64::MIN, 0, i64::MAX]));
        roundtrip(Variant::PackedFloat32Array(vec![0.1, -2.5, 1.0]));
        roundtrip(Variant::PackedFloat64Array(vec![
            0.1,
            1.23456789012345,
            -1e-200,
        ]));
        roundtrip(Variant::PackedStringArray(vec![
            "a".into(),
            "b \"c\"".into(),
        ]));
        roundtrip(Variant::PackedVector2Array(vec![[1.0, 2.0], [3.0, 4.0]]));
        roundtrip(Variant::PackedVector3Array(vec![[1.0, 2.0, 3.0]]));
        roundtrip(Variant::PackedColorArray(vec![[0.1, 0.2, 0.3, 1.0]]));
        roundtrip(Variant::ExtResource("1_mat".into()));
        roundtrip(Variant::SubResource("Box_1".into()));
        roundtrip(Variant::Object(
            "Node".into(),
            vec![("nome".into(), Variant::String("x".into()))],
        ));
    }

    #[test]
    fn floats_nunca_viram_int_e_roundtrip_exato() {
        for f in [
            0.0f64,
            1.0,
            -1.0,
            0.1,
            1.0 / 3.0,
            1e-10,
            1e10,
            f32::from_bits(0x3f800001) as f64,
            f32::EPSILON as f64,
        ] {
            let v = Variant::Float(f);
            let text = v.format();
            assert!(
                text.contains('.')
                    || text.contains('e')
                    || text.contains("inf")
                    || text.contains("nan"),
                "float sem ponto/expoente: {text}"
            );
            let back = Variant::parse(&text).unwrap();
            match back {
                Variant::Float(g) => assert_eq!(g.to_bits(), f.to_bits(), "{text}"),
                outro => panic!("virou {outro:?}"),
            }
        }
        // Float "inteiro" continua float.
        assert_eq!(Variant::parse("2.0").unwrap(), Variant::Float(2.0));
        assert_eq!(Variant::parse("2").unwrap(), Variant::Int(2));
    }

    #[test]
    fn numeros_underscores_cientificos_sinais() {
        assert_eq!(
            Variant::parse("1_000_000").unwrap(),
            Variant::Int(1_000_000)
        );
        assert_eq!(Variant::parse("-4_2").unwrap(), Variant::Int(-42));
        assert_eq!(Variant::parse("+7").unwrap(), Variant::Int(7));
        assert_eq!(Variant::parse("1.5e-3").unwrap(), Variant::Float(0.0015));
        assert_eq!(Variant::parse("-2E2").unwrap(), Variant::Float(-200.0));
        assert_eq!(Variant::parse("1.0_5").unwrap(), Variant::Float(1.05));
        assert_eq!(
            Variant::parse("inf").unwrap(),
            Variant::Float(f64::INFINITY)
        );
        assert!(matches!(
            Variant::parse("-inf").unwrap(),
            Variant::Float(f) if f == f64::NEG_INFINITY
        ));
        assert!(Variant::parse("12.3.4").is_err());
        assert!(Variant::parse("1e").is_err());
        assert!(Variant::parse(".5").unwrap() == Variant::Float(0.5));
        assert!(Variant::parse("999999999999999999999999999").is_err());
    }

    #[test]
    fn strings_escapes() {
        let v = Variant::parse(r#""linha\n\t\"aspas\" \\ \u{1F30D} \u0041""#).unwrap();
        assert_eq!(v, Variant::String("linha\n\t\"aspas\" \\ 🌍 A".into()));
        assert_eq!(
            Variant::parse(r#""\r\b\f\/\0""#).unwrap(),
            Variant::String("\r\u{8}\u{c}/\0".into())
        );
        assert!(Variant::parse("\"sem fim").is_err());
        assert_eq!(
            Variant::parse("\"quebra\nlinha\"").unwrap(),
            Variant::String("quebra\nlinha".into())
        );
        assert!(Variant::parse(r#""\x""#).is_err());
        assert!(Variant::parse(r#""\u{110000}""#).is_err());
    }

    #[test]
    fn comentarios_e_multilinha() {
        let text = r#"
        ; comentário no começo
        {
            "a": Vector3(
                1, 2, 3 ; dentro
            ),
            # outro comentário
            "b": [
                1,
                2,
            ],
        } ; fim
        "#;
        let v = Variant::parse(text).unwrap();
        assert_eq!(v.get("a"), Some(&Variant::Vector3([1.0, 2.0, 3.0])));
        assert_eq!(
            v.get("b"),
            Some(&Variant::Array(vec![Variant::Int(1), Variant::Int(2)]))
        );
    }

    #[test]
    fn erros_com_linha_e_coluna() {
        let e = Variant::parse("Vector3(1, 2)").unwrap_err();
        assert_eq!(e.line, 1);
        assert!(e.message.contains("Vector3"), "{e}");
        let e = Variant::parse("[\n  1,\n  2\n").unwrap_err();
        assert!(e.line >= 3, "{e}");
        let e = Variant::parse("{\n  \"a\": 1,\n  \"b\": @\n}").unwrap_err();
        assert_eq!(e.line, 3);
        assert!(e.column >= 8, "{e}");
        assert!(e.to_string().contains("linha 3"));
        assert!(e
            .display_with_file("cena.tcena")
            .starts_with("cena.tcena:3:"));
        let e = Variant::parse("Vector2(1, 2) lixo").unwrap_err();
        assert!(e.message.contains("sobrando"));
        let e = Variant::parse("{1: 2}").unwrap_err();
        assert!(e.message.contains("chave"));
        let e = Variant::parse("PackedByteArray(256)").unwrap_err();
        assert!(e.message.contains("255"));
        let e = Variant::parse("Foo(1)").unwrap_err();
        assert!(e.message.contains("desconhecido"));
    }

    #[test]
    fn json_ida_e_volta_meta() {
        let value = serde_json::json!({
            "autor": "teste",
            "versao": 2,
            "peso": 1.5,
            "lista": [1, "dois", true, null],
            "nested": {"a": 1}
        });
        let v = Variant::from_json(&value);
        assert_eq!(v.to_json(), value);
        let v2 = Variant::parse(&v.format()).unwrap();
        assert_eq!(v2.to_json(), value);
    }

    #[test]
    fn packed_aceita_formas_alternativas() {
        assert_eq!(
            Variant::parse("PackedVector2Array(1, 2, 3, 4)").unwrap(),
            Variant::PackedVector2Array(vec![[1.0, 2.0], [3.0, 4.0]])
        );
        assert_eq!(
            Variant::parse("PackedVector3Array(Vector3(1, 2, 3))").unwrap(),
            Variant::PackedVector3Array(vec![[1.0, 2.0, 3.0]])
        );
        assert_eq!(
            Variant::parse("PackedColorArray(1, 0, 0, 1)").unwrap(),
            Variant::PackedColorArray(vec![[1.0, 0.0, 0.0, 1.0]])
        );
        assert_eq!(
            Variant::parse("Object(Node, \"x\", 1)").unwrap(),
            Variant::Object("Node".into(), vec![("x".into(), Variant::Int(1))])
        );
    }

    #[test]
    fn transform3d_trs_aproxima() {
        let q = [0.0f32, 0.0, 0.38268343, 0.9238795];
        let t = Transform3D::from_trs([1.0, 2.0, 3.0], q, [2.0, 3.0, 4.0]);
        let (tr, q2, es) = t.to_trs();
        assert_eq!(tr, [1.0, 2.0, 3.0]);
        for i in 0..4 {
            assert!((q2[i] - q[i]).abs() < 1e-5, "{q2:?}");
        }
        for i in 0..3 {
            assert!((es[i] - [2.0, 3.0, 4.0][i]).abs() < 1e-5, "{es:?}");
        }
        let id = Transform3D::from_trs([0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0], [1.0, 1.0, 1.0]);
        let (tr, q, es) = id.to_trs();
        assert_eq!(tr, [0.0, 0.0, 0.0]);
        assert_eq!(q, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(es, [1.0, 1.0, 1.0]);
    }
}
