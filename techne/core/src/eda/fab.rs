//! Manufacturing outputs: Gerber X2 (copper, mask, profile), Excellon drill,
//! SVG preview, BOM/position CSV, fab package with manifest and preflight.
//! Pure functions over the `Pcb` model in millimetres.

use super::*;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

// ── helpers ─────────────────────────────────────────────────────────────────

/// Gerber coordinate: millimetres scaled to 1e6 with FSLAX46Y46.
fn gcoord(v: f32) -> i64 {
    (v as f64 * 1_000_000.0).round() as i64
}

fn gxy(x: f32, y: f32) -> String {
    format!("X{}Y{}", gcoord(x), gcoord(y))
}

fn norm_deg(d: f32) -> f32 {
    let mut r = d % 360.0;
    if r < 0.0 {
        r += 360.0;
    }
    r
}

/// True when the angle is a multiple of 90 degrees (within tolerance).
fn is_orthogonal(deg: f32) -> bool {
    let q = (deg / 90.0).round();
    (deg - q * 90.0).abs() < 0.01
}

/// Aperture key for a pad, accounting for footprint + pad rotation and an
/// optional growth (solder mask expansion). Returns (key, is_rotated_pad).
fn pad_aperture(pad: &Pad, total_deg: f32, grow: f32) -> String {
    let w = pad.w + grow;
    let h = pad.h + grow;
    let deg = norm_deg(total_deg);
    if pad.round {
        return format!("C,{:.4}", w.max(h));
    }
    if is_orthogonal(deg) {
        let quarters = (deg / 90.0).round() as i32;
        let swap = quarters.rem_euclid(2) == 1;
        let (aw, ah) = if swap { (h, w) } else { (w, h) };
        format!("R,{:.4}X{:.4}", aw, ah)
    } else {
        // Non-orthogonal rotation: approximate with a circle of the larger side.
        format!("C,{:.4}", w.max(h))
    }
}

struct Apertures {
    map: HashMap<String, usize>,
    list: Vec<String>,
}

impl Apertures {
    fn new() -> Self {
        Apertures {
            map: HashMap::new(),
            list: Vec::new(),
        }
    }

    fn add(&mut self, key: String) -> usize {
        if let Some(&code) = self.map.get(&key) {
            return code;
        }
        let code = 10 + self.list.len();
        self.map.insert(key.clone(), code);
        self.list.push(key);
        code
    }

    fn code(&self, key: &str) -> usize {
        self.map.get(key).copied().unwrap_or(10)
    }
}

/// Sanitizes a string for use inside a Gerber X2 attribute.
fn x2_attr(s: &str) -> String {
    s.chars()
        .filter(|c| *c != '*' && *c != '%' && *c != '\n' && *c != '\r')
        .collect()
}

fn pads_on_copper(layer: Layer, pad: &Pad, side: Layer) -> bool {
    match pad.kind {
        PadKind::Smd => side == layer,
        PadKind::ThruHole => true,
        PadKind::NpThruHole => false,
    }
}

fn pads_on_mask(pad: &Pad, layer: Layer, side: Layer) -> bool {
    match pad.kind {
        PadKind::Smd => side == layer,
        PadKind::ThruHole | PadKind::NpThruHole => true,
    }
}

// ── Gerber X2 ───────────────────────────────────────────────────────────────

