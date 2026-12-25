//! KiCad 10 PCB import/export.
//!
//! The importer understands the parts of a `.kicad_pcb` that the anima board
//! model can edit (footprints, pads, tracks, vias, nets, board outline) and
//! keeps every other node verbatim so a round trip through techne does not
//! lose zones, silkscreen, texts, dimensions, 3D models, etc.

use super::*;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};

/// Highest KiCad board format version this module knows how to read.
pub const MAX_KICAD_VERSION: u32 = 20260206;

// ── S-expression parser ────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
enum Sexp {
    Atom {
        value: String,
        start: usize,
        end: usize,
    },
    Str {
        value: String,
        start: usize,
        end: usize,
    },
    List {
        items: Vec<Sexp>,
        start: usize,
        end: usize,
    },
}

impl Sexp {
    fn head(&self) -> Option<&str> {
        match self {
            Sexp::List { items, .. } => items.first().and_then(|v| v.as_str()),
            _ => None,
        }
    }

    fn items(&self) -> &[Sexp] {
        match self {
            Sexp::List { items, .. } => items,
            _ => &[],
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Sexp::Atom { value, .. } | Sexp::Str { value, .. } => Some(value),
            Sexp::List { .. } => None,
        }
    }

    /// Exact text of this node in the original document.
    fn raw<'a>(&self, src: &'a str) -> &'a str {
        let (start, end) = match self {
            Sexp::Atom { start, end, .. }
            | Sexp::Str { start, end, .. }
            | Sexp::List { start, end, .. } => (*start, *end),
        };
        &src[start..end]
    }

    /// Serializes the node back to S-expression text (strings escaped).
    #[allow(dead_code)]
    fn render(&self) -> String {
        match self {
            Sexp::Atom { value, .. } => value.clone(),
            Sexp::Str { value, .. } => format!("\"{}\"", escape_str(value)),
            Sexp::List { items, .. } => {
                let mut out = String::from("(");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(' ');
                    }
                    out.push_str(&item.render());
                }
                out.push(')');
                out
            }
        }
    }
}

fn parse_error(src: &str, pos: usize, msg: &str) -> String {
    let pos = pos.min(src.len());
    let before = &src[..pos];
    let line = before.bytes().filter(|&b| b == b'\n').count() + 1;
    let col = before
        .rsplit('\n')
        .next()
        .map(|l| l.chars().count() + 1)
        .unwrap_or(1);
    format!("não é um .kicad_pcb (linha {line}, coluna {col}): {msg}")
}

struct Parser<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Parser { src, pos: 0 }
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.bump();
            } else {
                break;
            }
        }
    }

    fn parse_node(&mut self) -> Result<Sexp, String> {
        self.skip_ws();
        let start = self.pos;
        let Some(c) = self.peek() else {
            return Err(parse_error(
                self.src,
                self.pos,
                "fim inesperado da expressão",
            ));
        };
        match c {
            '(' => {
                self.bump();
                let mut items = Vec::new();
                loop {
                    self.skip_ws();
                    match self.peek() {
                        None => {
                            return Err(parse_error(
                                self.src,
                                start,
                                "falta ')' para fechar a lista",
                            ))
                        }
                        Some(')') => {
                            self.bump();
                            break;
                        }
                        Some(_) => items.push(self.parse_node()?),
                    }
                }
                Ok(Sexp::List {
                    items,
                    start,
                    end: self.pos,
                })
            }
            ')' => Err(parse_error(self.src, start, "')' inesperado")),
            '"' => self.parse_string(),
            _ => {
                while let Some(ch) = self.peek() {
                    if ch.is_whitespace() || ch == '(' || ch == ')' || ch == '"' {
                        break;
                    }
                    self.bump();
                }
                let value = self.src[start..self.pos].to_string();
                if value.is_empty() {
                    return Err(parse_error(self.src, start, "token inválido"));
                }
                Ok(Sexp::Atom {
                    value,
                    start,
                    end: self.pos,
                })
            }
        }
    }

    fn parse_string(&mut self) -> Result<Sexp, String> {
        let start = self.pos;
        self.bump(); // opening quote
        let mut value = String::new();
        loop {
            let Some(c) = self.bump() else {
                return Err(parse_error(
                    self.src,
                    start,
                    "string sem aspas de fechamento",
                ));
            };
            if c == '"' {
                break;
            }
            if c == '\\' {
                let Some(escaped) = self.bump() else {
                    return Err(parse_error(
                        self.src,
                        self.pos,
                        "escape incompleto dentro da string",
                    ));
                };
                value.push(match escaped {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    other => other,
                });
            } else {
                value.push(c);
            }
        }
        Ok(Sexp::Str {
            value,
            start,
            end: self.pos,
        })
    }
}

fn parse_document(text: &str) -> Result<Sexp, String> {
    let mut parser = Parser::new(text);
    parser.skip_ws();
    if parser.peek().is_none() {
        return Err(parse_error(text, 0, "arquivo vazio"));
    }
    let root = parser.parse_node()?;
    parser.skip_ws();
    if parser.pos < text.len() {
        return Err(parse_error(
            text,
            parser.pos,
            "conteúdo extra depois da expressão principal",
        ));
    }
    Ok(root)
}

fn parse_kicad_root(text: &str) -> Result<Sexp, String> {
    let root = parse_document(text)?;
    if root.head() != Some("kicad_pcb") {
        return Err(parse_error(text, 0, "esperado (kicad_pcb ...) na raiz"));
    }
    Ok(root)
}

fn escape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

fn child<'a>(node: &'a Sexp, name: &str) -> Option<&'a Sexp> {
    node.items().iter().find(|c| c.head() == Some(name))
}

fn num_at(node: &Sexp, idx: usize, default: f32) -> f32 {
    node.items()
        .get(idx)
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(default)
}

fn point_of(node: &Sexp) -> Option<(f32, f32)> {
    let x = node.items().get(1)?.as_str()?.parse::<f32>().ok()?;
    let y = node.items().get(2)?.as_str()?.parse::<f32>().ok()?;
    Some((x, y))
}

fn child_point(node: &Sexp, name: &str) -> Option<(f32, f32)> {
    child(node, name).and_then(point_of)
}

fn layer_of(node: &Sexp) -> Option<&str> {
    child(node, "layer")
        .and_then(|l| l.items().get(1))
        .and_then(|v| v.as_str())
}

fn resolve_net(node: &Sexp, table: &HashMap<u64, String>) -> String {
    let args = &node.items()[1..];
    if args.is_empty() {
        return String::new();
    }
    let first = args[0].as_str().unwrap_or("");
    if let Ok(id) = first.parse::<u64>() {
        if let Some(name) = args.get(1).and_then(|v| v.as_str()) {
            return name.to_string();
        }
        return table.get(&id).cloned().unwrap_or_default();
    }
    first.to_string()
}

// ── Import report ──────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub footprints: usize,
    pub pads: usize,
    pub tracks: usize,
    pub vias: usize,
    pub nets: usize,
    pub outline: String,
    pub preserved: Vec<(String, usize)>,
    pub unsupported: Vec<String>,
    pub warnings: Vec<String>,
}

impl ImportReport {
    pub fn summary(&self) -> String {
        let mut out = format!(
            "{} pegadas, {} pads, {} trilhas, {} vias, {} redes",
            self.footprints, self.pads, self.tracks, self.vias, self.nets
        );
        if !self.outline.is_empty() {
            let _ = write!(out, "; contorno {}", self.outline);
        }
        if !self.preserved.is_empty() {
            let items: Vec<String> = self
                .preserved
                .iter()
                .map(|(kind, n)| format!("{n} {kind}"))
                .collect();
            let _ = write!(out, "; preservado: {}", items.join(", "));
        }
        if !self.warnings.is_empty() {
            let _ = write!(out, "; {} aviso(s)", self.warnings.len());
        }
        out
    }
}

// ── Outline collection ─────────────────────────────────────────────────────

#[derive(Default)]
struct OutlineCollector {
    has_edge: bool,
    has_rect: bool,
    has_circle: bool,
    rect_min: Option<(f32, f32)>,
    rect_max: Option<(f32, f32)>,
    /// Polylines (points, is_closed_polygon). Lines and arcs are open.
    pieces: Vec<(Vec<(f32, f32)>, bool)>,
    points: Vec<(f32, f32)>,
}

impl OutlineCollector {
    fn add(&mut self, node: &Sexp) {
        match node.head() {
            Some("gr_rect") => {
                self.has_edge = true;
                self.has_rect = true;
                if let (Some(a), Some(b)) = (child_point(node, "start"), child_point(node, "end")) {
                    let lo = (a.0.min(b.0), a.1.min(b.1));
                    let hi = (a.0.max(b.0), a.1.max(b.1));
                    self.rect_min = Some(match self.rect_min {
                        None => lo,
                        Some(m) => (m.0.min(lo.0), m.1.min(lo.1)),
                    });
                    self.rect_max = Some(match self.rect_max {
                        None => hi,
                        Some(m) => (m.0.max(hi.0), m.1.max(hi.1)),
                    });
                }
            }
            Some("gr_line") => {
                self.has_edge = true;
                if let (Some(a), Some(b)) = (child_point(node, "start"), child_point(node, "end")) {
                    self.points.push(a);
                    self.points.push(b);
                    self.pieces.push((vec![a, b], false));
                }
            }
            Some("gr_poly") => {
                self.has_edge = true;
                let mut pts = Vec::new();
                if let Some(pts_node) = child(node, "pts") {
                    for item in &pts_node.items()[1..] {
                        if item.head() == Some("xy") {
                            if let Some(p) = point_of(item) {
                                pts.push(p);
                            }
                        }
                    }
                }
                self.points.extend(pts.iter().copied());
                if pts.len() >= 2 {
                    self.pieces.push((pts, true));
                }
            }
            Some("gr_arc") => {
                self.has_edge = true;
                let start = child_point(node, "start");
                let mid = child_point(node, "mid");
                let end = child_point(node, "end");
                match (start, end) {
                    (Some(a), Some(b)) => {
                        let pts = match mid {
                            Some(m) => sample_arc(a, m, b, 8),
                            None => vec![a, b],
                        };
                        self.points.extend(pts.iter().copied());
                        self.pieces.push((pts, false));
                    }
                    (Some(a), None) => self.points.push(a),
                    (None, Some(b)) => self.points.push(b),
                    _ => {}
                }
            }
            Some("gr_circle") => {
                self.has_edge = true;
                self.has_circle = true;
                if let (Some(center), Some(end)) =
                    (child_point(node, "center"), child_point(node, "end"))
                {
                    let r = ((end.0 - center.0).powi(2) + (end.1 - center.1).powi(2)).sqrt();
                    for i in 0..16 {
                        let ang = i as f32 * std::f32::consts::TAU / 16.0;
                        self.points
                            .push((center.0 + r * ang.cos(), center.1 + r * ang.sin()));
                    }
                }
            }
            _ => {}
        }
    }
}

fn sample_arc(
    start: (f32, f32),
    mid: (f32, f32),
    end: (f32, f32),
    segments: usize,
) -> Vec<(f32, f32)> {
    let (ax, ay) = (start.0 as f64, start.1 as f64);
    let (bx, by) = (mid.0 as f64, mid.1 as f64);
    let (cx, cy) = (end.0 as f64, end.1 as f64);
    let d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
    if d.abs() < 1e-12 {
        return vec![start, mid, end];
    }
    let ux = ((ax * ax + ay * ay) * (by - cy)
        + (bx * bx + by * by) * (cy - ay)
        + (cx * cx + cy * cy) * (ay - by))
        / d;
    let uy = ((ax * ax + ay * ay) * (cx - bx)
        + (bx * bx + by * by) * (ax - cx)
        + (cx * cx + cy * cy) * (bx - ax))
        / d;
    let r = ((ax - ux).powi(2) + (ay - uy).powi(2)).sqrt();
    let a0 = (ay - uy).atan2(ax - ux);
    let am = (by - uy).atan2(bx - ux);
    let a2 = (cy - uy).atan2(cx - ux);
    let tau = std::f64::consts::TAU;
    let norm = |a: f64| {
        let mut v = a % tau;
        if v < 0.0 {
            v += tau;
        }
        v
    };
    let ccw_delta = norm(a2 - a0);
    let mid_ccw = norm(am - a0);
    let delta = if mid_ccw <= ccw_delta + 1e-9 {
        ccw_delta
    } else {
        ccw_delta - tau
    };
    let mut out = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = i as f64 / segments as f64;
        let ang = a0 + delta * t;
        out.push(((ux + r * ang.cos()) as f32, (uy + r * ang.sin()) as f32));
    }
    if let Some(first) = out.first_mut() {
        *first = start;
    }
    if let Some(last) = out.last_mut() {
        *last = end;
    }
    out
}

