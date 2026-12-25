//! Leitura de Gerber X2 / Excellon e conferência independente dos arquivos
//! de fabricação contra a netlist da placa.
//!
//! O visualizador desenha os arquivos gerados; o verificador reconstrói o
//! cobre (flashes, traços e vias) a partir dos Gerbers e pergunta: os pads de
//! cada rede estão ligados entre si e alguma rede foi ligada a outra? É uma
//! checagem geométrica própria, não uma prova formal.

use super::connect::{dist, seg_point, seg_seg};
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const EPS: f32 = 0.02;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Aperture {
    Circle(f32),
    /// Rectangular (or oval, approximated by its bounding rectangle).
    Rect {
        w: f32,
        h: f32,
    },
}

impl Aperture {
    pub fn label(&self) -> String {
        match self {
            Aperture::Circle(d) => format!("C {d:.2}"),
            Aperture::Rect { w, h } => format!("R {w:.2}×{h:.2}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Flash {
    pub x: f32,
    pub y: f32,
    pub aperture: Aperture,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub diameter: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GerberPoly {
    pub points: Vec<(f32, f32)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drill {
    pub x: f32,
    pub y: f32,
    pub diameter: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GerberLayer {
    pub name: String,
    /// `%TF.FileFunction` when present (e.g. "Copper,L1,Top").
    pub file_function: String,
    pub flashes: Vec<Flash>,
    pub strokes: Vec<Stroke>,
    pub regions: Vec<GerberPoly>,
    pub warnings: Vec<String>,
}

impl GerberLayer {
    pub fn kind(&self) -> &'static str {
        let f = self.file_function.to_ascii_lowercase();
        if f.contains("silkscreen") || f.starts_with("legend") {
            if f.contains("top") {
                "silk_top"
            } else {
                "silk_bottom"
            }
        } else if f.starts_with("copper") {
            if f.contains("l1") || f.contains("top") {
                "copper_top"
            } else {
                "copper_bottom"
            }
        } else if f.starts_with("soldermask") {
            if f.contains("top") {
                "mask_top"
            } else {
                "mask_bottom"
            }
        } else if f.starts_with("profile") {
            "edge"
        } else if f.starts_with("legend") || f.starts_with("silkscreen") {
            if f.contains("top") {
                "silk_top"
            } else {
                "silk_bottom"
            }
        } else {
            let n = self.name.to_ascii_lowercase();
            if n.contains("f_cu") {
                "copper_top"
            } else if n.contains("b_cu") {
                "copper_bottom"
            } else if n.contains("f_mask") {
                "mask_top"
            } else if n.contains("b_mask") {
                "mask_bottom"
            } else if n.contains("edge") {
                "edge"
            } else {
                "other"
            }
        }
    }
}

// ── parser Gerber RS-274X (subconjunto usado pelo anima e pelo KiCad) ────

#[derive(Default)]
struct GState {
    int_x: u32,
    int_y: u32,
    dec_x: u32,
    dec_y: u32,
    unit_mm: bool,
    apertures: HashMap<i32, Aperture>,
    current: Option<(i32, Aperture)>,
    x: f32,
    y: f32,
    region: bool,
    region_pts: Vec<(f32, f32)>,
    warned_arc: bool,
    warned_clear: bool,
    warned_macro: bool,
}

impl GState {
    fn scale(&self) -> f32 {
        if self.unit_mm {
            1.0
        } else {
            25.4
        }
    }
    fn coord(&self, raw: &str, dec: u32) -> f32 {
        let v = raw.parse::<f64>().unwrap_or(0.0);
        (v / 10f64.powi(dec as i32)) as f32 * self.scale()
    }
    fn x_coord(&self, raw: &str) -> f32 {
        self.coord(raw, self.dec_x)
    }
    fn y_coord(&self, raw: &str) -> f32 {
        self.coord(raw, self.dec_y)
    }
    fn warn_once(&mut self, layer: &mut GerberLayer, which: &str, msg: &str) {
        let flag = match which {
            "arc" => &mut self.warned_arc,
            "clear" => &mut self.warned_clear,
            _ => &mut self.warned_macro,
        };
        if !*flag {
            *flag = true;
            layer.warnings.push(msg.to_string());
        }
    }
}

fn apply_extended(st: &mut GState, layer: &mut GerberLayer, block: &str) {
    for cmd in block.split('*').map(str::trim).filter(|c| !c.is_empty()) {
        if let Some(rest) = cmd.strip_prefix("FS") {
            // e.g. FSLAX46Y46
            if let Some(xi) = rest.find('X') {
                let after_x = &rest[xi + 1..];
                let mut digits: Vec<u32> = after_x
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .filter_map(|c| c.to_digit(10))
                    .collect();
                if let Some(d) = rest[xi + 1..].find('Y').map(|yi| &rest[xi + 1 + yi + 1..]) {
                    let mut yd: Vec<u32> = d
                        .chars()
                        .take_while(|c| c.is_ascii_digit())
                        .filter_map(|c| c.to_digit(10))
                        .collect();
                    if digits.len() >= 2 && yd.len() >= 2 {
                        st.int_x = digits[0];
                        st.dec_x = digits[1];
                        st.int_y = yd[0];
                        st.dec_y = yd[1];
                        return;
                    }
                    yd.clear();
                }
                if digits.len() >= 2 {
                    st.int_x = digits[0];
                    st.dec_x = digits[1];
                    st.int_y = digits[0];
                    st.dec_y = digits[1];
                }
                digits.clear();
            }
        } else if let Some(rest) = cmd.strip_prefix("MO") {
            st.unit_mm = !rest.starts_with("IN");
        } else if let Some(rest) = cmd.strip_prefix("AD") {
            // ADD10C,0.2500 or ADD11R,1.0X1.2 or ADD12O,1.5X1.0
            let rest = rest.strip_prefix('D').unwrap_or(rest);
            let mut chars = rest.chars().peekable();
            let mut code_s = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_ascii_digit() {
                    code_s.push(c);
                    chars.next();
                } else {
                    break;
                }
            }
            let code: i32 = code_s.parse().unwrap_or(0);
            let mut shape = String::new();
            while let Some(&c) = chars.peek() {
                if c == ',' {
                    chars.next();
                    break;
                }
                shape.push(c);
                chars.next();
            }
            let params: String = chars.collect();
            let nums: Vec<f32> = params
                .split('X')
                .filter_map(|p| p.trim().parse::<f32>().ok())
                .collect();
            let sc = st.scale();
            let ap = match shape.as_str() {
                "C" => Aperture::Circle((nums.first().copied().unwrap_or(0.2)) * sc),
                "R" => Aperture::Rect {
                    w: nums.first().copied().unwrap_or(0.2) * sc,
                    h: nums.get(1).copied().unwrap_or(0.2) * sc,
                },
                "O" => Aperture::Rect {
                    w: nums.first().copied().unwrap_or(0.2) * sc,
                    h: nums.get(1).copied().unwrap_or(0.2) * sc,
                },
                "P" => Aperture::Circle(nums.first().copied().unwrap_or(0.2) * sc),
                _ => {
                    st.warn_once(
                        layer,
                        "macro",
                        &format!("macro de abertura {shape} não suportada; aproximada por círculo"),
                    );
                    Aperture::Circle(nums.first().copied().unwrap_or(0.2) * sc)
                }
            };
            if code > 0 {
                st.apertures.insert(code, ap);
            }
        } else if let Some(rest) = cmd.strip_prefix("TF.FileFunction,") {
            layer.file_function = rest.trim().to_string();
        } else if cmd == "LPD" {
            // dark polarity (default)
        } else if cmd == "LPC" {
            st.warn_once(
                layer,
                "clear",
                "polaridade LPC (clear) não modelada na conferência; cobre limpo pode aparecer como presente",
            );
        }
    }
}

/// Parses a Gerber file into flashes, strokes and regions (mm).
pub fn parse_gerber(text: &str, name: &str) -> Result<GerberLayer, String> {
    let mut st = GState {
        int_x: 4,
        int_y: 4,
        dec_x: 6,
        dec_y: 6,
        unit_mm: true,
        ..GState::default()
    };
    let mut layer = GerberLayer {
        name: name.to_string(),
        ..GerberLayer::default()
    };
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut first_cmd = true;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '%' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end] as char != '%' {
                end += 1;
            }
            if end >= bytes.len() {
                return Err("Gerber: falta o fechamento de %…%".into());
            }
            let block = String::from_utf8_lossy(&bytes[start..end]);
            apply_extended(&mut st, &mut layer, &block);
            i = end + 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && bytes[i] as char != '*' {
            i += 1;
        }
        let cmd = String::from_utf8_lossy(&bytes[start..i]).trim().to_string();
        if i < bytes.len() {
            i += 1;
        }
        if cmd.is_empty() {
            continue;
        }
        if first_cmd && cmd.starts_with("G04") {
            first_cmd = false;
        }
        if cmd.starts_with("G04") || cmd.starts_with("TF.") {
            continue;
        }
        if cmd == "M02" || cmd == "M00" || cmd == "M01" {
            break;
        }
        // scan letters and their numeric values
        let chars: Vec<char> = cmd.chars().collect();
        let mut j = 0;
        let mut new_x: Option<f32> = None;
        let mut new_y: Option<f32> = None;
        let mut d_op: Option<i32> = None;
        let mut select_d: Option<i32> = None;
        let mut g_code: Option<i32> = None;
        let mut arc = false;
        while j < chars.len() {
            let ch = chars[j].to_ascii_uppercase();
            if ch.is_ascii_alphabetic() {
                j += 1;
                let mut num = String::new();
                while j < chars.len()
                    && (chars[j].is_ascii_digit() || chars[j] == '-' || chars[j] == '+')
                {
                    num.push(chars[j]);
                    j += 1;
                }
                match ch {
                    'X' => {
                        if !num.is_empty() {
                            new_x = Some(st.x_coord(&num));
                        }
                    }
                    'Y' => {
                        if !num.is_empty() {
                            new_y = Some(st.y_coord(&num));
                        }
                    }
                    'D' => {
                        let n: i32 = num.parse().unwrap_or(0);
                        if n >= 10 {
                            select_d = Some(n);
                        } else if n >= 1 {
                            d_op = Some(n);
                        }
                    }
                    'G' => {
                        let n: i32 = num.parse().unwrap_or(0);
                        g_code = Some(n);
                        match n {
                            1 => arc = false,
                            2 | 3 => arc = true,
                            36 => {
                                st.region = true;
                                st.region_pts.clear();
                            }
                            37 => {
                                st.region = false;
                                if st.region_pts.len() >= 3 {
                                    layer.regions.push(GerberPoly {
                                        points: std::mem::take(&mut st.region_pts),
                                    });
                                } else {
                                    st.region_pts.clear();
                                }
                            }
                            _ => {}
                        }
                    }
                    'M' => {
                        if num == "02" || num == "00" || num == "01" {
                            j = chars.len();
                        }
                    }
                    _ => {}
                }
            } else {
                j += 1;
            }
        }
        if let Some(code) = select_d {
            st.current = st.apertures.get(&code).map(|a| (code, *a));
            if st.current.is_none() {
                layer
                    .warnings
                    .push(format!("abertura D{code} não definida"));
            }
        }
        let _ = g_code;
        let nx = new_x.unwrap_or(st.x);
        let ny = new_y.unwrap_or(st.y);
        let op = if let Some(op) = d_op {
            op
        } else if select_d.is_some() || new_x.is_some() || new_y.is_some() {
            // coordinate without explicit D uses the last op (we default to move)
            if st.region {
                1
            } else {
                1
            }
        } else {
            0
        };
        if op == 2 {
            st.x = nx;
            st.y = ny;
            if st.region {
                if st.region_pts.len() > 1 {
                    // a D02 inside a region starts a new contour; keep simple
                }
                st.region_pts.clear();
                st.region_pts.push((nx, ny));
            }
        } else if op == 1 {
            if arc {
                st.warn_once(
                    &mut layer,
                    "arc",
                    "arcos Gerber (G02/G03) aproximados por reta na conferência",
                );
            }
            if st.region {
                if st.region_pts.is_empty() {
                    st.region_pts.push((st.x, st.y));
                }
                st.region_pts.push((nx, ny));
            } else if let Some((_, ap)) = st.current {
                if (nx - st.x).abs() > 1e-6 || (ny - st.y).abs() > 1e-6 {
                    let diameter = match ap {
                        Aperture::Circle(d) => d,
                        Aperture::Rect { w, h } => w.min(h),
                    };
                    layer.strokes.push(Stroke {
                        a: (st.x, st.y),
                        b: (nx, ny),
                        diameter,
                    });
                }
            }
            st.x = nx;
            st.y = ny;
        } else if op == 3 {
            if let Some((_, ap)) = st.current {
                layer.flashes.push(Flash {
                    x: nx,
                    y: ny,
                    aperture: ap,
                });
            }
            st.x = nx;
            st.y = ny;
        }
    }
    let _ = (st.int_x, st.int_y);
    Ok(layer)
}

/// Parses an Excellon drill file (mm) produced by the app or KiCad.
pub fn parse_excellon(text: &str) -> Vec<Drill> {
    let mut out = Vec::new();
    let mut tools: HashMap<String, f32> = HashMap::new();
    let mut current: Option<f32> = None;
    let mut in_header = false;
    let mut metric = true;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if line == "M48" {
            in_header = true;
            continue;
        }
        if line == "%" || line == "M95" {
            in_header = false;
            continue;
        }
        if line.starts_with("METRIC") {
            metric = true;
            continue;
        }
        if line.starts_with("INCH") {
            metric = false;
            continue;
        }
        if let Some(rest) = line.strip_prefix('T') {
            // T1C0.400 or T1 or T0
            let mut parts = rest.split('C');
            let t = parts.next().unwrap_or("").trim().to_string();
            if let Some(d) = parts.next() {
                let d: String = d
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                    .collect();
                if let Ok(mut dia) = d.parse::<f32>() {
                    if !metric {
                        dia *= 25.4;
                    }
                    tools.insert(t.clone(), dia);
                }
            }
            if !in_header {
                current = tools.get(&t).copied();
                if t == "0" {
                    current = None;
                }
            }
            continue;
        }
        if in_header || current.is_none() {
            continue;
        }
        if line.starts_with('X') || line.starts_with('Y') {
            let mut x: Option<f32> = None;
            let mut y: Option<f32> = None;
            let chars: Vec<char> = line.chars().collect();
            let mut i = 0;
            while i < chars.len() {
                let c = chars[i].to_ascii_uppercase();
                i += 1;
                if c == 'X' || c == 'Y' {
                    let mut num = String::new();
                    while i < chars.len()
                        && (chars[i].is_ascii_digit() || chars[i] == '.' || chars[i] == '-')
                    {
                        num.push(chars[i]);
                        i += 1;
                    }
                    if let Ok(mut v) = num.parse::<f32>() {
                        if !metric {
                            v *= 25.4;
                        }
                        if c == 'X' {
                            x = Some(v);
                        } else {
                            y = Some(v);
                        }
                    }
                }
            }
            if let (Some(x), Some(y), Some(d)) = (x, y, current) {
                out.push(Drill { x, y, diameter: d });
            }
        }
    }
    out
}

/// Reads the known fabrication files of `dir` for the visualizer.
pub fn load_fab_dir(dir: &Path) -> Result<(Vec<GerberLayer>, Vec<Drill>), String> {
    let mut layers = Vec::new();
    for (file, name) in [
        ("F_Cu.gbr", "F.Cu"),
        ("B_Cu.gbr", "B.Cu"),
        ("F_Mask.gbr", "F.Mask"),
        ("B_Mask.gbr", "B.Mask"),
        ("F_SilkS.gbr", "F.SilkS"),
        ("B_SilkS.gbr", "B.SilkS"),
        ("Edge_Cuts.gbr", "Edge.Cuts"),
    ] {
        let p = dir.join(file);
        if p.is_file() {
            let text = std::fs::read_to_string(&p).map_err(|e| format!("{file}: {e}"))?;
            layers.push(parse_gerber(&text, name)?);
        }
    }
    if layers.is_empty() {
        return Err("nenhum Gerber em Dev/fabricacao/<slug>/ — exporte fabricação primeiro".into());
    }
    let drills = std::fs::read_to_string(dir.join("furos.drl"))
        .map(|t| parse_excellon(&t))
        .unwrap_or_default();
    Ok((layers, drills))
}

// ── conferência Gerber + furo × netlist ───────────────────────────────────

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VerifyReport {
    /// "ok", "problemas" ou "inconclusivo".
    pub verdict: String,
    pub layers: Vec<String>,
    pub flashes: usize,
    pub strokes: usize,
    pub pads_matched: usize,
    pub drills_expected: usize,
    pub drills_found: usize,
    pub pads_missing: Vec<String>,
    pub opens: Vec<String>,
    pub shorts: Vec<String>,
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
}

impl VerifyReport {
    pub fn issue_count(&self) -> usize {
        self.pads_missing.len() + self.opens.len() + self.shorts.len()
    }
    pub fn summary(&self) -> String {
        let mark = match self.verdict.as_str() {
            "ok" => "✓",
            "inconclusivo" => "?",
            _ => "✕",
        };
        format!(
            "{mark} {} · {} flashes, {} traços, {}/{} pads, furos {}/{} · {} abertas, {} curto{}, {} faltando",
            self.verdict.to_uppercase(),
            self.flashes,
            self.strokes,
            self.pads_matched,
            self.pads_matched + self.pads_missing.len(),
            self.drills_found,
            self.drills_expected,
            self.opens.len(),
            self.shorts.len(),
            if self.shorts.len() == 1 { "" } else { "s" },
            self.pads_missing.len()
        )
    }
}

struct Dsu(Vec<usize>);
impl Dsu {
    fn new(n: usize) -> Self {
        Dsu((0..n).collect())
    }
    fn find(&mut self, mut x: usize) -> usize {
        while self.0[x] != x {
            self.0[x] = self.0[self.0[x]];
            x = self.0[x];
        }
        x
    }
    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0[b] = a;
        }
    }
}