/// Gerber X2 for one copper layer (F.Cu / B.Cu).
pub fn gerber_layer(pcb: &Pcb, layer: Layer) -> String {
    let (ox, oy) = pcb.origin;
    let file_function = match layer {
        Layer::Top => "Copper,L1,Top",
        Layer::Bottom => "Copper,L2,Bot",
    };

    // Pass 1: collect apertures in a deterministic order.
    let mut aps = Apertures::new();
    for t in &pcb.tracks {
        if t.layer == layer {
            aps.add(format!("C,{:.4}", t.width.max(0.01)));
        }
    }
    let mut pad_draws: Vec<(String, String, String, f32, f32, String)> = Vec::new();
    for f in &pcb.footprints {
        let side = pcb.footprint_side(&f.reference);
        for p in &f.pads {
            if !pads_on_copper(layer, p, side) {
                continue;
            }
            let (px, py) = f.pad_world(p);
            let total_deg = f.rotation as f32 + p.rotation;
            let key = pad_aperture(p, total_deg, 0.0);
            aps.add(key.clone());
            pad_draws.push((
                f.reference.clone(),
                p.number.clone(),
                p.net.clone(),
                px,
                py,
                key,
            ));
        }
    }
    for v in &pcb.vias {
        aps.add(format!("C,{:.4}", v.size.max(0.01)));
    }

    let mut out = String::new();
    let _ = writeln!(out, "G04 techne PCB Gerber X2*");
    let _ = writeln!(out, "%FSLAX46Y46*%");
    let _ = writeln!(out, "%MOMM*%");
    let _ = writeln!(out, "%TF.GenerationSoftware,techne,PCB,1.0*%");
    let _ = writeln!(out, "%TF.FilePolarity,Positive*%");
    let _ = writeln!(out, "%TF.FileFunction,{}*%", file_function);
    let _ = writeln!(out, "%LPD*%");
    for (i, key) in aps.list.iter().enumerate() {
        let _ = writeln!(out, "%ADD{}{}*%", 10 + i, key);
    }
    let _ = writeln!(out, "G01*");

    // Tracks.
    for t in &pcb.tracks {
        if t.layer != layer {
            continue;
        }
        let code = aps.code(&format!("C,{:.4}", t.width.max(0.01)));
        let _ = writeln!(out, "D{}*", code);
        let _ = writeln!(out, "{}D02*", gxy(t.a.0 + ox, t.a.1 + oy));
        let _ = writeln!(out, "{}D01*", gxy(t.b.0 + ox, t.b.1 + oy));
    }

    // Pads with X2 object attributes.
    for (reference, number, net, px, py, key) in &pad_draws {
        let apcode = aps.code(key);
        let _ = writeln!(out, "%TO.P,{},{}*%", x2_attr(reference), x2_attr(number));
        if !net.is_empty() {
            let _ = writeln!(out, "%TO.N,{}*%", x2_attr(net));
        }
        let _ = writeln!(out, "D{}*", apcode);
        let _ = writeln!(out, "{}D03*", gxy(*px + ox, *py + oy));
        let _ = writeln!(out, "%TD*%");
    }

    // Vias on both copper layers.
    for v in &pcb.vias {
        let code = aps.code(&format!("C,{:.4}", v.size.max(0.01)));
        if !v.net.is_empty() {
            let _ = writeln!(out, "%TO.N,{}*%", x2_attr(&v.net));
        }
        let _ = writeln!(out, "D{}*", code);
        let _ = writeln!(out, "{}D03*", gxy(v.x + ox, v.y + oy));
        if !v.net.is_empty() {
            let _ = writeln!(out, "%TD*%");
        }
    }

    let _ = writeln!(out, "M02*");
    out
}

/// Solder mask openings for one side (SMD pads of that side + through-hole).
pub fn gerber_mask(pcb: &Pcb, side: Layer) -> String {
    let (ox, oy) = pcb.origin;
    let file_function = match side {
        Layer::Top => "Soldermask,Top",
        Layer::Bottom => "Soldermask,Bot",
    };

    let mut aps = Apertures::new();
    let mut draws: Vec<(String, String, String, f32, f32, String)> = Vec::new();
    for f in &pcb.footprints {
        let fp_side = pcb.footprint_side(&f.reference);
        for p in &f.pads {
            if !pads_on_mask(p, side, fp_side) {
                continue;
            }
            let (px, py) = f.pad_world(p);
            let total_deg = f.rotation as f32 + p.rotation;
            let key = pad_aperture(p, total_deg, 0.1);
            aps.add(key.clone());
            draws.push((
                f.reference.clone(),
                p.number.clone(),
                p.net.clone(),
                px,
                py,
                key,
            ));
        }
    }

    let mut out = String::new();
    let _ = writeln!(out, "G04 techne PCB solder mask*");
    let _ = writeln!(out, "%FSLAX46Y46*%");
    let _ = writeln!(out, "%MOMM*%");
    let _ = writeln!(out, "%TF.GenerationSoftware,techne,PCB,1.0*%");
    let _ = writeln!(out, "%TF.FilePolarity,Positive*%");
    let _ = writeln!(out, "%TF.FileFunction,{}*%", file_function);
    let _ = writeln!(out, "%LPD*%");
    for (i, key) in aps.list.iter().enumerate() {
        let _ = writeln!(out, "%ADD{}{}*%", 10 + i, key);
    }
    let _ = writeln!(out, "G01*");
    for (reference, number, net, px, py, key) in &draws {
        let _ = writeln!(out, "%TO.P,{},{}*%", x2_attr(reference), x2_attr(number));
        if !net.is_empty() {
            let _ = writeln!(out, "%TO.N,{}*%", x2_attr(net));
        }
        let _ = writeln!(out, "D{}*", aps.code(key));
        let _ = writeln!(out, "{}D03*", gxy(*px + ox, *py + oy));
        let _ = writeln!(out, "%TD*%");
    }
    let _ = writeln!(out, "M02*");
    out
}

/// Board profile Gerber X2 (Edge.Cuts equivalent), closed outline, 0.1 mm pen.
pub fn gerber_edge(pcb: &Pcb) -> String {
    let (ox, oy) = pcb.origin;
    let pts = pcb.outline_points();
    let mut out = String::new();
    let _ = writeln!(out, "G04 techne PCB profile*");
    let _ = writeln!(out, "%FSLAX46Y46*%");
    let _ = writeln!(out, "%MOMM*%");
    let _ = writeln!(out, "%TF.GenerationSoftware,techne,PCB,1.0*%");
    let _ = writeln!(out, "%TF.FilePolarity,Positive*%");
    let _ = writeln!(out, "%TF.FileFunction,Profile,NP*%");
    let _ = writeln!(out, "%LPD*%");
    let _ = writeln!(out, "%ADD10C,0.1000*%");
    let _ = writeln!(out, "G01*");
    let _ = writeln!(out, "D10*");
    if let Some(first) = pts.first() {
        let _ = writeln!(out, "{}D02*", gxy(first.0 + ox, first.1 + oy));
        for p in pts.iter().skip(1) {
            let _ = writeln!(out, "{}D01*", gxy(p.0 + ox, p.1 + oy));
        }
        let _ = writeln!(out, "{}D01*", gxy(first.0 + ox, first.1 + oy));
    }
    let _ = writeln!(out, "M02*");
    out
}