type PtKey = (i64, i64);

fn pt_key(p: (f32, f32)) -> PtKey {
    (
        (p.0 as f64 * 1000.0).round() as i64,
        (p.1 as f64 * 1000.0).round() as i64,
    )
}

fn assemble_simple_contour(pieces: &[(Vec<(f32, f32)>, bool)]) -> Option<Vec<(f32, f32)>> {
    let mut edges: Vec<(PtKey, PtKey)> = Vec::new();
    let mut coords: HashMap<PtKey, (f32, f32)> = HashMap::new();
    for (pts, closed) in pieces {
        if pts.len() < 2 {
            continue;
        }
        let mut seq = pts.clone();
        if *closed {
            if let (Some(first), Some(last)) = (seq.first().copied(), seq.last().copied()) {
                if pt_key(first) != pt_key(last) {
                    seq.push(first);
                }
            }
        }
        for pair in seq.windows(2) {
            let ka = pt_key(pair[0]);
            let kb = pt_key(pair[1]);
            if ka == kb {
                continue;
            }
            coords.entry(ka).or_insert(pair[0]);
            coords.entry(kb).or_insert(pair[1]);
            edges.push((ka, kb));
        }
    }
    if edges.len() < 3 {
        return None;
    }
    let mut adj: HashMap<PtKey, Vec<usize>> = HashMap::new();
    for (ei, (a, b)) in edges.iter().enumerate() {
        adj.entry(*a).or_default().push(ei);
        adj.entry(*b).or_default().push(ei);
    }
    if adj.values().any(|inc| inc.len() != 2) {
        return None;
    }
    let start = edges[0].0;
    let mut used = vec![false; edges.len()];
    let mut order: Vec<PtKey> = vec![start];
    let mut cur = start;
    let mut prev_edge: Option<usize> = None;
    let mut count = 0usize;
    loop {
        let inc = adj.get(&cur)?;
        let &ei = inc.iter().find(|&&e| Some(e) != prev_edge)?;
        if used[ei] {
            return None;
        }
        used[ei] = true;
        count += 1;
        let (a, b) = edges[ei];
        let next = if a == cur { b } else { a };
        if next == start {
            break;
        }
        if order.contains(&next) {
            return None;
        }
        order.push(next);
        prev_edge = Some(ei);
        cur = next;
        if count > edges.len() {
            return None;
        }
    }
    if count != edges.len() || order.len() < 3 {
        return None;
    }
    Some(order.iter().map(|k| coords[k]).collect())
}

fn finalize_outline(
    collected: &OutlineCollector,
    warnings: &mut Vec<String>,
) -> (f32, f32, (f32, f32), Vec<(f32, f32)>, String) {
    if !collected.has_edge {
        warnings.push("sem contorno Edge.Cuts; usando placa 100×80 mm".into());
        return (100.0, 80.0, (0.0, 0.0), Vec::new(), String::new());
    }
    let mut bbox: Option<(f32, f32, f32, f32)> = None;
    let mut expand = |p: (f32, f32)| {
        bbox = Some(match bbox {
            None => (p.0, p.1, p.0, p.1),
            Some((minx, miny, maxx, maxy)) => {
                (minx.min(p.0), miny.min(p.1), maxx.max(p.0), maxy.max(p.1))
            }
        });
    };
    if collected.has_rect {
        if let (Some(lo), Some(hi)) = (collected.rect_min, collected.rect_max) {
            expand(lo);
            expand(hi);
        }
    }
    for p in &collected.points {
        expand(*p);
    }
    let Some((minx, miny, maxx, maxy)) = bbox else {
        warnings
            .push("contorno Edge.Cuts sem geometria reconhecível; usando placa 100×80 mm".into());
        return (100.0, 80.0, (0.0, 0.0), Vec::new(), String::new());
    };
    let width = (maxx - minx).max(0.0).max(10.0);
    let height = (maxy - miny).max(0.0).max(10.0);
    let origin = if minx.abs() > 1e-4 || miny.abs() > 1e-4 {
        (minx, miny)
    } else {
        (0.0, 0.0)
    };
    let mut poly = Vec::new();
    if !collected.has_rect && !collected.has_circle {
        if let Some(p) = assemble_simple_contour(&collected.pieces) {
            poly = p;
        }
    }
    let description = if !poly.is_empty() {
        format!("polígono de {} pontos", poly.len())
    } else if collected.has_rect {
        format!("retângulo de {}×{} mm", fmt_num(width), fmt_num(height))
    } else {
        format!("bbox de {}×{} mm", fmt_num(width), fmt_num(height))
    };
    (width, height, origin, poly, description)
}

// ── Import ─────────────────────────────────────────────────────────────────

fn is_edge_node(node: &Sexp) -> bool {
    match node.head() {
        Some("gr_rect") => matches!(layer_of(node), Some("Edge.Cuts") | None),
        Some("gr_line") | Some("gr_arc") | Some("gr_circle") | Some("gr_poly") => {
            layer_of(node) == Some("Edge.Cuts")
        }
        _ => false,
    }
}

fn norm_deg(d: f32) -> f32 {
    let mut r = d % 360.0;
    if r > 180.0 {
        r -= 360.0;
    }
    if r <= -180.0 {
        r += 360.0;
    }
    if r.abs() < 1e-4 {
        0.0
    } else {
        r
    }
}

fn parse_pad(
    node: &Sexp,
    fp_rot: f32,
    nets: &HashMap<u64, String>,
    used_nets: &mut HashSet<String>,
    approx_shapes: &mut BTreeMap<String, usize>,
) -> Pad {
    let items = node.items();
    let number = items
        .get(1)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let kind_str = items.get(2).and_then(|v| v.as_str()).unwrap_or("smd");
    let shape = items.get(3).and_then(|v| v.as_str()).unwrap_or("rect");
    let kind = match kind_str {
        "thru_hole" => PadKind::ThruHole,
        "np_thru_hole" => PadKind::NpThruHole,
        _ => PadKind::Smd,
    };
    let round = shape == "circle";
    match shape {
        "circle" | "rect" | "roundrect" => {}
        other => {
            *approx_shapes.entry(other.to_string()).or_insert(0) += 1;
        }
    }
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    let mut rotation = 0.0f32;
    if let Some(at) = child(node, "at") {
        x = num_at(at, 1, 0.0);
        y = num_at(at, 2, 0.0);
        if let Some(abs_rot) = at
            .items()
            .get(3)
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<f32>().ok())
        {
            rotation = norm_deg(abs_rot - fp_rot);
        }
    }
    let mut w = 1.8f32;
    let mut h = 1.8f32;
    if let Some(size) = child(node, "size") {
        w = num_at(size, 1, 1.8);
        h = num_at(size, 2, w);
    }
    let mut drill = 0.0f32;
    if let Some(d) = child(node, "drill") {
        let mut oval = false;
        let mut nums: Vec<f32> = Vec::new();
        for item in &d.items()[1..] {
            if let Some(s) = item.as_str() {
                if s == "oval" {
                    oval = true;
                } else if let Ok(v) = s.parse::<f32>() {
                    nums.push(v);
                }
            }
        }
        if !nums.is_empty() {
            drill = if oval && nums.len() >= 2 {
                nums[0].min(nums[1])
            } else {
                nums[0]
            };
        }
    }
    let net = child(node, "net")
        .map(|n| resolve_net(n, nets))
        .unwrap_or_default();
    if !net.is_empty() {
        used_nets.insert(net.clone());
    }
    Pad {
        number,
        net,
        x,
        y,
        w,
        h,
        round,
        rotation,
        kind,
        drill,
    }
}

fn parse_footprint(
    node: &Sexp,
    src: &str,
    nets: &HashMap<u64, String>,
    used_nets: &mut HashSet<String>,
    approx_shapes: &mut BTreeMap<String, usize>,
) -> (Footprint, FpMeta) {
    let items = node.items();
    let library_id = items
        .get(1)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let mut side = Layer::Top;
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    let mut fp_rot = 0.0f32;
    let mut uuid = String::new();
    let mut prop_ref: Option<String> = None;
    let mut prop_val: Option<String> = None;
    let mut text_ref: Option<String> = None;
    let mut text_val: Option<String> = None;
    let mut pads = Vec::new();
    let mut preserved = Vec::new();

    for c in &items[1..] {
        let Some(head) = c.head() else {
            continue;
        };
        match head {
            "layer" => {
                side = match c.items().get(1).and_then(|v| v.as_str()) {
                    Some("B.Cu") => Layer::Bottom,
                    _ => Layer::Top,
                };
            }
            "at" => {
                x = num_at(c, 1, 0.0);
                y = num_at(c, 2, 0.0);
                fp_rot = num_at(c, 3, 0.0);
            }
            "uuid" => {
                if let Some(v) = c.items().get(1).and_then(|v| v.as_str()) {
                    uuid = v.to_string();
                }
            }
            "property" => {
                let key = c.items().get(1).and_then(|v| v.as_str()).unwrap_or("");
                let val = c
                    .items()
                    .get(2)
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                match key {
                    "Reference" => prop_ref = Some(val),
                    "Value" => prop_val = Some(val),
                    _ => preserved.push(c.raw(src).to_string()),
                }
            }
            "fp_text" => {
                let kind = c.items().get(1).and_then(|v| v.as_str()).unwrap_or("");
                let val = c
                    .items()
                    .get(2)
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                match kind {
                    "reference" => text_ref = Some(val),
                    "value" => text_val = Some(val),
                    _ => preserved.push(c.raw(src).to_string()),
                }
            }
            "attr" => {
                // Read and regenerated on export.
            }
            "pad" => pads.push(parse_pad(c, fp_rot, nets, used_nets, approx_shapes)),
            _ => preserved.push(c.raw(src).to_string()),
        }
    }

    let default_ref = library_id
        .rsplit(':')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("REF")
        .to_string();
    let reference = prop_ref
        .or(text_ref)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_ref);
    let value = prop_val.or(text_val).unwrap_or_default();

    let footprint = Footprint {
        reference: reference.clone(),
        value,
        x,
        y,
        rotation: fp_rot.round() as i32,
        pads,
    };
    let meta = FpMeta {
        side,
        library_id,
        origin: "importada".into(),
        preserved,
        uuid,
    };
    (footprint, meta)
}

fn parse_track(
    node: &Sexp,
    layer: Layer,
    nets: &HashMap<u64, String>,
    used_nets: &mut HashSet<String>,
) -> Track {
    let a = child_point(node, "start").unwrap_or((0.0, 0.0));
    let b = child_point(node, "end").unwrap_or((0.0, 0.0));
    let width = child(node, "width")
        .map(|w| num_at(w, 1, 0.25))
        .unwrap_or(0.25);
    let net = child(node, "net")
        .map(|n| resolve_net(n, nets))
        .unwrap_or_default();
    if !net.is_empty() {
        used_nets.insert(net.clone());
    }
    Track {
        a,
        b,
        width,
        layer,
        net,
    }
}

fn via_is_through(node: &Sexp) -> bool {
    let Some(layers) = child(node, "layers") else {
        return true;
    };
    let names: Vec<&str> = layers.items()[1..]
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    if names.is_empty() || names.iter().any(|n| *n == "*.Cu") {
        return true;
    }
    names.len() == 2 && names.iter().any(|n| *n == "F.Cu") && names.iter().any(|n| *n == "B.Cu")
}

fn parse_via(node: &Sexp, nets: &HashMap<u64, String>, used_nets: &mut HashSet<String>) -> Via {
    let (x, y) = child_point(node, "at").unwrap_or((0.0, 0.0));
    let size = child(node, "size")
        .map(|s| num_at(s, 1, 0.8))
        .unwrap_or(0.8);
    let drill = child(node, "drill")
        .map(|d| {
            let nums: Vec<f32> = d.items()[1..]
                .iter()
                .filter_map(|v| v.as_str())
                .filter_map(|s| s.parse::<f32>().ok())
                .collect();
            nums.first().copied().unwrap_or(0.4)
        })
        .unwrap_or(0.4);
    let net = child(node, "net")
        .map(|n| resolve_net(n, nets))
        .unwrap_or_default();
    if !net.is_empty() {
        used_nets.insert(net.clone());
    }
    Via {
        x,
        y,
        size,
        drill,
        net,
    }
}

