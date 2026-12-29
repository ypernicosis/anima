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

/// Silkscreen Gerber X2 for one side. The current footprint model has no
/// imported silk primitives, so this draws a simplified body outline around
/// each footprint's pads plus a pin-1 cross; imported KiCad silk still lives
/// only in the preserved `.kicad_pcb` nodes.
pub fn gerber_silk(pcb: &Pcb, side: Layer) -> String {
    let (ox, oy) = pcb.origin;
    let file_function = match side {
        Layer::Top => "Other,Silkscreen,Top",
        Layer::Bottom => "Other,Silkscreen,Bot",
    };
    let mut out = String::new();
    let _ = writeln!(out, "G04 techne EDA silkscreen*");
    let _ = writeln!(out, "%FSLAX46Y46*%");
    let _ = writeln!(out, "%MOMM*%");
    let _ = writeln!(out, "%TF.GenerationSoftware,techne,EDA,1.0*%");
    let _ = writeln!(out, "%TF.FilePolarity,Positive*%");
    let _ = writeln!(out, "%TF.FileFunction,{}*%", file_function);
    let _ = writeln!(out, "%LPD*%");
    let _ = writeln!(out, "%ADD10C,0.1500*%");
    let _ = writeln!(out, "G01*");
    let _ = writeln!(out, "D10*");
    for f in &pcb.footprints {
        if pcb.footprint_side(&f.reference) != side || f.pads.is_empty() {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in &f.pads {
            let (px, py) = f.pad_world(p);
            let hw = p.w.max(p.h) / 2.0;
            x0 = x0.min(px - hw);
            y0 = y0.min(py - hw);
            x1 = x1.max(px + hw);
            y1 = y1.max(py + hw);
        }
        let m = 0.35;
        let gx0 = (x0 - m + ox).max(ox);
        let gy0 = (y0 - m + oy).max(oy);
        let gx1 = (x1 + m + ox).min(ox + pcb.width);
        let gy1 = (y1 + m + oy).min(oy + pcb.height);
        if gx1 <= gx0 || gy1 <= gy0 {
            continue;
        }
        let corners = [(gx0, gy0), (gx1, gy0), (gx1, gy1), (gx0, gy1)];
        let _ = writeln!(out, "{}D02*", gxy(corners[0].0, corners[0].1));
        for c in corners.iter().skip(1).chain(std::iter::once(&corners[0])) {
            let _ = writeln!(out, "{}D01*", gxy(c.0, c.1));
        }
        // pin-1 marker: small cross at the first pad
        let (p1x, p1y) = f.pad_world(&f.pads[0]);
        let (px, py) = (p1x + ox, p1y + oy);
        let _ = writeln!(out, "{}D02*", gxy(px - 0.3, py));
        let _ = writeln!(out, "{}D01*", gxy(px + 0.3, py));
        let _ = writeln!(out, "{}D02*", gxy(px, py - 0.3));
        let _ = writeln!(out, "{}D01*", gxy(px, py + 0.3));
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
    push("F_SilkS.gbr".into(), gerber_silk(pcb, Layer::Top));
    push("B_SilkS.gbr".into(), gerber_silk(pcb, Layer::Bottom));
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
    let _ = writeln!(
        out,
        "- Seda: `F_SilkS.gbr`, `B_SilkS.gbr` (contorno simplificado dos corpos e marca do pino 1)."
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

fn point_on_segment(p: (f32, f32), a: (f32, f32), b: (f32, f32), eps: f32) -> bool {
    connect::seg_point(p, a, b) <= eps
}

fn point_in_poly_or_edge(p: (f32, f32), poly: &[(f32, f32)]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    if (0..poly.len()).any(|i| point_on_segment(p, poly[i], poly[(i + 1) % poly.len()], 1e-3)) {
        return true;
    }
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        let hit =
            ((yi > p.1) != (yj > p.1)) && (p.0 < (xj - xi) * (p.1 - yi) / (yj - yi + 1e-12) + xi);
        if hit {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Pre-manufacturing checks shown before writing the fab package. `open`
/// should come from the same rule-based health summary used by the top bar
/// (so exclusions/severity stay coherent); `preflight` keeps the historical
/// raw-ratsnest convenience wrapper for callers without rules.
pub fn preflight_with(
    pcb: &Pcb,
    drc_errors: usize,
    open: usize,
    stale: bool,
) -> Vec<PreflightItem> {
    let mut items = Vec::new();

    // 1. DRC (always first; its ok reflects drc_errors == 0 and fresh state).
    items.push(PreflightItem {
        ok: drc_errors == 0 && !stale,
        label: "DRC".into(),
        detail: if stale {
            "verificação desatualizada — rode a verificação antes".into()
        } else if drc_errors == 0 {
            "sem erros de verificação (DRC/ERC/paridade)".into()
        } else {
            format!("{drc_errors} erro(s) de verificação (DRC/ERC/paridade)")
        },
    });

    // 2. Open connections (rule-based count passed by the UI).
    items.push(PreflightItem {
        ok: open == 0,
        label: "Conexões abertas".into(),
        detail: if open == 0 {
            "todas as conexões roteadas (regra DRC)".into()
        } else {
            format!("{open} conexão(ões) aberta(s) pela regra DRC")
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

    // 4. All pad corners inside the real outline polygon (not only the bbox).
    let mut outside: Vec<String> = Vec::new();
    let mut pad_count = 0usize;
    for f in &pcb.footprints {
        for p in &f.pads {
            pad_count += 1;
            let pb = connect::PadBox::new(f, p);
            let out = pb
                .corners()
                .iter()
                .any(|corner| !point_in_poly_or_edge(*corner, &pts));
            if out {
                outside.push(format!("{}.{}", f.reference, p.number));
            }
        }
    }
    items.push(PreflightItem {
        ok: outside.is_empty(),
        label: "Pads dentro da placa".into(),
        detail: if outside.is_empty() {
            format!("{pad_count} pad(s) dentro do contorno")
        } else {
            format!(
                "{} pad(s) fora do contorno: {}",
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

/// Pre-manufacturing checks shown before writing the fab package.
pub fn preflight(pcb: &Pcb, drc_errors: usize) -> Vec<PreflightItem> {
    preflight_with(pcb, drc_errors, connect::ratsnest(pcb).len(), false)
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
    let items = preflight(pcb, drc_errors);
    write_fab_package_with_preflight(root, pcb, name, drc_errors, unrouted, &items)
}

/// Like [`write_fab_package`] but records the caller's preflight verdicts
/// (same items shown in the fabrication sheet) as manifest warnings.
pub fn write_fab_package_with_preflight(
    root: &Path,
    pcb: &Pcb,
    name: &str,
    drc_errors: usize,
    unrouted: usize,
    items: &[PreflightItem],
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

    let warnings: Vec<String> = items
        .iter()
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

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Offline, self-contained interactive BOM (HTML + CSS + JS inline, no
/// network resources). Checkboxes persist in `localStorage`; the initial
/// soldered state comes from `soldados` (`Dev/montagem.json`).
pub fn ibom_html(pcb: &Pcb, soldados: &BTreeMap<String, bool>) -> String {
    let mut rows: Vec<(
        String,
        String,
        String,
        String,
        String,
        String,
        f32,
        f32,
        i32,
        bool,
    )> = Vec::new();
    let mut bom: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for f in &pcb.footprints {
        let side = if pcb.footprint_side(&f.reference) == Layer::Bottom {
            "B.Cu"
        } else {
            "F.Cu"
        };
        let lib = pcb
            .meta
            .get(&f.reference)
            .map(|m| m.library_id.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "—".into());
        let sold = soldados.get(&f.reference).copied().unwrap_or(false);
        bom.entry((f.value.clone(), lib.clone()))
            .or_default()
            .push(f.reference.clone());
        rows.push((
            f.reference.clone(),
            f.value.clone(),
            lib,
            side.to_string(),
            f.pads.len().to_string(),
            f.reference.clone(),
            f.x,
            f.y,
            f.rotation,
            sold,
        ));
    }
    rows.sort_by(|a, b| a.3.cmp(&b.3).then_with(|| a.0.cmp(&b.0)));
    let total = rows.len();
    let sold_count = rows.iter().filter(|r| r.9).count();

    let mut out = String::new();
    out.push_str("<!DOCTYPE html>\n<html lang=\"pt-BR\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    out.push_str(&format!(
        "<title>iBOM — {}</title>\n",
        html_escape(&pcb.name)
    ));
    out.push_str(
        "<style>\n:root{color-scheme:dark;--bg:#101418;--panel:#161c22;--line:#2a343e;--text:#dce4ec;--muted:#93a1ae;--accent:#c9a227;--ok:#3c7f5e;--err:#c0504d}\n*{box-sizing:border-box}body{margin:0;font:13px/1.45 system-ui,-apple-system,Segoe UI,Roboto,sans-serif;background:var(--bg);color:var(--text)}header{padding:18px 22px;border-bottom:1px solid var(--line);background:var(--panel)}h1{margin:0 0 4px;font-size:18px;font-weight:600}h2{font-size:13px;text-transform:uppercase;letter-spacing:.08em;color:var(--muted);margin:22px 0 8px}main{padding:0 22px 28px}.muted{color:var(--muted)}.bar{display:flex;flex-wrap:wrap;gap:10px;align-items:center;margin:14px 0}input[type=search],select{background:var(--bg);color:var(--text);border:1px solid var(--line);border-radius:4px;padding:6px 8px;min-width:180px}label{display:inline-flex;gap:6px;align-items:center;color:var(--muted)}table{width:100%;border-collapse:collapse;background:var(--panel);border:1px solid var(--line);border-radius:4px;overflow:hidden}th,td{padding:6px 9px;border-bottom:1px solid var(--line);text-align:left;font-size:12px}th{color:var(--muted);font-weight:600;background:#131920}td.num{text-align:right;font-variant-numeric:tabular-nums}tr.sold td{color:var(--muted)}tr.sold td.ref{text-decoration:line-through}tr.hidden{display:none}tr:hover td{background:#1b232c}.side{font-family:ui-monospace,SFMono-Regular,Menlo,monospace}.ok{color:var(--ok)}.accent{color:var(--accent)}.foot{margin-top:18px;color:var(--muted);font-size:11px}</style>\n</head>\n<body>\n",
    );
    out.push_str("<header>");
    out.push_str(&format!("<h1>iBOM — {}</h1>\n", html_escape(&pcb.name)));
    out.push_str(&format!(
        "<div class=\"muted\">{:.1}×{:.1} mm · {} pegadas · {} pads · {} soldados</div>\n",
        pcb.width,
        pcb.height,
        total,
        pcb.pad_worlds().len(),
        sold_count
    ));
    out.push_str("</header>\n<main>\n");
    out.push_str("<h2>bom</h2>\n<table id=\"bom\"><thead><tr><th>valor</th><th>pegada</th><th>qtd</th><th>referências</th></tr></thead><tbody>\n");
    for ((value, lib), refs) in &bom {
        out.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td class=\"num\">{}</td><td>{}</td></tr>\n",
            html_escape(value),
            html_escape(lib),
            refs.len(),
            html_escape(&refs.join(", "))
        ));
    }
    if bom.is_empty() {
        out.push_str("<tr><td colspan=\"4\" class=\"muted\">placa sem pegadas</td></tr>\n");
    }
    out.push_str("</tbody></table>\n");
    out.push_str("<h2>montagem</h2>\n<div class=\"bar\">\n");
    out.push_str("<input id=\"q\" type=\"search\" placeholder=\"buscar ref, valor ou pegada\" aria-label=\"buscar componentes\">\n");
    out.push_str("<select id=\"side\" aria-label=\"lado\"><option value=\"\">todos os lados</option><option value=\"F.Cu\">frente (F.Cu)</option><option value=\"B.Cu\">verso (B.Cu)</option></select>\n");
    out.push_str("<label><input id=\"hideSold\" type=\"checkbox\"> ocultar soldados</label>\n");
    out.push_str(&format!(
        "<span class=\"muted\"><b id=\"sold\">{sold_count}</b>/{total} soldados · <span id=\"shown\">{total}</span> visíveis</span>\n"
    ));
    out.push_str("</div>\n<table id=\"parts\"><thead><tr><th>soldado</th><th>ref</th><th>valor</th><th>lado</th><th>pads</th><th>posição (mm)</th><th>rotação</th></tr></thead><tbody>\n");
    for (reference, value, lib, side, pads, _, x, y, rotation, sold) in &rows {
        let r = html_escape(reference);
        let v = html_escape(value);
        let l = html_escape(lib);
        let checked = if *sold { " checked" } else { "" };
        out.push_str(&format!(
            "<tr data-ref=\"{r}\" class=\"{}\"><td><input type=\"checkbox\" aria-label=\"soldado {r}\"{checked}></td><td class=\"ref\">{r}</td><td>{v}</td><td class=\"side\">{side} · {l}</td><td class=\"num\">{pads}</td><td class=\"num\">{x:.2}, {y:.2}</td><td class=\"num\">{rotation}°</td></tr>\n",
            if *sold { "sold" } else { "" }
        ));
    }
    if rows.is_empty() {
        out.push_str(
            "<tr><td colspan=\"7\" class=\"muted\">placa sem componentes para montar</td></tr>\n",
        );
    }
    out.push_str("</tbody></table>\n<div class=\"foot\">arquivo offline gerado pelo anima; marque os itens conforme soldar (fica salvo neste navegador).</div>\n</main>\n");
    let key_js = serde_json::to_string(&format!("anima-ibom:{}", pcb.name))
        .unwrap_or_else(|_| "\"anima-ibom\"".into());
    let js = r##"<script>
(function () {
  var KEY = __KEY__;
  var saved = {};
  try { saved = JSON.parse(localStorage.getItem(KEY) || "{}") || {}; } catch (e) { saved = {}; }
  var rows = Array.prototype.slice.call(document.querySelectorAll("#parts tbody tr"));
  var q = document.getElementById("q");
  var side = document.getElementById("side");
  var hideSold = document.getElementById("hideSold");
  function save() { try { localStorage.setItem(KEY, JSON.stringify(saved)); } catch (e) {} }
  rows.forEach(function (tr) {
    var cb = tr.querySelector("input");
    if (!cb) return;
    var ref = tr.getAttribute("data-ref");
    if (Object.prototype.hasOwnProperty.call(saved, ref)) cb.checked = !!saved[ref];
    cb.addEventListener("change", function () { saved[ref] = cb.checked; save(); update(); });
  });
  function update() {
    var text = (q.value || "").trim().toLowerCase();
    var s = side.value;
    var sold = 0, shown = 0;
    rows.forEach(function (tr) {
      var cb = tr.querySelector("input");
      var isSold = !!(cb && cb.checked);
      if (isSold) sold++;
      tr.classList.toggle("sold", isSold);
      var okText = !text || tr.textContent.toLowerCase().indexOf(text) >= 0;
      var okSide = !s || tr.getAttribute("data-side") === s;
      var okSold = !hideSold.checked || !isSold;
      var vis = okText && okSide && okSold;
      tr.classList.toggle("hidden", !vis);
      if (vis) shown++;
    });
    document.getElementById("sold").textContent = String(sold);
    document.getElementById("shown").textContent = String(shown);
  }
  [q, side, hideSold].forEach(function (el) { el.addEventListener("input", update); el.addEventListener("change", update); });
  update();
})();
</script>
</body>
</html>
"##;
    out.push_str(&js.replace("__KEY__", &key_js));
    out
}

/// Writes the offline iBOM next to the fabrication package, creating the
/// folder if needed. Returns the relative path written.
pub fn write_ibom(
    root: &Path,
    pcb: &Pcb,
    soldados: &BTreeMap<String, bool>,
) -> Result<String, String> {
    let slug_raw = crate::techne::slug(&pcb.name);
    let slug = if slug_raw.is_empty() {
        "placa".to_string()
    } else {
        slug_raw
    };
    let rel = format!("Dev/fabricacao/{slug}/ibom.html");
    let path = root.join(&rel);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{rel}: {e}"))?;
    }
    crate::vault::write_atomic(&path, &ibom_html(pcb, soldados))
        .map_err(|e| format!("{rel}: {e}"))?;
    Ok(rel)
}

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
            "F_SilkS.gbr",
            "B_SilkS.gbr",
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
            "F_SilkS.gbr",
            "B_SilkS.gbr",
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
        assert_eq!(report.files.len(), 14);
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
    fn gerber_silk_desenha_contorno_e_marca_pino_1_por_lado() {
        let p = test_pcb();
        let top = gerber_silk(&p, Layer::Top);
        let bot = gerber_silk(&p, Layer::Bottom);
        assert!(
            top.contains("%TF.FileFunction,Other,Silkscreen,Top*%"),
            "{top}"
        );
        assert!(
            bot.contains("%TF.FileFunction,Other,Silkscreen,Bot*%"),
            "{bot}"
        );
        assert!(top.contains("D01*") && top.ends_with("M02*\n"), "{top}");
        // R1 outline only on top (x≈12.05), R2 only on bottom (x≈37.05).
        assert!(top.contains("X1204") && !top.contains("X3705"), "{top}");
        assert!(bot.contains("X3705") && !bot.contains("X1204"), "{bot}");
        let empty = Pcb::new("vazia", 20.0, 20.0);
        let e = gerber_silk(&empty, Layer::Top);
        assert!(!e.contains("D01*") && e.contains("M02*"), "{e}");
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

    #[test]
    fn preflight_usa_regra_e_contorno_poligonal() {
        // DRC/rule count and stale flag come from board_health, not raw airwires.
        let p = test_pcb();
        let ok = preflight_with(&p, 0, 0, false);
        assert!(ok[0].ok && ok[1].ok, "{ok:?}");
        let stale = preflight_with(&p, 0, 0, true);
        assert!(!stale[0].ok);
        assert!(stale[0].detail.contains("desatualizada"), "{stale:?}");
        let open = preflight_with(&p, 0, 3, false);
        assert!(!open[1].ok);
        assert!(open[1].detail.contains('3'), "{open:?}");

        // A triangular outline rejects a pad inside the bbox but outside the polygon.
        let mut tri = test_pcb();
        tri.width = 60.0;
        tri.height = 40.0;
        tri.outline = vec![(0.0, 0.0), (60.0, 0.0), (0.0, 40.0)];
        tri.footprints[0].x = 50.0;
        tri.footprints[0].y = 35.0;
        let items = preflight_with(&tri, 0, 0, false);
        let pads = items
            .iter()
            .find(|i| i.label.contains("Pads dentro"))
            .unwrap();
        assert!(!pads.ok, "{pads:?}");
    }
    #[test]
    fn ibom_html_e_offline_escapa_e_persiste_marcacoes() {
        let mut p = test_pcb();
        p.name = "placa <b>&\"x\"".into();
        p.footprints[0].reference = "R<&>1".into();
        p.footprints[0].value = "<script>alert(1)</script>".into();
        let mut sold = BTreeMap::new();
        sold.insert("R2".into(), true);
        let html = ibom_html(&p, &sold);
        assert!(
            html.starts_with("<!DOCTYPE html>"),
            "{}",
            &html[..40.min(html.len())]
        );
        assert!(
            html.contains("iBOM — placa &lt;b&gt;&amp;&quot;x&quot;"),
            "{html}"
        );
        assert!(html.contains("R&lt;&amp;&gt;1"), "{html}");
        assert!(
            html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
            "{html}"
        );
        assert!(!html.contains("<script>alert(1)"), "valor escapado");
        assert!(
            !html.contains("http://") && !html.contains("https://"),
            "sem rede"
        );
        assert!(!html.contains("<link "), "sem css externo");
        assert!(html.contains("localStorage"), "{html}");
        assert!(html.contains("data-ref=\"R2\" class=\"sold\""), "{html}");
        assert!(
            html.contains("1/2 soldados") || html.contains(">1</b>/2"),
            "{html}"
        );
        assert!(html.contains("F.Cu") && html.contains("B.Cu"), "{html}");
        // empty board still produces a valid page; writer creates the folder
        let empty = Pcb::new("vazia", 50.0, 40.0);
        let h = ibom_html(&empty, &sold);
        assert!(
            h.contains("placa sem pegadas") && h.contains("placa sem componentes"),
            "{h}"
        );
        let d = tempfile::tempdir().unwrap();
        let rel = write_ibom(d.path(), &p, &sold).unwrap();
        assert_eq!(rel, "Dev/fabricacao/placa-b-x/ibom.html");
        assert!(d.path().join(&rel).is_file());
    }
}
