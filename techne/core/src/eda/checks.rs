//! Verificações do editor EDA: DRC da placa, ERC do esquema e paridade
//! esquema ↔ placa. As distâncias de cobre vêm dos helpers exatos de
//! `connect` (retângulos girados de pad, trilhas e vias).

use super::connect::{
    dist, pad_pad_distance, pad_seg_distance, point_pad_distance, seg_point, seg_seg, PadBox, EPS,
};
use super::*;

/// Human-readable label (lowercase, house voice) for every rule id.
pub fn rule_label(rule: &str) -> &'static str {
    match rule {
        "fora_da_placa" => "fora da placa",
        "pad_tamanho" => "tamanho mínimo de pad",
        "borda" => "distância da borda",
        "clearance_pad_pad" => "clearance pad-pad",
        "largura_trilha" => "largura mínima de trilha",
        "clearance_trilha_trilha" => "clearance trilha-trilha",
        "clearance_trilha_pad" => "clearance trilha-pad",
        "via_tamanho" => "tamanho mínimo de via",
        "via_furo" => "furo mínimo de via",
        "via_anel" => "anel mínimo de via",
        "ratsnest" => "conexões sem trilha",
        "conexoes_abertas" => "conexões abertas",
        "curto" => "curto-circuito",
        "clearance_trilha_via" => "clearance trilha-via",
        "clearance_via_pad" => "clearance via-pad",
        "clearance_via_via" => "clearance via-via",
        "furo" => "furo inválido no pad",
        "furo_furo" => "clearance furo-furo",
        "pad" => "pad inválido",
        "ref_duplicada" => "referência duplicada",
        "pino_solto" => "pino solto",
        "fio_solto" => "fio solto",
        "rotulo_solto" => "rótulo solto",
        "conflito_de_driver" => "conflito de driver",
        "rede_sem_driver" => "rede sem driver",
        "label_mesmo_nome" => "rótulos com o mesmo nome",
        "paridade_sem_pegada" => "componente sem pegada",
        "paridade_extra" => "pegada fora do esquema",
        "paridade_rede" => "rede divergente",
        "paridade_valor" => "valor divergente",
        _ => "outra regra",
    }
}

/// Compact counter of errors/warnings for report panels and badges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CheckSummary {
    pub errors: usize,
    pub warnings: usize,
    pub total: usize,
}

impl CheckSummary {
    pub fn from_errors(v: &[DrcError]) -> Self {
        let errors = v.iter().filter(|e| e.error).count();
        let warnings = v.len() - errors;
        CheckSummary {
            errors,
            warnings,
            total: v.len(),
        }
    }

    pub fn from_report(r: &DrcReport) -> Self {
        Self::from_errors(&r.violations)
    }
}

pub type ErcReport = DrcReport;

fn net_text(net: &str) -> String {
    if net.is_empty() {
        "sem rede".into()
    } else {
        net.to_string()
    }
}

#[allow(clippy::too_many_arguments)]
fn issue(
    side: &str,
    rule: &str,
    error: bool,
    text: String,
    x: f32,
    y: f32,
    refs: Vec<String>,
    net: String,
    layer: String,
) -> DrcError {
    DrcError {
        error,
        text,
        rule: rule.into(),
        x,
        y,
        refs,
        net,
        layer,
        side: side.into(),
        fix: None,
    }
}

/// Applies a structured fix to the board. Returns false when the target no
/// longer exists (stale finding).
pub fn apply_fix(pcb: &mut Pcb, fix: &DrcFix) -> bool {
    match fix {
        DrcFix::TrackWidth { track, width } => match pcb.tracks.get_mut(*track) {
            Some(t) => {
                t.width = *width;
                true
            }
            None => false,
        },
        DrcFix::ViaSize { via, size } => match pcb.vias.get_mut(*via) {
            Some(v) => {
                v.size = *size;
                true
            }
            None => false,
        },
        DrcFix::ViaDrill { via, drill } => match pcb.vias.get_mut(*via) {
            Some(v) => {
                v.drill = *drill;
                true
            }
            None => false,
        },
        DrcFix::PadSize {
            footprint,
            pad,
            w,
            h,
        } => match pcb
            .footprints
            .get_mut(*footprint)
            .and_then(|f| f.pads.get_mut(*pad))
        {
            Some(p) => {
                p.w = *w;
                p.h = *h;
                true
            }
            None => false,
        },
    }
}

fn merge_refs(mut a: Vec<String>, b: Vec<String>) -> Vec<String> {
    for r in b {
        if !a.contains(&r) {
            a.push(r);
        }
    }
    a
}

fn point_in_polygon(p: (f32, f32), poly: &[(f32, f32)]) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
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

fn point_poly_boundary_dist(p: (f32, f32), poly: &[(f32, f32)]) -> f32 {
    let n = poly.len();
    let mut best = f32::MAX;
    for i in 0..n {
        let d = seg_point(p, poly[i], poly[(i + 1) % n]);
        if d < best {
            best = d;
        }
    }
    best
}

fn point_on_or_in_poly(p: (f32, f32), poly: &[(f32, f32)]) -> bool {
    point_in_polygon(p, poly) || point_poly_boundary_dist(p, poly) <= 1e-4
}

fn seg_poly_boundary_dist(a: (f32, f32), b: (f32, f32), poly: &[(f32, f32)]) -> f32 {
    let n = poly.len();
    let mut best = f32::MAX;
    for i in 0..n {
        let d = seg_seg(a, b, poly[i], poly[(i + 1) % n]);
        if d < best {
            best = d;
        }
    }
    best
}

fn pad_edge_distance(b: &PadBox, poly: &[(f32, f32)]) -> f32 {
    let corners = b.corners();
    let inside = corners.iter().all(|c| point_on_or_in_poly(*c, poly))
        && point_on_or_in_poly((b.cx, b.cy), poly);
    if !inside {
        return 0.0;
    }
    corners
        .iter()
        .map(|c| point_poly_boundary_dist(*c, poly))
        .fold(f32::MAX, f32::min)
}

enum Copper<'a> {
    Pad(&'a Footprint, &'a Pad, PadBox),
    Track(usize, &'a Track),
    Via(usize, &'a Via),
}

impl Copper<'_> {
    fn pos(&self) -> (f32, f32) {
        match self {
            Copper::Pad(_, _, b) => (b.cx, b.cy),
            Copper::Track(_, t) => ((t.a.0 + t.b.0) / 2.0, (t.a.1 + t.b.1) / 2.0),
            Copper::Via(_, v) => (v.x, v.y),
        }
    }

    fn net(&self) -> &str {
        match self {
            Copper::Pad(_, p, _) => &p.net,
            Copper::Track(_, t) => &t.net,
            Copper::Via(_, v) => &v.net,
        }
    }

    fn desc(&self) -> String {
        match self {
            Copper::Pad(f, p, _) => format!("pad {} de {}", p.number, f.reference),
            Copper::Track(i, _) => format!("trilha {}", i + 1),
            Copper::Via(i, _) => format!("via {}", i + 1),
        }
    }

    fn refs(&self) -> Vec<String> {
        match self {
            Copper::Pad(f, _, _) => vec![f.reference.clone()],
            _ => Vec::new(),
        }
    }

    fn layer(&self, pcb: &Pcb) -> String {
        match self {
            Copper::Pad(f, _, _) => pcb.footprint_side(&f.reference).kicad().to_string(),
            Copper::Track(_, t) => t.layer.kicad().to_string(),
            Copper::Via(_, _) => "F.Cu".into(),
        }
    }
}

/// (raw geometric distance, copper-to-copper gap). `None` means the two
/// items cannot touch (tracks on different layers).
fn copper_pair_distance(a: &Copper, b: &Copper) -> Option<(f32, f32)> {
    match (a, b) {
        (Copper::Pad(_, _, ba), Copper::Pad(_, _, bb)) => {
            let raw = pad_pad_distance(ba, bb);
            Some((raw, raw))
        }
        (Copper::Pad(_, _, pb), Copper::Track(_, t))
        | (Copper::Track(_, t), Copper::Pad(_, _, pb)) => {
            let raw = pad_seg_distance(pb, t.a, t.b);
            Some((raw, raw - t.width / 2.0))
        }
        (Copper::Pad(_, _, pb), Copper::Via(_, v)) | (Copper::Via(_, v), Copper::Pad(_, _, pb)) => {
            let raw = point_pad_distance((v.x, v.y), pb);
            Some((raw, raw - v.size / 2.0))
        }
        (Copper::Track(_, ta), Copper::Track(_, tb)) => {
            if ta.layer != tb.layer {
                return None;
            }
            let raw = seg_seg(ta.a, ta.b, tb.a, tb.b);
            Some((raw, raw - (ta.width + tb.width) / 2.0))
        }
        (Copper::Track(_, t), Copper::Via(_, v)) | (Copper::Via(_, v), Copper::Track(_, t)) => {
            let raw = seg_point((v.x, v.y), t.a, t.b);
            Some((raw, raw - v.size / 2.0 - t.width / 2.0))
        }
        (Copper::Via(_, va), Copper::Via(_, vb)) => {
            let raw = dist((va.x, va.y), (vb.x, vb.y));
            Some((raw, raw - (va.size + vb.size) / 2.0))
        }
    }
}