/// Imports a KiCad 6–10 `.kicad_pcb`. Returns the board in model coordinates
/// (origin removed) plus a report of what was read, preserved or approximated.
pub fn import_pcb(
    text: &str,
    name: &str,
    path: Option<&str>,
) -> Result<(Pcb, ImportReport), String> {
    let root = parse_kicad_root(text)?;
    let root_items = root.items();

    let version = child(&root, "version")
        .and_then(|v| v.items().get(1))
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    if version > MAX_KICAD_VERSION {
        return Err(format!(
            "arquivo KiCad {version} (mais novo que {MAX_KICAD_VERSION}): exporte como KiCad 10 no KiCad antes de importar"
        ));
    }

    // Top-level net table (KiCad 6–9 style `(net 1 "GND")`; KiCad 10 also
    // allows `(net "GND")` without ids).
    let mut net_table: HashMap<u64, String> = HashMap::new();
    let mut declared_nets: HashSet<String> = HashSet::new();
    for node in &root_items[1..] {
        if node.head() == Some("net") {
            let items = node.items();
            if let Some(first) = items.get(1).and_then(|v| v.as_str()) {
                if let Ok(id) = first.parse::<u64>() {
                    let net_name = items
                        .get(2)
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    if !net_name.is_empty() {
                        declared_nets.insert(net_name.clone());
                    }
                    net_table.insert(id, net_name);
                } else if !first.is_empty() {
                    declared_nets.insert(first.to_string());
                }
            }
        }
    }

    let mut pcb = Pcb::new(name, 100.0, 80.0);
    pcb.kicad_version = version;
    pcb.origin_path = path.unwrap_or("").to_string();

    let mut used_nets: HashSet<String> = HashSet::new();
    let mut preserved_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut approx_shapes: BTreeMap<String, usize> = BTreeMap::new();
    let mut outline = OutlineCollector::default();
    let mut warnings: Vec<String> = Vec::new();

    macro_rules! keep_node {
        ($node:expr, $ty:expr) => {{
            pcb.preserved.push($node.raw(text).to_string());
            *preserved_counts.entry($ty.to_string()).or_insert(0) += 1;
        }};
    }

    for node in &root_items[1..] {
        let Some(head) = node.head() else {
            continue;
        };
        match head {
            "version" | "generator" | "generator_version" | "general" | "paper" | "title_block"
            | "layers" | "setup" | "net" | "embedded_fonts" | "property" => {}
            "footprint" => {
                let (fp, meta) =
                    parse_footprint(node, text, &net_table, &mut used_nets, &mut approx_shapes);
                pcb.meta.insert(fp.reference.clone(), meta);
                pcb.footprints.push(fp);
            }
            "segment" => {
                let layer = match layer_of(node) {
                    Some("B.Cu") => Layer::Bottom,
                    Some("F.Cu") | None => Layer::Top,
                    Some(_) => {
                        keep_node!(node, "segment");
                        continue;
                    }
                };
                let track = parse_track(node, layer, &net_table, &mut used_nets);
                pcb.tracks.push(track);
            }
            "arc" => {
                keep_node!(node, "arc");
            }
            "via" => {
                if via_is_through(node) {
                    let via = parse_via(node, &net_table, &mut used_nets);
                    pcb.vias.push(via);
                } else {
                    keep_node!(node, "via");
                }
            }
            "gr_rect" | "gr_line" | "gr_arc" | "gr_circle" | "gr_poly" => {
                if is_edge_node(node) {
                    outline.add(node);
                } else {
                    keep_node!(node, head);
                }
            }
            _ => {
                keep_node!(node, head);
            }
        }
    }

    if !approx_shapes.is_empty() {
        let total: usize = approx_shapes.values().sum();
        let details: Vec<String> = approx_shapes
            .iter()
            .map(|(shape, n)| format!("{n} {shape}"))
            .collect();
        warnings.push(format!(
            "{} pad{} com formato aproximado como retângulo ({})",
            total,
            if total == 1 { "" } else { "s" },
            details.join(", ")
        ));
    }

    let (width, height, origin, outline_poly, outline_desc) =
        finalize_outline(&outline, &mut warnings);
    pcb.width = width;
    pcb.height = height;
    pcb.origin = origin;
    pcb.outline = outline_poly;

    if origin.0 != 0.0 || origin.1 != 0.0 {
        for p in &mut pcb.outline {
            p.0 -= origin.0;
            p.1 -= origin.1;
        }
        for f in &mut pcb.footprints {
            f.x -= origin.0;
            f.y -= origin.1;
        }
        for t in &mut pcb.tracks {
            t.a.0 -= origin.0;
            t.a.1 -= origin.1;
            t.b.0 -= origin.0;
            t.b.1 -= origin.1;
        }
        for v in &mut pcb.vias {
            v.x -= origin.0;
            v.y -= origin.1;
        }
    }

    // Report of preserved top-level nodes and what was left out.
    let mut unsupported: Vec<String> = Vec::new();
    let gfx_total: usize = ["gr_line", "gr_poly", "gr_circle", "gr_arc", "gr_rect"]
        .iter()
        .filter_map(|k| preserved_counts.get(*k))
        .sum();
    for (kind, n) in &preserved_counts {
        let n = *n;
        let s = |count: usize| if count == 1 { "" } else { "s" };
        let msg = match kind.as_str() {
            "zone" => format!("{} zona{} preservada{} sem edição", n, s(n), s(n)),
            "gr_text" => format!("{} texto{} preservado{}", n, s(n), s(n)),
            "segment" => format!(
                "camadas internas preservadas: {} segmento{} sem edição",
                n,
                s(n)
            ),
            "via" => format!("vias cegas/enterradas preservadas: {} sem edição", n),
            "arc" => format!("arcos de trilha preservados: {} sem edição", n),
            "gr_line" | "gr_poly" | "gr_circle" | "gr_arc" | "gr_rect" => {
                if *kind == "gr_line" {
                    format!(
                        "{} elemento{} gráfico{} preservado{} sem edição",
                        gfx_total,
                        s(gfx_total),
                        s(gfx_total),
                        s(gfx_total)
                    )
                } else {
                    continue;
                }
            }
            _ => format!("{} {} preservado{} sem edição", n, kind, s(n)),
        };
        unsupported.push(msg);
    }

    let mut all_nets = declared_nets;
    all_nets.extend(used_nets);

    let mut report = ImportReport::default();
    report.footprints = pcb.footprints.len();
    report.pads = pcb.footprints.iter().map(|f| f.pads.len()).sum();
    report.tracks = pcb.tracks.len();
    report.vias = pcb.vias.len();
    report.nets = all_nets.len();
    report.outline = outline_desc;
    report.preserved = preserved_counts.into_iter().collect();
    report.unsupported = unsupported;
    report.warnings = warnings;
    Ok((pcb, report))
}

// ── Export ─────────────────────────────────────────────────────────────────