fn point_rect_dist(p: (f32, f32), cx: f32, cy: f32, hw: f32, hh: f32) -> f32 {
    let dx = ((p.0 - cx).abs() - hw).max(0.0);
    let dy = ((p.1 - cy).abs() - hh).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

fn seg_aabb_dist(a: (f32, f32), b: (f32, f32), hw: f32, hh: f32) -> f32 {
    let inside = |p: (f32, f32)| p.0 >= -hw && p.0 <= hw && p.1 >= -hh && p.1 <= hh;
    if inside(a) || inside(b) {
        return 0.0;
    }
    let c = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)];
    let mut best = f32::MAX;
    for i in 0..4 {
        let d = seg_seg(a, b, c[i], c[(i + 1) % 4]);
        if d < best {
            best = d;
        }
    }
    best
}

fn flash_flash(a: &Flash, b: &Flash, eps: f32) -> bool {
    match (a.aperture, b.aperture) {
        (Aperture::Circle(da), Aperture::Circle(db)) => {
            dist((a.x, a.y), (b.x, b.y)) <= da / 2.0 + db / 2.0 + eps
        }
        (Aperture::Circle(d), Aperture::Rect { w, h })
        | (Aperture::Rect { w, h }, Aperture::Circle(d)) => {
            let (cx, cy) = match a.aperture {
                Aperture::Circle(_) => (b.x, b.y),
                Aperture::Rect { .. } => (a.x, a.y),
            };
            let (px, py) = match a.aperture {
                Aperture::Circle(_) => (a.x, a.y),
                Aperture::Rect { .. } => (b.x, b.y),
            };
            point_rect_dist((px, py), cx, cy, w / 2.0, h / 2.0) <= d / 2.0 + eps
        }
        (Aperture::Rect { w: wa, h: ha }, Aperture::Rect { w: wb, h: hb }) => {
            let dx = ((a.x - b.x).abs() - (wa + wb) / 2.0).max(0.0);
            let dy = ((a.y - b.y).abs() - (ha + hb) / 2.0).max(0.0);
            (dx * dx + dy * dy).sqrt() <= eps
        }
    }
}