// ── Excellon drill ──────────────────────────────────────────────────────────

/// Excellon drill file with via and through-hole pad holes, grouped by
/// diameter (tools ordered ascending).
pub fn excellon_drill(pcb: &Pcb) -> String {
    let (ox, oy) = pcb.origin;
    // Map: drill diameter in micrometres -> hole positions.
    let mut holes: BTreeMap<i64, Vec<(f32, f32)>> = BTreeMap::new();
    for v in &pcb.vias {
        if v.drill > 0.0 {
            let key = (v.drill as f64 * 1000.0).round() as i64;
            holes.entry(key).or_default().push((v.x, v.y));
        }
    }
    for f in &pcb.footprints {
        for p in &f.pads {
            if matches!(p.kind, PadKind::ThruHole | PadKind::NpThruHole) && p.drill > 0.0 {
                let key = (p.drill as f64 * 1000.0).round() as i64;
                let (x, y) = f.pad_world(p);
                holes.entry(key).or_default().push((x, y));
            }
        }
    }

    let mut out = String::new();
    out.push_str("M48\n");
    out.push_str("METRIC,TZ\n");
    for (i, (&dia, _)) in holes.iter().enumerate() {
        let _ = writeln!(out, "T{}C{:.3}", i + 1, dia as f64 / 1000.0);
    }
    out.push_str("%\n");
    out.push_str("G90\n");
    out.push_str("G05\n");
    for (i, (_, pts)) in holes.iter().enumerate() {
        let _ = writeln!(out, "T{}", i + 1);
        for (x, y) in pts {
            let _ = writeln!(out, "X{:.3}Y{:.3}", x + ox, y + oy);
        }
    }
    out.push_str("T0\n");
    out.push_str("M30\n");
    out
}

// ── SVG preview ─────────────────────────────────────────────────────────────

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// A simple SVG preview: board outline, tracks on both copper layers, pads,
/// vias and reference texts.
pub fn svg(pcb: &Pcb) -> String {
    let w = pcb.width;
    let h = pcb.height;
    let pts = pcb.outline_points();
    let poly = pts
        .iter()
        .map(|(x, y)| format!("{:.3},{:.3}", x, y))
        .collect::<Vec<_>>()
        .join(" ");

    let mut out = String::new();
    let _ = writeln!(out, "<!-- techne pcb -->");
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}mm\" height=\"{}mm\" viewBox=\"0 0 {} {}\">",
        w, h, w, h
    );
    let _ = writeln!(out, "<title>{}</title>", xml_escape(&pcb.name));
    let _ = writeln!(
        out,
        "<rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"#0f3d2e\"/>",
        w, h
    );
    let _ = writeln!(
        out,
        "<polygon points=\"{}\" fill=\"#0f3d2e\" stroke=\"#8fbf6a\" stroke-width=\"0.2\"/>",
        poly
    );

    // Tracks: bottom first, then top.
    for (layer, color) in [(Layer::Bottom, "#6090d0"), (Layer::Top, "#c9a227")] {
        let _ = writeln!(
            out,
            "<g class=\"tracks {}\">",
            layer.kicad().replace('.', "-")
        );
        for t in &pcb.tracks {
            if t.layer != layer {
                continue;
            }
            let _ = writeln!(
                out,
                "<line x1=\"{:.3}\" y1=\"{:.3}\" x2=\"{:.3}\" y2=\"{:.3}\" stroke=\"{}\" stroke-width=\"{:.3}\" stroke-linecap=\"round\"/>",
                t.a.0, t.a.1, t.b.0, t.b.1, color, t.width
            );
        }
        let _ = writeln!(out, "</g>");
    }

    // Pads.
    let _ = writeln!(out, "<g class=\"pads\">");
    for f in &pcb.footprints {
        let side = pcb.footprint_side(&f.reference);
        for p in &f.pads {
            let (px, py) = f.pad_world(p);
            let total_deg = f.rotation as f32 + p.rotation;
            let fill = match p.kind {
                PadKind::ThruHole => "#c9a227",
                PadKind::NpThruHole => "#444444",
                PadKind::Smd => match side {
                    Layer::Top => "#c9a227",
                    Layer::Bottom => "#6090d0",
                },
            };
            let transform = format!("transform=\"rotate({} {:.3} {:.3})\"", total_deg, px, py);
            if p.round {
                let r = p.w.max(p.h) / 2.0;
                let _ = writeln!(
                    out,
                    "<circle cx=\"{:.3}\" cy=\"{:.3}\" r=\"{:.3}\" fill=\"{}\"/>",
                    px, py, r, fill
                );
            } else {
                let _ = writeln!(
                    out,
                    "<rect x=\"{:.3}\" y=\"{:.3}\" width=\"{:.3}\" height=\"{:.3}\" fill=\"{}\" {} />",
                    px - p.w / 2.0,
                    py - p.h / 2.0,
                    p.w,
                    p.h,
                    fill,
                    transform
                );
            }
        }
    }
    let _ = writeln!(out, "</g>");

    // Vias.
    let _ = writeln!(out, "<g class=\"vias\">");
    for v in &pcb.vias {
        let _ = writeln!(
            out,
            "<circle cx=\"{:.3}\" cy=\"{:.3}\" r=\"{:.3}\" fill=\"#d8d8d8\" stroke=\"#333333\" stroke-width=\"0.1\"/>",
            v.x,
            v.y,
            v.size / 2.0
        );
        let _ = writeln!(
            out,
            "<circle cx=\"{:.3}\" cy=\"{:.3}\" r=\"{:.3}\" fill=\"#1a1a1a\"/>",
            v.x,
            v.y,
            (v.drill / 2.0).max(0.05)
        );
    }
    let _ = writeln!(out, "</g>");

    // References.
    let _ = writeln!(
        out,
        "<g class=\"refs\" fill=\"#ffffff\" font-family=\"monospace\" font-size=\"1.6\">"
    );
    for f in &pcb.footprints {
        let _ = writeln!(
            out,
            "<text x=\"{:.3}\" y=\"{:.3}\">{}</text>",
            f.x,
            f.y,
            xml_escape(&f.reference)
        );
    }
    let _ = writeln!(out, "</g>");
    let _ = writeln!(out, "</svg>");
    out
}