fn fmt_num(v: f32) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let r = (v as f64 * 10000.0).round() / 10000.0;
    let r = if r == 0.0 { 0.0 } else { r };
    if (r - r.round()).abs() < 1e-9 {
        format!("{}", r.round() as i64)
    } else {
        let s = format!("{:.4}", r);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn is_uuid_v4(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 36 {
        return false;
    }
    for (i, &c) in b.iter().enumerate() {
        match i {
            8 | 13 | 18 | 23 => {
                if c != b'-' {
                    return false;
                }
            }
            _ => {
                if !c.is_ascii_hexdigit() {
                    return false;
                }
            }
        }
    }
    b[14] == b'4' && matches!(b[19], b'8' | b'9' | b'a' | b'b' | b'A' | b'B')
}

fn stable_uuid(parts: &[String]) -> String {
    let mut h1 = DefaultHasher::new();
    for p in parts {
        p.hash(&mut h1);
    }
    let a = h1.finish();
    let mut h2 = DefaultHasher::new();
    for p in parts {
        p.hash(&mut h2);
    }
    0x9e37_79b9_7f4a_7c15u64.hash(&mut h2);
    let b = h2.finish();
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&a.to_le_bytes());
    bytes[8..].copy_from_slice(&b.to_le_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11],
        bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

/// Exports a board as a KiCad 10 `.kicad_pcb`.
pub fn export_pcb(pcb: &Pcb) -> String {
    let mut net_set: BTreeSet<String> = BTreeSet::new();
    for f in &pcb.footprints {
        for p in &f.pads {
            if !p.net.is_empty() {
                net_set.insert(p.net.clone());
            }
        }
    }
    for t in &pcb.tracks {
        if !t.net.is_empty() {
            net_set.insert(t.net.clone());
        }
    }
    for v in &pcb.vias {
        if !v.net.is_empty() {
            net_set.insert(v.net.clone());
        }
    }
    let mut net_ids: HashMap<String, u32> = HashMap::new();
    for (i, n) in net_set.iter().enumerate() {
        net_ids.insert(n.clone(), (i + 1) as u32);
    }
    let net_id = |name: &str| -> u32 { net_ids.get(name).copied().unwrap_or(0) };
    let (ox, oy) = pcb.origin;

    let mut out = String::new();
    out.push_str("(kicad_pcb\n");
    out.push_str("\t(version 20260206)\n");
    out.push_str("\t(generator \"techne\")\n");
    out.push_str("\t(generator_version \"10.0\")\n");
    out.push_str("\t(general\n\t\t(thickness 1.6)\n\t)\n");
    out.push_str("\t(paper \"A4\")\n");
    out.push_str("\t(layers\n");
    out.push_str("\t\t(0 \"F.Cu\" signal)\n");
    out.push_str("\t\t(31 \"B.Cu\" signal)\n");
    out.push_str("\t\t(36 \"B.SilkS\" user)\n");
    out.push_str("\t\t(37 \"F.SilkS\" user)\n");
    out.push_str("\t\t(38 \"B.Mask\" user)\n");
    out.push_str("\t\t(39 \"F.Mask\" user)\n");
    out.push_str("\t\t(44 \"Edge.Cuts\" user)\n");
    out.push_str("\t)\n");
    out.push_str("\t(setup\n\t\t(pad_to_mask_clearance 0)\n\t)\n");
    let _ = writeln!(out, "\t(net 0 \"\")");
    for (i, name) in net_set.iter().enumerate() {
        let _ = writeln!(out, "\t(net {} \"{}\")", i + 1, escape_str(name));
    }

    for (fi, fp) in pcb.footprints.iter().enumerate() {
        let meta = pcb.meta.get(&fp.reference);
        let side = meta.map(|m| m.side).unwrap_or(Layer::Top);
        let library_id = meta.map(|m| m.library_id.as_str()).unwrap_or("");
        let lib = if library_id.is_empty() {
            format!("techne:{}", fp.reference)
        } else {
            library_id.to_string()
        };
        let layer_s = if side == Layer::Bottom {
            "B.Cu"
        } else {
            "F.Cu"
        };
        let (silk_layer, fab_layer) = if side == Layer::Bottom {
            ("B.SilkS", "B.Fab")
        } else {
            ("F.SilkS", "F.Fab")
        };
        let uuid = meta
            .and_then(|m| {
                if is_uuid_v4(&m.uuid) {
                    Some(m.uuid.clone())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| {
                stable_uuid(&[
                    pcb.name.clone(),
                    "footprint".into(),
                    fp.reference.clone(),
                    fi.to_string(),
                ])
            });
        let _ = writeln!(
            out,
            "\t(footprint \"{}\" (layer \"{}\")",
            escape_str(&lib),
            layer_s
        );
        let _ = writeln!(
            out,
            "\t\t(at {} {} {})",
            fmt_num(fp.x + ox),
            fmt_num(fp.y + oy),
            fp.rotation
        );
        let _ = writeln!(out, "\t\t(uuid \"{}\")", uuid);
        let _ = writeln!(
            out,
            "\t\t(property \"Reference\" \"{}\" (at 0 -2 0) (layer \"{}\") (effects (font (size 1 1) (thickness 0.15))))",
            escape_str(&fp.reference),
            silk_layer
        );
        let _ = writeln!(
            out,
            "\t\t(property \"Value\" \"{}\" (at 0 2 0) (layer \"{}\") (hide yes) (effects (font (size 1 1) (thickness 0.15))))",
            escape_str(&fp.value),
            fab_layer
        );
        out.push_str("\t\t(attr smd)\n");

        for (pi, pad) in fp.pads.iter().enumerate() {
            let shape = if pad.round { "circle" } else { "roundrect" };
            let pad_type = match pad.kind {
                PadKind::Smd => "smd",
                PadKind::ThruHole => "thru_hole",
                PadKind::NpThruHole => "np_thru_hole",
            };
            let abs_rot = fp.rotation as f32 + pad.rotation;
            let pad_uuid = stable_uuid(&[
                pcb.name.clone(),
                "pad".into(),
                fp.reference.clone(),
                fi.to_string(),
                pi.to_string(),
            ]);
            let _ = writeln!(
                out,
                "\t\t(pad \"{}\" {} {}",
                escape_str(&pad.number),
                pad_type,
                shape
            );
            let _ = writeln!(
                out,
                "\t\t\t(at {} {} {})",
                fmt_num(pad.x),
                fmt_num(pad.y),
                fmt_num(abs_rot)
            );
            let _ = writeln!(out, "\t\t\t(size {} {})", fmt_num(pad.w), fmt_num(pad.h));
            if matches!(pad.kind, PadKind::ThruHole | PadKind::NpThruHole) {
                let _ = writeln!(out, "\t\t\t(drill {})", fmt_num(pad.drill));
            }
            let layers = match (pad.kind, side) {
                (PadKind::Smd, Layer::Bottom) => "\"B.Cu\" \"B.Paste\" \"B.Mask\"",
                (PadKind::Smd, Layer::Top) => "\"F.Cu\" \"F.Paste\" \"F.Mask\"",
                _ => "\"*.Cu\" \"*.Mask\"",
            };
            let _ = writeln!(out, "\t\t\t(layers {})", layers);
            if !pad.round {
                out.push_str("\t\t\t(roundrect_rratio 0.25)\n");
            }
            if !pad.net.is_empty() {
                let id = net_id(&pad.net);
                let _ = writeln!(out, "\t\t\t(net {} \"{}\")", id, escape_str(&pad.net));
            }
            let _ = writeln!(out, "\t\t\t(uuid \"{}\")", pad_uuid);
            out.push_str("\t\t)\n");
        }
        if let Some(m) = meta {
            for raw in &m.preserved {
                let _ = writeln!(out, "\t\t{}", raw);
            }
        }
        out.push_str("\t)\n");
    }

    for (i, track) in pcb.tracks.iter().enumerate() {
        let uuid = stable_uuid(&[
            pcb.name.clone(),
            "segment".into(),
            i.to_string(),
            track.net.clone(),
        ]);
        out.push_str("\t(segment\n");
        let _ = writeln!(
            out,
            "\t\t(start {} {})",
            fmt_num(track.a.0 + ox),
            fmt_num(track.a.1 + oy)
        );
        let _ = writeln!(
            out,
            "\t\t(end {} {})",
            fmt_num(track.b.0 + ox),
            fmt_num(track.b.1 + oy)
        );
        let _ = writeln!(out, "\t\t(width {})", fmt_num(track.width));
        let _ = writeln!(out, "\t\t(layer \"{}\")", track.layer.kicad());
        if !track.net.is_empty() {
            let _ = writeln!(out, "\t\t(net {})", net_id(&track.net));
        }
        let _ = writeln!(out, "\t\t(uuid \"{}\")", uuid);
        out.push_str("\t)\n");
    }

    for (i, via) in pcb.vias.iter().enumerate() {
        let uuid = stable_uuid(&[
            pcb.name.clone(),
            "via".into(),
            i.to_string(),
            via.net.clone(),
        ]);
        out.push_str("\t(via\n");
        let _ = writeln!(
            out,
            "\t\t(at {} {})",
            fmt_num(via.x + ox),
            fmt_num(via.y + oy)
        );
        let _ = writeln!(out, "\t\t(size {})", fmt_num(via.size));
        let _ = writeln!(out, "\t\t(drill {})", fmt_num(via.drill));
        out.push_str("\t\t(layers \"F.Cu\" \"B.Cu\")\n");
        if !via.net.is_empty() {
            let _ = writeln!(out, "\t\t(net {})", net_id(&via.net));
        }
        let _ = writeln!(out, "\t\t(uuid \"{}\")", uuid);
        out.push_str("\t)\n");
    }

    if pcb.outline.len() >= 3 {
        let pts: Vec<String> = pcb
            .outline
            .iter()
            .map(|(x, y)| format!("(xy {} {})", fmt_num(x + ox), fmt_num(y + oy)))
            .collect();
        out.push_str("\t(gr_poly\n");
        let _ = writeln!(out, "\t\t(pts {})", pts.join(" "));
        out.push_str("\t\t(stroke (width 0.1) (type solid))\n");
        out.push_str("\t\t(fill none)\n");
        out.push_str("\t\t(layer \"Edge.Cuts\")\n");
        let uuid = stable_uuid(&[pcb.name.clone(), "outline".into()]);
        let _ = writeln!(out, "\t\t(uuid \"{}\")", uuid);
        out.push_str("\t)\n");
    } else {
        let uuid = stable_uuid(&[pcb.name.clone(), "outline".into()]);
        out.push_str("\t(gr_rect\n");
        let _ = writeln!(out, "\t\t(start {} {})", fmt_num(ox), fmt_num(oy));
        let _ = writeln!(
            out,
            "\t\t(end {} {})",
            fmt_num(ox + pcb.width),
            fmt_num(oy + pcb.height)
        );
        out.push_str("\t\t(stroke (width 0.1) (type solid))\n");
        out.push_str("\t\t(fill none)\n");
        out.push_str("\t\t(layer \"Edge.Cuts\")\n");
        let _ = writeln!(out, "\t\t(uuid \"{}\")", uuid);
        out.push_str("\t)\n");
    }

    for raw in &pcb.preserved {
        let _ = writeln!(out, "\t{}", raw);
    }
    out.push_str(")\n");
    out
}

// ── biblioteca KiCad: .kicad_mod e .kicad_sym ──────────────────────────────

/// One pad read from a `.kicad_mod` for the project library.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModPad {
    pub number: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Original KiCad shape string ("rect", "roundrect", "circle", "oval"…).
    pub shape: String,
    pub kind: String,
    pub round: bool,
}

/// Result of reading one `.kicad_mod` footprint.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModImport {
    pub name: String,
    pub prefix: String,
    pub pads: Vec<ModPad>,
    pub graphics: usize,
    pub warnings: Vec<String>,
}

/// Result of reading one symbol of a `.kicad_sym` library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SymImport {
    pub name: String,
    pub reference: String,
    pub value: String,
    pub pins: Vec<String>,
    /// Closest built-in glyph (the board library cannot draw arbitrary pins).
    pub glyph: Symbol,
    pub warnings: Vec<String>,
}

fn parse_lib_root(text: &str, what: &str) -> Result<Sexp, String> {
    let root = parse_document(text).map_err(|e| e.replace(".kicad_pcb", what))?;
    Ok(root)
}

fn find_property(node: &Sexp, key: &str) -> Option<String> {
    for c in &node.items()[1..] {
        if c.head() == Some("property") {
            let k = c.items().get(1).and_then(|v| v.as_str()).unwrap_or("");
            if k == key {
                return c
                    .items()
                    .get(2)
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
            }
        }
    }
    None
}

fn collect_pins(node: &Sexp, out: &mut Vec<String>) {
    let items = node.items();
    if items.is_empty() {
        return;
    }
    if node.head() == Some("pin") {
        let number = child(node, "number")
            .and_then(|n| n.items().get(1))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let name = child(node, "name")
            .and_then(|n| n.items().get(1))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let label = if name.is_empty() {
            number
        } else if number.is_empty() || number == name {
            name
        } else {
            format!("{number}:{name}")
        };
        if !label.is_empty() {
            out.push(label);
        }
        return;
    }
    for item in &items[1..] {
        collect_pins(item, out);
    }
}

fn suggest_glyph(name: &str, reference: &str) -> Symbol {
    let n = name.to_lowercase();
    let r = reference
        .trim()
        .trim_end_matches(|c: char| c.is_ascii_digit() || c == '?' || c == '#' || c == '_')
        .to_ascii_uppercase();
    if n.contains("led") {
        return Symbol::Led;
    }
    if n.contains("diode") || n.contains("diodo") || n.contains("schottky") || r == "D" {
        return Symbol::Diode;
    }
    if n.contains("capacitor") || n.contains("cap") || r == "C" {
        return Symbol::Capacitor;
    }
    if n.contains("inductor") || n.contains("indutor") || n.contains("ferrite") || r == "L" {
        return Symbol::Inductor;
    }
    if n.contains("crystal")
        || n.contains("oscillator")
        || n.contains("cristal")
        || r == "Y"
        || r == "X"
    {
        return Symbol::Crystal;
    }
    if n.contains("ground") || n.contains("gnd") || n.contains("terra") || r == "GND" || r == "G" {
        return Symbol::Ground;
    }
    if n.contains("connector")
        || n.contains("conector")
        || n.contains("header")
        || r == "J"
        || r == "P"
        || r == "CN"
    {
        return Symbol::Connector;
    }
    if n.contains("pnp") {
        return Symbol::Pnp;
    }
    if n.contains("transistor") || n.contains("npn") || r == "Q" {
        return Symbol::Transistor;
    }
    if n.contains("resistor") || n.contains("pot") || r == "R" {
        return Symbol::Resistor;
    }
    if n.contains("source") || n.contains("battery") || n.contains("fonte") || r == "V" {
        return Symbol::Source;
    }
    Symbol::Ic
}

fn suggest_prefix(name: &str) -> String {
    let n = name.to_lowercase();
    if n.contains("conn") || n.contains("header") || n.contains("usb") {
        "J".into()
    } else if n.contains("sot") || n.contains("to-") || n.contains("transistor") {
        "Q".into()
    } else if n.starts_with("r_")
        || n.contains("resistor")
        || n.contains("0402")
        || n.contains("0603")
        || n.contains("0805")
        || n.contains("1206")
    {
        "R".into()
    } else if n.starts_with("c_") || n.contains("capacitor") || n.contains("cap_") {
        "C".into()
    } else if n.contains("led") {
        "D".into()
    } else if n.contains("crystal") || n.contains("hc49") {
        "Y".into()
    } else {
        "U".into()
    }
}

/// Reads a `.kicad_mod` footprint (KiCad 5 `(module …)` or 6+ `(footprint …)`).
/// Pads keep position, size and roundness; silk/fab graphics are counted but
/// not drawn, and unusual pad shapes are approximated by a rectangle.
pub fn import_mod(text: &str, fallback_name: &str) -> Result<ModImport, String> {
    let root = parse_lib_root(text, ".kicad_mod")?;
    let head = root.head().unwrap_or("");
    if head != "footprint" && head != "module" {
        return Err(".kicad_mod: esperado (footprint \"nome\" …) na raiz".into());
    }
    let raw_name = root
        .items()
        .get(1)
        .and_then(|v| v.as_str())
        .unwrap_or(fallback_name);
    let name = raw_name.rsplit(':').next().unwrap_or(raw_name).to_string();
    let mut pads: Vec<ModPad> = Vec::new();
    let mut graphics = 0usize;
    let mut ignored_models = 0usize;
    let mut approx_shapes: BTreeMap<String, usize> = BTreeMap::new();
    let mut empty_net = HashSet::new();
    for c in &root.items()[1..] {
        match c.head() {
            Some("pad") => {
                let shape = c
                    .items()
                    .get(3)
                    .and_then(|v| v.as_str())
                    .unwrap_or("rect")
                    .to_string();
                let pad = parse_pad(c, 0.0, &HashMap::new(), &mut empty_net, &mut approx_shapes);
                pads.push(ModPad {
                    number: pad.number,
                    x: pad.x,
                    y: pad.y,
                    w: pad.w,
                    h: pad.h,
                    shape: shape.clone(),
                    kind: match pad.kind {
                        PadKind::Smd => "smd".into(),
                        PadKind::ThruHole => "thru_hole".into(),
                        PadKind::NpThruHole => "np_thru_hole".into(),
                    },
                    round: shape == "circle",
                });
            }
            Some(
                "fp_line" | "fp_arc" | "fp_circle" | "fp_rect" | "fp_poly" | "fp_curve" | "fp_text"
                | "property",
            ) => graphics += 1,
            Some("model") => ignored_models += 1,
            _ => {}
        }
    }
    let mut warnings = Vec::new();
    if !pads.is_empty() && pads.iter().all(|p| p.number.is_empty()) {
        warnings.push("pads sem número no arquivo recebem numeração 1..n".into());
    }
    for (shape, n) in &approx_shapes {
        if shape != "circle" && shape != "rect" && shape != "roundrect" {
            warnings.push(format!(
                "{n} pad(s) com forma {shape} aproximados por retângulo"
            ));
        }
    }
    if graphics > 0 {
        warnings.push(format!(
            "{graphics} elemento(s) gráfico(s)/texto(s) não entram na biblioteca"
        ));
    }
    if ignored_models > 0 {
        warnings.push(format!(
            "{ignored_models} modelo(s) 3D ignorados (fora do escopo)"
        ));
    }
    Ok(ModImport {
        prefix: suggest_prefix(&name),
        name,
        pads,
        graphics,
        warnings,
    })
}