fn flash_stroke(f: &Flash, s: &Stroke, eps: f32) -> bool {
    match f.aperture {
        Aperture::Circle(d) => seg_point((f.x, f.y), s.a, s.b) <= d / 2.0 + s.diameter / 2.0 + eps,
        Aperture::Rect { w, h } => {
            let a = (s.a.0 - f.x, s.a.1 - f.y);
            let b = (s.b.0 - f.x, s.b.1 - f.y);
            seg_aabb_dist(a, b, w / 2.0, h / 2.0) <= s.diameter / 2.0 + eps
        }
    }
}

fn stroke_stroke(a: &Stroke, b: &Stroke, eps: f32) -> bool {
    seg_seg(a.a, a.b, b.a, b.b) <= (a.diameter + b.diameter) / 2.0 + eps
}

fn find_flash(layer: &GerberLayer, x: f32, y: f32, tol: f32) -> Option<usize> {
    let mut best: Option<(f32, usize)> = None;
    for (i, f) in layer.flashes.iter().enumerate() {
        let d = dist((f.x, f.y), (x, y));
        if d <= tol && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, i));
        }
    }
    best.map(|(_, i)| i)
}

/// Rebuilds connectivity from `F_Cu.gbr` / `B_Cu.gbr` (and checks drill
/// counts) and compares it with the board nets. `dir` is the fabrication
/// package folder.
pub fn verify_dir(dir: &Path, pcb: &Pcb) -> Result<VerifyReport, String> {
    let read = |file: &str| -> Result<GerberLayer, String> {
        let text = std::fs::read_to_string(dir.join(file)).map_err(|e| format!("{file}: {e}"))?;
        parse_gerber(&text, file)
    };
    let top = read("F_Cu.gbr")?;
    let bottom = read("B_Cu.gbr")?;
    let mut report = VerifyReport::default();
    for (layer, label) in [(&top, "F.Cu"), (&bottom, "B.Cu")] {
        report.layers.push(label.into());
        report
            .warnings
            .extend(layer.warnings.iter().map(|w| format!("{label}: {w}")));
        report.notes.push(format!(
            "{label}: {} flashes, {} traços, {} regiões",
            layer.flashes.len(),
            layer.strokes.len(),
            layer.regions.len()
        ));
    }
    if !top.regions.is_empty() || !bottom.regions.is_empty() {
        report
            .warnings
            .push("regiões Gerber (G36/G37) não entram na conferência de conectividade".into());
    }
    report.flashes = top.flashes.len() + bottom.flashes.len();
    report.strokes = top.strokes.len() + bottom.strokes.len();

    // node index bases: top flashes, top strokes, bottom flashes, bottom strokes
    let top_f = 0usize;
    let top_s = top.flashes.len();
    let bot_f = top_s + top.strokes.len();
    let bot_s = bot_f + bottom.flashes.len();
    let n = bot_s + bottom.strokes.len();
    let mut dsu = Dsu::new(n);

    let unite_layer =
        |flashes: &[Flash], strokes: &[Stroke], fb: usize, sb: usize, dsu: &mut Dsu| {
            for i in 0..flashes.len() {
                for j in i + 1..flashes.len() {
                    if flash_flash(&flashes[i], &flashes[j], EPS) {
                        dsu.union(fb + i, fb + j);
                    }
                }
                for (k, s) in strokes.iter().enumerate() {
                    if flash_stroke(&flashes[i], s, EPS) {
                        dsu.union(fb + i, sb + k);
                    }
                }
            }
            for i in 0..strokes.len() {
                for j in i + 1..strokes.len() {
                    if stroke_stroke(&strokes[i], &strokes[j], EPS) {
                        dsu.union(sb + i, sb + j);
                    }
                }
            }
        };
    unite_layer(&top.flashes, &top.strokes, top_f, top_s, &mut dsu);
    unite_layer(&bottom.flashes, &bottom.strokes, bot_f, bot_s, &mut dsu);

    let (ox, oy) = pcb.origin;
    let mut labels: Vec<Vec<String>> = vec![Vec::new(); n];
    let mut net_roots: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    let tol = 0.35_f32;

    for f in &pcb.footprints {
        let side = pcb.footprint_side(&f.reference);
        for pad in &f.pads {
            let (px, py) = f.pad_world(pad);
            let (gx, gy) = (px + ox, py + oy);
            let through = matches!(pad.kind, PadKind::ThruHole | PadKind::NpThruHole);
            let mut matched_any = false;
            let mut matched_nodes: Vec<usize> = Vec::new();
            let mut layers: Vec<(usize, &GerberLayer)> = Vec::new();
            if through {
                layers.push((top_f, &top));
                layers.push((bot_f, &bottom));
            } else if side == Layer::Bottom {
                layers.push((bot_f, &bottom));
            } else {
                layers.push((top_f, &top));
            }
            for (base, layer) in &layers {
                if let Some(fi) = find_flash(layer, gx, gy, tol) {
                    matched_any = true;
                    matched_nodes.push(base + fi);
                }
            }
            if through && matched_nodes.len() == 2 {
                dsu.union(matched_nodes[0], matched_nodes[1]);
            }
            if matched_any {
                report.pads_matched += 1;
                if !pad.net.is_empty() {
                    for node in &matched_nodes {
                        labels[*node].push(pad.net.clone());
                        net_roots
                            .entry(pad.net.clone())
                            .or_default()
                            .insert(dsu.find(*node));
                    }
                }
            } else {
                let layer = if through {
                    "F/B.Cu"
                } else if side == Layer::Bottom {
                    "B.Cu"
                } else {
                    "F.Cu"
                };
                report.pads_missing.push(format!(
                    "{}.{} ({layer}) em ({px:.2}, {py:.2})",
                    f.reference, pad.number
                ));
            }
        }
    }
    // vias are flashes on both copper layers; link the two copper faces.
    for (vi, v) in pcb.vias.iter().enumerate() {
        let (gx, gy) = (v.x + ox, v.y + oy);
        let a = find_flash(&top, gx, gy, tol);
        let b = find_flash(&bottom, gx, gy, tol);
        match (a, b) {
            (Some(a), Some(b)) => dsu.union(top_f + a, bot_f + b),
            _ => report.warnings.push(format!(
                "via {} em ({:.2}, {:.2}) sem flash nas duas camadas",
                vi + 1,
                v.x,
                v.y
            )),
        }
    }

    // merge labels by component and detect shorts
    let mut comp: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for node in 0..n {
        let root = dsu.find(node);
        for net in &labels[node] {
            if !net.is_empty() {
                comp.entry(root).or_default().insert(net.clone());
            }
        }
    }
    for nets in comp.values() {
        if nets.len() > 1 {
            let list: Vec<&str> = nets.iter().map(|s| s.as_str()).collect();
            report
                .shorts
                .push(format!("cobre une redes diferentes: {}", list.join(" × ")));
        }
    }
    // opens: a net's matched pads must share one component
    for (net, roots) in &net_roots {
        let resolved: BTreeSet<usize> = roots.iter().map(|r| dsu.find(*r)).collect();
        if resolved.len() > 1 {
            report
                .opens
                .push(format!("{net}: {} ilhas de cobre ligadas", resolved.len()));
        }
    }

    // drill count against the board
    for v in &pcb.vias {
        if v.drill > 0.0 {
            report.drills_expected += 1;
        }
    }
    for f in &pcb.footprints {
        for p in &f.pads {
            if matches!(p.kind, PadKind::ThruHole | PadKind::NpThruHole) && p.drill > 0.0 {
                report.drills_expected += 1;
            }
        }
    }
    if let Ok(txt) = std::fs::read_to_string(dir.join("furos.drl")) {
        report.drills_found = parse_excellon(&txt).len();
    } else {
        report.warnings.push("furos.drl ausente na pasta".into());
        report.drills_found = 0;
    }
    if report.drills_found != report.drills_expected {
        report.warnings.push(format!(
            "furos: {} no .drl, {} esperados na placa",
            report.drills_found, report.drills_expected
        ));
    }
    if !dir.join("Edge_Cuts.gbr").is_file() {
        report
            .warnings
            .push("Edge_Cuts.gbr ausente na pasta".into());
    } else if let Ok(edge) = std::fs::read_to_string(dir.join("Edge_Cuts.gbr")) {
        if let Ok(l) = parse_gerber(&edge, "Edge.Cuts") {
            if l.strokes.is_empty() && l.regions.is_empty() {
                report.warnings.push("Edge_Cuts.gbr sem contorno".into());
            }
        }
    }

    report.verdict = if !report.pads_missing.is_empty()
        || !report.opens.is_empty()
        || !report.shorts.is_empty()
        || report.drills_found != report.drills_expected
    {
        "problemas".into()
    } else if !report.warnings.is_empty() {
        "inconclusivo".into()
    } else {
        "ok".into()
    };
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eda::{fab, Footprint, Pad};

    fn demo_pcb() -> Pcb {
        let mut p = Pcb::new("conf", 40.0, 30.0);
        p.footprints.push(Footprint {
            reference: "R1".into(),
            value: "1k".into(),
            x: 10.0,
            y: 10.0,
            rotation: 0,
            pads: vec![
                Pad::smd("1", "A", -2.0, 0.0, 1.4, 1.2, false),
                Pad::smd("2", "B", 2.0, 0.0, 1.4, 1.2, false),
            ],
        });
        p.footprints.push(Footprint {
            reference: "R2".into(),
            value: "1k".into(),
            x: 30.0,
            y: 10.0,
            rotation: 0,
            pads: vec![
                Pad::smd("1", "A", -2.0, 0.0, 1.4, 1.2, false),
                Pad::smd("2", "B", 2.0, 0.0, 1.4, 1.2, false),
            ],
        });
        p.vias.push(Via {
            x: 20.0,
            y: 20.0,
            size: 0.8,
            drill: 0.4,
            net: "A".into(),
        });
        p
    }

    fn routed(p: &mut Pcb) {
        // A: R1.1 (8,10) -> (8,6) -> (28,6) -> R2.1 (28,10)
        for (a, b) in [
            ((8.0, 10.0), (8.0, 6.0)),
            ((8.0, 6.0), (28.0, 6.0)),
            ((28.0, 6.0), (28.0, 10.0)),
        ] {
            p.tracks.push(Track {
                a,
                b,
                width: 0.25,
                layer: Layer::Top,
                net: "A".into(),
            });
        }
        // B: R1.2 (12,10) -> (12,14) -> (32,14) -> R2.2 (32,10)
        for (a, b) in [
            ((12.0, 10.0), (12.0, 14.0)),
            ((12.0, 14.0), (32.0, 14.0)),
            ((32.0, 14.0), (32.0, 10.0)),
        ] {
            p.tracks.push(Track {
                a,
                b,
                width: 0.25,
                layer: Layer::Top,
                net: "B".into(),
            });
        }
    }

    #[test]
    fn parse_gerber_le_flashes_tracos_e_atributos() {
        let mut pcb = demo_pcb();
        routed(&mut pcb);
        let g = fab::gerber_layer(&pcb, Layer::Top);
        let l = parse_gerber(&g, "F.Cu").unwrap();
        assert!(l.file_function.starts_with("Copper"));
        assert_eq!(l.kind(), "copper_top");
        assert!(
            l.flashes.len() >= 3,
            "pads do topo + via: {}",
            l.flashes.len()
        );
        assert!(!l.strokes.is_empty());
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    }

    #[test]
    fn confere_pacote_bom_e_acha_abertura_e_curto() {
        let d = tempfile::tempdir().unwrap();
        let mut ok = demo_pcb();
        routed(&mut ok);
        // keep the via flashes on both layers; the package for "ok" is clean
        let rep = fab::write_fab_package(d.path(), &ok, "conf", 0, 0).unwrap();
        let dir = d.path().join(&rep.dir);
        let v = verify_dir(&dir, &ok).expect("confere");
        assert_eq!(
            v.verdict,
            "ok",
            "{}\n{:?}\n{:?}",
            v.summary(),
            v.opens,
            v.warnings
        );
        assert_eq!(v.pads_missing.len(), 0);
        assert_eq!(v.shorts.len(), 0);
        assert_eq!(v.drills_found, 1);

        // a package without the B track but the same board: B is open
        let mut open_pkg = demo_pcb();
        for (a, b) in [
            ((8.0, 10.0), (8.0, 6.0)),
            ((8.0, 6.0), (28.0, 6.0)),
            ((28.0, 6.0), (28.0, 10.0)),
        ] {
            open_pkg.tracks.push(Track {
                a,
                b,
                width: 0.25,
                layer: Layer::Top,
                net: "A".into(),
            });
        }
        let d2 = tempfile::tempdir().unwrap();
        let rep2 = fab::write_fab_package(d2.path(), &open_pkg, "open", 0, 0).unwrap();
        let v2 = verify_dir(&d2.path().join(&rep2.dir), &ok).unwrap();
        assert_eq!(v2.verdict, "problemas", "{}", v2.summary());
        assert!(
            v2.opens.iter().any(|o| o.starts_with("B")),
            "{:?}",
            v2.opens
        );

        // a copper bridge between A and B flashes is a short
        let mut short_pkg = demo_pcb();
        routed(&mut short_pkg);
        short_pkg.tracks.push(Track {
            a: (20.0, 6.0),
            b: (20.0, 14.0),
            width: 0.25,
            layer: Layer::Top,
            net: "A".into(),
        });
        let d3 = tempfile::tempdir().unwrap();
        let rep3 = fab::write_fab_package(d3.path(), &short_pkg, "short", 0, 0).unwrap();
        let v3 = verify_dir(&d3.path().join(&rep3.dir), &ok).unwrap();
        assert_eq!(v3.verdict, "problemas", "{}", v3.summary());
        assert!(!v3.shorts.is_empty(), "{:?}", v3.summary());
    }

    #[test]
    fn excellon_conta_furos_e_ferramentas() {
        let mut p = demo_pcb();
        p.footprints[0].pads[0].kind = PadKind::ThruHole;
        p.footprints[0].pads[0].drill = 0.8;
        let txt = fab::excellon_drill(&p);
        let drills = parse_excellon(&txt);
        assert_eq!(drills.len(), 2, "{txt}");
        assert!(drills.iter().any(|d| (d.diameter - 0.8).abs() < 1e-4));
    }

    #[test]
    fn load_fab_dir_carrega_camadas_e_furos() {
        let d = tempfile::tempdir().unwrap();
        let mut p = demo_pcb();
        routed(&mut p);
        let rep = fab::write_fab_package(d.path(), &p, "view", 0, 0).unwrap();
        let (layers, drills) = load_fab_dir(&d.path().join(&rep.dir)).unwrap();
        assert_eq!(layers.len(), 7);
        assert_eq!(drills.len(), 1);
    }

    #[test]
    fn polaridade_clear_gera_aviso_e_inconclusivo() {
        let g = "%FSLAX46Y46*%\n%MOMM*%\n%LPD*%\n%LPC*%\n%ADD10C,0.5*%\nD10*\nX1000000Y1000000D03*\nM02*\n";
        let l = parse_gerber(g, "t.gbr").unwrap();
        assert_eq!(l.flashes.len(), 1);
        assert!(l.warnings.iter().any(|w| w.contains("LPC")));
    }
}