fn pair_midpoint(a: &Copper, b: &Copper) -> (f32, f32) {
    let pa = a.pos();
    let pb = b.pos();
    ((pa.0 + pb.0) / 2.0, (pa.1 + pb.1) / 2.0)
}

fn pair_layer(a: &Copper, b: &Copper, pcb: &Pcb) -> String {
    match (a, b) {
        (Copper::Track(..), _) => a.layer(pcb),
        (_, Copper::Track(..)) => b.layer(pcb),
        (Copper::Pad(..), _) => a.layer(pcb),
        (_, Copper::Pad(..)) => b.layer(pcb),
        _ => "F.Cu".into(),
    }
}

fn find_pad_at<'a>(pcb: &'a Pcb, p: (f32, f32)) -> Option<(&'a Footprint, &'a Pad)> {
    for f in &pcb.footprints {
        for pad in &f.pads {
            let w = f.pad_world(pad);
            if (w.0 - p.0).abs() <= 1e-3 && (w.1 - p.1).abs() <= 1e-3 {
                return Some((f, pad));
            }
        }
    }
    None
}

/// Runs the board DRC: old rules (same ids/texts) plus shorts, exact copper
/// clearances involving vias, THT drill validation and open connections.
pub fn drc(pcb: &Pcb, rules: &DrcRules) -> Vec<DrcError> {
    let mut out: Vec<DrcError> = Vec::new();
    let clearance = rules.clearance.max(0.0);
    let edge = rules.edge_clearance.max(0.0);
    let poly = pcb.outline_points();

    // ── per-pad rules ──────────────────────────────────────────────────
    for (fi, f) in pcb.footprints.iter().enumerate() {
        let flayer = pcb.footprint_side(&f.reference).kicad().to_string();
        for (pi, p) in f.pads.iter().enumerate() {
            let b = PadBox::new(f, p);
            let (x, y) = (b.cx, b.cy);
            if x < 0.0 || y < 0.0 || x > pcb.width || y > pcb.height {
                out.push(issue(
                    "placa",
                    "fora_da_placa",
                    true,
                    format!("{}: pad {} fora da placa", f.reference, p.number),
                    x,
                    y,
                    vec![f.reference.clone()],
                    p.net.clone(),
                    flayer.clone(),
                ));
            }
            let min_side = p.w.min(p.h);
            if min_side < rules.min_pad_size {
                let mut e = issue(
                    "placa",
                    "pad_tamanho",
                    true,
                    format!(
                        "{}: pad {} menor que o mínimo ({:.2} mm < {:.2} mm)",
                        f.reference, p.number, min_side, rules.min_pad_size
                    ),
                    x,
                    y,
                    vec![f.reference.clone()],
                    p.net.clone(),
                    flayer.clone(),
                );
                e.fix = Some(DrcFix::PadSize {
                    footprint: fi,
                    pad: pi,
                    w: p.w.max(rules.min_pad_size),
                    h: p.h.max(rules.min_pad_size),
                });
                out.push(e);
            }
            if matches!(p.kind, PadKind::ThruHole | PadKind::NpThruHole)
                && (p.drill <= 0.0 || p.drill >= min_side)
            {
                out.push(issue(
                    "placa",
                    "furo",
                    true,
                    format!(
                        "{}: pad {} furo inválido ({:.2} mm para pad {:.2} × {:.2} mm)",
                        f.reference, p.number, p.drill, p.w, p.h
                    ),
                    x,
                    y,
                    vec![f.reference.clone()],
                    p.net.clone(),
                    flayer.clone(),
                ));
            }
            if edge > 0.0 && x >= 0.0 && y >= 0.0 && x <= pcb.width && y <= pcb.height {
                let d = pad_edge_distance(&b, &poly);
                if d < edge {
                    out.push(issue(
                        "placa",
                        "borda",
                        true,
                        format!(
                            "{}: pad {} a {:.2} mm da borda (mínimo {:.2} mm)",
                            f.reference,
                            p.number,
                            d.max(0.0),
                            edge
                        ),
                        x,
                        y,
                        vec![f.reference.clone()],
                        p.net.clone(),
                        flayer.clone(),
                    ));
                }
            }
        }
    }

    // ── per-track rules ────────────────────────────────────────────────
    for (i, t) in pcb.tracks.iter().enumerate() {
        let mid = ((t.a.0 + t.b.0) / 2.0, (t.a.1 + t.b.1) / 2.0);
        let tlayer = t.layer.kicad().to_string();
        if t.width < rules.min_track_width {
            let mut e = issue(
                "placa",
                "largura_trilha",
                true,
                format!(
                    "trilha {} mais estreita que o mínimo ({:.2} mm < {:.2} mm)",
                    i + 1,
                    t.width,
                    rules.min_track_width
                ),
                mid.0,
                mid.1,
                Vec::new(),
                t.net.clone(),
                tlayer.clone(),
            );
            e.fix = Some(DrcFix::TrackWidth {
                track: i,
                width: rules.min_track_width,
            });
            out.push(e);
        }
        let fora = t.a.0 < 0.0
            || t.a.1 < 0.0
            || t.b.0 < 0.0
            || t.b.1 < 0.0
            || t.a.0 > pcb.width
            || t.a.1 > pcb.height
            || t.b.0 > pcb.width
            || t.b.1 > pcb.height;
        if fora {
            out.push(issue(
                "placa",
                "fora_da_placa",
                true,
                format!("trilha {} fora da placa", i + 1),
                mid.0,
                mid.1,
                Vec::new(),
                t.net.clone(),
                tlayer.clone(),
            ));
        } else if edge > 0.0 {
            let inside = point_on_or_in_poly(t.a, &poly) && point_on_or_in_poly(t.b, &poly);
            let raw = if inside {
                seg_poly_boundary_dist(t.a, t.b, &poly)
            } else {
                0.0
            };
            let d = raw - t.width / 2.0;
            if d < edge {
                out.push(issue(
                    "placa",
                    "borda",
                    true,
                    format!(
                        "trilha {} a {:.2} mm da borda (mínimo {:.2} mm)",
                        i + 1,
                        d.max(0.0),
                        edge
                    ),
                    mid.0,
                    mid.1,
                    Vec::new(),
                    t.net.clone(),
                    tlayer.clone(),
                ));
            }
        }
    }

    // ── per-via rules ──────────────────────────────────────────────────
    for (i, v) in pcb.vias.iter().enumerate() {
        if v.x < 0.0 || v.y < 0.0 || v.x > pcb.width || v.y > pcb.height {
            out.push(issue(
                "placa",
                "fora_da_placa",
                true,
                format!("via {} fora da placa", i + 1),
                v.x,
                v.y,
                Vec::new(),
                v.net.clone(),
                "F.Cu".into(),
            ));
        }
        if v.size < rules.min_via_size {
            let mut e = issue(
                "placa",
                "via_tamanho",
                true,
                format!(
                    "via {} menor que o mínimo ({:.2} mm < {:.2} mm)",
                    i + 1,
                    v.size,
                    rules.min_via_size
                ),
                v.x,
                v.y,
                Vec::new(),
                v.net.clone(),
                "F.Cu".into(),
            );
            e.fix = Some(DrcFix::ViaSize {
                via: i,
                size: rules.min_via_size,
            });
            out.push(e);
        }
        if v.drill < rules.min_via_drill {
            let mut e = issue(
                "placa",
                "via_furo",
                true,
                format!(
                    "via {} com furo menor que o mínimo ({:.2} mm < {:.2} mm)",
                    i + 1,
                    v.drill,
                    rules.min_via_drill
                ),
                v.x,
                v.y,
                Vec::new(),
                v.net.clone(),
                "F.Cu".into(),
            );
            e.fix = Some(DrcFix::ViaDrill {
                via: i,
                drill: rules.min_via_drill,
            });
            out.push(e);
        }
        let ring = (v.size - v.drill) / 2.0;
        if ring < rules.min_annular_ring || v.drill >= v.size {
            out.push(issue(
                "placa",
                "via_anel",
                true,
                format!(
                    "via {} com anel insuficiente ({:.2} mm < {:.2} mm)",
                    i + 1,
                    ring.max(0.0),
                    rules.min_annular_ring
                ),
                v.x,
                v.y,
                Vec::new(),
                v.net.clone(),
                "F.Cu".into(),
            ));
        }
        if edge > 0.0 && v.x >= 0.0 && v.y >= 0.0 && v.x <= pcb.width && v.y <= pcb.height {
            let inside = point_on_or_in_poly((v.x, v.y), &poly);
            let raw = if inside {
                point_poly_boundary_dist((v.x, v.y), &poly)
            } else {
                0.0
            };
            let d = raw - v.size / 2.0;
            if d < edge {
                out.push(issue(
                    "placa",
                    "borda",
                    true,
                    format!(
                        "via {} a {:.2} mm da borda (mínimo {:.2} mm)",
                        i + 1,
                        d.max(0.0),
                        edge
                    ),
                    v.x,
                    v.y,
                    Vec::new(),
                    v.net.clone(),
                    "F.Cu".into(),
                ));
            }
        }
    }

    // ── pairwise copper: shorts and clearances ─────────────────────────
    let mut items: Vec<Copper> = Vec::new();
    for f in &pcb.footprints {
        for p in &f.pads {
            items.push(Copper::Pad(f, p, PadBox::new(f, p)));
        }
    }
    for (i, t) in pcb.tracks.iter().enumerate() {
        items.push(Copper::Track(i, t));
    }
    for (i, v) in pcb.vias.iter().enumerate() {
        items.push(Copper::Via(i, v));
    }

    for i in 0..items.len() {
        for j in (i + 1)..items.len() {
            let a = &items[i];
            let b = &items[j];
            let Some((raw, gap)) = copper_pair_distance(a, b) else {
                continue;
            };
            let na = a.net();
            let nb = b.net();

            if na != nb && gap <= EPS {
                let (x, y) = pair_midpoint(a, b);
                let net = if !na.is_empty() {
                    na.to_string()
                } else {
                    nb.to_string()
                };
                out.push(issue(
                    "placa",
                    "curto",
                    true,
                    format!(
                        "curto: {} ({}) toca {} ({})",
                        a.desc(),
                        net_text(na),
                        b.desc(),
                        net_text(nb)
                    ),
                    x,
                    y,
                    merge_refs(a.refs(), b.refs()),
                    net,
                    pair_layer(a, b, pcb),
                ));
            }

            if clearance > 0.0 && gap > EPS && gap < clearance {
                match (a, b) {
                    (&Copper::Pad(fa, pa, _), &Copper::Pad(fb, pb, _)) => {
                        if pa.net != pb.net {
                            let (x, y) = pair_midpoint(a, b);
                            let net = if !pa.net.is_empty() {
                                pa.net.clone()
                            } else {
                                pb.net.clone()
                            };
                            out.push(issue(
                                "placa",
                                "clearance_pad_pad",
                                true,
                                format!(
                                    "pads {} de {} e {} de {} perto demais ({:.2} mm)",
                                    pa.number, fa.reference, pb.number, fb.reference, raw
                                ),
                                x,
                                y,
                                merge_refs(a.refs(), b.refs()),
                                net,
                                pair_layer(a, b, pcb),
                            ));
                        }
                    }
                    (&Copper::Pad(f, p, _), &Copper::Track(ti, t)) => {
                        let skip = !t.net.is_empty() && t.net == p.net;
                        if !skip {
                            let (x, y) = pair_midpoint(a, b);
                            let net = if !t.net.is_empty() {
                                t.net.clone()
                            } else {
                                p.net.clone()
                            };
                            out.push(issue(
                                "placa",
                                "clearance_trilha_pad",
                                true,
                                format!(
                                    "trilha {} perto do pad {} de {} ({:.2} mm)",
                                    ti + 1,
                                    p.number,
                                    f.reference,
                                    raw
                                ),
                                x,
                                y,
                                vec![f.reference.clone()],
                                net,
                                t.layer.kicad().to_string(),
                            ));
                        }
                    }
                    (&Copper::Pad(f, p, _), &Copper::Via(vi, v)) => {
                        if p.net != v.net {
                            let (x, y) = pair_midpoint(a, b);
                            let net = if !v.net.is_empty() {
                                v.net.clone()
                            } else {
                                p.net.clone()
                            };
                            out.push(issue(
                                "placa",
                                "clearance_via_pad",
                                true,
                                format!(
                                    "via {} perto do pad {} de {} ({:.2} mm)",
                                    vi + 1,
                                    p.number,
                                    f.reference,
                                    gap
                                ),
                                x,
                                y,
                                vec![f.reference.clone()],
                                net,
                                pair_layer(a, b, pcb),
                            ));
                        }
                    }
                    (&Copper::Track(ti, ta), &Copper::Track(tj, tb)) => {
                        let skip = !ta.net.is_empty() && ta.net == tb.net;
                        if !skip {
                            let (x, y) = pair_midpoint(a, b);
                            let net = if !ta.net.is_empty() {
                                ta.net.clone()
                            } else {
                                tb.net.clone()
                            };
                            out.push(issue(
                                "placa",
                                "clearance_trilha_trilha",
                                true,
                                format!(
                                    "trilhas {} e {} perto demais ({:.2} mm)",
                                    ti + 1,
                                    tj + 1,
                                    raw
                                ),
                                x,
                                y,
                                Vec::new(),
                                net,
                                ta.layer.kicad().to_string(),
                            ));
                        }
                    }
                    (&Copper::Track(ti, t), &Copper::Via(vi, v)) => {
                        if t.net != v.net {
                            let (x, y) = pair_midpoint(a, b);
                            let net = if !t.net.is_empty() {
                                t.net.clone()
                            } else {
                                v.net.clone()
                            };
                            out.push(issue(
                                "placa",
                                "clearance_trilha_via",
                                true,
                                format!(
                                    "trilha {} perto da via {} ({:.2} mm)",
                                    ti + 1,
                                    vi + 1,
                                    gap
                                ),
                                x,
                                y,
                                Vec::new(),
                                net,
                                t.layer.kicad().to_string(),
                            ));
                        }
                    }
                    (&Copper::Via(vi, va), &Copper::Via(vj, vb)) => {
                        if va.net != vb.net {
                            let (x, y) = pair_midpoint(a, b);
                            let net = if !va.net.is_empty() {
                                va.net.clone()
                            } else {
                                vb.net.clone()
                            };
                            out.push(issue(
                                "placa",
                                "clearance_via_via",
                                true,
                                format!(
                                    "vias {} e {} perto demais ({:.2} mm)",
                                    vi + 1,
                                    vj + 1,
                                    gap
                                ),
                                x,
                                y,
                                Vec::new(),
                                net,
                                "F.Cu".into(),
                            ));
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    // ── open connections from real copper connectivity ─────────────────
    for (a_pt, b_pt, net) in connect::ratsnest(pcb) {
        let (x, y) = a_pt;
        let (text, refs, layer) = match (find_pad_at(pcb, a_pt), find_pad_at(pcb, b_pt)) {
            (Some((fa, pa)), Some((fb, pb))) => {
                let refs = merge_refs(vec![fa.reference.clone()], vec![fb.reference.clone()]);
                let layer = pcb.footprint_side(&fa.reference).kicad().to_string();
                (
                    format!(
                        "{}.{} ↔ {}.{}: conexão ainda sem trilha ({})",
                        fa.reference, pa.number, fb.reference, pb.number, net
                    ),
                    refs,
                    layer,
                )
            }
            _ => (
                format!(
                    "({:.1}, {:.1}) ↔ ({:.1}, {:.1}): conexão ainda sem trilha ({})",
                    a_pt.0, a_pt.1, b_pt.0, b_pt.1, net
                ),
                Vec::new(),
                "F.Cu".into(),
            ),
        };
        out.push(issue(
            "placa",
            "conexoes_abertas",
            false,
            text,
            x,
            y,
            refs,
            net,
            layer,
        ));
    }

    // ── hole-to-hole clearance (via drill × via drill × pad drill) ─────
    let hole_clear = rules.min_hole_clearance.max(0.0);
    if hole_clear > 0.0 {
        struct Hole {
            x: f32,
            y: f32,
            r: f32,
            label: String,
            refs: Vec<String>,
            net: String,
        }
        let mut holes: Vec<Hole> = Vec::new();
        for (i, v) in pcb.vias.iter().enumerate() {
            if v.drill > 0.0 {
                holes.push(Hole {
                    x: v.x,
                    y: v.y,
                    r: v.drill / 2.0,
                    label: format!("via {}", i + 1),
                    refs: Vec::new(),
                    net: v.net.clone(),
                });
            }
        }
        for f in &pcb.footprints {
            for p in &f.pads {
                if matches!(p.kind, PadKind::ThruHole | PadKind::NpThruHole) && p.drill > 0.0 {
                    let (x, y) = f.pad_world(p);
                    holes.push(Hole {
                        x,
                        y,
                        r: p.drill / 2.0,
                        label: format!("{}.{}", f.reference, p.number),
                        refs: vec![f.reference.clone()],
                        net: p.net.clone(),
                    });
                }
            }
        }
        for i in 0..holes.len() {
            for j in i + 1..holes.len() {
                let a = &holes[i];
                let b = &holes[j];
                let d = dist((a.x, a.y), (b.x, b.y)) - a.r - b.r;
                if d < hole_clear - 1e-4 {
                    let mid = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
                    out.push(issue(
                        "placa",
                        "furo_furo",
                        true,
                        format!(
                            "furos {} e {} a {:.2} mm (mínimo {:.2} mm)",
                            a.label,
                            b.label,
                            d.max(0.0),
                            hole_clear
                        ),
                        mid.0,
                        mid.1,
                        merge_refs(a.refs.clone(), b.refs.clone()),
                        if !a.net.is_empty() {
                            a.net.clone()
                        } else {
                            b.net.clone()
                        },
                        String::new(),
                    ));
                }
            }
        }
    }

    apply_severities(out, rules)
}

/// Every rule id known to the checks, for the severity editor.
pub const RULE_IDS: &[&str] = &[
    "fora_da_placa",
    "pad_tamanho",
    "borda",
    "clearance_pad_pad",
    "largura_trilha",
    "clearance_trilha_trilha",
    "clearance_trilha_pad",
    "clearance_trilha_via",
    "clearance_via_pad",
    "clearance_via_via",
    "via_tamanho",
    "via_furo",
    "via_anel",
    "furo",
    "furo_furo",
    "curto",
    "conexoes_abertas",
    "ref_duplicada",
    "pino_solto",
    "fio_solto",
    "rotulo_solto",
    "conflito_de_driver",
    "rede_sem_driver",
    "paridade_sem_pegada",
    "paridade_extra",
    "paridade_rede",
    "paridade_valor",
];

/// Built-in severity of a rule before `DrcRules.severity` overrides it.
pub fn default_severity(rule: &str) -> RuleSeverity {
    match rule {
        "conexoes_abertas" | "fio_solto" | "rotulo_solto" | "rede_sem_driver"
        | "paridade_extra" | "paridade_valor" => RuleSeverity::Warning,
        _ => RuleSeverity::Error,
    }
}

/// Applies the per-rule overrides (`erro`/`aviso`/`off`) and the documented
/// exclusions; an `off` rule removes its findings, a warning/error override
/// changes `error`, and a matching exclusion hides the finding.
pub fn apply_severities(mut v: Vec<DrcError>, rules: &DrcRules) -> Vec<DrcError> {
    v.retain_mut(|e| match rules.severity.get(&e.rule) {
        Some(RuleSeverity::Off) => false,
        Some(RuleSeverity::Warning) => {
            e.error = false;
            true
        }
        Some(RuleSeverity::Error) => {
            e.error = true;
            true
        }
        None => true,
    });
    v.retain(|e| !rules.is_excluded(e));
    v
}

/// Deterministic Markdown report of ERC, DRC and parity plus rules and
/// documented exclusions. Written by the UI to `Dev/relatorio-verificacao.md`.
pub fn report_markdown(
    project: &str,
    erc: &DrcReport,
    drc: &DrcReport,
    parity: &DrcReport,
    rules: &DrcRules,
) -> String {
    let mut out = String::new();
    out.push_str(&format!("# relatório de verificação — {project}\n\n"));
    out.push_str(&format!(
        "- regras: {}; exclusões ativas: {}\n",
        report_rules_summary(rules),
        rules.exclusions.len()
    ));
    for (title, report) in [
        ("esquema (ERC)", erc),
        ("placa (DRC)", drc),
        ("paridade", parity),
    ] {
        let e = report.errors();
        let w = report.warnings();
        let mark = if e == 0 && w == 0 { "✓" } else { "✕" };
        out.push_str(&format!(
            "\n## {title} — {mark} {e} erro(s) · {w} aviso(s)\n\n"
        ));
        if report.violations.is_empty() {
            out.push_str("sem achados ativos.\n");
            continue;
        }
        for v in &report.violations {
            let sev = if v.error { "erro" } else { "aviso" };
            out.push_str(&format!(
                "- [{sev}] {} — regra `{}` ({}) em ({:.2}, {:.2}){}{}\n",
                v.text,
                v.rule,
                rule_label(&v.rule),
                v.x,
                v.y,
                if v.net.is_empty() {
                    String::new()
                } else {
                    format!(" · rede {}", v.net)
                },
                if v.refs.is_empty() {
                    String::new()
                } else {
                    format!(" · refs {}", v.refs.join(","))
                }
            ));
        }
    }
    out.push_str("\n## exclusões ativas\n\n");
    if rules.exclusions.is_empty() {
        out.push_str("nenhuma.\n");
    } else {
        for x in &rules.exclusions {
            out.push_str(&format!("- {} — \"{}\"\n", x.describe(), x.comment));
        }
    }
    out
}

fn report_rules_summary(rules: &DrcRules) -> String {
    let mut s = format!(
        "clearance {:.2} mm, trilha {:.2} mm, via {:.2}/{:.2} mm, pad {:.2} mm, borda {:.2} mm",
        rules.clearance,
        rules.min_track_width,
        rules.min_via_size,
        rules.min_via_drill,
        rules.min_pad_size,
        rules.edge_clearance
    );
    s.push_str(&format!(", furo-furo {:.2} mm", rules.min_hole_clearance));
    if !rules.severity.is_empty() {
        let items: Vec<String> = rules
            .severity
            .iter()
            .map(|(r, sev)| {
                format!(
                    "{}={}",
                    r,
                    match sev {
                        RuleSeverity::Error => "erro",
                        RuleSeverity::Warning => "aviso",
                        RuleSeverity::Off => "off",
                    }
                )
            })
            .collect();
        s.push_str(&format!("; severidades: {}", items.join(", ")));
    }
    s
}

fn comp_pin_point(c: &Comp, pin: u8) -> Option<(f32, f32)> {
    c.pins()
        .into_iter()
        .find(|(n, _, _)| *n == pin)
        .map(|(_, x, y)| (x, y))
}

impl Schematic {
    /// Basic electrical rule check: duplicate refs, loose pins/wires/labels,
    /// driver conflicts and nets without a driver.
    pub fn erc(&self) -> Vec<DrcError> {
        let mut out: Vec<DrcError> = Vec::new();
        let tol = 0.15;

        // duplicate references
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for c in &self.comps {
            *counts.entry(c.reference.as_str()).or_insert(0) += 1;
        }
        let mut seen: HashSet<&str> = HashSet::new();
        for c in &self.comps {
            let n = counts.get(c.reference.as_str()).copied().unwrap_or(1);
            if n > 1 && seen.insert(c.reference.as_str()) {
                out.push(issue(
                    "esquema",
                    "ref_duplicada",
                    true,
                    format!("{}: referência duplicada ({} componentes)", c.reference, n),
                    c.x,
                    c.y,
                    vec![c.reference.clone()],
                    String::new(),
                    String::new(),
                ));
            }
        }

        let mut pins: Vec<(String, u8, f32, f32)> = Vec::new();
        for c in &self.comps {
            for (pin, x, y) in c.pins() {
                pins.push((c.reference.clone(), pin, x, y));
            }
        }
        let netlist = self.netlist();
        let mut pin_nets: HashMap<(String, u8), String> = HashMap::new();
        for net in &netlist.nets {
            for (r, p) in &net.pins {
                pin_nets.insert((r.clone(), *p), net.name.clone());
            }
        }

        // loose component pins
        for c in &self.comps {
            for (pin, x, y) in c.pins() {
                let pt = (x, y);
                let mut connected = false;
                for w in &self.wires {
                    if on_segment(pt, w.a, w.b, tol) {
                        connected = true;
                        break;
                    }
                }
                if !connected {
                    for l in &self.labels {
                        if dist(pt, (l.x, l.y)) <= tol {
                            connected = true;
                            break;
                        }
                    }
                }
                if !connected {
                    for (rf, pn, px, py) in &pins {
                        if !(rf == &c.reference && *pn == pin) && dist(pt, (*px, *py)) <= tol {
                            connected = true;
                            break;
                        }
                    }
                }
                if !connected {
                    let shares = netlist.nets.iter().any(|n| {
                        n.pins.len() > 1
                            && n.pins.iter().any(|(r, p)| r == &c.reference && *p == pin)
                    });
                    if shares {
                        connected = true;
                    }
                }
                if !connected {
                    let net = pin_nets
                        .get(&(c.reference.clone(), pin))
                        .cloned()
                        .unwrap_or_default();
                    out.push(issue(
                        "esquema",
                        "pino_solto",
                        true,
                        format!("{}.{} não conectado", c.reference, pin),
                        x,
                        y,
                        vec![c.reference.clone()],
                        net,
                        String::new(),
                    ));
                }
            }
        }

        // loose wire ends
        for (i, w) in self.wires.iter().enumerate() {
            for pt in [w.a, w.b] {
                let mut connected = false;
                for (_, _, x, y) in &pins {
                    if dist(pt, (*x, *y)) <= tol {
                        connected = true;
                        break;
                    }
                }
                if !connected {
                    for l in &self.labels {
                        if dist(pt, (l.x, l.y)) <= tol {
                            connected = true;
                            break;
                        }
                    }
                }
                if !connected {
                    for (j, other) in self.wires.iter().enumerate() {
                        if j == i {
                            continue;
                        }
                        if on_segment(pt, other.a, other.b, tol) {
                            connected = true;
                            break;
                        }
                    }
                }
                if !connected {
                    out.push(issue(
                        "esquema",
                        "fio_solto",
                        false,
                        format!(
                            "fio {}: extremidade solta em ({:.1}, {:.1})",
                            i + 1,
                            pt.0,
                            pt.1
                        ),
                        pt.0,
                        pt.1,
                        Vec::new(),
                        String::new(),
                        String::new(),
                    ));
                }
            }
        }

        // loose labels
        for l in &self.labels {
            let pt = (l.x, l.y);
            let mut connected = false;
            for w in &self.wires {
                if on_segment(pt, w.a, w.b, tol) {
                    connected = true;
                    break;
                }
            }
            if !connected {
                for (_, _, x, y) in &pins {
                    if dist(pt, (*x, *y)) <= tol {
                        connected = true;
                        break;
                    }
                }
            }
            if !connected {
                out.push(issue(
                    "esquema",
                    "rotulo_solto",
                    false,
                    format!("rótulo {} solto em ({:.1}, {:.1})", l.text, l.x, l.y),
                    l.x,
                    l.y,
                    Vec::new(),
                    l.text.clone(),
                    String::new(),
                ));
            }
        }

        let symbol_of = |reference: &str| -> Option<Symbol> {
            self.comps
                .iter()
                .find(|c| c.reference == reference)
                .map(|c| c.symbol)
        };

        // more than one source on the same net
        for net in &netlist.nets {
            let mut driver_refs: Vec<String> = Vec::new();
            for (r, _) in &net.pins {
                if symbol_of(r) == Some(Symbol::Source) && !driver_refs.contains(r) {
                    driver_refs.push(r.clone());
                }
            }
            if driver_refs.len() > 1 {
                let mut ax = 0.0;
                let mut ay = 0.0;
                if let Some((r, p)) = net.pins.iter().find(|(r, _)| driver_refs.contains(r)) {
                    if let Some(c) = self.comps.iter().find(|c| &c.reference == r) {
                        if let Some((x, y)) = comp_pin_point(c, *p) {
                            ax = x;
                            ay = y;
                        } else {
                            ax = c.x;
                            ay = c.y;
                        }
                    }
                }
                out.push(issue(
                    "esquema",
                    "conflito_de_driver",
                    true,
                    format!(
                        "rede {}: conflito de driver (mais de uma fonte: {})",
                        net.name,
                        driver_refs.join(", ")
                    ),
                    ax,
                    ay,
                    driver_refs,
                    net.name.clone(),
                    String::new(),
                ));
            }
        }

        // connector/IC net with no driver
        let is_driver = |s: Symbol| {
            matches!(
                s,
                Symbol::Source | Symbol::Transistor | Symbol::Pnp | Symbol::Ic
            )
        };
        let is_io = |s: Symbol| matches!(s, Symbol::Connector | Symbol::Ic);
        for net in &netlist.nets {
            let mut has_io = false;
            let mut has_driver = false;
            let mut io_refs: Vec<String> = Vec::new();
            for (r, _) in &net.pins {
                if let Some(sym) = symbol_of(r) {
                    if is_io(sym) {
                        has_io = true;
                        if !io_refs.contains(r) {
                            io_refs.push(r.clone());
                        }
                    }
                    if is_driver(sym) {
                        has_driver = true;
                    }
                }
            }
            if has_io && !has_driver {
                let mut ax = 0.0;
                let mut ay = 0.0;
                if let Some((r, p)) = net.pins.iter().find(|(r, _)| io_refs.contains(r)) {
                    if let Some(c) = self.comps.iter().find(|c| &c.reference == r) {
                        if let Some((x, y)) = comp_pin_point(c, *p) {
                            ax = x;
                            ay = y;
                        } else {
                            ax = c.x;
                            ay = c.y;
                        }
                    }
                }
                let refs = io_refs;
                let text = if refs.is_empty() {
                    format!("rede {} sem driver", net.name)
                } else {
                    format!("rede {} sem driver ({})", net.name, refs.join(", "))
                };
                out.push(issue(
                    "esquema",
                    "rede_sem_driver",
                    false,
                    text,
                    ax,
                    ay,
                    refs,
                    net.name.clone(),
                    String::new(),
                ));
            }
        }

        out
    }

    pub fn erc_report(&self) -> DrcReport {
        DrcReport::from_violations(self.erc())
    }
}

impl Pcb {
    /// Schematic ↔ board parity: missing/extra footprints, pad nets and
    /// footprint values.
    pub fn parity(&self, s: &Schematic) -> Vec<DrcError> {
        let mut out: Vec<DrcError> = Vec::new();
        let comp_refs: HashSet<&str> = s.comps.iter().map(|c| c.reference.as_str()).collect();
        let fp_refs: HashSet<&str> = self
            .footprints
            .iter()
            .map(|f| f.reference.as_str())
            .collect();

        for c in &s.comps {
            if !fp_refs.contains(c.reference.as_str()) {
                out.push(issue(
                    "paridade",
                    "paridade_sem_pegada",
                    true,
                    format!("{}: componente do esquema sem pegada na placa", c.reference),
                    c.x,
                    c.y,
                    vec![c.reference.clone()],
                    String::new(),
                    String::new(),
                ));
            }
        }

        let pin_nets = s.pin_nets();
        for f in &self.footprints {
            let flayer = self.footprint_side(&f.reference).kicad().to_string();
            if !comp_refs.contains(f.reference.as_str()) {
                out.push(issue(
                    "paridade",
                    "paridade_extra",
                    false,
                    format!("{}: pegada fora do esquema (mantida)", f.reference),
                    f.x,
                    f.y,
                    vec![f.reference.clone()],
                    String::new(),
                    flayer,
                ));
                continue;
            }
            let Some(c) = s.comps.iter().find(|c| c.reference == f.reference) else {
                continue;
            };

            for p in &f.pads {
                let Ok(pin) = p.number.trim().parse::<u8>() else {
                    continue;
                };
                let Some(pin_net) = pin_nets.get(&(f.reference.clone(), pin)) else {
                    continue;
                };
                if pin_net.is_empty() && p.net.is_empty() {
                    continue;
                }
                if &p.net != pin_net {
                    let (x, y) = f.pad_world(p);
                    let net = if !p.net.is_empty() {
                        p.net.clone()
                    } else {
                        pin_net.clone()
                    };
                    out.push(issue(
                        "paridade",
                        "paridade_rede",
                        true,
                        format!(
                            "{}.{}: rede do pad «{}» difere do esquema «{}»",
                            f.reference,
                            p.number,
                            net_text(&p.net),
                            net_text(pin_net)
                        ),
                        x,
                        y,
                        vec![f.reference.clone()],
                        net,
                        flayer.clone(),
                    ));
                }
            }

            if f.value != c.value {
                out.push(issue(
                    "paridade",
                    "paridade_valor",
                    false,
                    format!(
                        "{}: valor na placa «{}» diverge do esquema «{}»",
                        f.reference, f.value, c.value
                    ),
                    f.x,
                    f.y,
                    vec![f.reference.clone()],
                    String::new(),
                    flayer,
                ));
            }
        }

        out
    }

    pub fn parity_report(&self, s: &Schematic) -> DrcReport {
        DrcReport::from_violations(self.parity(s))
    }
}

/// Live check while routing: would this 45° path (same net, layer and width)
/// touch or crowd another net? Returns an anchor and a short reason.
pub fn segment_conflict(
    pcb: &Pcb,
    path: &[(f32, f32)],
    net: &str,
    layer: Layer,
    width: f32,
    rules: &DrcRules,
) -> Option<(f32, f32, String)> {
    if path.len() < 2 {
        return None;
    }
    let clearance = rules.clearance.max(0.0);
    let edge = rules.edge_clearance.max(0.0);
    if width < rules.min_track_width {
        let p = path[0];
        return Some((
            p.0,
            p.1,
            format!(
                "largura {:.2} mm < mínimo {:.2} mm",
                width, rules.min_track_width
            ),
        ));
    }
    for seg in path.windows(2) {
        let (a, b) = (seg[0], seg[1]);
        if dist(a, b) < 1e-4 {
            continue;
        }
        let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        for p in [a, b] {
            if p.0 < 0.0 || p.1 < 0.0 || p.0 > pcb.width || p.1 > pcb.height {
                return Some((
                    mid.0,
                    mid.1,
                    format!("fora da placa ({:.1}, {:.1} mm)", p.0, p.1),
                ));
            }
        }
        if edge > 0.0 {
            let d =
                a.0.min(a.1)
                    .min(b.0)
                    .min(b.1)
                    .min(pcb.width - a.0)
                    .min(pcb.width - b.0)
                    .min(pcb.height - a.1)
                    .min(pcb.height - b.1)
                    - width / 2.0;
            if d < edge {
                return Some((
                    mid.0,
                    mid.1,
                    format!(
                        "trilha a {:.2} mm da borda (mínimo {:.2} mm)",
                        d.max(0.0),
                        edge
                    ),
                ));
            }
        }
        for f in &pcb.footprints {
            for p in &f.pads {
                if !net.is_empty() && p.net == net {
                    continue;
                }
                if net.is_empty() && p.net.is_empty() {
                    continue;
                }
                let pad = PadBox::new(f, p);
                let d = pad_seg_distance(&pad, a, b) - width / 2.0;
                if d <= EPS {
                    return Some((
                        pad.cx,
                        pad.cy,
                        format!(
                            "curto com {}.{} ({})",
                            f.reference,
                            p.number,
                            if p.net.is_empty() { "sem rede" } else { &p.net }
                        ),
                    ));
                }
                if d < clearance {
                    return Some((
                        mid.0,
                        mid.1,
                        format!(
                            "muito perto de {}.{}: {:.2} < {:.2} mm",
                            f.reference,
                            p.number,
                            d.max(0.0),
                            clearance
                        ),
                    ));
                }
            }
        }
        for (i, t) in pcb.tracks.iter().enumerate() {
            if t.layer != layer {
                continue;
            }
            if !net.is_empty() && t.net == net {
                continue;
            }
            if net.is_empty() && t.net.is_empty() {
                continue;
            }
            let d = seg_seg(a, b, t.a, t.b) - (width + t.width) / 2.0;
            if d <= EPS {
                return Some((
                    mid.0,
                    mid.1,
                    format!(
                        "curto com trilha {} ({})",
                        i + 1,
                        if t.net.is_empty() { "sem rede" } else { &t.net }
                    ),
                ));
            }
            if d < clearance {
                return Some((
                    mid.0,
                    mid.1,
                    format!(
                        "trilha {} perto demais ({:.2} < {:.2} mm)",
                        i + 1,
                        d.max(0.0),
                        clearance
                    ),
                ));
            }
        }
        for (i, v) in pcb.vias.iter().enumerate() {
            if !net.is_empty() && v.net == net {
                continue;
            }
            if net.is_empty() && v.net.is_empty() {
                continue;
            }
            let d = seg_point((v.x, v.y), a, b) - width / 2.0 - v.size / 2.0;
            if d <= EPS {
                return Some((
                    v.x,
                    v.y,
                    format!(
                        "curto com via {} ({})",
                        i + 1,
                        if v.net.is_empty() { "sem rede" } else { &v.net }
                    ),
                ));
            }
            if d < clearance {
                return Some((
                    mid.0,
                    mid.1,
                    format!(
                        "via {} perto demais ({:.2} < {:.2} mm)",
                        i + 1,
                        d.max(0.0),
                        clearance
                    ),
                ));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad_board() -> Pcb {
        let mut p = Pcb::new("regras", 60.0, 60.0);
        p.footprints.push(Footprint {
            reference: "R1".into(),
            value: "1k".into(),
            x: 20.0,
            y: 20.0,
            rotation: 0,
            pads: vec![
                Pad::smd("1", "A", -2.0, 0.0, 1.2, 1.2, false),
                Pad::smd("2", "B", 2.0, 0.0, 1.2, 1.2, false),
            ],
        });
        p
    }

    #[test]
    fn drc_preserva_largura_pad_minimo_borda_e_via() {
        let mut p = pad_board();
        p.tracks.push(Track {
            a: (5.0, 40.0),
            b: (40.0, 40.0),
            width: 0.15,
            layer: Layer::Top,
            net: "A".into(),
        });
        let mut rules = DrcRules::default();
        rules.min_track_width = 0.1;
        assert_eq!(p.drc_report(&rules).count("largura_trilha"), 0);
        rules.min_track_width = 0.2;
        let report = p.drc_report(&rules);
        assert_eq!(report.count("largura_trilha"), 1);
        assert!(report
            .violations
            .iter()
            .any(|v| v.text.contains("mais estreita")));

        // pad too small
        p.footprints[0].pads[0].w = 0.4;
        rules = DrcRules::default();
        rules.min_pad_size = 0.3;
        assert_eq!(p.drc_report(&rules).count("pad_tamanho"), 0);
        rules.min_pad_size = 0.5;
        let report = p.drc_report(&rules);
        assert_eq!(report.count("pad_tamanho"), 1);
        assert!(report.violations.iter().any(|v| v.text.contains("R1")));

        // edge margin
        let mut p = pad_board();
        let mut rules = DrcRules::default();
        rules.edge_clearance = 0.5;
        p.footprints[0].x = 2.7;
        let report = p.drc_report(&rules);
        assert_eq!(report.count("borda"), 1, "{:?}", report.violations);
        p.footprints[0].x = 20.0;
        p.tracks.push(Track {
            a: (20.0, 0.5),
            b: (40.0, 0.5),
            width: 0.3,
            layer: Layer::Top,
            net: "A".into(),
        });
        assert_eq!(p.drc_report(&rules).count("borda"), 1);
        p.vias.push(Via {
            x: 59.6,
            y: 30.0,
            size: 0.8,
            drill: 0.4,
            net: "A".into(),
        });
        assert_eq!(p.drc_report(&rules).count("borda"), 2);

        // via ring
        let mut p = pad_board();
        p.vias.push(Via {
            x: 30.0,
            y: 30.0,
            size: 0.8,
            drill: 0.5,
            net: "A".into(),
        });
        let mut rules = DrcRules::default();
        rules.min_annular_ring = 0.2;
        assert_eq!(p.drc_report(&rules).count("via_anel"), 1);
    }

    #[test]
    fn drc_clearance_exato_com_pad_girado_e_curto_sem_duplicar() {
        let mut p = Pcb::new("rot", 60.0, 60.0);
        let mut pad = Pad::smd("1", "A", 0.0, 0.0, 1.0, 3.0, false);
        pad.rotation = 90.0;
        p.footprints.push(Footprint {
            reference: "R1".into(),
            value: "1k".into(),
            x: 30.0,
            y: 34.0,
            rotation: 0,
            pads: vec![pad],
        });
        // pad girado 90°: caixa no mundo 3 mm (x) × 1 mm (y), y em [33.5, 34.5]
        let mut track = Track {
            a: (25.0, 35.5),
            b: (35.0, 35.5),
            width: 0.2,
            layer: Layer::Top,
            net: "B".into(),
        };
        p.tracks.push(track.clone());
        let report = p.drc_report(&DrcRules::default());
        assert_eq!(
            report.count("clearance_trilha_pad"),
            0,
            "{:?}",
            report.violations
        );
        assert_eq!(report.count("curto"), 0);

        // 0.2 mm entre centelha e face do pad, menos 0.1 de meia-largura: folga 0.1
        track.a.1 = 34.7;
        track.b.1 = 34.7;
        p.tracks[0] = track;
        let report = p.drc_report(&DrcRules::default());
        assert_eq!(
            report.count("clearance_trilha_pad"),
            1,
            "{:?}",
            report.violations
        );
        assert_eq!(report.count("curto"), 0);
        assert!(report
            .violations
            .iter()
            .any(|v| v.rule == "clearance_trilha_pad"
                && v.text.contains("trilha 1 perto do pad 1 de R1")
                && v.refs == vec!["R1".to_string()]));

        // encostando: vira curto, não clearance
        p.tracks[0].a.1 = 34.6;
        p.tracks[0].b.1 = 34.6;
        let report = p.drc_report(&DrcRules::default());
        assert_eq!(report.count("curto"), 1, "{:?}", report.violations);
        assert_eq!(report.count("clearance_trilha_pad"), 0);
        let curto = report
            .violations
            .iter()
            .find(|v| v.rule == "curto")
            .unwrap();
        assert!(curto.error);
        assert!(curto.text.contains("curto"));
        assert!(curto.text.contains("R1"));
        assert_eq!(curto.side, "placa");
    }

    #[test]
    fn drc_furo_invalido_em_pad_tht() {
        let mut p = pad_board();
        let mut pad = Pad::smd("3", "C", 8.0, 0.0, 1.6, 1.6, false);
        pad.kind = PadKind::ThruHole;
        pad.drill = 0.0;
        p.footprints[0].pads.push(pad);
        let report = p.drc_report(&DrcRules::default());
        assert_eq!(report.count("furo"), 1, "{:?}", report.violations);
        assert!(report
            .violations
            .iter()
            .any(|v| v.text.contains("furo inválido")));
        p.footprints[0].pads[2].drill = 0.8;
        assert_eq!(p.drc_report(&DrcRules::default()).count("furo"), 0);
    }

    #[test]
    fn drc_conexoes_abertas_somem_com_a_rota() {
        let mut p = Pcb::new("aberta", 60.0, 60.0);
        p.footprints.push(Footprint {
            reference: "R1".into(),
            value: "1k".into(),
            x: 10.0,
            y: 10.0,
            rotation: 0,
            pads: vec![
                Pad::smd("1", "A", -3.0, 0.0, 1.8, 1.8, false),
                Pad::smd("2", "B", 3.0, 0.0, 1.8, 1.8, false),
            ],
        });
        p.footprints.push(Footprint {
            reference: "R2".into(),
            value: "1k".into(),
            x: 30.0,
            y: 10.0,
            rotation: 0,
            pads: vec![
                Pad::smd("1", "A", -3.0, 0.0, 1.8, 1.8, false),
                Pad::smd("2", "B", 3.0, 0.0, 1.8, 1.8, false),
            ],
        });
        let report = p.drc_report(&DrcRules::default());
        assert_eq!(
            report.count("conexoes_abertas"),
            2,
            "{:?}",
            report.violations
        );
        assert_eq!(report.count("ratsnest"), 0);
        let air = report
            .violations
            .iter()
            .find(|v| v.rule == "conexoes_abertas")
            .unwrap();
        assert!(!air.error);
        assert_eq!(air.side, "placa");
        assert!(air.text.contains("conexão ainda sem trilha"));
        assert!(air.refs.contains(&"R1".to_string()));
        assert!(air.refs.contains(&"R2".to_string()));

        // liga a rede A por cima (sem cruzar a rede B)
        let segs_a = [
            ((7.0, 10.0), (7.0, 30.0)),
            ((7.0, 30.0), (27.0, 30.0)),
            ((27.0, 30.0), (27.0, 10.0)),
        ];
        for (a, b) in segs_a {
            p.tracks.push(Track {
                a,
                b,
                width: 0.25,
                layer: Layer::Top,
                net: "A".into(),
            });
        }
        let report = p.drc_report(&DrcRules::default());
        assert_eq!(
            report.count("conexoes_abertas"),
            1,
            "{:?}",
            report.violations
        );
        let air = report
            .violations
            .iter()
            .find(|v| v.rule == "conexoes_abertas")
            .unwrap();
        assert_eq!(air.net, "B");

        // liga a rede B por baixo
        let segs_b = [
            ((13.0, 10.0), (13.0, 5.0)),
            ((13.0, 5.0), (33.0, 5.0)),
            ((33.0, 5.0), (33.0, 10.0)),
        ];
        for (a, b) in segs_b {
            p.tracks.push(Track {
                a,
                b,
                width: 0.25,
                layer: Layer::Top,
                net: "B".into(),
            });
        }
        let report = p.drc_report(&DrcRules::default());
        assert_eq!(
            report.count("conexoes_abertas"),
            0,
            "{:?}",
            report.violations
        );
        assert_eq!(report.count("curto"), 0, "{:?}", report.violations);
    }

    #[test]
    fn drc_clearances_de_via_com_trilha_pad_e_via() {
        let mut p = Pcb::new("vias", 60.0, 60.0);
        p.footprints.push(Footprint {
            reference: "R1".into(),
            value: "1k".into(),
            x: 20.0,
            y: 20.0,
            rotation: 0,
            pads: vec![Pad::smd("1", "A", 0.0, 0.0, 1.0, 1.0, false)],
        });
        p.tracks.push(Track {
            a: (5.0, 10.0),
            b: (10.0, 10.0),
            width: 0.2,
            layer: Layer::Top,
            net: "B".into(),
        });
        p.vias.push(Via {
            x: 12.0,
            y: 10.0,
            size: 0.8,
            drill: 0.4,
            net: "C".into(),
        });
        p.vias.push(Via {
            x: 13.0,
            y: 10.0,
            size: 0.8,
            drill: 0.4,
            net: "D".into(),
        });
        let mut rules = DrcRules::default();
        rules.clearance = 0.5;
        let report = p.drc_report(&rules);
        // trilha termina em 10, via em 12: centro 2 - 0.1 - 0.4 = 1.5 > 0.5
        assert_eq!(
            report.count("clearance_trilha_via"),
            0,
            "{:?}",
            report.violations
        );
        // vias a 1.0 mm com raios 0.4+0.4 -> folga 0.2 < 0.5
        assert_eq!(
            report.count("clearance_via_via"),
            1,
            "{:?}",
            report.violations
        );
        // via 1 e pad A: distância ~sqrt(8^2+10^2) longe
        assert_eq!(report.count("clearance_via_pad"), 0);
        p.vias[0].x = 20.0;
        p.vias[0].y = 21.0;
        // centro a 1.0 do pad 1x1: distância ao retângulo 0.5 - raio 0.4 = 0.1
        let report = p.drc_report(&rules);
        assert_eq!(
            report.count("clearance_via_pad"),
            1,
            "{:?}",
            report.violations
        );
    }

    #[test]
    fn erc_demo_limpo_e_regras_basicas() {
        let demo = Schematic::add_demo();
        let r = demo.erc_report();
        assert_eq!(r.errors(), 0, "{:?}", r.violations);
        assert_eq!(r.warnings(), 0, "{:?}", r.violations);

        // referência duplicada
        let mut s = Schematic::default();
        s.add(Symbol::Resistor, 10.0, 10.0);
        s.add(Symbol::Resistor, 30.0, 10.0);
        s.comps[1].reference = "R1".into();
        let e = s.erc();
        assert!(e.iter().any(|v| v.rule == "ref_duplicada"
            && v.error
            && v.side == "esquema"
            && v.text.contains("referência duplicada (2 componentes)")
            && v.refs == vec!["R1".to_string()]));

        // pino solto (incluindo terra)
        let mut s = Schematic::default();
        s.add(Symbol::Resistor, 20.0, 20.0);
        s.add(Symbol::Ground, 40.0, 20.0);
        let e = s.erc();
        assert!(e.iter().any(|v| v.rule == "pino_solto"
            && v.error
            && v.text == "R1.1 não conectado"
            && v.side == "esquema"));
        assert!(e
            .iter()
            .any(|v| v.rule == "pino_solto" && v.text == "GND1.1 não conectado"));
        assert_eq!(e.iter().filter(|v| v.rule == "pino_solto").count(), 3);

        // fio solto e rótulo solto
        let mut s = Schematic::default();
        s.add(Symbol::Resistor, 20.0, 20.0); // pinos em (15,20) e (25,20)
        s.wires.push(Wire {
            a: (15.0, 20.0),
            b: (15.0, 10.0),
        });
        s.labels.push(Label {
            text: "X".into(),
            x: 50.0,
            y: 50.0,
        });
        let e = s.erc();
        let fio = e.iter().find(|v| v.rule == "fio_solto").expect("fio solto");
        assert!(!fio.error);
        assert!(fio.text.contains("extremidade solta"));
        assert_eq!(e.iter().filter(|v| v.rule == "fio_solto").count(), 1);
        let rot = e
            .iter()
            .find(|v| v.rule == "rotulo_solto")
            .expect("rótulo solto");
        assert!(!rot.error);
        assert!(rot.text.contains("X"));
    }

    #[test]
    fn erc_conflito_de_driver_e_rede_sem_driver() {
        let mut s = Schematic::default();
        let v1 = s.add(Symbol::Source, 10.0, 10.0);
        let v2 = s.add(Symbol::Source, 30.0, 10.0);
        // pin1 dos dois sources em (10,4) e (30,4)
        let p1 = s.comps[v1].pins()[0];
        let p2 = s.comps[v2].pins()[0];
        s.wires.push(Wire {
            a: (p1.1, p1.2),
            b: (p2.1, p2.2),
        });
        let e = s.erc();
        let c = e
            .iter()
            .find(|v| v.rule == "conflito_de_driver")
            .expect("conflito");
        assert!(c.error);
        assert!(c.refs.contains(&"V1".to_string()));
        assert!(c.refs.contains(&"V2".to_string()));
        assert_eq!(
            e.iter().filter(|v| v.rule == "conflito_de_driver").count(),
            1
        );

        let mut s = Schematic::default();
        let j = s.add(Symbol::Connector, 10.0, 10.0);
        let r = s.add(Symbol::Resistor, 30.0, 10.0);
        let jp = s.comps[j].pins()[0];
        let rp = s.comps[r].pins()[0];
        s.wires.push(Wire {
            a: (jp.1, jp.2),
            b: (rp.1, rp.2),
        });
        let e = s.erc();
        let w = e
            .iter()
            .find(|v| v.rule == "rede_sem_driver")
            .expect("rede sem driver");
        assert!(!w.error);
        assert!(w.refs.contains(&"J1".to_string()));
        assert!(w.side == "esquema");
    }

    #[test]
    fn paridade_faltando_extra_rede_e_valor() {
        let mut s = Schematic::default();
        let r = s.add(Symbol::Resistor, 20.0, 20.0);
        s.comps[r].value = "1k".into();
        s.labels.push(Label {
            text: "A".into(),
            x: 15.0,
            y: 20.0,
        });
        s.labels.push(Label {
            text: "B".into(),
            x: 25.0,
            y: 20.0,
        });
        let mut p = Pcb::new("par", 60.0, 60.0);
        p.update_from_schematic(&s);
        assert!(p.parity(&s).is_empty(), "{:?}", p.parity(&s));

        // rede divergente
        p.footprints[0].pads[0].net = "B".into();
        let e = p.parity(&s);
        let rede = e
            .iter()
            .find(|v| v.rule == "paridade_rede")
            .expect("rede divergente");
        assert!(rede.error);
        assert_eq!(rede.side, "paridade");
        assert_eq!(rede.refs, vec!["R1".to_string()]);
        assert!(rede.text.contains("R1.1"));
        assert_eq!(p.parity_report(&s).count("paridade_rede"), 1);

        // valor divergente
        p.footprints[0].pads[0].net = "A".into();
        p.footprints[0].value = "2k".into();
        let e = p.parity(&s);
        assert!(e
            .iter()
            .any(|v| v.rule == "paridade_valor" && !v.error && v.text.contains("2k")));

        // pega fora do esquema
        p.footprints.push(Footprint {
            reference: "J9".into(),
            value: "2P".into(),
            x: 50.0,
            y: 50.0,
            rotation: 0,
            pads: vec![Pad::smd("1", "", 0.0, 0.0, 1.6, 1.6, false)],
        });
        let e = p.parity(&s);
        let extra = e
            .iter()
            .find(|v| v.rule == "paridade_extra")
            .expect("extra");
        assert!(!extra.error);
        assert_eq!(extra.text, "J9: pegada fora do esquema (mantida)");

        // componente do esquema sem pegada
        let mut s2 = Schematic::default();
        s2.add(Symbol::Resistor, 20.0, 20.0);
        let empty = Pcb::new("vazia", 60.0, 60.0);
        let e = empty.parity(&s2);
        let sem = e
            .iter()
            .find(|v| v.rule == "paridade_sem_pegada")
            .expect("sem pegada");
        assert!(sem.error);
        assert_eq!(sem.text, "R1: componente do esquema sem pegada na placa");
        assert_eq!(sem.x, 20.0);
        assert_eq!(sem.y, 20.0);
    }

    #[test]
    fn exclusoes_com_comentario_escondem_so_o_achado_casado() {
        let mut p = pad_board();
        p.tracks.push(Track {
            a: (10.0, 45.0),
            b: (20.0, 45.0),
            width: 0.08,
            layer: Layer::Top,
            net: "A".into(),
        });
        let mut rules = DrcRules::default();
        rules.min_track_width = 0.25;
        let base = p.drc_report(&rules);
        let n = base.count("largura_trilha");
        assert!(n >= 1, "{:?}", base.violations);

        // blank exclusion never hides anything
        rules.exclusions.push(DrcExclusion::default());
        assert_eq!(p.drc_report(&rules).count("largura_trilha"), n);

        // matching rule + net + text substring hides only that finding
        rules.exclusions.clear();
        rules.exclusions.push(DrcExclusion {
            rule: "largura_trilha".into(),
            side: "placa".into(),
            net: "A".into(),
            refs: Vec::new(),
            text: "estreita".into(),
            comment: "trilha curta de teste".into(),
        });
        let filtered = p.drc_report(&rules);
        assert_eq!(
            filtered.count("largura_trilha"),
            0,
            "{:?}",
            filtered.violations
        );
        assert_eq!(
            rules.exclusions[0]
                .describe()
                .contains("regra largura_trilha"),
            true
        );
        assert!(!DrcExclusion::default().matches(&base.violations[0]));

        // a different rule or net does not match
        let wrong = DrcExclusion {
            rule: "borda".into(),
            side: "placa".into(),
            net: "A".into(),
            refs: Vec::new(),
            text: String::new(),
            comment: "não casa".into(),
        };
        assert!(!wrong.matches(&base.violations[0]));

        // exclusions persist in drc-regras.json (and old files still load)
        let d = tempfile::tempdir().unwrap();
        rules.save(d.path(), DrcRules::rel()).unwrap();
        let back = DrcRules::load(d.path(), DrcRules::rel()).unwrap();
        assert_eq!(back.exclusions, rules.exclusions);
        std::fs::write(d.path().join(DrcRules::rel()), r#"{"clearance": 0.3}"#).unwrap();
        let old = DrcRules::load(d.path(), DrcRules::rel()).unwrap();
        assert!(old.exclusions.is_empty());

        let erc = DrcReport::from_violations(Vec::new());
        let parity = DrcReport::from_violations(Vec::new());
        let md = report_markdown("placa-teste", &erc, &p.drc_report(&rules), &parity, &rules);
        assert!(
            md.contains("# relatório de verificação — placa-teste"),
            "{md}"
        );
        assert!(md.contains("placa (DRC)"), "{md}");
        assert!(md.contains("exclusões ativas"), "{md}");
        assert!(md.contains("trilha curta de teste"), "{md}");
    }

    #[test]
    fn corrigir_aplica_fix_estruturado_e_limpa_o_achado() {
        let mut p = pad_board();
        p.footprints[0].pads[0].w = 0.3;
        p.footprints[0].pads[0].h = 0.3;
        p.tracks.push(Track {
            a: (10.0, 45.0),
            b: (20.0, 45.0),
            width: 0.08,
            layer: Layer::Top,
            net: "A".into(),
        });
        p.vias.push(Via {
            x: 30.0,
            y: 30.0,
            size: 0.4,
            drill: 0.15,
            net: "A".into(),
        });
        let mut rules = DrcRules::default();
        rules.min_track_width = 0.25;
        let report = p.drc_report(&rules);
        let track = report
            .violations
            .iter()
            .find(|e| e.rule == "largura_trilha")
            .unwrap();
        assert!(matches!(track.fix, Some(DrcFix::TrackWidth { .. })));
        assert!(apply_fix(&mut p, track.fix.as_ref().unwrap()));
        let pad = report
            .violations
            .iter()
            .find(|e| e.rule == "pad_tamanho")
            .unwrap();
        assert!(matches!(pad.fix, Some(DrcFix::PadSize { .. })));
        assert!(apply_fix(&mut p, pad.fix.as_ref().unwrap()));
        let vs = report
            .violations
            .iter()
            .find(|e| e.rule == "via_tamanho")
            .unwrap();
        assert!(apply_fix(&mut p, vs.fix.as_ref().unwrap()));
        let vd = report
            .violations
            .iter()
            .find(|e| e.rule == "via_furo")
            .unwrap();
        assert!(apply_fix(&mut p, vd.fix.as_ref().unwrap()));
        let after = p.drc_report(&rules);
        for rule in ["largura_trilha", "pad_tamanho", "via_tamanho", "via_furo"] {
            assert_eq!(after.count(rule), 0, "{rule}: {:?}", after.violations);
        }
        // stale targets are refused safely
        assert!(!apply_fix(
            &mut p,
            &DrcFix::TrackWidth {
                track: 99,
                width: 0.2
            }
        ));
        assert!(!apply_fix(
            &mut p,
            &DrcFix::PadSize {
                footprint: 99,
                pad: 0,
                w: 1.0,
                h: 1.0
            }
        ));
    }

    #[test]
    fn furo_furo_acusa_furos_proximos_e_respeita_o_minimo() {
        let mut p = Pcb::new("furos", 40.0, 40.0);
        p.vias.push(Via {
            x: 10.0,
            y: 10.0,
            size: 0.8,
            drill: 0.4,
            net: "A".into(),
        });
        p.vias.push(Via {
            x: 10.5,
            y: 10.0,
            size: 0.8,
            drill: 0.4,
            net: "A".into(),
        });
        let rules = DrcRules::default();
        let rep = p.drc_report(&rules);
        assert_eq!(rep.count("furo_furo"), 1, "{:?}", rep.violations);
        let e = rep
            .violations
            .iter()
            .find(|e| e.rule == "furo_furo")
            .unwrap();
        assert!(
            e.text.contains("via 1") && e.text.contains("via 2"),
            "{}",
            e.text
        );
        assert!(e.fix.is_none());
        let mut loose = rules.clone();
        loose.min_hole_clearance = 0.05;
        assert_eq!(p.drc_report(&loose).count("furo_furo"), 0);
        // far apart: clean; a THT pad hole also participates
        let mut q = Pcb::new("furos", 50.0, 50.0);
        q.vias.push(Via {
            x: 10.0,
            y: 10.0,
            size: 0.8,
            drill: 0.4,
            net: "A".into(),
        });
        q.footprints.push(Footprint {
            reference: "J1".into(),
            value: "conn".into(),
            x: 10.5,
            y: 10.0,
            rotation: 0,
            pads: vec![Pad {
                number: "1".into(),
                net: "A".into(),
                w: 1.2,
                h: 1.2,
                round: true,
                kind: PadKind::ThruHole,
                drill: 0.6,
                ..Pad::default()
            }],
        });
        let rep2 = q.drc_report(&rules);
        let e2 = rep2
            .violations
            .iter()
            .find(|e| e.rule == "furo_furo")
            .expect("via e pad THT próximos");
        assert!(
            e2.text.contains("via 1") && e2.text.contains("J1.1"),
            "{}",
            e2.text
        );
        assert_eq!(e2.refs, vec!["J1".to_string()]);
        // label and summary
        assert_eq!(rule_label("furo_furo"), "clearance furo-furo");
        assert!(report_markdown(
            "x",
            &DrcReport::default(),
            &rep,
            &DrcReport::default(),
            &rules
        )
        .contains("furo-furo"));
    }

    #[test]
    fn resumo_e_rotulos_de_regras() {
        let p = pad_board();
        let report = p.drc_report(&DrcRules::default());
        let s = CheckSummary::from_report(&report);
        assert_eq!(s.total, 0);
        assert_eq!(s.errors, 0);
        assert_eq!(s.warnings, 0);
        let v = vec![
            issue(
                "placa",
                "curto",
                true,
                String::new(),
                0.0,
                0.0,
                Vec::new(),
                String::new(),
                String::new(),
            ),
            issue(
                "placa",
                "conexoes_abertas",
                false,
                String::new(),
                0.0,
                0.0,
                Vec::new(),
                String::new(),
                String::new(),
            ),
        ];
        let s = CheckSummary::from_errors(&v);
        assert_eq!((s.errors, s.warnings, s.total), (1, 1, 2));
        assert_eq!(rule_label("curto"), "curto-circuito");
        assert_eq!(rule_label("conexoes_abertas"), "conexões abertas");
        assert_eq!(rule_label("nao_existe"), "outra regra");
    }
}