/// Reads every symbol of a `.kicad_sym` library. Each symbol becomes a custom
/// library row using the closest built-in glyph; pin count/names are kept as
/// tags/warnings because the schematic model only draws built-in glyphs.
pub fn import_sym(text: &str, _fallback_name: &str) -> Result<Vec<SymImport>, String> {
    let root = parse_lib_root(text, ".kicad_sym")?;
    if root.head() != Some("kicad_symbol_lib") {
        return Err(".kicad_sym: esperado (kicad_symbol_lib …) na raiz".into());
    }
    let mut out = Vec::new();
    for c in &root.items()[1..] {
        if c.head() != Some("symbol") {
            continue;
        }
        let raw_name = c.items().get(1).and_then(|v| v.as_str()).unwrap_or("");
        if raw_name.is_empty() {
            continue;
        }
        let name = raw_name.rsplit(':').next().unwrap_or(raw_name).to_string();
        let reference = find_property(c, "Reference").unwrap_or_else(|| "U".into());
        let value = find_property(c, "Value").unwrap_or_else(|| name.clone());
        let mut pins = Vec::new();
        collect_pins(c, &mut pins);
        let glyph = suggest_glyph(&name, &reference);
        let mut warnings = Vec::new();
        if pins.is_empty() {
            warnings.push("símbolo sem pinos no arquivo".into());
        }
        let built_in_pins = glyph.pins().len();
        if !pins.is_empty() && pins.len() != built_in_pins {
            warnings.push(format!(
                "{} pino(s) no arquivo; o glifo embutido {} tem {} — geometria aproximada",
                pins.len(),
                glyph.label(),
                built_in_pins
            ));
        }
        out.push(SymImport {
            name,
            reference,
            value,
            pins,
            glyph,
            warnings,
        });
    }
    if out.is_empty() {
        return Err(".kicad_sym: nenhum símbolo encontrado".into());
    }
    Ok(out)
}

// ── KiCad schematic (.kicad_sch) ───────────────────────────────────────────

/// Coverage summary of an imported `.kicad_sch`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SchImportReport {
    pub comps: usize,
    pub wires: usize,
    pub labels: usize,
    pub warnings: Vec<String>,
}

impl SchImportReport {
    pub fn summary(&self) -> String {
        format!(
            "{} componente(s) · {} fio(s) · {} rótulo(s){}",
            self.comps,
            self.wires,
            self.labels,
            if self.warnings.is_empty() {
                String::new()
            } else {
                format!(" · {} aviso(s)", self.warnings.len())
            }
        )
    }
}

fn sch_at(node: &Sexp) -> (f32, f32, f32) {
    let Some(at) = child(node, "at") else {
        return (0.0, 0.0, 0.0);
    };
    (num_at(at, 1, 0.0), num_at(at, 2, 0.0), num_at(at, 3, 0.0))
}

/// Imports a `.kicad_sch` schematic: symbol instances (mapped to the closest
/// built-in glyph by lib_id/reference), wires and labels. Hierarchical sheets,
/// buses, images and custom symbol geometry are reported/ignored; positions
/// are recentered/scaled into the 120×80 mm anima sheet.
pub fn import_sch(text: &str, fallback_name: &str) -> Result<(Schematic, SchImportReport), String> {
    let root = parse_lib_root(text, ".kicad_sch")?;
    if root.head() != Some("kicad_sch") {
        return Err(".kicad_sch: esperado (kicad_sch …) na raiz".into());
    }
    let mut sch = Schematic::default();
    let mut report = SchImportReport::default();
    let mut skipped = 0usize;
    let mut labels_pending: Vec<Label> = Vec::new();
    for c in &root.items()[1..] {
        match c.head() {
            Some("symbol") => {
                let lib_id = child(c, "lib_id")
                    .and_then(|n| n.items().get(1))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let short = lib_id.rsplit(':').next().unwrap_or(&lib_id).to_string();
                let mut reference = find_property(c, "Reference").unwrap_or_default();
                let value = find_property(c, "Value").unwrap_or_else(|| short.clone());
                let (x, y, rot) = sch_at(c);
                let is_power = lib_id.starts_with("power:")
                    || reference.starts_with('#')
                    || short.eq_ignore_ascii_case("gnd")
                    || short.eq_ignore_ascii_case("earth");
                if is_power {
                    if reference.is_empty() || reference.starts_with('#') {
                        reference = format!("GND{}", sch.comps.len() + 1);
                    }
                } else if reference.is_empty() {
                    reference = format!("U{}", sch.comps.len() + 1);
                }
                let glyph = if is_power {
                    Symbol::Ground
                } else {
                    suggest_glyph(&short, &reference)
                };
                let rotation = ((rot.round() as i32) % 360 + 360) % 360;
                sch.comps.push(Comp {
                    reference,
                    value: if is_power && value.is_empty() {
                        "GND".into()
                    } else {
                        value
                    },
                    symbol: glyph,
                    x,
                    y,
                    rotation,
                    footprint: find_property(c, "Footprint").unwrap_or_default(),
                });
                report.comps += 1;
            }
            Some("wire") => {
                if let Some(pts) = child(c, "pts") {
                    let pts: Vec<(f32, f32)> = pts
                        .items()
                        .iter()
                        .skip(1)
                        .filter(|n| n.head() == Some("xy"))
                        .map(|n| (num_at(n, 1, 0.0), num_at(n, 2, 0.0)))
                        .collect();
                    for pair in pts.windows(2) {
                        if (pair[0].0 - pair[1].0).abs() > 1e-6
                            || (pair[0].1 - pair[1].1).abs() > 1e-6
                        {
                            sch.wires.push(Wire {
                                a: pair[0],
                                b: pair[1],
                            });
                            report.wires += 1;
                        }
                    }
                }
            }
            Some("label" | "global_label" | "hierarchical_label") => {
                let text = c
                    .items()
                    .get(1)
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if !text.is_empty() {
                    let (x, y, _) = sch_at(c);
                    labels_pending.push(Label { text, x, y });
                }
            }
            Some("sheet" | "bus" | "bus_entry" | "image" | "polyline") => skipped += 1,
            _ => {}
        }
    }
    if skipped > 0 {
        report.warnings.push(format!(
            "{skipped} elemento(s) não suportado(s) ignorado(s) (folhas, barramentos, imagens…)"
        ));
    }
    if report.comps == 0 && report.wires == 0 && labels_pending.is_empty() {
        report.warnings.push(format!(
            "nenhum conteúdo reconhecido em {fallback_name}.kicad_sch"
        ));
    }
    // Recenter + uniform scale into the 120×80 sheet with 6 mm margins.
    let mut x0 = f32::MAX;
    let mut y0 = f32::MAX;
    let mut x1 = f32::MIN;
    let mut y1 = f32::MIN;
    let mut add_pt = |x: f32, y: f32| {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    };
    for c in &sch.comps {
        add_pt(c.x, c.y);
    }
    for w in &sch.wires {
        add_pt(w.a.0, w.a.1);
        add_pt(w.b.0, w.b.1);
    }
    for l in &labels_pending {
        add_pt(l.x, l.y);
    }
    if x0.is_finite() {
        let span_x = (x1 - x0).max(1e-3);
        let span_y = (y1 - y0).max(1e-3);
        let scale = (108.0 / span_x).min(68.0 / span_y).min(1.0);
        let tx = |x: f32| 60.0 + (x - (x0 + x1) / 2.0) * scale;
        let ty = |y: f32| 40.0 + (y - (y0 + y1) / 2.0) * scale;
        for c in &mut sch.comps {
            c.x = tx(c.x);
            c.y = ty(c.y);
        }
        for w in &mut sch.wires {
            w.a = (tx(w.a.0), ty(w.a.1));
            w.b = (tx(w.b.0), ty(w.b.1));
        }
        for l in &mut labels_pending {
            l.x = tx(l.x);
            l.y = ty(l.y);
        }
    }
    sch.labels = labels_pending;
    report.labels = sch.labels.len();
    Ok((sch, report))
}

fn kicad_lib_name(sym: Symbol) -> &'static str {
    match sym {
        Symbol::Resistor => "techne:R",
        Symbol::Capacitor => "techne:C",
        Symbol::Inductor => "techne:L",
        Symbol::Diode => "techne:D",
        Symbol::Led => "techne:LED",
        Symbol::Source => "techne:Source",
        Symbol::Ground => "power:GND",
        Symbol::Ic => "techne:IC",
        Symbol::Transistor => "techne:Q_NPN",
        Symbol::Pnp => "techne:Q_PNP",
        Symbol::Crystal => "techne:Y",
        Symbol::Connector => "techne:J",
    }
}

fn sch_escape(s: &str) -> String {
    escape_str(s)
}

fn lib_symbol_block(sym: Symbol) -> String {
    let lib = kicad_lib_name(sym);
    let prefix = sym.label();
    let pins = sym.pins();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "  (symbol \"{}\" (pin_names (offset 0.5)) (in_bom yes) (on_board yes)",
        sch_escape(lib)
    );
    let _ = writeln!(
        out,
        "    (property \"Reference\" \"{}\" (at 0 5.08 0) (effects (font (size 1.27 1.27))))",
        sch_escape(prefix)
    );
    let _ = writeln!(
        out,
        "    (property \"Value\" \"{}\" (at 0 -5.08 0) (effects (font (size 1.27 1.27))))",
        sch_escape(prefix)
    );
    let _ = writeln!(
        out,
        "    (property \"Footprint\" \"\" (at 0 0 0) (effects (font (size 1.27 1.27)) hide))"
    );
    let _ = writeln!(
        out,
        "    (symbol \"{}_0_1\" (rectangle (start -2.54 3.81) (end 2.54 -3.81) (stroke (width 0.254) (type default)) (fill (type none))))",
        sym.label()
    );
    let _ = writeln!(out, "    (symbol \"{}_1_1\"", sym.label());
    for (n, x, y) in pins {
        let angle = if *y > 0.0 {
            90.0
        } else if *y < 0.0 {
            270.0
        } else if *x > 0.0 {
            0.0
        } else {
            180.0
        };
        let _ = writeln!(
            out,
            "      (pin passive line (at {} {} {}) (length 1.27) (name \"~\" (effects (font (size 1.27 1.27)))) (number \"{}\" (effects (font (size 1.27 1.27)))))",
            fmt_num(*x),
            fmt_num(*y),
            fmt_num(angle),
            n
        );
    }
    let _ = writeln!(out, "    )");
    let _ = writeln!(out, "  )");
    out
}