// ── BOM / position CSV ──────────────────────────────────────────────────────

fn csv_field(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn package_of(pcb: &Pcb, f: &Footprint) -> String {
    if let Some(m) = pcb.meta.get(&f.reference) {
        if !m.library_id.is_empty() {
            return m.library_id.clone();
        }
    }
    f.value.clone()
}

fn cmp_ref(a: &str, b: &str) -> std::cmp::Ordering {
    // Natural-ish compare: split into alternating non-digit / digit chunks.
    fn chunks(s: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for c in s.chars() {
            let is_digit = c.is_ascii_digit();
            if let Some((last_digit, text)) = out.last_mut() {
                if *last_digit == is_digit {
                    text.push(c);
                    continue;
                }
            }
            out.push((is_digit, c.to_string()));
        }
        out
    }
    let ca = chunks(a);
    let cb = chunks(b);
    for (x, y) in ca.iter().zip(cb.iter()) {
        if x.0 && y.0 {
            let nx: u64 = x.1.parse().unwrap_or(0);
            let ny: u64 = y.1.parse().unwrap_or(0);
            match nx.cmp(&ny) {
                std::cmp::Ordering::Equal => {}
                o => return o,
            }
        } else {
            match x.1.cmp(&y.1) {
                std::cmp::Ordering::Equal => {}
                o => return o,
            }
        }
    }
    ca.len().cmp(&cb.len())
}

/// Bill of materials CSV, one line per footprint.
pub fn bom_csv(pcb: &Pcb) -> String {
    let mut out = String::from("referencia,valor,pegada,lado,quantidade\n");
    let mut fps: Vec<&Footprint> = pcb.footprints.iter().collect();
    fps.sort_by(|a, b| cmp_ref(&a.reference, &b.reference));
    for f in fps {
        let side = match pcb.footprint_side(&f.reference) {
            Layer::Top => "top",
            Layer::Bottom => "bottom",
        };
        let _ = writeln!(
            out,
            "{},{},{},{},{}",
            csv_field(&f.reference),
            csv_field(&f.value),
            csv_field(&package_of(pcb, f)),
            side,
            1
        );
    }
    out
}

/// Pick and place CSV (mm, model coordinates).
pub fn pos_csv(pcb: &Pcb) -> String {
    let mut out = String::from("Ref,Val,Package,PosX,PosY,Rot,Side\n");
    let mut fps: Vec<&Footprint> = pcb.footprints.iter().collect();
    fps.sort_by(|a, b| cmp_ref(&a.reference, &b.reference));
    for f in fps {
        let side = match pcb.footprint_side(&f.reference) {
            Layer::Top => "top",
            Layer::Bottom => "bottom",
        };
        let _ = writeln!(
            out,
            "{},{},{},{:.3},{:.3},{},{}",
            csv_field(&f.reference),
            csv_field(&f.value),
            csv_field(&package_of(pcb, f)),
            f.x,
            f.y,
            f.rotation,
            side
        );
    }
    out
}

// ── Fab package ─────────────────────────────────────────────────────────────

pub fn fab_files(pcb: &Pcb, slug: &str) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut push = |name: String, text: String| {
        files.push((name, text.into_bytes()));
    };
    push("F_Cu.gbr".into(), gerber_layer(pcb, Layer::Top));
    push("B_Cu.gbr".into(), gerber_layer(pcb, Layer::Bottom));
    push("F_Mask.gbr".into(), gerber_mask(pcb, Layer::Top));
    push("B_Mask.gbr".into(), gerber_mask(pcb, Layer::Bottom));
    push("Edge_Cuts.gbr".into(), gerber_edge(pcb));
    push("furos.drl".into(), excellon_drill(pcb));
    push(format!("{slug}.kicad_pcb"), super::kicad::export_pcb(pcb));
    push(format!("{slug}.svg"), svg(pcb));
    push("bom.csv".into(), bom_csv(pcb));
    push("posicao.csv".into(), pos_csv(pcb));
    files
}

fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    let mut s = String::with_capacity(64);
    for b in digest {
        let _ = write!(s, "{:02x}", b);
    }
    s
}

fn file_info(name: &str, data: &[u8]) -> FabFileInfo {
    FabFileInfo {
        name: name.to_string(),
        bytes: data.len(),
        sha256: sha256_hex(data),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FabFileInfo {
    pub name: String,
    pub bytes: usize,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FabReport {
    pub dir: String,
    pub files: Vec<FabFileInfo>,
    pub warnings: Vec<String>,
}

pub fn manifest_json(
    files: &[(String, Vec<u8>)],
    pcb: &Pcb,
    drc_errors: usize,
    unrouted: usize,
) -> String {
    let generated = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let file_entries: Vec<serde_json::Value> = files
        .iter()
        .map(|(name, data)| {
            serde_json::json!({
                "name": name,
                "bytes": data.len(),
                "sha256": sha256_hex(data),
            })
        })
        .collect();
    let pads: usize = pcb.footprints.iter().map(|f| f.pads.len()).sum();
    let doc = serde_json::json!({
        "software": "techne",
        "version": "1.0",
        "board": pcb.name,
        "generated_at": generated,
        "width_mm": pcb.width,
        "height_mm": pcb.height,
        "origin": [pcb.origin.0, pcb.origin.1],
        "footprints": pcb.footprints.len(),
        "pads": pads,
        "tracks": pcb.tracks.len(),
        "vias": pcb.vias.len(),
        "drc_errors": drc_errors,
        "unrouted": unrouted,
        "files": file_entries,
    });
    serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".into())
}

pub fn fabricacao_md(
    files: &[(String, Vec<u8>)],
    pcb: &Pcb,
    drc_errors: usize,
    unrouted: usize,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Fabricação — {}", pcb.name);
    let _ = writeln!(out);
    let _ = writeln!(out, "Pacote de fabricação gerado pelo techne.");
    let _ = writeln!(out);
    let _ = writeln!(out, "- Placa: {} × {} mm", pcb.width, pcb.height);
    let _ = writeln!(out, "- Pegadas: {}", pcb.footprints.len());
    let _ = writeln!(out, "- Trilhas: {}", pcb.tracks.len());
    let _ = writeln!(out, "- Vias: {}", pcb.vias.len());
    let _ = writeln!(out, "- Erros de DRC: {}", drc_errors);
    let _ = writeln!(out, "- Conexões abertas: {}", unrouted);
    let _ = writeln!(out);
    let _ = writeln!(out, "## Arquivos");
    let _ = writeln!(out);
    let _ = writeln!(out, "| Arquivo | Bytes | SHA-256 |");
    let _ = writeln!(out, "| --- | ---: | --- |");
    for (name, data) in files {
        let _ = writeln!(
            out,
            "| `{}` | {} | `{}` |",
            name,
            data.len(),
            sha256_hex(data)
        );
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "## Notas de fabricação");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "- Cobre: `F_Cu.gbr` (topo), `B_Cu.gbr` (fundo), Gerber X2 RS-274X, mm."
    );
    let _ = writeln!(
        out,
        "- Máscara: `F_Mask.gbr`, `B_Mask.gbr` (aberturas +0,1 mm)."
    );
    let _ = writeln!(out, "- Contorno: `Edge_Cuts.gbr` (Profile, NP).");
    let _ = writeln!(out, "- Furação: `furos.drl` (Excellon, METRIC, TZ).");
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreflightItem {
    pub ok: bool,
    pub label: String,
    pub detail: String,
}

/// Pre-manufacturing checks shown before writing the fab package.
pub fn preflight(pcb: &Pcb, drc_errors: usize) -> Vec<PreflightItem> {
    let mut items = Vec::new();

    // 1. DRC (always first; its ok reflects drc_errors == 0).
    items.push(PreflightItem {
        ok: drc_errors == 0,
        label: "DRC".into(),
        detail: if drc_errors == 0 {
            "sem erros de DRC".into()
        } else {
            format!("{} erro(s) de DRC", drc_errors)
        },
    });

    // 2. Open connections (ratsnest).
    let open = connect::ratsnest(pcb).len();
    items.push(PreflightItem {
        ok: open == 0,
        label: "Conexões abertas".into(),
        detail: if open == 0 {
            "todas as conexões roteadas".into()
        } else {
            format!("{} conexão(ões) aberta(s)", open)
        },
    });

    // 3. Board outline closed with positive area.
    let pts = pcb.outline_points();
    let mut area2 = 0.0f64;
    if pts.len() >= 3 {
        for i in 0..pts.len() {
            let (x1, y1) = pts[i];
            let (x2, y2) = pts[(i + 1) % pts.len()];
            area2 += x1 as f64 * y2 as f64 - x2 as f64 * y1 as f64;
        }
    }
    let area = (area2 / 2.0).abs();
    items.push(PreflightItem {
        ok: pts.len() >= 3 && area > 0.0,
        label: "Contorno".into(),
        detail: if pts.len() >= 3 && area > 0.0 {
            format!("contorno fechado, área {:.1} mm²", area)
        } else {
            "contorno inválido ou sem área".into()
        },
    });

    // 4. All pads inside [0,width] x [0,height].
    let pads = pcb.pad_worlds();
    let mut outside: Vec<String> = Vec::new();
    for (x, y, p, f) in &pads {
        if *x < 0.0 || *y < 0.0 || *x > pcb.width || *y > pcb.height {
            outside.push(format!("{}.{}", f.reference, p.number));
        }
    }
    items.push(PreflightItem {
        ok: outside.is_empty(),
        label: "Pads dentro da placa".into(),
        detail: if outside.is_empty() {
            format!("{} pad(s) dentro da placa", pads.len())
        } else {
            format!(
                "{} pad(s) fora da placa: {}",
                outside.len(),
                outside.join(", ")
            )
        },
    });

    // 5. At least one footprint.
    items.push(PreflightItem {
        ok: !pcb.footprints.is_empty(),
        label: "Pegadas".into(),
        detail: if pcb.footprints.is_empty() {
            "nenhuma pegada na placa".into()
        } else {
            format!("{} pegada(s)", pcb.footprints.len())
        },
    });

    items
}

/// Writes the complete manufacturing package under
/// `root/Dev/fabricacao/<slug>/` without deleting unrelated files.
pub fn write_fab_package(
    root: &Path,
    pcb: &Pcb,
    name: &str,
    drc_errors: usize,
    unrouted: usize,
) -> Result<FabReport, String> {
    let slug_raw = crate::techne::slug(name);
    let slug = if slug_raw.is_empty() {
        "placa".to_string()
    } else {
        slug_raw
    };
    let rel = format!("Dev/fabricacao/{slug}");
    let dir = root.join("Dev").join("fabricacao").join(&slug);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{rel}: {e}"))?;

    let mut files = fab_files(pcb, &slug);
    let manifest = manifest_json(&files, pcb, drc_errors, unrouted);
    let md = fabricacao_md(&files, pcb, drc_errors, unrouted);
    files.push(("manifest.json".into(), manifest.into_bytes()));
    files.push(("FABRICACAO.md".into(), md.into_bytes()));

    let mut infos = Vec::new();
    for (file_name, data) in &files {
        let path = dir.join(file_name);
        let text = String::from_utf8_lossy(data);
        crate::vault::write_atomic(&path, &text).map_err(|e| format!("{rel}/{file_name}: {e}"))?;
        infos.push(file_info(file_name, data));
    }

    let warnings: Vec<String> = preflight(pcb, drc_errors)
        .into_iter()
        .filter(|it| !it.ok)
        .map(|it| format!("{}: {}", it.label, it.detail))
        .collect();

    Ok(FabReport {
        dir: rel,
        files: infos,
        warnings,
    })
}

// ── tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn test_pcb() -> Pcb {
        let mut p = Pcb::new("Teste & <PCB>", 60.0, 40.0);
        p.footprints.push(Footprint {
            reference: "R1".into(),
            value: "1k".into(),
            x: 15.0,
            y: 20.0,
            rotation: 0,
            pads: vec![
                Pad::smd("1", "NET_A", -2.0, 0.0, 1.2, 1.0, false),
                Pad::smd("2", "NET_B", 2.0, 0.0, 1.2, 1.0, false),
            ],
        });
        p.footprints.push(Footprint {
            reference: "R2".into(),
            value: "2k".into(),
            x: 40.0,
            y: 20.0,
            rotation: 0,
            pads: vec![
                Pad {
                    number: "1".into(),
                    net: "NET_A".into(),
                    x: -2.0,
                    y: 0.0,
                    w: 1.2,
                    h: 1.2,
                    kind: PadKind::ThruHole,
                    drill: 0.8,
                    ..Pad::default()
                },
                Pad::smd("2", "NET_B", 2.0, 0.0, 1.2, 1.0, false),
            ],
        });
        p.set_footprint_side("R2", Layer::Bottom);
        p.tracks.push(Track {
            a: (10.0, 10.0),
            b: (30.0, 10.0),
            width: 0.3,
            layer: Layer::Top,
            net: "NET_A".into(),
        });
        p.tracks.push(Track {
            a: (10.0, 30.0),
            b: (30.0, 30.0),
            width: 0.3,
            layer: Layer::Bottom,
            net: "NET_B".into(),
        });
        p.vias.push(Via {
            x: 30.0,
            y: 10.0,
            size: 0.8,
            drill: 0.4,
            net: "NET_A".into(),
        });
        p
    }

    #[test]
    fn gerber_cu_tem_cabecalho_aperturas_e_pads_do_lado_certo() {
        let p = test_pcb();
        let top = gerber_layer(&p, Layer::Top);
        let bot = gerber_layer(&p, Layer::Bottom);
        assert!(top.contains("%TF.FileFunction,Copper,L1,Top*%"), "{top}");
        assert!(bot.contains("%TF.FileFunction,Copper,L2,Bot*%"), "{bot}");
        assert!(top.contains("%ADD"), "{top}");
        assert!(top.contains("M02*"), "{top}");
        assert!(top.contains("%TO.P,R1,1*%"), "{top}");
        assert!(top.contains("%TO.P,R1,2*%"), "{top}");
        // R2 is on the bottom, but its THT pad 1 appears on both copper layers.
        assert!(top.contains("%TO.P,R2,1*%"), "{top}");
        assert!(!top.contains("%TO.P,R2,2*%"), "{top}");
        assert!(bot.contains("%TO.P,R2,2*%"), "{bot}");
        assert!(bot.contains("%TO.P,R2,1*%"), "{bot}");
        assert!(!bot.contains("%TO.P,R1,1*%"), "{bot}");
        // Via appears on both copper layers.
        assert!(top.contains("X30000000Y10000000D03*"), "{top}");
        assert!(bot.contains("X30000000Y10000000D03*"), "{bot}");
        // TOP track only on top, bottom track only on bottom.
        assert!(top.contains("X30000000Y10000000D01*"), "{top}");
        assert!(!bot.contains("X30000000Y10000000D01*"), "{bot}");
        assert!(bot.contains("X30000000Y30000000D01*"), "{bot}");
        assert!(!top.contains("X30000000Y30000000D01*"), "{top}");
    }

    #[test]
    fn gerber_mask_tem_aberturas_por_lado() {
        let p = test_pcb();
        let top = gerber_mask(&p, Layer::Top);
        let bot = gerber_mask(&p, Layer::Bottom);
        assert!(top.contains("%TF.FileFunction,Soldermask,Top*%"), "{top}");
        assert!(bot.contains("%TF.FileFunction,Soldermask,Bot*%"), "{bot}");
        assert!(top.contains("%ADD10"), "{top}");
        // Pad 1.2 x 1.0 grows to 1.3 x 1.1.
        assert!(top.contains("R,1.3000X1.1000"), "{top}");
        assert!(top.contains("%TO.P,R1,1*%"), "{top}");
        assert!(top.contains("%TO.P,R2,1*%"), "{top}");
        assert!(!top.contains("%TO.P,R2,2*%"), "{top}");
        assert!(bot.contains("%TO.P,R2,2*%"), "{bot}");
        assert!(!bot.contains("%TO.P,R1,1*%"), "{bot}");
        assert!(top.contains("M02*"), "{top}");
    }

    #[test]
    fn excellon_tem_um_furo_por_via_e_tht() {
        let p = test_pcb();
        let d = excellon_drill(&p);
        assert!(d.starts_with("M48\n"), "{d}");
        assert!(d.contains("METRIC,TZ"), "{d}");
        assert!(d.contains("T1C0.400"), "{d}");
        assert!(d.contains("T2C0.800"), "{d}");
        let holes: Vec<&str> = d.lines().filter(|l| l.starts_with('X')).collect();
        assert_eq!(holes.len(), 2, "{d}");
        assert!(holes.contains(&"X30.000Y10.000"), "{d}");
        assert!(holes.contains(&"X38.000Y20.000"), "{d}");
        assert!(d.contains("M30"), "{d}");
    }

    #[test]
    fn edge_cuts_emite_profile_fechado() {
        let p = test_pcb();
        let e = gerber_edge(&p);
        assert!(e.contains("%TF.FileFunction,Profile,NP*%"), "{e}");
        assert!(e.contains("%ADD10C,0.1000*%"), "{e}");
        assert!(e.contains("M02*"), "{e}");
        // Closed contour: back to (0,0) on the default rectangle.
        assert_eq!(e.matches("X0Y0D01*").count(), 1, "{e}");
        assert!(e.contains("X60000000Y40000000D01*"), "{e}");
    }

    #[test]
    fn svg_escapa_xml_e_contem_vias() {
        let p = test_pcb();
        let s = svg(&p);
        assert!(s.contains("<!-- techne pcb -->"), "{s}");
        assert!(s.contains("Teste &amp; &lt;PCB&gt;"), "{s}");
        assert!(s.contains("viewBox=\"0 0 60 40\""), "{s}");
        assert!(s.contains("#c9a227"), "{s}");
        assert!(s.contains("#6090d0"), "{s}");
        assert!(s.contains("<circle cx=\"30.000\" cy=\"10.000\""), "{s}");
        assert!(s.contains("rotate("), "{s}");
        // Escape a reference with special chars too.
        let mut q = test_pcb();
        q.footprints[0].reference = "R&<'1'>".into();
        let s2 = svg(&q);
        assert!(s2.contains("R&amp;&lt;&apos;1&apos;&gt;"), "{s2}");
    }

    #[test]
    fn bom_e_posicao_contam_certo() {
        let p = test_pcb();
        let bom = bom_csv(&p);
        assert!(
            bom.starts_with("referencia,valor,pegada,lado,quantidade\n"),
            "{bom}"
        );
        let lines: Vec<&str> = bom.lines().collect();
        assert_eq!(lines.len(), 3, "{bom}");
        assert!(lines[1].starts_with("R1,1k,"), "{bom}");
        assert!(lines[1].ends_with(",top,1"), "{bom}");
        assert!(lines[2].starts_with("R2,2k,"), "{bom}");
        assert!(lines[2].ends_with(",bottom,1"), "{bom}");

        let pos = pos_csv(&p);
        assert!(
            pos.starts_with("Ref,Val,Package,PosX,PosY,Rot,Side\n"),
            "{pos}"
        );
        let plines: Vec<&str> = pos.lines().collect();
        assert_eq!(plines.len(), 3, "{pos}");
        assert!(plines[1].contains(",15.000,20.000,0,top"), "{pos}");
        assert!(plines[2].contains(",40.000,20.000,0,bottom"), "{pos}");

        // library_id, when present, is used as the package.
        let mut q = test_pcb();
        q.meta.entry("R1".into()).or_default().library_id = "Resistor_SMD:R_0805".into();
        let bom2 = bom_csv(&q);
        assert!(bom2.contains("Resistor_SMD:R_0805"), "{bom2}");
    }

    #[test]
    fn fab_files_inclui_kicad_e_svg() {
        let p = test_pcb();
        let files = fab_files(&p, "teste");
        let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        for expected in [
            "F_Cu.gbr",
            "B_Cu.gbr",
            "F_Mask.gbr",
            "B_Mask.gbr",
            "Edge_Cuts.gbr",
            "furos.drl",
            "teste.kicad_pcb",
            "teste.svg",
            "bom.csv",
            "posicao.csv",
        ] {
            assert!(names.contains(&expected), "faltou {expected}: {names:?}");
        }
        let kicad = files.iter().find(|(n, _)| n == "teste.kicad_pcb").unwrap();
        let text = String::from_utf8_lossy(&kicad.1);
        assert!(text.contains("(kicad_pcb"), "{text}");
    }

    #[test]
    fn write_fab_package_cria_tudo_com_manifest_sha256() {
        let dir = tempfile::tempdir().unwrap();
        let p = test_pcb();
        let report = write_fab_package(dir.path(), &p, "Minha Placa", 0, 1).unwrap();
        assert_eq!(report.dir, "Dev/fabricacao/minha-placa");
        let out = dir.path().join("Dev/fabricacao/minha-placa");
        for name in [
            "F_Cu.gbr",
            "B_Cu.gbr",
            "F_Mask.gbr",
            "B_Mask.gbr",
            "Edge_Cuts.gbr",
            "furos.drl",
            "minha-placa.kicad_pcb",
            "minha-placa.svg",
            "bom.csv",
            "posicao.csv",
            "manifest.json",
            "FABRICACAO.md",
        ] {
            assert!(out.join(name).is_file(), "faltou {name}");
        }
        assert_eq!(report.files.len(), 12);
        let manifest_text = std::fs::read_to_string(out.join("manifest.json")).unwrap();
        let manifest: serde_json::Value = serde_json::from_str(&manifest_text).unwrap();
        let arr = manifest["files"].as_array().unwrap();
        assert!(!arr.is_empty());
        for entry in arr {
            let sha = entry["sha256"].as_str().unwrap();
            assert_eq!(sha.len(), 64, "{sha}");
            assert!(sha.chars().all(|c| c.is_ascii_hexdigit()), "{sha}");
        }
        for info in &report.files {
            assert_eq!(info.sha256.len(), 64, "{}", info.name);
        }
        let md = std::fs::read_to_string(out.join("FABRICACAO.md")).unwrap();
        assert!(md.contains("Fabricação"), "{md}");
        assert!(md.contains("F_Cu.gbr"), "{md}");
    }

    #[test]
    fn preflight_acusa_drc_conexoes_e_pad_fora() {
        let p = test_pcb();
        // All good except DRC passed as 0 and one open connection? test_pcb has
        // NET_A connecting R1.1, R2.1 and a via/track; R1 and R2 pads are not
        // joined, so there is at least one open connection.
        let good = preflight(&p, 0);
        assert!(good[0].ok);
        assert_eq!(good[0].label, "DRC");

        let bad = preflight(&p, 2);
        assert!(!bad[0].ok);
        let conn = bad.iter().find(|i| i.label.contains("Conexões")).unwrap();
        assert!(!conn.ok, "{conn:?}");
        let outline = bad.iter().find(|i| i.label == "Contorno").unwrap();
        assert!(outline.ok, "{outline:?}");
        let fps = bad.iter().find(|i| i.label == "Pegadas").unwrap();
        assert!(fps.ok, "{fps:?}");

        let mut outside = test_pcb();
        outside.footprints[0].x = 200.0;
        let items = preflight(&outside, 0);
        let pads = items
            .iter()
            .find(|i| i.label.contains("Pads dentro"))
            .unwrap();
        assert!(!pads.ok, "{pads:?}");

        let empty = Pcb::new("vazia", 50.0, 50.0);
        let items = preflight(&empty, 0);
        let fps = items.iter().find(|i| i.label == "Pegadas").unwrap();
        assert!(!fps.ok);
    }
}