/// Exports the anima schematic as a KiCad 10-compatible `.kicad_sch` with
/// embedded `lib_symbols` (`techne:*` simple glyphs and `power:GND`), symbol
/// instances, wires and labels. It is intentionally a generic conversion:
/// custom KiCad graphics from an import are not preserved.
pub fn export_sch(sch: &Schematic, project: &str) -> String {
    let root_uuid = stable_uuid(&["kicad_sch".into(), project.into()]);
    let mut used: Vec<Symbol> = Vec::new();
    for c in &sch.comps {
        if !used.contains(&c.symbol) {
            used.push(c.symbol);
        }
    }
    let mut out = String::new();
    let _ = writeln!(out, "(kicad_sch (version 20231120) (generator \"techne\")");
    let _ = writeln!(out, "  (uuid \"{}\")", root_uuid);
    let _ = writeln!(out, "  (paper \"A4\")");
    let _ = writeln!(out, "  (lib_symbols");
    used.sort_by_key(|s| kicad_lib_name(*s));
    for s in used {
        out.push_str(&lib_symbol_block(s));
    }
    let _ = writeln!(out, "  )");
    for (i, c) in sch.comps.iter().enumerate() {
        let lib = kicad_lib_name(c.symbol);
        let uuid = stable_uuid(&[
            "sym".into(),
            project.into(),
            i.to_string(),
            c.reference.clone(),
        ]);
        let _ = writeln!(
            out,
            "  (symbol (lib_id \"{}\") (at {} {} {}) (unit 1) (in_bom yes) (on_board yes) (uuid \"{}\")",
            sch_escape(lib),
            fmt_num(c.x),
            fmt_num(c.y),
            c.rotation % 360,
            uuid
        );
        let _ = writeln!(
            out,
            "    (property \"Reference\" \"{}\" (at {} {} 0) (effects (font (size 1.27 1.27))))",
            sch_escape(&c.reference),
            fmt_num(c.x),
            fmt_num(c.y - 6.0)
        );
        let _ = writeln!(
            out,
            "    (property \"Value\" \"{}\" (at {} {} 0) (effects (font (size 1.27 1.27))))",
            sch_escape(&c.value),
            fmt_num(c.x),
            fmt_num(c.y + 6.0)
        );
        let fp = if c.footprint.is_empty() {
            String::new()
        } else {
            c.footprint.clone()
        };
        let _ = writeln!(
            out,
            "    (property \"Footprint\" \"{}\" (at {} {} 0) (effects (font (size 1.27 1.27)) hide))",
            sch_escape(&fp),
            fmt_num(c.x),
            fmt_num(c.y)
        );
        for (n, _, _) in c.symbol.pins() {
            let puuid = stable_uuid(&["pin".into(), project.into(), i.to_string(), n.to_string()]);
            let _ = writeln!(out, "    (pin \"{}\" (uuid \"{}\"))", n, puuid);
        }
        let _ = writeln!(
            out,
            "    (instances (project \"{}\" (path \"/{}\" (reference \"{}\") (unit 1))))",
            sch_escape(project),
            root_uuid,
            sch_escape(&c.reference)
        );
        let _ = writeln!(out, "  )");
    }
    for (i, w) in sch.wires.iter().enumerate() {
        let uuid = stable_uuid(&["wire".into(), project.into(), i.to_string()]);
        let _ = writeln!(
            out,
            "  (wire (pts (xy {} {}) (xy {} {})) (stroke (width 0) (type default)) (uuid \"{}\"))",
            fmt_num(w.a.0),
            fmt_num(w.a.1),
            fmt_num(w.b.0),
            fmt_num(w.b.1),
            uuid
        );
    }
    for (i, l) in sch.labels.iter().enumerate() {
        let uuid = stable_uuid(&["label".into(), project.into(), i.to_string()]);
        let _ = writeln!(
            out,
            "  (label \"{}\" (at {} {} 0) (effects (font (size 1.27 1.27)) (justify left bottom)) (uuid \"{}\"))",
            sch_escape(&l.text),
            fmt_num(l.x),
            fmt_num(l.y),
            uuid
        );
    }
    let _ = writeln!(out, "  (sheet_instances (path \"/\" (page \"1\")))");
    let _ = writeln!(out, ")");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str = r#"(kicad_pcb (version 20240108)
      (net 0 "") (net 1 "GND") (net 2 "VCC")
      (gr_rect (start 0 0) (end 50 40) (layer "Edge.Cuts"))
      (footprint "Resistor_SMD:R_0805" (layer "F.Cu") (at 10 10 0)
        (uuid "11111111-2222-4333-8444-555555555555")
        (property "Reference" "R1" (at 0 -2 0) (layer "F.SilkS"))
        (property "Value" "10k" (at 0 2 0) (layer "F.Fab"))
        (fp_line (start -1 -1) (end 1 -1) (stroke (width 0.12) (type solid)) (layer "F.SilkS"))
        (attr smd)
        (pad "1" smd roundrect (at -2 0) (size 1.5 1.5) (layers "F.Cu") (net 1 "GND"))
        (pad "2" smd roundrect (at 2 0) (size 1.5 1.5) (layers "F.Cu") (net 2 "VCC")))
      (segment (start 8 10) (end 12 10) (width 0.3) (layer "F.Cu") (net 1))
      (segment (start 12 10) (end 20 10) (width 0.3) (layer "B.Cu") (net 2))
      (via (at 20 20) (size 0.8) (drill 0.4) (layers "F.Cu" "B.Cu") (net 2))
    )"#;

    #[test]
    fn importa_kicad_minimo() {
        let (p, rep) = import_pcb(MINIMAL, "importada", Some("/tmp/x.kicad_pcb")).unwrap();
        assert_eq!((p.width, p.height), (50.0, 40.0));
        assert_eq!(p.origin, (0.0, 0.0));
        assert_eq!(p.footprints.len(), 1);
        assert_eq!(p.footprints[0].reference, "R1");
        assert_eq!(p.footprints[0].value, "10k");
        assert_eq!(p.footprints[0].pads.len(), 2);
        assert_eq!(p.footprints[0].pads[0].net, "GND");
        assert_eq!(p.tracks.len(), 2);
        assert_eq!(p.tracks[0].layer, Layer::Top);
        assert_eq!(p.tracks[1].layer, Layer::Bottom);
        assert_eq!(p.tracks[0].net, "GND");
        assert_eq!(p.vias.len(), 1);
        assert_eq!(p.vias[0].net, "VCC");
        assert_eq!(p.kicad_version, 20240108);
        assert_eq!(p.origin_path, "/tmp/x.kicad_pcb");
        let m = &p.meta["R1"];
        assert_eq!(m.side, Layer::Top);
        assert_eq!(m.library_id, "Resistor_SMD:R_0805");
        assert_eq!(m.origin, "importada");
        assert_eq!(m.uuid, "11111111-2222-4333-8444-555555555555");
        assert!(m.preserved.iter().any(|s| s.starts_with("(fp_line")));
        assert!(!m.preserved.iter().any(|s| s.starts_with("(attr")));
        assert_eq!(rep.footprints, 1);
        assert_eq!(rep.pads, 2);
        assert_eq!(rep.tracks, 2);
        assert_eq!(rep.vias, 1);
        assert_eq!(rep.nets, 2);
        assert!(rep.outline.contains("retângulo"), "{}", rep.outline);
        assert!(rep.summary().contains("1 pegadas"), "{}", rep.summary());
    }

    #[test]
    fn exporta_reimporta_e_preserva() {
        let (p, _) = import_pcb(MINIMAL, "importada", None).unwrap();
        let text = export_pcb(&p);
        assert!(text.contains("(version 20260206)"), "{text}");
        assert!(text.contains("(generator \"techne\")"), "{text}");
        assert!(text.contains("(generator_version \"10.0\")"), "{text}");
        assert!(text.contains("(net 0 \"\")"), "{text}");
        assert!(text.contains("(net 1 \"GND\")"), "{text}");
        assert!(text.contains("(layer \"F.SilkS\")"), "{text}");
        assert!(text.contains("(layer \"F.Fab\")"), "{text}");
        let (p2, _) = import_pcb(&text, "importada", None).unwrap();
        assert_eq!(p2.width, p.width);
        assert_eq!(p2.height, p.height);
        assert_eq!(p2.footprints.len(), p.footprints.len());
        assert_eq!(p2.footprints[0].reference, "R1");
        assert_eq!(p2.footprints[0].value, "10k");
        assert_eq!(p2.footprints[0].pads, p.footprints[0].pads);
        assert!(p2.footprints[0].pads[0].net == "GND");
        assert_eq!(p2.tracks.len(), 2);
        assert_eq!(p2.tracks[0].layer, Layer::Top);
        assert_eq!(p2.tracks[1].layer, Layer::Bottom);
        assert_eq!(p2.tracks[0].a, p.tracks[0].a);
        assert_eq!(p2.tracks[0].b, p.tracks[0].b);
        assert_eq!(p2.vias.len(), 1);
        assert_eq!(p2.vias[0], p.vias[0]);
        assert!(p2.footprints[0].pads[0].net == "GND");
        assert_eq!(p2.meta["R1"].side, Layer::Top);
        assert!(p2.meta["R1"]
            .preserved
            .iter()
            .any(|s| s.starts_with("(fp_line")));
        assert_eq!(export_pcb(&p), export_pcb(&p2));
    }

    #[test]
    fn versao_futura_e_recusada() {
        let text = r#"(kicad_pcb (version 20261217) (gr_rect (start 0 0) (end 10 10) (layer "Edge.Cuts")))"#;
        let err = import_pcb(text, "x", None).unwrap_err();
        assert_eq!(
            err,
            "arquivo KiCad 20261217 (mais novo que 20260206): exporte como KiCad 10 no KiCad antes de importar"
        );
    }

    #[test]
    fn erro_de_parse_tem_linha_e_coluna() {
        let err = import_pcb("(kicad_pcb (version 1)", "x", None).unwrap_err();
        assert!(err.contains("não é um .kicad_pcb"), "{err}");
        assert!(err.contains("linha"), "{err}");
        assert!(err.contains("coluna"), "{err}");
        let err = import_pcb("(not_kicad)", "x", None).unwrap_err();
        assert!(err.contains("não é um .kicad_pcb"), "{err}");
    }

    #[test]
    fn zona_preservada_e_reemitida() {
        let text = r#"(kicad_pcb (version 20260206)
          (net 0 "") (net 1 "GND")
          (gr_rect (start 0 0) (end 50 40) (layer "Edge.Cuts"))
          (zone (net "GND") (layer "B.Cu") (hatch edge 0.5) (polygon (pts (xy 1 1) (xy 9 1) (xy 9 9))))
          (gr_text "ola" (at 5 5 0) (layer "F.SilkS"))
        )"#;
        let (p, rep) = import_pcb(text, "z", None).unwrap();
        assert_eq!(p.preserved.len(), 2);
        assert_eq!(
            rep.preserved,
            vec![("gr_text".to_string(), 1), ("zone".to_string(), 1)]
        );
        assert!(
            rep.unsupported.iter().any(|s| s.contains("zona")),
            "{:?}",
            rep.unsupported
        );
        assert!(
            rep.unsupported.iter().any(|s| s.contains("texto")),
            "{:?}",
            rep.unsupported
        );
        let out = export_pcb(&p);
        assert!(out.contains("(zone (net \"GND\")"), "{out}");
        assert!(out.contains("(gr_text \"ola\""), "{out}");
        let (p2, rep2) = import_pcb(&out, "z", None).unwrap();
        assert_eq!(rep2.preserved, rep.preserved);
        assert_eq!(p2.preserved.len(), 2);
    }

    #[test]
    fn contorno_por_gr_line_vira_outline_e_size() {
        let text = r#"(kicad_pcb (version 20260206)
          (net 0 "") (net 1 "GND")
          (gr_line (start 10 20) (end 110 20) (layer "Edge.Cuts"))
          (gr_line (start 110 20) (end 110 80) (layer "Edge.Cuts"))
          (gr_line (start 110 80) (end 10 80) (layer "Edge.Cuts"))
          (gr_line (start 10 80) (end 10 20) (layer "Edge.Cuts"))
          (footprint "Test:FP" (layer "F.Cu") (at 20 30 0)
            (property "Reference" "U1" (at 0 0) (layer "F.SilkS"))
            (pad "1" smd rect (at 0 0) (size 1 1) (net 1 "GND")))
          (segment (start 20 30) (end 30 30) (width 0.25) (layer "F.Cu") (net 1))
          (via (at 30 30) (size 0.8) (drill 0.4) (net 1))
        )"#;
        let (p, rep) = import_pcb(text, "o", None).unwrap();
        assert_eq!((p.width, p.height), (100.0, 60.0));
        assert_eq!(p.origin, (10.0, 20.0));
        assert_eq!(p.outline.len(), 4);
        assert!(p
            .outline
            .iter()
            .any(|&(x, y)| x.abs() < 1e-4 && y.abs() < 1e-4));
        assert!(p
            .outline
            .iter()
            .any(|&(x, y)| (x - 100.0).abs() < 1e-3 && (y - 60.0).abs() < 1e-3));
        assert_eq!(p.footprints[0].x, 10.0);
        assert_eq!(p.footprints[0].y, 10.0);
        assert_eq!(p.tracks[0].a, (10.0, 10.0));
        assert_eq!(p.vias[0].x, 20.0);
        assert!(rep.outline.contains("polígono"), "{}", rep.outline);
        let out = export_pcb(&p);
        assert!(out.contains("(gr_poly"), "{out}");
        assert!(out.contains("(xy 10 20)"), "{out}");
        let (p2, _) = import_pcb(&out, "o", None).unwrap();
        assert_eq!(p2.width, p.width);
        assert_eq!(p2.height, p.height);
        assert_eq!(p2.origin, (10.0, 20.0));
        assert_eq!(p2.footprints[0].x, 10.0);
        assert_eq!(p2.tracks[0].a, (10.0, 10.0));
    }

    #[test]
    fn origem_nao_zero_translada_e_volta() {
        let text = r#"(kicad_pcb (version 20260206)
          (net 0 "") (net 1 "GND")
          (gr_rect (start 50 25) (end 150 75) (layer "Edge.Cuts"))
          (footprint "Test:FP" (layer "F.Cu") (at 60 35 0)
            (property "Reference" "R1" (at 0 0) (layer "F.SilkS"))
            (pad "1" smd rect (at -1 0) (size 1 1) (net 1 "GND")))
          (segment (start 60 35) (end 80 40) (width 0.3) (layer "F.Cu") (net 1))
          (via (at 90 50) (size 0.8) (drill 0.4) (net 1))
        )"#;
        let (p, _) = import_pcb(text, "t", None).unwrap();
        assert_eq!(p.origin, (50.0, 25.0));
        assert_eq!((p.width, p.height), (100.0, 50.0));
        assert_eq!((p.footprints[0].x, p.footprints[0].y), (10.0, 10.0));
        assert_eq!(p.tracks[0].a, (10.0, 10.0));
        assert_eq!(p.tracks[0].b, (30.0, 15.0));
        assert_eq!((p.vias[0].x, p.vias[0].y), (40.0, 25.0));
        let out = export_pcb(&p);
        assert!(out.contains("(start 50 25)"), "{out}");
        assert!(out.contains("(end 150 75)"), "{out}");
        assert!(out.contains("(at 60 35 0)"), "{out}");
        let (p2, _) = import_pcb(&out, "t", None).unwrap();
        assert_eq!(p2.origin, (50.0, 25.0));
        assert_eq!((p2.footprints[0].x, p2.footprints[0].y), (10.0, 10.0));
        assert_eq!(p2.tracks[0].a, (10.0, 10.0));
    }

    #[test]
    fn pegada_girada_exporta_pad_com_rotacao_absoluta() {
        // Model built directly: footprint rotated 90°, pad relative 0°.
        let mut p = Pcb::new("rot", 50.0, 50.0);
        p.footprints.push(Footprint {
            reference: "R1".into(),
            value: "1k".into(),
            x: 10.0,
            y: 10.0,
            rotation: 90,
            pads: vec![Pad::smd("1", "GND", 2.0, 0.0, 1.0, 1.0, false)],
        });
        p.meta.insert(
            "R1".into(),
            FpMeta {
                side: Layer::Top,
                library_id: "Test:R1".into(),
                origin: "placa".into(),
                ..FpMeta::default()
            },
        );
        let out = export_pcb(&p);
        assert!(out.contains("(at 2 0 90)"), "{out}");
        assert!(out.contains("(footprint \"Test:R1\""), "{out}");

        // KiCad file (pads store absolute orientation): keep 90 on export.
        let text = r#"(kicad_pcb (version 20260206)
          (gr_rect (start 0 0) (end 50 50) (layer "Edge.Cuts"))
          (footprint "Test:R1" (layer "F.Cu") (at 10 10 90)
            (property "Reference" "R1" (at 0 0) (layer "F.SilkS"))
            (pad "1" smd rect (at 2 0 90) (size 1 1))
            (pad "2" smd rect (at -2 0 90) (size 1 1)))
        )"#;
        let (p2, _) = import_pcb(text, "rot", None).unwrap();
        assert_eq!(p2.footprints[0].rotation, 90);
        assert_eq!(p2.footprints[0].pads[0].rotation, 0.0);
        let out2 = export_pcb(&p2);
        assert!(out2.contains("(at 2 0 90)"), "{out2}");
        assert!(out2.contains("(at -2 0 90)"), "{out2}");

        // ...and explicit odd pad rotation survives round-trip.
        let text = r#"(kicad_pcb (version 20260206)
          (gr_rect (start 0 0) (end 50 50) (layer "Edge.Cuts"))
          (footprint "Test:R1" (layer "F.Cu") (at 10 10 90)
            (property "Reference" "R1" (at 0 0) (layer "F.SilkS"))
            (pad "1" smd rect (at 2 0 90) (size 1 1)))
        )"#;
        let (p3, _) = import_pcb(text, "rot", None).unwrap();
        assert_eq!(p3.footprints[0].pads[0].rotation, 0.0);
    }

    #[test]
    fn strings_com_aspas_e_campos_preservados() {
        let mut p = Pcb::new("escapa", 50.0, 50.0);
        p.footprints.push(Footprint {
            reference: "R1".into(),
            value: "12\" \"k\"\n".into(),
            x: 10.0,
            y: 10.0,
            rotation: 0,
            pads: vec![Pad::smd("1", "N\"1", 0.0, 0.0, 1.0, 1.0, false)],
        });
        p.meta.insert(
            "R1".into(),
            FpMeta {
                side: Layer::Top,
                library_id: "Lib:R\"1".into(),
                origin: "importada".into(),
                preserved: vec!["(fp_line (start -1 -1) (end 1 1))".into()],
                uuid: String::new(),
            },
        );
        let out = export_pcb(&p);
        assert!(out.contains("\\\""), "{out}");
        assert!(out.contains("\\n"), "{out}");
        assert!(out.contains("(fp_line (start -1 -1) (end 1 1))"), "{out}");
        let (p2, _) = import_pcb(&out, "escapa", None).unwrap();
        assert_eq!(p2.footprints[0].value, "12\" \"k\"\n");
        assert_eq!(p2.footprints[0].pads[0].net, "N\"1");
        assert_eq!(p2.meta["R1"].library_id, "Lib:R\"1");
        assert!(p2.meta["R1"]
            .preserved
            .iter()
            .any(|s| s.contains("fp_line")));
        // deterministic unique v4 uuids
        let a = export_pcb(&p);
        assert_eq!(a, out);
        let mut uuids = HashSet::new();
        for part in out.split("(uuid \"").skip(1) {
            let u = part.split('"').next().unwrap().to_string();
            assert_eq!(u.len(), 36, "{u}");
            assert_eq!(u.as_bytes()[14], b'4', "{u}");
            assert!(matches!(u.as_bytes()[19], b'8' | b'9' | b'a' | b'b'), "{u}");
            assert!(uuids.insert(u), "uuid repetido");
        }
    }

    #[test]
    fn preserva_filhos_do_footprint_e_fp_text_antigo() {
        let text = r#"(kicad_pcb (version 20240108)
          (gr_rect (start 0 0) (end 50 40) (layer "Edge.Cuts"))
          (footprint "Legacy:R" (at 10 10 0)
            (fp_text reference "R7" (at 0 -2 0))
            (fp_text value "4k7" (at 0 2 0))
            (fp_text user "hello" (at 0 0 0) (layer "F.Fab"))
            (fp_line (start -1 -1) (end 1 -1) (layer "F.SilkS"))
            (fp_arc (start 0 0) (mid 1 1) (end 2 0) (layer "F.SilkS"))
            (model "foo.wrl" (offset (xyz 0 0 0)))
            (property "Datasheet" "https://x" (at 0 0 0) (layer "F.Fab"))
            (pad "1" smd circle (at 0 0) (size 1 1)))
        )"#;
        let (p, _) = import_pcb(text, "legacy", None).unwrap();
        assert_eq!(p.footprints[0].reference, "R7");
        assert_eq!(p.footprints[0].value, "4k7");
        let meta = &p.meta["R7"];
        assert!(meta.preserved.iter().any(|s| s.starts_with("(fp_line")));
        assert!(meta.preserved.iter().any(|s| s.starts_with("(fp_arc")));
        assert!(meta.preserved.iter().any(|s| s.starts_with("(model")));
        assert!(meta
            .preserved
            .iter()
            .any(|s| s.starts_with("(property \"Datasheet\"")));
        assert!(meta.preserved.iter().any(|s| s.contains("fp_text user")));
        let out = export_pcb(&p);
        assert!(out.contains("(fp_line (start -1 -1)"), "{out}");
        assert!(out.contains("(model \"foo.wrl\""), "{out}");
        let (p2, _) = import_pcb(&out, "legacy", None).unwrap();
        assert_eq!(p2.footprints[0].reference, "R7");
        assert_eq!(p2.footprints[0].value, "4k7");
    }

    #[test]
    fn trilhas_arcos_vias_cegas_e_camadas_internas_sao_preservados() {
        let text = r#"(kicad_pcb (version 20260206)
          (net 0 "") (net 1 "GND")
          (gr_rect (start 0 0) (end 50 40) (layer "Edge.Cuts"))
          (segment (start 0 0) (end 5 0) (width 0.2) (layer "In1.Cu") (net 1))
          (arc (start 0 0) (mid 5 5) (end 10 0) (width 0.2) (layer "F.Cu") (net 1))
          (via (at 5 5) (size 0.6) (drill 0.3) (layers "F.Cu" "In1.Cu") (net 1))
          (via (at 6 6) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net 1))
        )"#;
        let (p, rep) = import_pcb(text, "pres", None).unwrap();
        assert_eq!(p.tracks.len(), 0);
        assert_eq!(p.vias.len(), 1);
        assert_eq!(p.preserved.len(), 3);
        assert_eq!(rep.preserved.len(), 3);
        assert!(rep.preserved.contains(&("segment".to_string(), 1)));
        assert!(rep.preserved.contains(&("arc".to_string(), 1)));
        assert!(rep.preserved.contains(&("via".to_string(), 1)));
        assert!(
            rep.unsupported
                .iter()
                .any(|s| s.contains("camadas internas")),
            "{:?}",
            rep.unsupported
        );
        assert!(
            rep.unsupported
                .iter()
                .any(|s| s.contains("arcos de trilha")),
            "{:?}",
            rep.unsupported
        );
        let out = export_pcb(&p);
        assert!(out.contains("(arc (start 0 0)"), "{out}");
        assert!(out.contains("(layer \"In1.Cu\")"), "{out}");
    }

    #[test]
    fn pads_oval_custom_sao_aproximados_com_aviso() {
        let text = r#"(kicad_pcb (version 20260206)
          (gr_rect (start 0 0) (end 50 40) (layer "Edge.Cuts"))
          (footprint "Test:FP" (layer "F.Cu") (at 10 10 0)
            (property "Reference" "J1" (at 0 0) (layer "F.SilkS"))
            (pad "1" thru_hole oval (at 0 0) (size 1.6 2.8) (drill oval 1 1.6) (net "GND"))
            (pad "2" smd custom (at 2 0) (size 0.3 0.5) (net "GND")))
        )"#;
        let (p, rep) = import_pcb(text, "pad", None).unwrap();
        assert_eq!(p.footprints[0].pads[0].kind, PadKind::ThruHole);
        assert_eq!(p.footprints[0].pads[0].drill, 1.0);
        assert!(!p.footprints[0].pads[0].round);
        assert!(
            rep.warnings
                .iter()
                .any(|s| s.contains("oval") && s.contains("custom")),
            "{:?}",
            rep.warnings
        );
    }

    #[test]
    fn sem_edge_cuts_usa_fallback() {
        let text = r#"(kicad_pcb (version 20260206) (net 0 ""))"#;
        let (p, rep) = import_pcb(text, "sem", None).unwrap();
        assert_eq!((p.width, p.height), (100.0, 80.0));
        assert!(p.outline.is_empty());
        assert!(
            rep.warnings.iter().any(|s| s.contains("Edge.Cuts")),
            "{:?}",
            rep.warnings
        );
        assert!(rep.outline.is_empty());
    }

    #[test]
    fn parser_serializa_no_bruto() {
        let src = r#"(alpha (beta "x\"y\\z\n") tail)"#;
        let root = parse_document(src).unwrap();
        assert_eq!(root.head(), Some("alpha"));
        let beta = child(&root, "beta").unwrap();
        let arg = &beta.items()[1];
        assert_eq!(arg.as_str(), Some("x\"y\\z\n"));
        assert_eq!(arg.raw(src), "\"x\\\"y\\\\z\\n\"");
        assert_eq!(beta.render(), "(beta \"x\\\"y\\\\z\\n\")");
    }

    #[test]
    fn teste_opcional_corpus() {
        let Ok(dir) = std::env::var("TECHNE_PCB_CORPUS") else {
            return;
        };
        let path = std::path::Path::new(&dir)
            .join("pic_programmer")
            .join("pic_programmer.kicad_pcb");
        let text = std::fs::read_to_string(&path).expect("corpus kicad_pcb");
        let (pcb, report) = import_pcb(&text, "pic_programmer", path.to_str()).unwrap();
        assert!(report.footprints >= 60, "{}", report.summary());
        assert!(report.tracks >= 300, "{}", report.summary());
        let zones = report
            .preserved
            .iter()
            .find(|(k, _)| k == "zone")
            .map(|(_, n)| *n)
            .unwrap_or(0);
        // This corpus file currently has one top-level zone node; keep it
        // permissive so updated corpus copies with more zones still pass.
        assert!(
            zones >= 1,
            "zonas preservadas: {zones} ({})",
            report.summary()
        );
        assert_eq!(report.vias, 6);
        assert!(!pcb.outline.is_empty());
        assert!(!report.outline.is_empty());
        let out = export_pcb(&pcb);
        assert!(out.contains("(version 20260206)"));
        let (pcb2, rep2) = import_pcb(&out, "pic_programmer", None).unwrap();
        assert_eq!(rep2.footprints, report.footprints);
        assert_eq!(rep2.pads, report.pads);
        assert_eq!(rep2.tracks, report.tracks);
        assert_eq!(rep2.vias, report.vias);
        assert_eq!(rep2.preserved, report.preserved);
        assert_eq!(pcb2.outline.len(), pcb.outline.len());
        println!("corpus: {}", report.summary());
    }
    #[test]
    fn importa_kicad_sch_com_simbolos_fios_rotulos_e_power() {
        let text = r##"(kicad_sch (version 20231120) (generator "eeschema")
  (uuid "root")
  (lib_symbols (symbol "Device:R"))
  (symbol (lib_id "Device:R") (at 50 60 90)
    (property "Reference" "R1" (at 50 60 0)) (property "Value" "10k" (at 50 60 0)))
  (symbol (lib_id "Device:C") (at 80 60 0)
    (property "Reference" "C1" (at 80 60 0)) (property "Value" "100n" (at 80 60 0)))
  (symbol (lib_id "power:GND") (at 80 80 0)
    (property "Reference" "#PWR01" (at 80 80 0)) (property "Value" "GND" (at 80 80 0)))
  (wire (pts (xy 50 60) (xy 80 60)))
  (wire (pts (xy 80 60) (xy 80 80)))
  (wire (pts (xy 10 10) (xy 20 10) (xy 20 20)))
  (label "SINAL" (at 60 55 0))
  (global_label "GND" (at 80 80 0))
  (sheet (at 1 1))
  (text "nota" (at 0 0 0))
)"##;
        let (sch, rep) = import_sch(text, "teste").unwrap();
        assert_eq!(rep.comps, 3);
        assert_eq!(sch.comps.len(), 3);
        assert_eq!(sch.comps[0].reference, "R1");
        assert_eq!(sch.comps[0].value, "10k");
        assert_eq!(sch.comps[0].symbol, Symbol::Resistor);
        assert_eq!(sch.comps[0].rotation, 90);
        assert_eq!(sch.comps[1].symbol, Symbol::Capacitor);
        assert_eq!(sch.comps[2].symbol, Symbol::Ground);
        assert!(
            !sch.comps[2].reference.starts_with('#'),
            "{}",
            sch.comps[2].reference
        );
        // 3-point polyline becomes 2 wire segments; total 4 wires
        assert_eq!(rep.wires, 4, "{:?}", sch.wires);
        assert_eq!(sch.wires.len(), 4);
        assert_eq!(rep.labels, 2);
        assert_eq!(sch.labels[0].text, "SINAL");
        assert!(
            rep.warnings.iter().any(|w| w.contains("não suportado")),
            "{:?}",
            rep.warnings
        );
        // geometry is recentered/scaled inside the 120×80 sheet
        for c in &sch.comps {
            assert!(c.x > 0.0 && c.x < 120.0 && c.y > 0.0 && c.y < 80.0, "{c:?}");
        }
        assert!(import_sch("(kicad_pcb)", "x").is_err());
        assert!(import_sch("", "x").is_err());
    }

    #[test]
    fn exporta_kicad_sch_e_consegue_importar_de_volta() {
        let s = Schematic::add_demo();
        let text = export_sch(&s, "demo");
        assert!(text.contains("(kicad_sch (version 20231120)"), "{text}");
        assert!(text.contains("(lib_symbols"), "{text}");
        assert!(text.contains("(property \"Reference\" \"R1\""), "{text}");
        assert!(text.contains("(instances (project \"demo\""), "{text}");
        assert!(text.contains("(label \"GND\""), "{text}");
        assert!(text.contains("(sheet_instances"), "{text}");
        let (back, rep) = import_sch(&text, "demo").unwrap();
        assert_eq!(rep.comps, s.comps.len());
        assert_eq!(back.comps.len(), s.comps.len());
        assert!(!back.wires.is_empty());
        assert!(!back.labels.is_empty());
        let r = back.comps.iter().find(|c| c.reference == "R1").unwrap();
        assert_eq!(r.value, "1k");
        assert_eq!(r.symbol, Symbol::Resistor);
        // specialized glyphs keep their type across export/import
        let mut custom = Schematic::default();
        custom.comps.push(Comp {
            reference: "U1".into(),
            value: "MCU".into(),
            symbol: Symbol::Ic,
            x: 30.0,
            y: 20.0,
            rotation: 0,
            footprint: "DIP-8".into(),
        });
        custom.comps.push(Comp {
            reference: "LED1".into(),
            value: "red".into(),
            symbol: Symbol::Led,
            x: 70.0,
            y: 20.0,
            rotation: 180,
            footprint: String::new(),
        });
        custom.comps.push(Comp {
            reference: "Q1".into(),
            value: "2N2222".into(),
            symbol: Symbol::Transistor,
            x: 50.0,
            y: 50.0,
            rotation: 270,
            footprint: String::new(),
        });
        let out = export_sch(&custom, "custom");
        assert!(out.contains("(lib_id \"techne:IC\")"), "{out}");
        assert!(out.contains("(lib_id \"techne:LED\")"), "{out}");
        assert!(out.contains("(lib_id \"techne:Q_NPN\")"), "{out}");
        let (c2, _) = import_sch(&out, "custom").unwrap();
        let g = |r: &str| c2.comps.iter().find(|c| c.reference == r).unwrap();
        assert_eq!(g("U1").symbol, Symbol::Ic);
        assert_eq!(g("U1").footprint, "DIP-8");
        assert_eq!(g("LED1").symbol, Symbol::Led);
        assert_eq!(g("LED1").rotation, 180);
        assert_eq!(g("Q1").symbol, Symbol::Transistor);
        assert_eq!(g("Q1").rotation, 270);
    }

    #[test]
    fn importa_kicad_mod_com_pads_geometria_e_avisos() {
        let text = r#"(footprint "SOIC-8_Test" (version 20240108) (generator "pcbnew")
  (layer "F.Cu")
  (fp_text reference "REF**" (at 0 -3) (layer "F.SilkS"))
  (fp_line (start -1 0) (end 1 0) (layer "F.SilkS"))
  (pad "1" smd roundrect (at -1.905 -1.27) (size 1.5 0.6) (layers "F.Cu" "F.Paste" "F.Mask") (roundrect_rratio 0.25))
  (pad "2" smd rect (at -1.905 0) (size 1.5 0.6) (layers "F.Cu"))
  (pad "3" thru_hole circle (at 0 0) (size 1.2 1.2) (drill 0.7) (layers "*.Cu" "*.Mask"))
  (pad "4" smd oval (at 1.9 0) (size 1.2 0.7) (layers "F.Cu"))
  (model "x.wrl" (at (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))
)"#;
        let m = import_mod(text, "fallback").unwrap();
        assert_eq!(m.name, "SOIC-8_Test");
        assert_eq!(m.prefix, "U");
        assert_eq!(m.pads.len(), 4, "{:?}", m.pads);
        assert_eq!(m.pads[0].number, "1");
        assert!((m.pads[0].x + 1.905).abs() < 1e-4);
        assert!((m.pads[0].y + 1.27).abs() < 1e-4);
        assert!((m.pads[0].w - 1.5).abs() < 1e-4);
        assert_eq!(m.pads[0].shape, "roundrect");
        assert_eq!(m.pads[0].kind, "smd");
        assert!(!m.pads[0].round);
        assert!(m.pads[2].round);
        assert_eq!(m.pads[2].kind, "thru_hole");
        assert_eq!(m.pads[3].shape, "oval");
        assert_eq!(m.graphics, 2, "fp_text + fp_line");
        assert!(
            m.warnings.iter().any(|w| w.contains("oval")),
            "{:?}",
            m.warnings
        );
        assert!(
            m.warnings.iter().any(|w| w.contains("modelo")),
            "{:?}",
            m.warnings
        );
        assert!(
            m.warnings.iter().any(|w| w.contains("gráfico")),
            "{:?}",
            m.warnings
        );

        // KiCad 5 legacy root and malformed files
        let legacy = r#"(module "Legacy" (layer F.Cu) (pad "1" smd rect (at 0 0) (size 1 1)))"#;
        let l = import_mod(legacy, "fallback").unwrap();
        assert_eq!(l.name, "Legacy");
        assert_eq!(l.pads.len(), 1);
        assert!(import_mod("(not_a_footprint)", "x").is_err());
        assert!(import_mod("", "x").is_err());
    }

    #[test]
    fn importa_kicad_sym_com_simbolos_pinos_e_glifo_sugerido() {
        let text = r#"(kicad_symbol_lib (version 20241209) (generator kicad_symbol_editor)
  (symbol "Device:R" (property "Reference" "R" (at 0 0 0)) (property "Value" "R" (at 0 0 0))
    (symbol "R_0_1" (rectangle (start -1 -2) (end 1 2) (stroke (width 0.2)) (fill (type none))))
    (symbol "R_1_1"
      (pin passive line (at 0 3.81 270) (length 1.27) (name "~") (number "1"))
      (pin passive line (at 0 -3.81 90) (length 1.27) (name "~") (number "2"))))
  (symbol "Amplifier_Operational:LM358" (property "Reference" "U" (at 0 0 0)) (property "Value" "LM358" (at 0 0 0))
    (symbol "LM358_1_1"
      (pin input line (at -5 2 0) (length 1.27) (name "IN+") (number "3"))
      (pin output line (at 5 0 0) (length 1.27) (name "OUT") (number "1"))))
)"#;
        let syms = import_sym(text, "Device").unwrap();
        assert_eq!(syms.len(), 2);
        assert_eq!(syms[0].name, "R");
        assert_eq!(syms[0].reference, "R");
        assert_eq!(syms[0].glyph, Symbol::Resistor);
        assert_eq!(syms[0].pins.len(), 2);
        // outer pins are numbered 1/2 but nested inner symbol pins are counted once each
        assert!(syms[0].warnings.is_empty(), "{:?}", syms[0].warnings);
        assert_eq!(syms[1].name, "LM358");
        assert_eq!(syms[1].value, "LM358");
        assert_eq!(syms[1].glyph, Symbol::Ic);
        assert_eq!(syms[1].pins.len(), 2);
        assert!(
            syms[1].pins.contains(&"3:IN+".to_string()),
            "{:?}",
            syms[1].pins
        );
        assert!(
            syms[1].warnings.iter().any(|w| w.contains("pino")),
            "{:?}",
            syms[1].warnings
        );
        assert!(import_sym("(kicad_pcb)", "x").is_err());
        assert!(import_sym("(kicad_symbol_lib)", "x").is_err());
    }
}
