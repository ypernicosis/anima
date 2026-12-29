//! **Techne EDA** — a área de design de PCB do dev studio: três palcos
//! (esquema, placa, montagem), inspetor com abas, biblioteca e simulação em
//! drawers, folha de fabricação, bancada multipainel, busca unificada (⌘K) e
//! verificação que leva ao problema.

use super::*;
use crate::icons;
use crate::kit;
use crate::studios::chrome;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use techne_core::eda::checks::CheckSummary;
use techne_core::eda::{
    connect, fab, kicad, sim, DrcExclusion, Footprint, Pad, PadKind, RuleSeverity, SyncReport,
};

// ── cores do canvas (conteúdo; o cromo usa só a paleta) ────────────────────
// Cores de canvas são independentes do tema: contraste sobre o verde escuro
// da placa vale tanto no tema claro quanto no escuro.
fn canvas_ref() -> Color32 {
    Color32::from_rgb(0xea, 0xe4, 0xd5)
}
fn canvas_selected() -> Color32 {
    Color32::from_rgb(0xff, 0xd1, 0x66)
}
fn canvas_airwire() -> Color32 {
    Color32::from_rgb(0xa8, 0xcf, 0xd9)
}
fn canvas_outline() -> Color32 {
    Color32::from_rgb(0xb8, 0xc2, 0xb4)
}
fn canvas_dark() -> Color32 {
    Color32::from_rgb(0x0c, 0x15, 0x17)
}
fn canvas_sch_wire() -> Color32 {
    Color32::from_rgb(0x8f, 0xb8, 0xa8)
}
fn canvas_label() -> Color32 {
    Color32::from_rgb(0x9b, 0xd3, 0xea)
}
fn canvas_error() -> Color32 {
    Color32::from_rgb(0xff, 0x7b, 0x72)
}
fn canvas_ok() -> Color32 {
    Color32::from_rgb(0x6f, 0xd0, 0x9b)
}
fn board_bg() -> Color32 {
    Color32::from_rgb(0x0f, 0x3d, 0x2e)
}
fn copper_top() -> Color32 {
    Color32::from_rgb(0xc9, 0xa2, 0x27)
}
fn copper_bottom() -> Color32 {
    Color32::from_rgb(0x60, 0x90, 0xd0)
}
fn pad_color() -> Color32 {
    Color32::from_rgb(0xd9, 0xd4, 0xc5)
}
fn pad_bottom_color() -> Color32 {
    Color32::from_rgb(0xa9, 0xbe, 0xd2)
}
/// Text-safe warning tone for UI chrome (≥ 4.5:1 on both themes).
fn ui_warn(p: Palette) -> Color32 {
    if p.dark {
        Color32::from_rgb(0xe6, 0xb0, 0x52)
    } else {
        Color32::from_rgb(0x86, 0x55, 0x0f)
    }
}
/// Text-safe success tone for UI chrome (≥ 4.5:1 on both themes).
fn ui_ok(p: Palette) -> Color32 {
    if p.dark {
        Color32::from_rgb(0x74, 0xd3, 0xa1)
    } else {
        Color32::from_rgb(0x23, 0x66, 0x49)
    }
}
/// Color used by the Gerber viewer for one layer kind.
fn gerber_color(kind: &str) -> Color32 {
    match kind {
        "copper_top" => copper_top(),
        "copper_bottom" => copper_bottom(),
        "mask_top" => Color32::from_rgb(0x6f, 0x8f, 0x5a),
        "mask_bottom" => Color32::from_rgb(0x4f, 0x6f, 0x8a),
        "edge" => Color32::from_rgb(0xd9, 0xd4, 0xc5),
        "silk_top" => Color32::from_rgb(0xe8, 0xe2, 0xd0),
        "silk_bottom" => Color32::from_rgb(0xb9, 0xb4, 0xa6),
        _ => Color32::from_rgb(0x90, 0x90, 0x90),
    }
}

// ── grade, ímã e constantes de interação ────────────────────────────────────
/// Visual grid and snap step on the board (documented in PCB.md/status bar).
const BOARD_GRID: f32 = 1.25;
/// Fine snap when Shift is held during a board drag.
const BOARD_FINE_GRID: f32 = 0.25;
/// Grid step of the schematic wires/labels/components.
const SCH_GRID: f32 = 2.5;
/// Screen radius (px) of the schematic pin magnet.
const PIN_SNAP_PX: f32 = 8.0;
/// Palette result cap (after ranking, never before).
const PALETTE_LIMIT: usize = 40;

fn snap_step(v: f32, step: f32) -> f32 {
    (v / step).round() * step
}

fn board_snap(v: f32, fine: bool) -> f32 {
    snap_step(v, if fine { BOARD_FINE_GRID } else { BOARD_GRID })
}

fn clamp_inspector_w(w: f32) -> f32 {
    w.clamp(260.0, 420.0)
}

// ── teclado: dispatcher puro e Esc em dois estágios ─────────────────────────
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PcbKey {
    Cancel,
    Palette,
    Preview,
    Undo,
    Redo,
    Save,
    Sync,
    Library,
    SimToggle,
    ChecksToggle,
    ToggleInspector,
}

/// Pure global-key classifier (no egui state): text/popup guards are applied
/// by the caller before consulting it. `⌘` on macOS and Ctrl elsewhere both
/// map to `mods.command || mods.ctrl`.
fn pcb_key_action(key: egui::Key, mods: egui::Modifiers, stage: PlacaView) -> Option<PcbKey> {
    let cmd = mods.command || mods.ctrl;
    let plain = !(mods.command || mods.ctrl || mods.alt || mods.shift);
    match key {
        egui::Key::P if cmd && mods.shift && !mods.alt => Some(PcbKey::Preview),
        egui::Key::K | egui::Key::P if cmd && !mods.shift && !mods.alt => Some(PcbKey::Palette),
        egui::Key::Z if cmd && mods.shift => Some(PcbKey::Redo),
        egui::Key::Z if cmd && !mods.shift => Some(PcbKey::Undo),
        egui::Key::S if cmd && !mods.shift && !mods.alt => Some(PcbKey::Save),
        egui::Key::Backslash if cmd && !mods.shift && !mods.alt => Some(PcbKey::ToggleInspector),
        egui::Key::F8 if plain => Some(PcbKey::Sync),
        egui::Key::B if plain => Some(PcbKey::Library),
        egui::Key::F6 if plain && stage == PlacaView::Esquema => Some(PcbKey::SimToggle),
        egui::Key::C if mods.alt && !mods.command && !mods.ctrl && !mods.shift => {
            Some(PcbKey::ChecksToggle)
        }
        egui::Key::Escape if plain => Some(PcbKey::Cancel),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EscAction {
    CancelRoute,
    CancelWire,
    DisarmFootprint,
    ToolToSelect,
    ClearSelection,
    ClearFinding,
    CloseSim,
    CloseLibrary,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct EscState {
    route_active: bool,
    wire_active: bool,
    arm_fp: bool,
    stage_tool_active: bool,
    selection: bool,
    finding: bool,
    sim_open: bool,
    library_open: bool,
}

/// Two-stage Esc precedence: gesture → tool/arm → selection → finding → drawers.
/// Library only closes when the stage has nothing left to cancel.
fn pcb_esc_action(s: &EscState) -> EscAction {
    if s.route_active {
        EscAction::CancelRoute
    } else if s.wire_active {
        EscAction::CancelWire
    } else if s.arm_fp {
        EscAction::DisarmFootprint
    } else if s.stage_tool_active {
        EscAction::ToolToSelect
    } else if s.selection {
        EscAction::ClearSelection
    } else if s.finding {
        EscAction::ClearFinding
    } else if s.sim_open {
        EscAction::CloseSim
    } else if s.library_open {
        EscAction::CloseLibrary
    } else {
        EscAction::None
    }
}

/// Responsive sheet size: desired size clamped to the viewport with a 16 px
/// margin (never larger than the screen; keeps a minimal legible size).
fn sheet_rect(screen: Rect, desired: [f32; 2], min: [f32; 2]) -> [f32; 2] {
    let margin = 16.0_f32;
    let max_w = (screen.width() - margin * 2.0).max(120.0);
    let max_h = (screen.height() - margin * 2.0).max(120.0);
    let w = desired[0]
        .min(max_w)
        .max(min[0].min(max_w).min(screen.width()));
    let h = desired[1]
        .min(max_h)
        .max(min[1].min(max_h).min(screen.height()));
    [w, h]
}

fn sheet_size(ctx: &egui::Context, desired_w: f32, desired_h: f32) -> [f32; 2] {
    sheet_rect(ctx.content_rect(), [desired_w, desired_h], [300.0, 220.0])
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PinSnap {
    x: f32,
    y: f32,
    pin: u8,
    comp: usize,
    dist: f32,
}

/// Nearest schematic pin in screen space (priority target for wire/label/place).
/// `tol_world = PIN_SNAP_PX / scale`; returns the exact pin coordinate.
fn pin_snap(s: &Schematic, x: f32, y: f32, tol_world: f32) -> Option<PinSnap> {
    let mut best: Option<PinSnap> = None;
    for (ci, c) in s.comps.iter().enumerate() {
        for (pin, px, py) in c.pins() {
            let d = dist2((x, y), (px, py));
            if d <= tol_world && best.is_none_or(|b| d < b.dist) {
                best = Some(PinSnap {
                    x: px,
                    y: py,
                    pin,
                    comp: ci,
                    dist: d,
                });
            }
        }
    }
    best
}

/// Schematic snap: grid 2.5 mm, overridden by a pin within `PIN_SNAP_PX`
/// screen pixels (Shift disables the magnet and keeps the plain grid).
fn snap_sch_point(
    s: &Schematic,
    wx: f32,
    wy: f32,
    scale: f32,
    ignore_magnet: bool,
) -> ((f32, f32), Option<PinSnap>) {
    let grid = (snap_step(wx, SCH_GRID), snap_step(wy, SCH_GRID));
    if ignore_magnet || scale <= 0.0 {
        return (grid, None);
    }
    match pin_snap(s, wx, wy, PIN_SNAP_PX / scale) {
        Some(pin) => ((pin.x, pin.y), Some(pin)),
        None => (grid, None),
    }
}

/// Stage body layout: rail, canvas and inspector (collapsed when `side_w == 0`).
fn stage_rects(full: Rect, status_h: f32, side_w: f32) -> (Rect, Rect, Rect, Rect) {
    let body = Rect::from_min_max(
        full.min,
        egui::pos2(full.max.x, (full.max.y - status_h).max(full.min.y + 120.0)),
    );
    let rail_w = 40.0;
    let rail = Rect::from_min_max(body.min, egui::pos2(body.min.x + rail_w, body.max.y));
    let side_w = side_w.clamp(0.0, (body.width() - rail_w - 120.0).max(0.0));
    let side_split = body.max.x - side_w;
    let side = Rect::from_min_max(egui::pos2(side_split, body.min.y), body.max);
    let canvas = Rect::from_min_max(
        egui::pos2(rail.max.x + 4.0, body.min.y),
        egui::pos2(
            (side_split - if side_w > 0.0 { 6.0 } else { 4.0 }).max(rail.max.x + 40.0),
            body.max.y,
        ),
    );
    (body, rail, canvas, side)
}

/// Inline feedback slot shared by all sheets/drawers.
fn sheet_feedback(ui: &mut egui::Ui, msg: Option<&(String, bool)>, p: Palette) {
    if let Some((text, is_error)) = msg {
        if text.trim().is_empty() {
            return;
        }
        let color = if *is_error { p.error } else { ui_ok(p) };
        egui::Frame::new()
            .fill(p.bg_secondary)
            .stroke(Stroke::new(1.0_f32, color))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!("{} {text}", if *is_error { "!" } else { "✓" }))
                        .size(10.5)
                        .color(color),
                );
            });
    }
}

/// Output file list of a fab package (12 fab_files + manifest + FABRICACAO.md).
fn fab_file_list(pcb: &Pcb, slug: &str) -> Vec<String> {
    let mut files: Vec<String> = fab::fab_files(pcb, slug)
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    files.push("manifest.json".into());
    files.push("FABRICACAO.md".into());
    files
}

fn fab_output_description(pcb: &Pcb, slug: &str) -> String {
    let files = fab_file_list(pcb, slug);
    format!(
        "pasta: Dev/fabricacao/{slug}/ — {} arquivos: Gerber X2 F.Cu, B.Cu, F.Mask, B.Mask, F.SilkS, B.SilkS, Edge.Cuts · Excellon furos.drl · .kicad_pcb · .svg · bom.csv · posicao.csv · manifest.json · FABRICACAO.md",
        files.len()
    )
}

/// Whether the Gerber package on disk matches the current board bytes.
fn package_matches_pcb(root: &Path, pcb: &Pcb, slug: &str) -> bool {
    let dir = root.join("Dev/fabricacao").join(slug);
    let files = fab::fab_files(pcb, slug);
    let mut any = false;
    for (name, bytes) in files {
        let path = dir.join(&name);
        match std::fs::read(&path) {
            Ok(old) if old == bytes => any = true,
            _ => return false,
        }
    }
    any
}

// ── câmera dos canvases ─────────────────────────────────────────────────────
fn fit_scale(rect: Rect, world_w: f32, world_h: f32, zoom: f32) -> f32 {
    (rect.width() / world_w.max(1.0)).min(rect.height() / world_h.max(1.0)) * 0.9 * zoom
}

fn world_origin(rect: Rect, world_w: f32, world_h: f32, zoom: f32, pan: Vec2) -> Pos2 {
    let s = fit_scale(rect, world_w, world_h, zoom);
    rect.center() - Vec2::new(world_w * s / 2.0, world_h * s / 2.0) + pan
}

fn to_screen(rect: Rect, w: f32, h: f32, zoom: f32, pan: Vec2, p: (f32, f32)) -> Pos2 {
    let s = fit_scale(rect, w, h, zoom);
    world_origin(rect, w, h, zoom, pan) + Vec2::new(p.0 * s, p.1 * s)
}

fn to_world(rect: Rect, w: f32, h: f32, zoom: f32, pan: Vec2, pos: Pos2) -> (f32, f32) {
    let s = fit_scale(rect, w, h, zoom);
    let o = world_origin(rect, w, h, zoom, pan);
    ((pos.x - o.x) / s, (pos.y - o.y) / s)
}

/// Zooms keeping the world point under the pointer fixed.
fn zoom_at(
    rect: Rect,
    w: f32,
    h: f32,
    zoom: &mut f32,
    pan: &mut Vec2,
    pointer: Pos2,
    delta_y: f32,
) -> bool {
    if !rect.contains(pointer) || delta_y.abs() < 1e-4 {
        return false;
    }
    let before = to_world(rect, w, h, *zoom, *pan, pointer);
    let factor = (delta_y * 0.0025).exp();
    let next = (*zoom * factor).clamp(0.3, 20.0);
    if (next - *zoom).abs() < 1e-5 {
        return false;
    }
    *zoom = next;
    let s = fit_scale(rect, w, h, *zoom);
    *pan = Vec2::new(
        pointer.x - rect.center().x + w * s / 2.0 - before.0 * s,
        pointer.y - rect.center().y + h * s / 2.0 - before.1 * s,
    );
    true
}

/// Centers a world point in the canvas at the current zoom.
fn center_on(rect: Rect, w: f32, h: f32, zoom: f32, pan: &mut Vec2, p: (f32, f32)) {
    let s = fit_scale(rect, w, h, zoom);
    *pan = Vec2::new(w * s / 2.0 - p.0 * s, h * s / 2.0 - p.1 * s);
}

fn dist2(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn seg_point_dist(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let ab = (b.0 - a.0, b.1 - a.1);
    let ap = (p.0 - a.0, p.1 - a.1);
    let l = ab.0 * ab.0 + ab.1 * ab.1;
    if l < 1e-9 {
        return dist2(p, a);
    }
    let t = ((ap.0 * ab.0 + ap.1 * ab.1) / l).clamp(0.0, 1.0);
    dist2(p, (a.0 + ab.0 * t, a.1 + ab.1 * t))
}

fn rot_xy(x: f32, y: f32, deg: f32) -> (f32, f32) {
    let r = deg.to_radians();
    let (s, c) = (r.sin(), r.cos());
    (x * c - y * s, x * s + y * c)
}

fn sch_hit_comp(s: &Schematic, x: f32, y: f32) -> Option<usize> {
    sch_hit_comp_tol(s, x, y, 9.0)
}

fn sch_hit_comp_tol(s: &Schematic, x: f32, y: f32, tol: f32) -> Option<usize> {
    let mut best: Option<(f32, usize)> = None;
    for (i, c) in s.comps.iter().enumerate() {
        let mut d = dist2((c.x, c.y), (x, y));
        for (_, px, py) in c.pins() {
            d = d.min(dist2((px, py), (x, y)));
        }
        if d <= tol && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, i));
        }
    }
    best.map(|(_, i)| i)
}

fn sch_hit_label(s: &Schematic, x: f32, y: f32) -> Option<usize> {
    sch_hit_label_tol(s, x, y, 5.0)
}

fn sch_hit_label_tol(s: &Schematic, x: f32, y: f32, tol: f32) -> Option<usize> {
    let mut best: Option<(f32, usize)> = None;
    for (i, l) in s.labels.iter().enumerate() {
        let d = dist2((l.x, l.y), (x, y));
        if d <= tol && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, i));
        }
    }
    best.map(|(_, i)| i)
}

/// Pad corners in world mm (rotated by footprint + pad rotation).
fn pad_corners(f: &Footprint, p: &Pad) -> [(f32, f32); 4] {
    let (cx, cy) = f.pad_world(p);
    let rot = f.rotation as f32 + p.rotation;
    let (hw, hh) = (p.w / 2.0, p.h / 2.0);
    let mut out = [(0.0, 0.0); 4];
    for (i, (sx, sy)) in [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)]
        .into_iter()
        .enumerate()
    {
        let (dx, dy) = rot_xy(sx, sy, rot);
        out[i] = (cx + dx, cy + dy);
    }
    out
}

/// 45° elbow between two points: diagonal first, then straight.
fn route45(a: (f32, f32), b: (f32, f32)) -> Vec<(f32, f32)> {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    if dx.abs() < 1e-4 || dy.abs() < 1e-4 || (dx.abs() - dy.abs()).abs() < 1e-4 {
        return vec![a, b];
    }
    let m = dx.abs().min(dy.abs());
    let mid = (a.0 + m * dx.signum(), a.1 + m * dy.signum());
    if dist2(a, mid) < 1e-4 || dist2(mid, b) < 1e-4 {
        vec![a, b]
    } else {
        vec![a, mid, b]
    }
}

/// World-space bounding box of a footprint (all pad corners).
fn footprint_bounds(f: &Footprint) -> Option<(f32, f32, f32, f32)> {
    let mut x0 = f32::MAX;
    let mut y0 = f32::MAX;
    let mut x1 = f32::MIN;
    let mut y1 = f32::MIN;
    for pad in &f.pads {
        for (x, y) in pad_corners(f, pad) {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if f.pads.is_empty() {
        None
    } else {
        Some((x0, y0, x1, y1))
    }
}

fn open_folder(path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(path).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

/// Keeps a read-only copy of the imported KiCad file under `Dev/importadas/`
/// so the original can stay untouched wherever it lives. Never overwrites a
/// different file with the same name.
fn copy_import_original(root: &Path, file: &str) -> Option<String> {
    let src = Path::new(file);
    let name = src.file_name()?.to_string_lossy().to_string();
    let dir_rel = "Dev/importadas";
    let dir = root.join(dir_rel);
    std::fs::create_dir_all(&dir).ok()?;
    let mut dest = dir.join(&name);
    if dest.exists() {
        let same = std::fs::read(&dest).ok() == std::fs::read(src).ok();
        if same {
            return Some(format!("{dir_rel}/{name}"));
        }
        let stem = src
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "importada".into());
        let ext = src
            .extension()
            .map(|s| format!(".{}", s.to_string_lossy()))
            .unwrap_or_default();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        dest = dir.join(format!("{stem}-{stamp}{ext}"));
    }
    std::fs::copy(src, &dest).ok()?;
    let final_name = dest.file_name()?.to_string_lossy();
    Some(format!("{dir_rel}/{final_name}"))
}

fn sheet_frame(p: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.bg)
        .stroke(egui::Stroke::new(1.0_f32, p.border_strong))
        .corner_radius(10.0)
        .inner_margin(14.0)
}

/// Keyboard hint: a small bordered keycap followed by a readable label.
/// Used in status bars, sheets and empty states so shortcuts look actionable.
fn hint(ui: &mut egui::Ui, key: &str, label: &str, p: Palette) {
    let text = if key.is_empty() { label } else { key };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::monospace(8.5), p.muted);
    let w = (galley.size().x + 8.0).max(16.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 15.0), Sense::hover());
    ui.painter().rect(
        rect,
        3.0,
        p.bg_secondary,
        Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, p.muted);
    if !key.is_empty() {
        ui.label(egui::RichText::new(label).size(9.0).color(p.muted));
    }
}

/// Small metric cell used in inspector summaries (label above, value below).
fn stat_tile(ui: &mut egui::Ui, value: &str, label: &str, p: Palette) {
    egui::Frame::new()
        .fill(p.bg_secondary)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(value)
                        .font(kit::medium(15.0))
                        .color(p.text),
                );
                ui.label(egui::RichText::new(label).size(8.5).color(p.muted));
            });
        });
}

/// Built-in schematic starters for a new project (0 = empty).
fn template_schematic(kind: u8) -> Schematic {
    match kind {
        1 => Schematic::add_demo(),
        2 => {
            let mut s = Schematic::default();
            let v = s.add(Symbol::Source, 30.0, 30.0);
            s.comps[v].value = "12V".into();
            s.comps[v].rotation = 90;
            let r = s.add(Symbol::Resistor, 60.0, 30.0);
            s.comps[r].value = "1k".into();
            let g = s.add(Symbol::Ground, 80.0, 50.0);
            let vp = s.comps[v].pins();
            let rp = s.comps[r].pins();
            let gp = s.comps[g].pins();
            s.wires.push(Wire {
                a: (vp[0].1, vp[0].2),
                b: (rp[0].1, rp[0].2),
            });
            s.wires.push(Wire {
                a: (rp[1].1, rp[1].2),
                b: (gp[0].1, gp[0].2),
            });
            s.labels.push(Label {
                text: "GND".into(),
                x: gp[0].1,
                y: gp[0].2,
            });
            s
        }
        3 => {
            let mut s = Schematic::default();
            let v = s.add(Symbol::Source, 25.0, 30.0);
            s.comps[v].value = "5V".into();
            s.comps[v].rotation = 90;
            let r = s.add(Symbol::Resistor, 50.0, 30.0);
            s.comps[r].value = "1k".into();
            let c = s.add(Symbol::Capacitor, 75.0, 30.0);
            s.comps[c].value = "100n".into();
            s.comps[c].rotation = 90;
            let g = s.add(Symbol::Ground, 90.0, 50.0);
            let vp = s.comps[v].pins();
            let rp = s.comps[r].pins();
            let cp = s.comps[c].pins();
            let gp = s.comps[g].pins();
            s.wires.push(Wire {
                a: (vp[0].1, vp[0].2),
                b: (rp[0].1, rp[0].2),
            });
            let r_right = rp.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            let c_top = cp.iter().min_by(|a, b| a.2.total_cmp(&b.2)).unwrap();
            let c_bot = cp.iter().max_by(|a, b| a.2.total_cmp(&b.2)).unwrap();
            s.wires.push(Wire {
                a: (r_right.1, r_right.2),
                b: (c_top.1, c_top.2),
            });
            s.wires.push(Wire {
                a: (c_bot.1, c_bot.2),
                b: (gp[0].1, gp[0].2),
            });
            s.labels.push(Label {
                text: "GND".into(),
                x: gp[0].1,
                y: gp[0].2,
            });
            s
        }
        _ => Schematic::default(),
    }
}

impl Dev {
    /// Entry point called from the dev studio for `Mode::Pcb`.
    pub(super) fn placa(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        // Legacy keys (`TECHNE_DEV_TAB=biblioteca`/`sim`) open the drawers.
        match self.placa_view {
            PlacaView::Biblioteca => {
                self.library_open = true;
                self.placa_view = PlacaView::Placa;
            }
            PlacaView::Sim => {
                self.sim_open = true;
                self.placa_view = PlacaView::Esquema;
            }
            _ => {}
        }
        let modal = self.pcb_modal_open();
        if !self.library_open {
            self.library_focus = false;
        }
        if !modal {
            self.handle_pcb_keys(ui, root, p);
        }
        // The project bar stays visible behind a sheet, but disabled so no
        // action can fire under the modal.
        ui.add_enabled_ui(!modal, |ui| self.top_bar(ui, root, p));
        kit::hairline(ui, p);
        if self.split_open {
            self.split_stage(ui, root, p, modal);
        } else {
            match self.placa_view.stage() {
                PlacaView::Esquema => self.schematic_stage(ui, root, p, modal),
                PlacaView::Montagem => self.montage_stage(ui, root, p, modal),
                _ => self.board_stage(ui, root, p, modal),
            }
        }
        if self.sim_open
            && !self.split_open
            && self.placa_view.stage() == PlacaView::Esquema
            && !modal
        {
            self.sim_drawer(ui.ctx(), root, p);
        }
        if self.library_open && !modal {
            self.library_drawer(ui.ctx(), root, p);
        }
        if modal {
            kit::scrim(ui.ctx(), p);
        }
        self.draw_sheets(ui.ctx(), root, p);
        if self.pcb_palette_open {
            self.palette_window(ui.ctx(), root, p);
        }
        if self.pcb_preview.is_open() {
            let board_text = self.preview_board_text();
            self.pcb_preview.ui(ui.ctx(), p, &board_text);
        }
        // Flush deferred preferences when leaving the area or losing focus.
        if self.prefs_dirty && ui.ctx().memory(|m| m.focused().is_none()) {
            self.flush_pcb_prefs(root, false);
        }
    }

    /// S-expression for the preview, cached by `pcb_rev`.
    pub(crate) fn preview_board_text(&mut self) -> String {
        if self.preview_text_rev != self.pcb_rev {
            self.preview_text = techne_core::eda::kicad::export_pcb(&self.pcb);
            self.preview_text_rev = self.pcb_rev;
        }
        self.preview_text.clone()
    }

    fn handle_pcb_keys(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        // Palette/sheets have their own key routing and focus.
        if self.pcb_palette_open {
            return;
        }
        let text = ui.ctx().egui_wants_keyboard_input();
        let popup = ui.ctx().any_popup_open();
        let ime_active = ui
            .ctx()
            .input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Ime(_))));
        if text || popup || ime_active {
            return;
        }
        let stage = if self.split_open {
            PlacaView::Placa
        } else {
            self.placa_view.stage()
        };
        let mut actions: Vec<PcbKey> = Vec::new();
        ui.ctx().input_mut(|i| {
            let events = i.events.clone();
            for ev in events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = ev
                {
                    if let Some(act) = pcb_key_action(key, modifiers, stage) {
                        if i.consume_key(modifiers, key) {
                            actions.push(act);
                        }
                    }
                }
            }
        });
        for act in actions {
            match act {
                PcbKey::Cancel => self.pcb_cancel_esc(ui.ctx()),
                PcbKey::Palette => self.open_pcb_palette(),
                PcbKey::Preview => {
                    self.open_pcb_preview();
                    ui.ctx().request_repaint();
                }
                PcbKey::Redo => {
                    self.redo_pcb(root);
                }
                PcbKey::Undo => {
                    self.undo_pcb(root);
                }
                PcbKey::Save => {
                    if self.pcb_save_now(root) {
                        self.status = Some("Techne EDA salvo.".into());
                    }
                }
                PcbKey::Sync => self.open_sync(),
                PcbKey::Library => {
                    self.library_open = !self.library_open;
                    if !self.library_open {
                        self.library_focus = false;
                    }
                }
                PcbKey::SimToggle if stage == PlacaView::Esquema => {
                    self.sim_open = !self.sim_open;
                    self.sim_derived = None;
                }
                PcbKey::ChecksToggle => {
                    self.inspector_open = true;
                    self.inspector_tab = if self.inspector_tab == 3 { 0 } else { 3 };
                    if self.inspector_tab == 3 {
                        self.recompute_checks();
                    }
                    self.mark_prefs_dirty();
                }
                PcbKey::ToggleInspector => {
                    self.inspector_open = !self.inspector_open;
                    self.mark_prefs_dirty();
                }
                PcbKey::SimToggle => {}
            }
        }
        let _ = p;
    }

    fn pcb_esc_state(&self) -> EscState {
        let stage = self.placa_view.stage();
        let sch_sel = self.sel_comp.is_some() || self.sel_label.is_some();
        let board_sel = self.sel_fp.is_some()
            || self.sel_pad.is_some()
            || self.sel_track.is_some()
            || self.sel_via.is_some()
            || self.sel_net.is_some()
            || self.montagem_sel.is_some();
        let selection = match stage {
            PlacaView::Esquema => sch_sel,
            PlacaView::Montagem => board_sel || self.montagem_sel.is_some(),
            _ => board_sel,
        };
        EscState {
            route_active: self.route_start.is_some(),
            wire_active: self.wire_start.is_some(),
            arm_fp: self.arm_fp.is_some(),
            stage_tool_active: match stage {
                PlacaView::Esquema => self.sch_tool != SchTool::Select,
                PlacaView::Placa => self.pcb_tool != PcbTool::Select,
                _ => false,
            },
            selection,
            finding: self.finding_marker.is_some(),
            sim_open: self.sim_open,
            library_open: self.library_open,
        }
    }

    fn pcb_cancel_esc(&mut self, ctx: &egui::Context) {
        match pcb_esc_action(&self.pcb_esc_state()) {
            EscAction::CancelRoute => {
                if let Some(base) = self.route_base.take() {
                    self.restore_snap(*base);
                }
                self.route_start = None;
                self.route_net.clear();
                self.recompute_checks();
                self.status = Some("rota cancelada.".into());
            }
            EscAction::CancelWire => {
                if let Some(base) = self.wire_base.take() {
                    self.restore_snap(*base);
                }
                self.wire_start = None;
                self.recompute_checks();
                self.status = Some("fio cancelado.".into());
            }
            EscAction::DisarmFootprint => {
                self.arm_fp = None;
                self.status = Some("colocação de pegada cancelada.".into());
            }
            EscAction::ToolToSelect => {
                self.sch_tool = SchTool::Select;
                self.pcb_tool = PcbTool::Select;
                self.wire_start = None;
                self.wire_base = None;
                self.route_start = None;
                self.route_base = None;
                self.arm_fp = None;
            }
            EscAction::ClearSelection => {
                self.clear_pcb_selection();
                self.finding_marker = None;
                self.click_pick = None;
            }
            EscAction::ClearFinding => {
                self.finding_marker = None;
                self.click_pick = None;
            }
            EscAction::CloseSim => {
                self.sim_open = false;
                self.status = Some("simulação fechada.".into());
            }
            EscAction::CloseLibrary => {
                self.library_open = false;
                self.library_focus = false;
            }
            EscAction::None => {}
        }
        ctx.request_repaint();
    }

    fn top_bar(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let mut open_new = false;
        let mut open_kicad = false;
        let mut open_kicad_lib = false;
        let mut open_tpcb = false;
        let mut open_tsch = false;
        let mut save_tpcb = false;
        let mut save_tsch = false;
        let mut net_csv = false;
        let mut net_spice = false;
        let mut clear_routes = false;
        let mut clear_wires = false;
        let mut open_fab = false;
        let mut open_gerber = false;
        let mut open_preview = false;
        let mut open_history = false;
        let mut save_now = false;
        let mut export_kind: Option<&str> = None;
        let mut set_stage: Option<PlacaView> = None;
        let mut open_library = false;
        let mut click_checks = false;
        let mut click_sync = false;
        let mut toggle_sim = false;
        let mut toggle_split = false;

        let checks_stale = self.checks_stale || self.pcb_check_due.is_some();
        let health = board_drc::board_health(
            &self.pcb,
            &self.erc_report,
            &self.drc_report,
            &self.parity_report,
            checks_stale,
            self.sch_dirty,
        );
        let clean = health.clean();
        let dirty = self.pcb_dirty;
        let saved = self.pcb_saved_at.clone();
        let save_error = self.pcb_save_error.clone();
        let name = self.pcb.name.clone();
        let (pw, ph) = (self.pcb.width, self.pcb.height);
        let stage = self.placa_view.stage();
        let sch_dirty = self.sch_dirty;
        let library_open = self.library_open;
        let inspector_tab = self.inspector_tab;
        let sim_open = self.sim_open;
        let split_open = self.split_open;

        ui.horizontal(|ui| {
            ui.add_space(2.0);
            chrome::menu(ui, "arquivo", p, |ui| {
                if kit::menu_item(ui, icons::FILE_PLUS, "novo projeto…", p) {
                    open_new = true;
                    ui.close();
                }
                if kit::menu_item(ui, icons::FOLDER_OPEN, "abrir .tpcb…", p) {
                    open_tpcb = true;
                    ui.close();
                }
                if kit::menu_item(ui, icons::UPLOAD, "importar .kicad_pcb…", p) {
                    open_kicad = true;
                    ui.close();
                }
                if kit::menu_item(ui, icons::UPLOAD, "importar biblioteca KiCad…", p) {
                    open_kicad_lib = true;
                    ui.close();
                }
                if stage == PlacaView::Esquema {
                    if kit::menu_item(ui, icons::SAVE, "salvar esquema .tsch", p) {
                        save_tsch = true;
                        ui.close();
                    }
                    if kit::menu_item(ui, icons::FOLDER_OPEN, "abrir esquema .tsch…", p) {
                        open_tsch = true;
                        ui.close();
                    }
                } else if stage == PlacaView::Placa {
                    if kit::menu_item(ui, icons::SAVE, "salvar placa .tpcb", p) {
                        save_tpcb = true;
                        ui.close();
                    }
                }
                kit::menu_sep(ui, p);
                if stage == PlacaView::Esquema {
                    if kit::menu_item(ui, icons::TABLE, "netlist csv", p) {
                        net_csv = true;
                        ui.close();
                    }
                    if kit::menu_item(ui, icons::SIGMA, "netlist spice", p) {
                        net_spice = true;
                        ui.close();
                    }
                    if kit::menu_item(ui, icons::TRASH_2, "limpar fios", p) {
                        clear_wires = true;
                        ui.close();
                    }
                } else if stage == PlacaView::Placa {
                    if kit::menu_item(ui, icons::TRASH_2, "limpar trilhas e vias", p) {
                        clear_routes = true;
                        ui.close();
                    }
                }
                kit::menu_sep(ui, p);
                if kit::menu_item(ui, icons::SAVE, "salvar agora", p) {
                    save_now = true;
                    ui.close();
                }
                if kit::menu_item(ui, icons::CLOCK, "histórico…", p) {
                    open_history = true;
                    ui.close();
                }
                kit::menu_sep(ui, p);
                if kit::menu_item(ui, icons::DOWNLOAD, "fabricação…", p) {
                    open_fab = true;
                    ui.close();
                }
                if kit::menu_item(ui, icons::IMAGE, "visualizador Gerber…", p) {
                    open_gerber = true;
                    ui.close();
                }
                if kit::menu_item(ui, icons::IMAGE, "pré-visualização da placa…", p) {
                    open_preview = true;
                    ui.close();
                }
                if kit::menu_item(ui, icons::DOWNLOAD, "exportar .kicad_pcb", p) {
                    export_kind = Some("kicad");
                    ui.close();
                }
                if kit::menu_item(ui, icons::DOWNLOAD, "exportar .svg", p) {
                    export_kind = Some("svg");
                    ui.close();
                }
                if kit::menu_item(ui, icons::DOWNLOAD, "gerber F.Cu", p) {
                    export_kind = Some("gbr-top");
                    ui.close();
                }
                if kit::menu_item(ui, icons::DOWNLOAD, "gerber B.Cu", p) {
                    export_kind = Some("gbr-bot");
                    ui.close();
                }
                if kit::menu_item(ui, icons::TABLE, "bom.csv", p) {
                    export_kind = Some("bom");
                    ui.close();
                }
                if kit::menu_item(ui, icons::TABLE, "iBOM HTML offline", p) {
                    export_kind = Some("ibom");
                    ui.close();
                }
            });
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                egui::RichText::new(format!("{name} · {pw:.0}×{ph:.0} mm"))
                    .font(kit::medium(12.5))
                    .color(p.text),
            );
            if let Some(e) = &save_error {
                let r = kit::quiet(ui, Some(icons::TRIANGLE_ALERT), "não salvou", p);
                if r.on_hover_text(e).clicked() {
                    save_now = true;
                }
            } else if dirty {
                ui.label(egui::RichText::new("salvando…").size(9.5).color(p.faint));
            } else {
                let saved_txt = match saved.as_deref() {
                    Some("salvo") | None => "salvo".to_string(),
                    Some(s) => format!("salvo · {s}"),
                };
                ui.label(egui::RichText::new(saved_txt).size(9.5).color(p.faint));
            }
            ui.add_space(6.0);
            let items = [("", "esquema"), ("", "placa"), ("", "montagem")];
            if !split_open {
                if let Some(i) = kit::tabs(ui, &items, stage.index(), p) {
                    set_stage = Some(PlacaView::from_index(i));
                }
            } else {
                ui.label(
                    egui::RichText::new("bancada")
                        .font(kit::medium(11.5))
                        .color(p.accent_strong),
                );
                if kit::chip(ui, Some(icons::GRID_2X2), "3d · placa · esquema", true, p).clicked()
                {
                    toggle_split = true;
                }
            }
            if !split_open
                && kit::chip(ui, Some(icons::GRID_2X2), "bancada", false, p)
                    .on_hover_text("visualização multipainel: 3D + placa + esquema")
                    .clicked()
            {
                toggle_split = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if clean && !sch_dirty {
                    if kit::primary(ui, "fabricar…", p).clicked() {
                        open_fab = true;
                    }
                } else if kit::button(ui, Some(icons::DOWNLOAD), "fabricar…", p).clicked() {
                    open_fab = true;
                }
                let (find_label, glyph) = if self.pcb_check_due.is_some() {
                    ("verificando…".to_string(), icons::REFRESH_CW)
                } else if health.stale {
                    (health.chip_label(), icons::REFRESH_CW)
                } else if health.errors > 0 {
                    (health.chip_label(), icons::TRIANGLE_ALERT)
                } else if health.warnings > 0 {
                    (health.chip_label(), icons::TRIANGLE_ALERT)
                } else {
                    (health.chip_label(), icons::CHECK)
                };
                if kit::chip(ui, Some(glyph), &find_label, inspector_tab == 3, p)
                    .on_hover_text(format!(
                        "abre a aba verificação: {} erro(s), {} aviso(s), {} conexão(ões) aberta(s) (regra DRC)",
                        health.errors, health.warnings, health.open_connections
                    ))
                    .clicked()
                {
                    click_checks = true;
                }
                if kit::chip(ui, Some(icons::LIBRARY), "biblioteca", library_open, p)
                    .on_hover_text("biblioteca de símbolos e pegadas (B)")
                    .clicked()
                {
                    open_library = true;
                }
                if stage == PlacaView::Esquema {
                    if kit::chip(ui, Some(icons::SIGMA), "simular", sim_open, p)
                        .on_hover_text("simulação derivada do esquema (F6)")
                        .clicked()
                    {
                        toggle_sim = true;
                    }
                }
                if sch_dirty {
                    if kit::primary(ui, "atualizar placa", p)
                        .on_hover_text("revisa o que muda antes de aplicar (F8)")
                        .clicked()
                    {
                        click_sync = true;
                    }
                }
            });
        });

        if open_new {
            self.new_project_open = true;
            self.sheet_msg = None;
            self.new_name = self.pcb.name.clone();
            self.new_w = format!("{:.0}", self.pcb.width);
            self.new_h = format!("{:.0}", self.pcb.height);
        }
        if open_tpcb {
            self.pick_open_tpcb(root);
        }
        if open_kicad {
            self.pick_import_kicad(root);
        }
        if open_kicad_lib {
            self.pick_import_kicad_lib(root);
        }
        if open_tsch {
            self.pick_open_tsch(root);
        }
        if save_tsch {
            let mut pkg = Package::new(
                techne_core::native::Kind::Schematic,
                "esquema",
                serde_json::to_value(&self.schematic).unwrap_or_default(),
            );
            pkg = pkg.with_source("Dev/esquema.tsch");
            match write_atomic_bytes(&root.join("Dev/esquema.tsch"), &pkg.to_bytes()) {
                Ok(()) => self.status = Some("salvo em Dev/esquema.tsch".into()),
                Err(e) => self.status = Some(e.to_string()),
            }
        }
        if save_tpcb {
            let mut pkg = Package::new(
                techne_core::native::Kind::Pcb,
                &self.pcb.name,
                serde_json::to_value(&self.pcb).unwrap_or_default(),
            );
            if let Some(rel) = &self.pcb_rel {
                pkg = pkg.with_source(rel);
            }
            match write_atomic_bytes(&root.join("Dev/placa.tpcb"), &pkg.to_bytes()) {
                Ok(()) => self.status = Some("salvo em Dev/placa.tpcb".into()),
                Err(e) => self.status = Some(e.to_string()),
            }
        }
        if net_csv {
            match write_atomic(&root.join("Dev/netlist.csv"), &self.schematic.to_csv()) {
                Ok(()) => self.status = Some("netlist salva em Dev/netlist.csv".into()),
                Err(e) => self.status = Some(e.to_string()),
            }
        }
        if net_spice {
            match write_atomic(&root.join("Dev/esquema.cir"), &self.schematic.to_spice()) {
                Ok(()) => self.status = Some("esquema SPICE salvo em Dev/esquema.cir".into()),
                Err(e) => self.status = Some(e.to_string()),
            }
        }
        if clear_wires {
            if !self.schematic.wires.is_empty() {
                self.remember_pcb_label("limpar fios");
                self.schematic.wires.clear();
                self.sch_dirty = true;
                self.sim_derived = None;
                self.pcb_touch();
                self.recompute_checks();
                self.pcb_save_now(root);
                self.status = Some("fios apagados (undo restaura).".into());
            }
        }
        if clear_routes {
            if !self.pcb.tracks.is_empty() || !self.pcb.vias.is_empty() {
                self.remember_pcb_label("limpar trilhas e vias");
                self.pcb.tracks.clear();
                self.pcb.vias.clear();
                self.sel_track = None;
                self.sel_via = None;
                self.pcb_touch();
                self.recompute_checks();
                self.pcb_save_now(root);
                self.status = Some("trilhas e vias apagadas (undo restaura).".into());
            }
        }
        if open_fab {
            if self.checks_stale || self.pcb_check_due.is_some() {
                self.recompute_checks();
            }
            self.fab_open = true;
            self.fab_report = None;
            self.sheet_msg = None;
            self.pcb_preview.fab_status = None;
            self.pcb_preview.fab_error = None;
        }
        if open_gerber {
            self.open_gerber(root);
        }
        if open_preview {
            self.open_pcb_preview();
            ui.ctx().request_repaint();
        }
        if open_history {
            self.history_open = true;
            self.history_sel = None;
            self.sheet_msg = None;
        }
        if save_now {
            if self.pcb_save_now(root) {
                self.status = Some("Techne EDA salvo.".into());
            }
        }
        if let Some(kind) = export_kind {
            self.export_board(root, kind);
        }
        if let Some(st) = set_stage {
            self.placa_view = st;
            self.split_open = false;
            self.finding_marker = None;
        }
        if toggle_split {
            self.split_open = !self.split_open;
            if self.split_open {
                self.finding_marker = None;
            }
        }
        if open_library {
            self.library_open = !self.library_open;
        }
        if click_checks {
            self.inspector_tab = 3;
            self.recompute_checks();
        }
        if toggle_sim {
            self.sim_open = !self.sim_open;
            self.sim_derived = None;
        }
        if click_sync {
            self.open_sync();
        }
    }

    pub(crate) fn open_pcb_palette(&mut self) {
        self.pcb_palette_open = true;
        self.pcb_palette_query.clear();
        self.pcb_palette_sel = 0;
    }

    /// Abre a pré-visualização real da placa com o estado atual do PCB.
    pub(crate) fn open_pcb_preview(&mut self) {
        let text = techne_core::eda::kicad::export_pcb(&self.pcb);
        self.preview_text = text.clone();
        self.preview_text_rev = self.pcb_rev;
        self.pcb_preview
            .open_with_named(&text, 1200, 900, &self.pcb.name);
    }

    pub(crate) fn open_sync(&mut self) {
        let templates = board_lib::template_map(&self.user_library);
        let (next, report) = self.pcb.plan_sync(&self.schematic, &templates);
        if report.is_empty() {
            self.sch_dirty = false;
            let extra = if report.warnings.is_empty() {
                String::new()
            } else {
                format!(" · {}", report.warnings.join("; "))
            };
            self.status = Some(format!("placa em dia ({}){extra}", report.summary()));
            return;
        }
        self.sheet_msg = None;
        self.sync_preview = Some((next, report));
    }

    fn apply_sync(&mut self, root: &Path, next: Pcb, report: SyncReport) {
        self.sync_preview = None;
        self.sheet_msg = None;
        self.remember_pcb_label("atualizar placa");
        self.pcb = next;
        self.sch_dirty = false;
        self.sel_fp = None;
        self.sel_pad = None;
        self.sel_track = None;
        self.sel_via = None;
        self.recompute_checks();
        self.pcb_touch();
        self.pcb_save_now(root);
        self.status = Some(format!("placa atualizada ({})", report.summary()));
    }

    /// Applies an imported board. On backup failure the sheet stays open with
    /// an inline error and the parsed board intact for a retry.
    fn apply_import(&mut self, root: &Path, mut pcb: Pcb, report: kicad::ImportReport, file: &str) {
        match self.backup_pcb(root) {
            Ok(backup) => {
                self.import_preview = None;
                self.sheet_msg = None;
                if let Some(rel) = copy_import_original(root, file) {
                    pcb.origin_path = rel;
                }
                self.remember_pcb_label("importar KiCad");
                self.pcb = pcb;
                self.pcb_rel = Some("Dev/placa.json".into());
                self.sel_fp = None;
                self.sel_pad = None;
                self.sel_track = None;
                self.sel_via = None;
                self.sel_net = None;
                self.sel_comp = None;
                self.recompute_checks();
                self.pcb_touch();
                self.pcb_save_now(root);
                self.status = Some(format!(
                    "importado {file}: {} (backup em {backup})",
                    report.summary()
                ));
            }
            Err(e) => {
                self.sheet_msg = Some((format!("não consegui fazer backup: {e}"), true));
                self.import_preview = Some((pcb, report, file.to_string()));
            }
        }
    }

    fn pick_import_kicad(&mut self, _root: &Path) {
        if let Some(f) = rfd::FileDialog::new()
            .add_filter("KiCad PCB", &["kicad_pcb"])
            .pick_file()
        {
            match std::fs::read_to_string(&f) {
                Ok(text) => {
                    let stem = f
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| "importada".into());
                    match kicad::import_pcb(&text, &stem, Some(&f.to_string_lossy())) {
                        Ok((pcb, report)) => {
                            self.sheet_msg = None;
                            self.import_preview = Some((pcb, report, f.to_string_lossy().into()));
                        }
                        Err(e) => {
                            self.sheet_msg = Some((format!("importação falhou: {e}"), true));
                            self.status = Some(format!("importação falhou: {e}"));
                        }
                    }
                }
                Err(e) => {
                    self.sheet_msg = Some((format!("não consegui ler o arquivo: {e}"), true));
                    self.status = Some(format!("não consegui ler o arquivo: {e}"));
                }
            }
        }
    }

    fn pick_import_kicad_lib(&mut self, root: &Path) {
        let Some(f) = rfd::FileDialog::new()
            .add_filter(
                "KiCad (.kicad_mod, .kicad_sym)",
                &["kicad_mod", "kicad_sym"],
            )
            .pick_file()
        else {
            return;
        };
        let ext = f
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let stem = f
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("importada")
            .to_string();
        let text = match std::fs::read_to_string(&f) {
            Ok(t) => t,
            Err(e) => {
                let msg = format!("não consegui ler o arquivo: {e}");
                self.sheet_msg = Some((msg.clone(), true));
                self.status = Some(msg);
                return;
            }
        };
        let fail = |dev: &mut Dev, msg: String| {
            dev.sheet_msg = Some((msg.clone(), true));
            dev.status = Some(msg);
        };
        match ext.as_str() {
            "kicad_mod" => match kicad::import_mod(&text, &stem) {
                Ok(m) => {
                    let name = if m.name.trim().is_empty() {
                        stem.clone()
                    } else {
                        m.name.clone()
                    };
                    let fp = board_lib::CustomFootprint {
                        name: name.clone(),
                        prefix: m.prefix.clone(),
                        tags: format!("kicad importada {stem} {} pads", m.pads.len()),
                        pads: m
                            .pads
                            .iter()
                            .map(|p| board_lib::PadSpec {
                                x: p.x,
                                y: p.y,
                                w: p.w,
                                h: p.h,
                                round: p.round,
                            })
                            .collect(),
                    };
                    let before = self.snap();
                    match self.user_library.add_footprint(fp) {
                        Ok(()) => match self.user_library.save(root) {
                            Ok(()) => {
                                self.push_pcb_snapshot(before, "importar biblioteca");
                                self.remember_library(&name);
                                self.save_pcb_prefs(root);
                                self.pcb_save_now(root);
                                let warn = if m.warnings.is_empty() {
                                    String::new()
                                } else {
                                    format!(" · {}", m.warnings.join("; "))
                                };
                                let msg = format!(
                                    "pegada importada: {name} ({} pads){warn}",
                                    m.pads.len()
                                );
                                self.sheet_msg = Some((msg.clone(), false));
                                self.status = Some(msg);
                            }
                            Err(e) => fail(self, e),
                        },
                        Err(e) => fail(self, e),
                    }
                }
                Err(e) => fail(self, e),
            },
            "kicad_sym" => match kicad::import_sym(&text, &stem) {
                Ok(list) => {
                    let mut added: Vec<String> = Vec::new();
                    let mut skipped: Vec<String> = Vec::new();
                    let mut warnings: Vec<String> = Vec::new();
                    let before = self.snap();
                    for sym in list {
                        let tags =
                            format!("kicad importada {} {} pinos", sym.reference, sym.pins.len());
                        let cs = board_lib::CustomSymbol {
                            name: sym.name.clone(),
                            symbol: sym.glyph,
                            tags,
                            value: sym.value.clone(),
                        };
                        match self.user_library.add_symbol(cs) {
                            Ok(()) => {
                                added.push(sym.name.clone());
                                warnings.extend(
                                    sym.warnings.iter().map(|w| format!("{}: {w}", sym.name)),
                                );
                            }
                            Err(e) => skipped.push(e),
                        }
                    }
                    if added.is_empty() {
                        fail(
                            self,
                            skipped
                                .first()
                                .cloned()
                                .unwrap_or_else(|| "nenhum símbolo importado".into()),
                        );
                        return;
                    }
                    match self.user_library.save(root) {
                        Ok(()) => {
                            self.push_pcb_snapshot(before, "importar biblioteca");
                            self.pcb_save_now(root);
                            let skip = if skipped.is_empty() {
                                String::new()
                            } else {
                                format!(" · {} ignorado(s): {}", skipped.len(), skipped[0])
                            };
                            let warn = if warnings.is_empty() {
                                String::new()
                            } else {
                                format!(" · {}", warnings.join("; "))
                            };
                            let msg = format!(
                                "{} símbolo(s) importado(s): {}{skip}{warn}",
                                added.len(),
                                added.join(", ")
                            );
                            self.sheet_msg = Some((msg.clone(), false));
                            self.status = Some(msg);
                        }
                        Err(e) => fail(self, e),
                    }
                }
                Err(e) => fail(self, e),
            },
            _ => fail(self, "arquivo não é .kicad_mod nem .kicad_sym".into()),
        }
    }

    fn pick_open_tpcb(&mut self, root: &Path) {
        if let Some(f) = rfd::FileDialog::new()
            .add_filter("Techne EDA", &["tpcb"])
            .pick_file()
        {
            match Package::load(&f).and_then(|pkg| {
                serde_json::from_value::<Pcb>(pkg.content).map_err(|e| e.to_string())
            }) {
                Ok(pcb) => match self.backup_pcb(root) {
                    Ok(backup) => {
                        self.remember_pcb_label("abrir .tpcb");
                        self.pcb = pcb;
                        self.recompute_checks();
                        self.pcb_touch();
                        self.pcb_save_now(root);
                        self.status = Some(format!("aberto: {} (backup em {backup})", f.display()));
                    }
                    Err(e) => self.status = Some(format!("não consegui fazer backup: {e}")),
                },
                Err(e) => self.status = Some(e),
            }
        }
    }

    fn pick_open_tsch(&mut self, root: &Path) {
        if let Some(f) = rfd::FileDialog::new()
            .add_filter("Techne esquema", &["tsch"])
            .pick_file()
        {
            match Package::load(&f).and_then(|pkg| {
                serde_json::from_value::<Schematic>(pkg.content).map_err(|e| e.to_string())
            }) {
                Ok(s) => match self.backup_pcb(root) {
                    Ok(backup) => {
                        self.remember_pcb_label("abrir .tsch");
                        self.schematic = s;
                        self.sel_comp = None;
                        self.sel_label = None;
                        self.sch_dirty = true;
                        self.sim_derived = None;
                        self.recompute_checks();
                        self.pcb_touch();
                        self.pcb_save_now(root);
                        self.status = Some(format!(
                            "esquema aberto: {} (backup em {backup})",
                            f.display()
                        ));
                    }
                    Err(e) => self.status = Some(format!("não consegui fazer backup: {e}")),
                },
                Err(e) => self.status = Some(e),
            }
        }
    }

    fn draw_sheets(&mut self, ctx: &egui::Context, root: &Path, p: Palette) {
        if self.new_project_open {
            self.sheet_new_project(ctx, root, p);
        }
        if self.sync_preview.is_some() {
            self.sheet_sync(ctx, root, p);
        }
        if self.import_preview.is_some() {
            self.sheet_import(ctx, root, p);
        }
        if self.fab_open {
            self.sheet_fab(ctx, root, p);
        }
        if self.gerber_open {
            self.gerber_sheet(ctx, root, p);
        }
        if self.external_change.is_some() {
            self.sheet_external_change(ctx, root, p);
        }
        if self.part_editor.is_some() {
            self.sheet_part_editor(ctx, root, p);
        }
        if self.history_open {
            self.sheet_history(ctx, root, p);
        }
    }

    fn sheet_history(&mut self, ctx: &egui::Context, root: &Path, p: Palette) {
        let files = Dev::history_files(root);
        if self.history_sel.is_none() {
            self.history_sel = files.first().cloned();
        }
        let sel = self.history_sel.clone();
        let preview = sel.as_ref().and_then(|f| Dev::load_history(root, f).ok());
        let msg = self.sheet_msg.clone();
        let size = sheet_size(ctx, 560.0, 440.0);
        let mut pick: Option<String> = None;
        let mut restore = false;
        let mut close = false;
        egui::Window::new("histórico")
            .id(egui::Id::unique("pcb-history-sheet"))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_size(size)
            .frame(sheet_frame(p))
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("histórico de versões")
                        .font(kit::medium(14.0))
                        .color(p.text),
                );
                ui.label(
                    egui::RichText::new(
                        "revisões salvas automaticamente em Dev/historico/ (últimas 40)",
                    )
                    .size(10.0)
                    .color(p.muted),
                );
                ui.add_space(6.0);
                let body_h = (ui.available_height() - 48.0).max(90.0);
                egui::ScrollArea::vertical()
                    .id_salt("pcb-history-body")
                    .max_height(body_h)
                    .show(ui, |ui| {
                        if files.is_empty() {
                            ui.label(
                                egui::RichText::new(
                                    "nenhuma revisão ainda · edite ou salve o PCB para começar o histórico.",
                                )
                                .size(10.5)
                                .color(p.faint),
                            );
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt("pcb-history-list")
                                .max_height(160.0)
                                .show(ui, |ui| {
                                    for f in &files {
                                        let on = sel.as_deref() == Some(f.as_str());
                                        let label = f.trim_end_matches(".json");
                                        if kit::chip(ui, None, label, on, p).clicked() {
                                            pick = Some(f.clone());
                                        }
                                    }
                                });
                            ui.add_space(6.0);
                            kit::section(ui, "revisão selecionada", p);
                            if let Some(doc) = &preview {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} · {} pegadas · {} trilhas · {} vias · {} componentes",
                                        doc.time,
                                        doc.pcb.footprints.len(),
                                        doc.pcb.tracks.len(),
                                        doc.pcb.vias.len(),
                                        doc.schematic.comps.len()
                                    ))
                                    .size(10.0)
                                    .color(p.text),
                                );
                                if !doc.label.is_empty() {
                                    ui.label(
                                        egui::RichText::new(format!("rótulo: {}", doc.label))
                                            .size(9.5)
                                            .color(p.faint),
                                    );
                                }
                            } else if let Some(f) = &sel {
                                ui.label(
                                    egui::RichText::new(format!("não consegui ler {f}"))
                                        .size(9.5)
                                        .color(p.error),
                                );
                            }
                        }
                    });
                sheet_feedback(ui, msg.as_ref(), p);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let can = preview.is_some() && sel.is_some();
                    let clicked = ui
                        .add_enabled_ui(can, |ui| kit::primary(ui, "restaurar esta", p).clicked())
                        .inner;
                    if clicked {
                        restore = true;
                    }
                    if kit::quiet(ui, None, "fechar", p).clicked() {
                        close = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        hint(ui, "esc", "fechar", p);
                    });
                });
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    close = true;
                }
            });
        if let Some(f) = pick {
            self.history_sel = Some(f);
        }
        if restore {
            if let Some(f) = sel {
                if let Err(e) = self.restore_history(root, &f) {
                    self.sheet_msg = Some((format!("não consegui restaurar: {e}"), true));
                    self.status = Some(format!("não consegui restaurar: {e}"));
                } else {
                    self.history_open = false;
                    self.sheet_msg = None;
                }
            }
        }
        if close {
            self.history_open = false;
            self.sheet_msg = None;
        }
    }

    fn open_part_editor(&mut self, symbol: bool) {
        let pads = if symbol {
            Vec::new()
        } else {
            vec![
                board_lib::PadSpec {
                    x: -1.27,
                    y: 0.0,
                    w: 1.6,
                    h: 1.6,
                    round: true,
                },
                board_lib::PadSpec {
                    x: 1.27,
                    y: 0.0,
                    w: 1.6,
                    h: 1.6,
                    round: true,
                },
            ]
        };
        self.part_editor = Some(PartEditor {
            symbol,
            name: if symbol {
                "meu símbolo"
            } else {
                "MINHA-PEGADA"
            }
            .into(),
            prefix: if symbol { "U" } else { "J" }.into(),
            tags: if symbol {
                "meu símbolo custom"
            } else {
                "minha pegada custom"
            }
            .into(),
            value: if symbol { "1" } else { "" }.into(),
            glyph: Symbol::Ic,
            pads,
            msg: None,
        });
    }

    /// Validates and stores the editor's part in `Dev/biblioteca.json`.
    fn save_part_editor(&mut self, root: &Path, ed: &PartEditor) -> Result<String, String> {
        let name = ed.name.trim().to_string();
        let before = self.snap();
        if ed.symbol {
            self.user_library.add_symbol(board_lib::CustomSymbol {
                name: name.clone(),
                symbol: ed.glyph,
                tags: ed.tags.trim().to_string(),
                value: ed.value.trim().to_string(),
            })?;
        } else {
            self.user_library
                .add_footprint(board_lib::CustomFootprint {
                    name: name.clone(),
                    prefix: ed.prefix.trim().to_string(),
                    tags: ed.tags.trim().to_string(),
                    pads: ed.pads.clone(),
                })?;
        }
        self.push_pcb_snapshot(before, "editar biblioteca");
        self.user_library.save(root)?;
        self.pcb_save_now(root);
        Ok(if ed.symbol {
            format!("símbolo {name} salvo em Dev/biblioteca.json.")
        } else {
            format!(
                "pegada {name} ({} pads) salva em Dev/biblioteca.json.",
                ed.pads.len()
            )
        })
    }

    fn sheet_part_editor(&mut self, ctx: &egui::Context, root: &Path, p: Palette) {
        let Some(mut ed) = self.part_editor.take() else {
            return;
        };
        let mut save = false;
        let mut close = false;
        let mut add_pad = false;
        let mut remove_pad: Option<usize> = None;
        let title = if ed.symbol {
            "novo símbolo"
        } else {
            "nova pegada"
        };
        let size = sheet_size(ctx, 560.0, 440.0);
        egui::Window::new(title)
            .id(egui::Id::unique("pcb-part-editor"))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_size(size)
            .vscroll(true)
            .frame(sheet_frame(p))
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(title)
                        .font(kit::medium(14.0))
                        .color(p.text),
                );
                ui.label(
                    egui::RichText::new(if ed.symbol {
                        "entra em Dev/biblioteca.json com um glifo embutido e valor padrão"
                    } else {
                        "pads em mm, relativos à âncora; guarda posição, tamanho e redondez"
                    })
                    .size(9.5)
                    .color(p.muted),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("nome").size(10.0).color(p.faint));
                    ui.add(
                        egui::TextEdit::singleline(&mut ed.name)
                            .desired_width(160.0)
                            .hint_text("nome único na biblioteca"),
                    );
                    if ed.symbol {
                        ui.label(egui::RichText::new("valor").size(10.0).color(p.faint));
                        ui.add(
                            egui::TextEdit::singleline(&mut ed.value)
                                .desired_width(70.0)
                                .hint_text("1k"),
                        );
                    } else {
                        ui.label(egui::RichText::new("prefixo").size(10.0).color(p.faint));
                        ui.add(
                            egui::TextEdit::singleline(&mut ed.prefix)
                                .desired_width(54.0)
                                .hint_text("J"),
                        );
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("tags").size(10.0).color(p.faint));
                    ui.add(
                        egui::TextEdit::singleline(&mut ed.tags)
                            .desired_width(360.0)
                            .hint_text("busca: conector, 2 pinos…"),
                    );
                });
                ui.add_space(6.0);
                if ed.symbol {
                    kit::section(ui, "glifo embutido", p);
                    ui.horizontal_wrapped(|ui| {
                        for (sym, label) in [
                            (Symbol::Resistor, "resistor"),
                            (Symbol::Capacitor, "capacitor"),
                            (Symbol::Inductor, "indutor"),
                            (Symbol::Diode, "diodo"),
                            (Symbol::Led, "led"),
                            (Symbol::Source, "fonte"),
                            (Symbol::Ground, "terra"),
                            (Symbol::Ic, "ci"),
                            (Symbol::Transistor, "npn"),
                            (Symbol::Pnp, "pnp"),
                            (Symbol::Crystal, "cristal"),
                            (Symbol::Connector, "conector"),
                        ] {
                            if kit::chip(ui, None, label, ed.glyph == sym, p).clicked() {
                                ed.glyph = sym;
                            }
                        }
                    });
                    let comp = Comp {
                        reference: if ed.prefix.trim().is_empty() {
                            ed.glyph.label().into()
                        } else {
                            ed.prefix.clone()
                        },
                        value: ed.value.clone(),
                        symbol: ed.glyph,
                        x: 60.0,
                        y: 40.0,
                        rotation: 0,
                        footprint: String::new(),
                    };
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 110.0),
                        Sense::hover(),
                    );
                    ui.painter().rect_filled(rect, 4.0, canvas_dark());
                    draw_symbol(ui.painter(), &comp, rect, 3.0, canvas_ref());
                } else {
                    kit::section(ui, "pads", p);
                    egui::ScrollArea::vertical()
                        .id_salt("pcb-part-pads")
                        .max_height(190.0)
                        .show(ui, |ui| {
                            for (i, pad) in ed.pads.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!("#{}", i + 1))
                                            .monospace()
                                            .size(9.5)
                                            .color(p.faint),
                                    );
                                    for (label, val) in [
                                        ("x", &mut pad.x),
                                        ("y", &mut pad.y),
                                        ("w", &mut pad.w),
                                        ("h", &mut pad.h),
                                    ] {
                                        ui.label(
                                            egui::RichText::new(label).size(9.0).color(p.faint),
                                        );
                                        ui.add(
                                            egui::DragValue::new(val)
                                                .speed(0.1)
                                                .range(-100.0..=100.0)
                                                .fixed_decimals(2),
                                        );
                                    }
                                    ui.checkbox(&mut pad.round, "redondo");
                                    if kit::quiet(ui, Some(icons::TRASH_2), "remover", p).clicked()
                                    {
                                        remove_pad = Some(i);
                                    }
                                });
                            }
                        });
                    ui.horizontal(|ui| {
                        if kit::quiet(ui, Some(icons::PLUS), "adicionar pad", p).clicked() {
                            add_pad = true;
                        }
                        ui.label(
                            egui::RichText::new(format!("{} pad(s)", ed.pads.len()))
                                .size(9.5)
                                .color(p.faint),
                        );
                    });
                    // mini preview
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 86.0),
                        Sense::hover(),
                    );
                    ui.painter().rect_filled(rect, 4.0, canvas_dark());
                    if !ed.pads.is_empty() {
                        let (mut x0, mut y0, mut x1, mut y1) =
                            (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                        for pad in &ed.pads {
                            x0 = x0.min(pad.x - pad.w / 2.0);
                            y0 = y0.min(pad.y - pad.h / 2.0);
                            x1 = x1.max(pad.x + pad.w / 2.0);
                            y1 = y1.max(pad.y + pad.h / 2.0);
                        }
                        let span_x = (x1 - x0).max(1.0);
                        let span_y = (y1 - y0).max(1.0);
                        let s = ((rect.width() - 24.0) / span_x)
                            .min((rect.height() - 16.0) / span_y)
                            .min(16.0);
                        let cx = (x0 + x1) / 2.0;
                        let cy = (y0 + y1) / 2.0;
                        for pad in &ed.pads {
                            let c = rect.center() + Vec2::new((pad.x - cx) * s, (pad.y - cy) * s);
                            let sz = egui::vec2((pad.w * s).max(2.0), (pad.h * s).max(2.0));
                            if pad.round {
                                ui.painter()
                                    .circle_filled(c, sz.x.min(sz.y) / 2.0, p.accent);
                            } else {
                                ui.painter().rect_filled(
                                    Rect::from_center_size(c, sz),
                                    1.0,
                                    p.accent,
                                );
                            }
                        }
                    }
                }
                if let Some(msg) = &ed.msg {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(msg).size(9.5).color(p.error));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if kit::primary(ui, "salvar na biblioteca", p).clicked() {
                        save = true;
                    }
                    if kit::quiet(ui, None, "cancelar", p).clicked() {
                        close = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        hint(ui, "esc", "fechar", p);
                    });
                });
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    close = true;
                }
            });
        if let Some(i) = remove_pad {
            if i < ed.pads.len() {
                ed.pads.remove(i);
            }
        }
        if add_pad {
            ed.pads.push(board_lib::PadSpec {
                x: 0.0,
                y: 0.0,
                w: 1.6,
                h: 1.6,
                round: true,
            });
        }
        if save {
            match self.save_part_editor(root, &ed) {
                Ok(msg) => {
                    self.remember_library(&ed.name);
                    self.save_pcb_prefs(root);
                    self.status = Some(msg);
                    close = true;
                }
                Err(e) => {
                    ed.msg = Some(e);
                }
            }
        }
        if !close {
            self.part_editor = Some(ed);
        }
    }

    fn sheet_external_change(&mut self, ctx: &egui::Context, root: &Path, p: Palette) {
        let Some(ch) = self.external_change.clone() else {
            return;
        };
        let mut reload = false;
        let mut keep = false;
        let size = sheet_size(ctx, 540.0, 310.0);
        egui::Window::new("arquivo mudou no disco")
            .id(egui::Id::unique("pcb-external-change"))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_size(size)
            .vscroll(true)
            .frame(sheet_frame(p))
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("arquivo mudou no disco")
                        .font(kit::medium(14.0))
                        .color(p.text),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!("mudou fora do app: {}", ch.files.join(", ")))
                        .size(10.5)
                        .color(ui_warn(p)),
                );
                ui.add_space(6.0);
                if let Some(pcb) = &ch.pcb {
                    ui.label(
                        egui::RichText::new(format!(
                            "placa: {} · {} pegadas · {} trilhas · {} vias",
                            pcb.name,
                            pcb.footprints.len(),
                            pcb.tracks.len(),
                            pcb.vias.len()
                        ))
                        .size(10.0)
                        .color(p.text),
                    );
                }
                if let Some(sch) = &ch.schematic {
                    ui.label(
                        egui::RichText::new(format!(
                            "esquema: {} componentes · {} fios · {} rótulos",
                            sch.comps.len(),
                            sch.wires.len(),
                            sch.labels.len()
                        ))
                        .size(10.0)
                        .color(p.text),
                    );
                }
                if let Some(rules) = &ch.rules {
                    ui.label(
                        egui::RichText::new(format!(
                            "regras: clearance {:.2} mm · {} exclusões",
                            rules.clearance,
                            rules.exclusions.len()
                        ))
                        .size(10.0)
                        .color(p.text),
                    );
                }
                for e in &ch.errors {
                    ui.label(
                        egui::RichText::new(format!("! {e}"))
                            .size(9.5)
                            .color(p.error),
                    );
                }
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "recarregar substitui o que está no app pelo que está no disco (entra no undo). manter o meu ignora esta mudança até a próxima alteração no disco.",
                    )
                    .size(9.5)
                    .color(p.faint),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let clicked = ui
                        .add_enabled_ui(ch.errors.is_empty(), |ui| {
                            kit::primary(ui, "recarregar do disco", p).clicked()
                        })
                        .inner;
                    if clicked {
                        reload = true;
                    }
                    if kit::button(ui, Some(icons::X), "manter o meu", p).clicked() {
                        keep = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        hint(ui, "esc", "manter o meu", p);
                    });
                });
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    keep = true;
                }
            });
        if reload {
            self.reload_external_change(root);
        }
        if keep {
            self.keep_external_change();
        }
    }

    fn sheet_new_project(&mut self, ctx: &egui::Context, root: &Path, p: Palette) {
        let mut create = false;
        let mut cancel = false;
        let msg = self.sheet_msg.clone();
        let size = sheet_size(ctx, 460.0, 290.0);
        egui::Window::new("novo projeto")
            .id(egui::Id::unique("pcb-new-project"))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_size(size)
            .vscroll(true)
            .frame(sheet_frame(p))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("novo projeto")
                            .font(kit::medium(14.0))
                            .color(p.text),
                    );
                });
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "os arquivos atuais do PCB são copiados para Dev/backups/ antes de começar.",
                    )
                    .size(10.0)
                    .color(p.faint),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("modelo").size(10.5).color(p.faint));
                    for (i, label) in [
                        (0u8, "vazio"),
                        (1, "divisor"),
                        (2, "fonte"),
                        (3, "filtro RC"),
                    ] {
                        if kit::chip(ui, None, label, self.new_template == i, p).clicked() {
                            self.new_template = i;
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("nome").size(10.5).color(p.faint));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_name)
                            .hint_text("placa")
                            .desired_width(200.0),
                    );
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("largura").size(10.5).color(p.faint));
                    ui.add(egui::TextEdit::singleline(&mut self.new_w).desired_width(60.0));
                    ui.label(egui::RichText::new("mm").size(10.0).color(p.faint));
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new("altura").size(10.5).color(p.faint));
                    ui.add(egui::TextEdit::singleline(&mut self.new_h).desired_width(60.0));
                    ui.label(egui::RichText::new("mm").size(10.0).color(p.faint));
                });
                let w_ok: Option<f32> = self.new_w.trim().parse().ok();
                let h_ok: Option<f32> = self.new_h.trim().parse().ok();
                let dims_ok = w_ok.is_some_and(|w| (20.0..=1000.0).contains(&w))
                    && h_ok.is_some_and(|h| (20.0..=1000.0).contains(&h));
                if w_ok.is_none() || h_ok.is_none() {
                    ui.label(
                        egui::RichText::new("largura e altura precisam ser números em mm.")
                            .size(9.5)
                            .color(p.error),
                    );
                } else if !dims_ok {
                    ui.label(
                        egui::RichText::new(
                            "use medidas entre 20 e 1000 mm (o inspetor aceita 10–2000 mm depois).",
                        )
                        .size(9.5)
                        .color(p.error),
                    );
                }
                sheet_feedback(ui, msg.as_ref(), p);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let clicked = ui
                        .add_enabled_ui(dims_ok, |ui| kit::primary(ui, "criar", p).clicked())
                        .inner;
                    if clicked {
                        create = true;
                    }
                    if kit::quiet(ui, None, "cancelar", p).clicked() {
                        cancel = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        hint(ui, "enter", "criar", p);
                        hint(ui, "esc", "cancelar", p);
                    });
                });
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    cancel = true;
                }
                if dims_ok && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    create = true;
                }
            });
        if cancel {
            self.new_project_open = false;
            self.sheet_msg = None;
        }
        if create {
            let name = self.new_name.trim().to_string();
            let name = if name.is_empty() {
                "placa".to_string()
            } else {
                name
            };
            let w: f32 = self.new_w.trim().parse().unwrap_or(100.0);
            let h: f32 = self.new_h.trim().parse().unwrap_or(80.0);
            if !(20.0..=1000.0).contains(&w) || !(20.0..=1000.0).contains(&h) {
                self.sheet_msg = Some(("tamanho inválido: use de 20 a 1000 mm.".into(), true));
                return;
            }
            match self.backup_pcb(root) {
                Ok(backup) => {
                    self.new_project_open = false;
                    self.sheet_msg = None;
                    self.clear_undo();
                    self.schematic = Schematic::default();
                    self.pcb = Pcb::new(&name, w, h);
                    if self.new_template != 0 {
                        self.schematic = template_schematic(self.new_template);
                        let templates = board_lib::template_map(&self.user_library);
                        let _ = self.pcb.sync_from_schematic(&self.schematic, &templates);
                        self.sch_dirty = false;
                    }
                    self.pcb_rel = Some("Dev/placa.json".into());
                    self.solution = None;
                    self.circuit_error = None;
                    self.sim_derived = None;
                    self.sim_lines.clear();
                    self.sim_plot = None;
                    self.sel_comp = None;
                    self.sel_fp = None;
                    self.sel_pad = None;
                    self.sel_track = None;
                    self.sel_via = None;
                    self.sel_label = None;
                    self.sel_net = None;
                    self.montagem.clear();
                    self.montagem_sel = None;
                    self.sch_dirty = false;
                    self.pcb_layer = Layer::Top;
                    self.pcb_zoom = 1.0;
                    self.pcb_pan = Vec2::ZERO;
                    self.sch_zoom = 1.0;
                    self.sch_pan = Vec2::ZERO;
                    self.recompute_checks();
                    self.pcb_touch();
                    self.pcb_save_now(root);
                    self.status = Some(format!(
                        "projeto novo «{name}» ({w:.0}×{h:.0} mm) · backup em {backup}"
                    ));
                }
                Err(e) => {
                    self.sheet_msg = Some((format!("não consegui fazer backup: {e}"), true));
                }
            }
        }
    }

    fn sheet_sync(&mut self, ctx: &egui::Context, root: &Path, p: Palette) {
        let Some((next, report)) = self.sync_preview.take() else {
            return;
        };
        let mut apply = false;
        let mut cancel = false;
        let msg = self.sheet_msg.clone();
        let size = sheet_size(ctx, 500.0, 360.0);
        egui::Window::new("atualizar placa")
            .id(egui::Id::unique("pcb-sync-preview"))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_size(size)
            .vscroll(true)
            .frame(sheet_frame(p))
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("atualizar placa a partir do esquema")
                        .font(kit::medium(14.0))
                        .color(p.text),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{} · {} componente(s) sem pegada usam a genérica",
                        report.summary(),
                        report.no_footprint.len()
                    ))
                    .size(10.5)
                    .color(p.muted),
                );
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .id_salt("pcb-sync-list")
                    .max_height(190.0)
                    .show(ui, |ui| {
                        for c in &report.changes {
                            let (mark, col) = match c.kind {
                                techne_core::eda::SyncKind::Added => ("+", ui_ok(p)),
                                techne_core::eda::SyncKind::Updated => ("~", p.accent_strong),
                                techne_core::eda::SyncKind::Removed => ("−", p.error),
                                techne_core::eda::SyncKind::Kept => ("·", p.faint),
                            };
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    egui::RichText::new(mark).monospace().size(10.5).color(col),
                                );
                                ui.label(
                                    egui::RichText::new(&c.reference)
                                        .monospace()
                                        .size(10.5)
                                        .color(p.text),
                                );
                                ui.label(egui::RichText::new(&c.detail).size(10.0).color(p.muted));
                            });
                        }
                        for w in &report.warnings {
                            ui.label(
                                egui::RichText::new(format!("! {w}"))
                                    .size(9.5)
                                    .color(ui_warn(p)),
                            );
                        }
                        if report
                            .changes
                            .iter()
                            .all(|c| matches!(c.kind, techne_core::eda::SyncKind::Kept))
                        {
                            ui.label(
                                egui::RichText::new("nenhuma pegada muda de forma; só metadados.")
                                    .size(9.5)
                                    .color(p.faint),
                            );
                        }
                    });
                sheet_feedback(ui, msg.as_ref(), p);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if kit::primary(ui, "aplicar", p).clicked() {
                        apply = true;
                    }
                    if kit::quiet(ui, None, "cancelar", p).clicked() {
                        cancel = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        hint(ui, "enter", "aplicar", p);
                        hint(ui, "esc", "cancelar", p);
                    });
                });
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    cancel = true;
                }
                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    apply = true;
                }
            });
        if apply {
            self.apply_sync(root, next, report);
        } else if cancel {
            self.sync_preview = None;
            self.sheet_msg = None;
            self.status = Some("sincronização cancelada.".into());
        } else {
            self.sync_preview = Some((next, report));
        }
    }

    fn sheet_import(&mut self, ctx: &egui::Context, root: &Path, p: Palette) {
        let Some((pcb, report, file)) = self.import_preview.take() else {
            return;
        };
        let mut apply = false;
        let mut cancel = false;
        let summary = report.summary();
        let msg = self.sheet_msg.clone();
        let size = sheet_size(ctx, 520.0, 380.0);
        egui::Window::new("importar KiCad")
            .id(egui::Id::unique("pcb-import-preview"))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_size(size)
            .vscroll(true)
            .frame(sheet_frame(p))
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("importar .kicad_pcb")
                        .font(kit::medium(14.0))
                        .color(p.text),
                );
                ui.add_space(4.0);
                let short: String = file.chars().rev().take(52).collect::<String>().chars().rev().collect();
                ui.label(egui::RichText::new(short).monospace().size(10.0).color(p.muted));
                ui.add_space(4.0);
                ui.label(egui::RichText::new(&summary).size(11.0).color(p.text));
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .id_salt("pcb-import-list")
                    .max_height(180.0)
                    .show(ui, |ui| {
                        for (kind, n) in &report.preserved {
                            ui.label(
                                egui::RichText::new(format!(
                                    "· preservado sem edição: {n} × {kind}"
                                ))
                                .size(10.0)
                                .color(p.muted),
                            );
                        }
                        for w in &report.warnings {
                            ui.label(
                                egui::RichText::new(format!("! {w}"))
                                    .size(9.5)
                                    .color(ui_warn(p)),
                            );
                        }
                        for u in &report.unsupported {
                            ui.label(
                                egui::RichText::new(format!("· {u}"))
                                    .size(9.5)
                                    .color(p.faint),
                            );
                        }
                    });
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "o projeto atual vai para Dev/backups/ antes de ser substituído; o arquivo de origem não é alterado.",
                    )
                    .size(9.5)
                    .color(p.faint),
                );
                sheet_feedback(ui, msg.as_ref(), p);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if kit::primary(ui, "importar", p).clicked() {
                        apply = true;
                    }
                    if kit::quiet(ui, None, "cancelar", p).clicked() {
                        cancel = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        hint(ui, "enter", "importar", p);
                        hint(ui, "esc", "cancelar", p);
                    });
                });
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    cancel = true;
                }
                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    apply = true;
                }
            });
        if apply {
            self.apply_import(root, pcb, report, &file);
        } else if cancel {
            self.sheet_msg = None;
            self.status = Some("importação cancelada.".into());
        } else {
            self.import_preview = Some((pcb, report, file));
        }
    }

    fn sheet_fab(&mut self, ctx: &egui::Context, root: &Path, p: Palette) {
        let mut export = false;
        let mut close = false;
        let mut open = false;
        let mut view = false;
        let mut ibom = false;
        let mut problems = false;
        let mut zip = false;
        self.pcb_preview.poll_fab();
        let stale = self.checks_stale || self.pcb_check_due.is_some();
        let health = board_drc::board_health(
            &self.pcb,
            &self.erc_report,
            &self.drc_report,
            &self.parity_report,
            stale,
            self.sch_dirty,
        );
        let items = fab::preflight_with(&self.pcb, health.errors, health.open_connections, stale);
        let all_ok = items.iter().all(|i| i.ok);
        let slug = techne_core::techne::slug(&self.pcb.name);
        let dir_rel = format!("Dev/fabricacao/{slug}");
        let report = self.fab_report.clone();
        let name = self.pcb.name.clone();
        let msg = self.sheet_msg.clone();
        let out_desc = fab_output_description(&self.pcb, &slug);
        let airwires = self.board_airwires().len();
        let zip_busy = self.pcb_preview.fabricating;
        let zip_status = self.pcb_preview.fab_status.clone();
        let zip_error = self.pcb_preview.fab_error.clone();
        let size = sheet_size(ctx, 600.0, 450.0);
        egui::Window::new("fabricação")
            .id(egui::Id::unique("pcb-fab-sheet"))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_size(size)
            .vscroll(true)
            .frame(sheet_frame(p))
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("fabricação")
                        .font(kit::medium(14.0))
                        .color(p.text),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{} · {:.0}×{:.0} mm · {} pegadas · {} pads",
                        name,
                        self.pcb.width,
                        self.pcb.height,
                        self.pcb.footprints.len(),
                        self.pcb.pad_worlds().len()
                    ))
                    .size(10.5)
                    .color(p.muted),
                );
                ui.add_space(6.0);
                kit::section(ui, "pré-voo", p);
                for it in &items {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(if it.ok { "✓" } else { "!" })
                                .monospace()
                                .size(10.5)
                                .color(if it.ok { ui_ok(p) } else { p.error }),
                        );
                        ui.label(
                            egui::RichText::new(&it.label).size(10.5).color(p.text),
                        );
                        if !it.detail.is_empty() {
                            ui.label(
                                egui::RichText::new(&it.detail).size(9.5).color(p.faint),
                            );
                        }
                    });
                }
                ui.label(
                    egui::RichText::new(format!(
                        "airwires visuais: {airwires} · conexões abertas (regra DRC): {}",
                        health.open_connections
                    ))
                    .size(9.5)
                    .color(p.faint),
                );
                if stale {
                    ui.label(
                        egui::RichText::new(
                            "verificação desatualizada — rode a verificação antes de exportar.",
                        )
                        .size(9.5)
                        .color(ui_warn(p)),
                    );
                }
                ui.add_space(6.0);
                kit::section(ui, "saída", p);
                ui.label(
                    egui::RichText::new(out_desc)
                        .size(9.5)
                        .color(p.muted),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "destino: {dir_rel}/ · pré-voo derivado de board_health (DRC/ERC/paridade)"
                    ))
                    .size(9.5)
                    .color(p.faint),
                );
                ui.add_space(8.0);
                if let Some(rep) = &report {
                    let _ = kit::done_row(
                        ui,
                        icons::CHECK,
                        "exportado",
                        &format!("{} arquivos · {}", rep.files.len(), rep.dir),
                        p,
                    );
                    for w in &rep.warnings {
                        ui.label(egui::RichText::new(format!("! {w}")).size(9.5).color(ui_warn(p)));
                    }
                }
                if !all_ok {
                    ui.label(
                        egui::RichText::new(
                            "há pendências no pré-voo; exportar mesmo assim grava o aviso no manifest.json.",
                        )
                        .size(9.5)
                        .color(ui_warn(p)),
                    );
                }
                if zip_busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new(
                                zip_status
                                    .as_deref()
                                    .unwrap_or("gerando ZIP de fabricação…"),
                            )
                            .size(9.5)
                            .color(p.muted),
                        );
                    });
                } else if let Some(err) = &zip_error {
                    ui.label(egui::RichText::new(err).size(9.5).color(p.error));
                } else if let Some(status) = &zip_status {
                    ui.label(egui::RichText::new(status).size(9.5).color(p.muted));
                }
                sheet_feedback(ui, msg.as_ref(), p);
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if all_ok {
                        if kit::primary(ui, "exportar tudo", p).clicked() {
                            export = true;
                        }
                    } else {
                        if kit::primary(ui, "ver problemas", p).clicked() {
                            problems = true;
                        }
                        if kit::button(ui, Some(icons::DOWNLOAD), "exportar mesmo assim", p)
                            .on_hover_text(
                                "grava também com pendências; o aviso fica no manifest.json",
                            )
                            .clicked()
                        {
                            export = true;
                        }
                    }
                    if kit::button(ui, Some(icons::ARCHIVE), "ZIP para fabricante…", p)
                        .on_hover_text(
                            "ZIP opcional (techne_eda_fab) a partir do mesmo estado; o pacote do projeto continua em Dev/fabricacao/<slug>/",
                        )
                        .clicked()
                    {
                        zip = true;
                    }
                    if kit::button(ui, Some(icons::TABLE), "iBOM HTML", p)
                        .on_hover_text("BOM interativa offline em Dev/fabricacao/<slug>/ibom.html")
                        .clicked()
                    {
                        ibom = true;
                    }
                    if report.is_some() {
                        if kit::button(ui, Some(icons::IMAGE), "ver Gerbers", p).clicked() {
                            view = true;
                        }
                        if kit::button(ui, Some(icons::FOLDER_OPEN), "abrir pasta", p).clicked() {
                            open = true;
                        }
                    }
                    if kit::quiet(ui, None, "fechar", p).clicked() {
                        close = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        hint(ui, "esc", "fechar", p);
                    });
                });
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    close = true;
                }
            });
        if export {
            if self.checks_stale || self.pcb_check_due.is_some() {
                self.recompute_checks();
            }
            let health = board_drc::board_health(
                &self.pcb,
                &self.erc_report,
                &self.drc_report,
                &self.parity_report,
                false,
                self.sch_dirty,
            );
            let items =
                fab::preflight_with(&self.pcb, health.errors, health.open_connections, false);
            match fab::write_fab_package_with_preflight(
                root,
                &self.pcb,
                &self.pcb.name,
                health.errors,
                health.open_connections,
                &items,
            ) {
                Ok(rep) => {
                    let msg = format!("fabricação: {} arquivos em {}", rep.files.len(), rep.dir);
                    self.sheet_msg = Some((msg.clone(), false));
                    self.status = Some(msg);
                    self.fab_report = Some(rep);
                }
                Err(e) => {
                    let msg = format!("não consegui exportar: {e}");
                    self.sheet_msg = Some((msg.clone(), true));
                    self.status = Some(msg);
                }
            }
        }
        if open {
            open_folder(&root.join(&dir_rel));
        }
        if ibom {
            match fab::write_ibom(root, &self.pcb, &self.montagem) {
                Ok(rel) => {
                    let msg = format!("iBOM salvo em {rel}");
                    self.sheet_msg = Some((msg.clone(), false));
                    self.status = Some(msg);
                }
                Err(e) => {
                    let msg = format!("não consegui exportar o iBOM: {e}");
                    self.sheet_msg = Some((msg.clone(), true));
                    self.status = Some(msg);
                }
            }
        }
        if zip {
            let text = techne_core::eda::kicad::export_pcb(&self.pcb);
            self.pcb_preview.board_name = self.pcb.name.clone();
            self.pcb_preview.pick_fab_zip(&text);
        }
        if problems {
            self.fab_open = false;
            self.sheet_msg = None;
            self.inspector_tab = 3;
            self.recompute_checks();
        }
        if view {
            self.fab_open = false;
            self.sheet_msg = None;
            self.open_gerber(root);
        }
        if close {
            self.fab_open = false;
            self.sheet_msg = None;
        }
    }

    // ── visualizador Gerber + conferência independente ─────────────────────
    pub(super) fn open_gerber(&mut self, root: &Path) {
        let slug = techne_core::techne::slug(&self.pcb.name);
        let dir = root.join("Dev/fabricacao").join(&slug);
        self.gerber_open = true;
        self.gerber_msg = None;
        self.gerber_verify = None;
        self.gerber_stale = !package_matches_pcb(root, &self.pcb, &slug);
        match techne_core::eda::gerber::load_fab_dir(&dir) {
            Ok((layers, drills)) => {
                self.gerber_visible = vec![true; layers.len()];
                self.gerber_layers = layers;
                self.gerber_drills = drills;
                self.gerber_zoom = 1.0;
                self.gerber_pan = Vec2::ZERO;
                match techne_core::eda::gerber::verify_dir(&dir, &self.pcb) {
                    Ok(rep) => self.gerber_verify = Some(rep),
                    Err(e) => self.gerber_msg = Some(format!("conferência indisponível: {e}")),
                }
            }
            Err(e) => {
                self.gerber_layers.clear();
                self.gerber_drills.clear();
                self.gerber_visible.clear();
                self.gerber_msg = Some(e);
            }
        }
    }

    fn gerber_sheet(&mut self, ctx: &egui::Context, root: &Path, p: Palette) {
        let mut close = false;
        let mut reload = false;
        let mut open_fab = false;
        let mut toggle: Option<usize> = None;
        let slug = techne_core::techne::slug(&self.pcb.name);
        let dir_rel = format!("Dev/fabricacao/{slug}");
        let (ox, oy) = self.pcb.origin;
        let (bw, bh) = (self.pcb.width, self.pcb.height);
        let mut zoom = self.gerber_zoom;
        let mut pan = self.gerber_pan;
        let layers = &self.gerber_layers;
        let drills = &self.gerber_drills;
        let visible = &self.gerber_visible;
        let show_drills = self.gerber_show_drills;
        let verify = self.gerber_verify.as_ref();
        let msg = self.gerber_msg.as_ref();
        let stale = self.gerber_stale;
        let size = sheet_size(ctx, 820.0, 650.0);
        let win_h = size[1];
        egui::Window::new("visualizador Gerber")
            .id(egui::Id::unique("pcb-gerber-viewer"))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_size(size)
            .vscroll(true)
            .frame(sheet_frame(p))
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("visualizador Gerber")
                        .font(kit::medium(14.0))
                        .color(p.text),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "{dir_rel}/ · 7 camadas Gerber (F.Cu, B.Cu, F.Mask, B.Mask, F.SilkS, B.SilkS, Edge.Cuts) e furos.drl"
                    ))
                    .size(9.5)
                    .color(p.muted),
                );
                if let Some(e) = msg {
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(e).size(10.5).color(ui_warn(p)));
                }
                if layers.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(
                            "nenhum pacote de fabricação neste projeto ainda. exporte pela folha de fabricação (pré-voo + 14 arquivos).",
                        )
                        .size(10.5)
                        .color(p.muted),
                    );
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if kit::primary(ui, "abrir fabricação…", p).clicked() {
                            open_fab = true;
                        }
                        if kit::button(ui, Some(icons::UNDO_2), "recarregar do disco", p).clicked()
                        {
                            reload = true;
                        }
                        if kit::quiet(ui, None, "fechar", p).clicked() {
                            close = true;
                        }
                    });
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        close = true;
                    }
                    return;
                }
                if stale {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            "! pacote desatualizado em relação à placa atual — exporte de novo na folha de fabricação (a conferência pode acusar diferenças antigas).",
                        )
                        .size(9.5)
                        .color(ui_warn(p)),
                    );
                }
                ui.add_space(4.0);
                // layer toggles
                ui.horizontal_wrapped(|ui| {
                    for (i, l) in layers.iter().enumerate() {
                        let on = visible.get(i).copied().unwrap_or(false);
                        let name = l.name.as_str();
                        let col = gerber_color(l.kind());
                        let label = format!("{name} · {} flashes · {} traços", l.flashes.len(), l.strokes.len());
                        let resp = kit::chip(ui, None, &label, on, p);
                        // color swatch over the chip
                        ui.painter().circle_filled(
                            resp.rect.left_top() + Vec2::new(8.0, 8.0),
                            3.0,
                            col,
                        );
                        if resp.clicked() {
                            toggle = Some(i);
                        }
                    }
                    if kit::chip(
                        ui,
                        None,
                        &format!("furos · {}", drills.len()),
                        show_drills,
                        p,
                    )
                    .clicked()
                    {
                        self.gerber_show_drills = !show_drills;
                    }
                });
                ui.add_space(4.0);
                // board canvas (adapted to the window height)
                let canvas_h = (win_h - 280.0).clamp(140.0, 340.0);
                let size = egui::vec2(ui.available_width(), canvas_h);
                let (resp, painter) = ui.allocate_painter(size, Sense::drag());
                let rect = resp.rect;
                painter.rect_filled(rect, 4.0, canvas_dark());
                let clip = painter.with_clip_rect(rect.intersect(ui.clip_rect()));
                let s = fit_scale(rect, bw, bh, zoom);
                let center = rect.center() + pan;
                let to_screen = |gx: f32, gy: f32| -> Pos2 {
                    Pos2::new(
                        center.x + (gx - (ox + bw / 2.0)) * s,
                        center.y - (gy - (oy + bh / 2.0)) * s,
                    )
                };
                // board background / outline
                clip.rect_filled(
                    Rect::from_center_size(center, egui::vec2(bw * s, bh * s)),
                    0.0,
                    board_bg(),
                );
                for (i, l) in layers.iter().enumerate() {
                    if !visible.get(i).copied().unwrap_or(false) {
                        continue;
                    }
                    let col = gerber_color(l.kind());
                    let stroke_col = match l.kind() {
                        "mask_top" | "mask_bottom" => col.gamma_multiply(0.55),
                        _ => col,
                    };
                    for stroke in &l.strokes {
                        let a = to_screen(stroke.a.0, stroke.a.1);
                        let b = to_screen(stroke.b.0, stroke.b.1);
                        clip.line_segment(
                            [a, b],
                            Stroke::new((stroke.diameter * s).max(1.0), stroke_col),
                        );
                    }
                    for region in &l.regions {
                        if region.points.len() < 3 {
                            continue;
                        }
                        let pts: Vec<Pos2> = region
                            .points
                            .iter()
                            .map(|q| to_screen(q.0, q.1))
                            .collect();
                        let fill = col.gamma_multiply(0.45);
                        clip.add(egui::Shape::convex_polygon(
                            pts.clone(),
                            fill,
                            Stroke::new(0.6_f32, col),
                        ));
                        clip.add(egui::Shape::closed_line(pts, Stroke::new(0.5_f32, col)));
                    }
                    for f in &l.flashes {
                        let c = to_screen(f.x, f.y);
                        match f.aperture {
                            techne_core::eda::gerber::Aperture::Circle(d) => {
                                clip.circle_filled(c, (d / 2.0 * s).max(0.8), col);
                            }
                            techne_core::eda::gerber::Aperture::Rect { w, h } => {
                                let r = Rect::from_center_size(
                                    c,
                                    egui::vec2((w * s).max(1.0), (h * s).max(1.0)),
                                );
                                clip.rect_filled(r, 0.0, col);
                            }
                        }
                    }
                }
                if show_drills {
                    for d in drills {
                        let c = to_screen(d.x, d.y);
                        let r = (d.diameter / 2.0 * s).max(0.8);
                        clip.circle_filled(c, r, canvas_dark());
                        clip.circle_stroke(c, r, Stroke::new(0.6_f32, pad_color()));
                    }
                }
                // canvas interactions: drag pan, wheel zoom at centre
                if resp.dragged_by(egui::PointerButton::Primary) {
                    pan += resp.drag_delta();
                }
                if resp.hovered() {
                    let dy = ui.input(|i| i.smooth_scroll_delta.y);
                    if dy.abs() > 0.0 {
                        zoom = (zoom * (dy * 0.0025).exp()).clamp(0.3, 30.0);
                    }
                }
                ui.label(
                    egui::RichText::new(
                        "arraste: pan · roda: zoom · clique no nome da camada para mostrar/ocultar · esc: fechar",
                    )
                    .size(9.0)
                    .color(p.faint),
                );
                ui.add_space(4.0);
                // verification report
                kit::section(ui, "conferência Gerber + furos × netlist", p);
                if let Some(rep) = verify {
                    let col = match rep.verdict.as_str() {
                        "ok" => ui_ok(p),
                        "inconclusivo" => ui_warn(p),
                        _ => p.error,
                    };
                    ui.label(
                        egui::RichText::new(rep.summary())
                            .monospace()
                            .size(10.0)
                            .color(col),
                    );
                    egui::ScrollArea::vertical()
                        .max_height(130.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for f in &rep.pads_missing {
                                ui.label(
                                    egui::RichText::new(format!("! pad sem flash: {f}"))
                                        .size(9.5)
                                        .color(p.error),
                                );
                            }
                            for o in &rep.opens {
                                ui.label(
                                    egui::RichText::new(format!("! aberta: {o}"))
                                        .size(9.5)
                                        .color(p.error),
                                );
                            }
                            for s in &rep.shorts {
                                ui.label(
                                    egui::RichText::new(format!("! curto: {s}"))
                                        .size(9.5)
                                        .color(p.error),
                                );
                            }
                            for w in &rep.warnings {
                                ui.label(
                                    egui::RichText::new(format!("? {w}"))
                                        .size(9.5)
                                        .color(ui_warn(p)),
                                );
                            }
                            for n in &rep.notes {
                                ui.label(
                                    egui::RichText::new(n).size(9.0).color(p.faint),
                                );
                            }
                        });
                    if !rep.pads_missing.is_empty()
                        || !rep.opens.is_empty()
                        || !rep.shorts.is_empty()
                    {
                        ui.label(
                            egui::RichText::new(
                                "a conferência lê os Gerbers e refaz o cobre (flashes, traços, furos) contra os pads/redes da placa; não é prova formal e regiões/arcos são aproximados.",
                            )
                            .size(9.0)
                            .color(p.faint),
                        );
                    }
                } else if msg.is_none() {
                    ui.label(
                        egui::RichText::new("sem relatório de conferência").size(9.5).color(p.faint),
                    );
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if kit::button(ui, Some(icons::UNDO_2), "recarregar do disco", p).clicked() {
                        reload = true;
                    }
                    if kit::quiet(ui, None, "fechar", p).clicked() {
                        close = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        hint(ui, "esc", "fechar", p);
                    });
                });
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    close = true;
                }
            });
        if let Some(i) = toggle {
            if let Some(v) = self.gerber_visible.get_mut(i) {
                *v = !*v;
            }
        }
        if !layers.is_empty() {
            self.gerber_zoom = zoom;
            self.gerber_pan = pan;
        }
        if reload {
            self.open_gerber(root);
        }
        if open_fab {
            self.gerber_open = false;
            if self.checks_stale || self.pcb_check_due.is_some() {
                self.recompute_checks();
            }
            self.fab_open = true;
            self.fab_report = None;
            self.sheet_msg = None;
            self.pcb_preview.fab_status = None;
            self.pcb_preview.fab_error = None;
        }
        if close {
            self.gerber_open = false;
        }
    }

    // ── seleção e foco compartilhados ──────────────────────────────────────
    fn cross_select_comp(&mut self, idx: usize) {
        self.sel_comp = Some(idx);
        self.sel_label = None;
        self.sel_fps.clear();
        if let Some(c) = self.schematic.comps.get(idx) {
            if let Some(fi) = self
                .pcb
                .footprints
                .iter()
                .position(|f| f.reference == c.reference)
            {
                self.sel_fp = Some(fi);
                self.montagem_sel = Some(c.reference.clone());
                self.sel_pad = None;
                self.sel_track = None;
                self.sel_via = None;
            }
        }
    }

    fn cross_select_fp(&mut self, idx: usize) {
        self.sel_fp = Some(idx);
        self.sel_fps.clear();
        self.sel_pad = None;
        self.sel_track = None;
        self.sel_via = None;
        if let Some(f) = self.pcb.footprints.get(idx) {
            if let Some(ci) = self
                .schematic
                .comps
                .iter()
                .position(|c| c.reference == f.reference)
            {
                self.sel_comp = Some(ci);
            }
            self.montagem_sel = Some(f.reference.clone());
        }
    }

    fn clear_pcb_selection(&mut self) {
        self.sel_comp = None;
        self.sel_fp = None;
        self.sel_pad = None;
        self.sel_track = None;
        self.sel_via = None;
        self.sel_label = None;
        self.sel_net = None;
        self.montagem_sel = None;
        self.sel_fps.clear();
        self.marquee = None;
    }

    fn restore_snap(&mut self, snap: PcbSnap) {
        if self.pcb_undo.last().is_some_and(|l| {
            l.schematic == snap.schematic
                && l.pcb == snap.pcb
                && l.rules == snap.rules
                && l.montagem == snap.montagem
                && l.user_library == snap.user_library
        }) {
            self.pcb_undo.pop();
            self.pcb_history.note_undo();
        }
        self.schematic = snap.schematic;
        self.pcb = snap.pcb;
        self.drc_rules = snap.rules;
        self.montagem = snap.montagem;
        self.user_library = snap.user_library;
        self.sanitize_selection();
        self.bump_pcb_rev();
        self.pcb_touch();
    }

    pub(crate) fn go_to_finding(&mut self, e: &DrcError) {
        self.finding_marker = Some((e.x, e.y, e.text.clone()));
        if e.side == "esquema" {
            self.placa_view = PlacaView::Esquema;
            self.focus_sch = Some((e.x, e.y));
        } else {
            self.placa_view = PlacaView::Placa;
            self.focus_pcb = Some((e.x, e.y));
        }
        if let Some(r) = e.refs.first() {
            if let Some(ci) = self.schematic.comps.iter().position(|c| &c.reference == r) {
                self.cross_select_comp(ci);
            }
            if let Some(fi) = self.pcb.footprints.iter().position(|f| &f.reference == r) {
                self.cross_select_fp(fi);
            }
        }
        if !e.net.is_empty() {
            self.sel_net = Some(e.net.clone());
        }
        self.inspector_tab = 3;
    }

    /// Cached airwires for the current board revision.
    fn board_airwires(&mut self) -> &[((f32, f32), (f32, f32), String)] {
        let rev = self.pcb_rev;
        let stale = !matches!(self.ratsnest_cache.as_ref(), Some((r, _)) if *r == rev);
        if stale {
            let air = self.pcb.ratsnest();
            self.ratsnest_cache = Some((rev, air));
        }
        self.ratsnest_cache
            .as_ref()
            .map(|(_, v)| v.as_slice())
            .unwrap_or(&[])
    }

    /// Cached per-net metrics (name, pads, islands, routed mm).
    fn board_net_metrics(&mut self) -> Vec<(String, usize, usize, f32)> {
        let rev = self.pcb_rev;
        let stale = !matches!(self.nets_cache.as_ref(), Some((r, _)) if *r == rev);
        if stale {
            let nets: Vec<(String, usize, usize, f32)> = connect::board_nets(&self.pcb)
                .into_iter()
                .map(|(name, count)| {
                    let islands = connect::net_island_count(&self.pcb, &name);
                    let len = connect::net_length(&self.pcb, &name);
                    (name, count, islands, len)
                })
                .collect();
            self.nets_cache = Some((rev, nets));
        }
        self.nets_cache
            .as_ref()
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    }

    fn apply_board_pick(&mut self, pick: BoardPick) {
        self.finding_marker = None;
        self.sel_fps.clear();
        self.marquee = None;
        match pick {
            BoardPick::Pad(fi, pi) => {
                self.cross_select_fp(fi);
                self.sel_pad = Some((fi, pi));
                self.sel_track = None;
                self.sel_via = None;
                if let Some(f) = self.pcb.footprints.get(fi) {
                    if let Some(pad) = f.pads.get(pi) {
                        self.sel_net = (!pad.net.is_empty()).then(|| pad.net.clone());
                    }
                }
            }
            BoardPick::Via(vi) => {
                self.sel_fp = None;
                self.sel_pad = None;
                self.sel_track = None;
                self.sel_via = Some(vi);
                if let Some(v) = self.pcb.vias.get(vi) {
                    self.sel_net = (!v.net.is_empty()).then(|| v.net.clone());
                }
            }
            BoardPick::Track(ti) => {
                self.sel_fp = None;
                self.sel_pad = None;
                self.sel_via = None;
                self.sel_track = Some(ti);
                if let Some(t) = self.pcb.tracks.get(ti) {
                    self.sel_net = (!t.net.is_empty()).then(|| t.net.clone());
                }
            }
            BoardPick::Fp(fi) => {
                self.cross_select_fp(fi);
                self.sel_net = None;
            }
        }
        if self.inspector_tab != 1 && self.inspector_tab != 3 {
            self.inspector_tab = 0;
        }
    }

    // ── palco esquema ──────────────────────────────────────────────────────
    fn schematic_stage(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette, modal: bool) {
        let plain = !modal && !ui.ctx().egui_wants_keyboard_input() && !ui.ctx().any_popup_open();
        if plain {
            let mut set_tool: Option<SchTool> = None;
            let mut open_lib = false;
            let mut fit = false;
            let mut rotate_sel = false;
            let mut delete_sel = false;
            ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::W) {
                    set_tool = Some(SchTool::Wire);
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::L) {
                    set_tool = Some(SchTool::Label);
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::A) {
                    open_lib = true;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::R) {
                    rotate_sel = true;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::F) {
                    fit = true;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::E) {
                    self.inspector_tab = 0;
                    self.inspector_open = true;
                    self.inspector_focus = true;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
                {
                    delete_sel = true;
                }
            });
            if let Some(t) = set_tool {
                if self.sch_tool == t {
                    self.sch_tool = SchTool::Select;
                } else {
                    self.sch_tool = t;
                }
                self.wire_start = None;
                self.wire_base = None;
            }
            if open_lib {
                self.library_open = true;
            }
            if fit {
                self.sch_zoom = 1.0;
                self.sch_pan = Vec2::ZERO;
            }
            if rotate_sel {
                if let Some(i) = self.sel_comp {
                    if i < self.schematic.comps.len() {
                        self.remember_pcb_label("girar componente");
                        self.schematic.comps[i].rotation =
                            (self.schematic.comps[i].rotation + 90) % 360;
                        self.sch_dirty = true;
                        self.sim_derived = None;
                        self.pcb_touch();
                    }
                }
            }
            if delete_sel {
                if let Some(i) = self.sel_label {
                    if i < self.schematic.labels.len() {
                        self.remember_pcb_label("apagar rótulo");
                        self.schematic.labels.remove(i);
                        self.sel_label = None;
                        self.sch_dirty = true;
                        self.sim_derived = None;
                        self.pcb_touch();
                    }
                } else if let Some(i) = self.sel_comp {
                    if i < self.schematic.comps.len() {
                        self.remember_pcb_label("apagar componente");
                        self.schematic.comps.remove(i);
                        self.sel_comp = None;
                        self.sch_dirty = true;
                        self.sim_derived = None;
                        self.pcb_touch();
                    }
                }
            }
        }

        // toolbar
        let mut arm_symbol: Option<Symbol> = None;
        let mut arm_label = false;
        ui.horizontal_wrapped(|ui| {
            ui.add_space(2.0);
            for &(sym, label) in SCH_QUICK_SYMBOLS {
                let on = self.sch_tool == SchTool::Place(sym);
                if kit::chip(ui, Some(icons::COMPONENT), label, on, p).clicked() {
                    arm_symbol = Some(sym);
                }
            }
            let more = super::glyph_menu(ui, icons::ELLIPSIS, "mais símbolos…", p, |ui| {
                for &(sym, label) in SCH_QUICK_SYMBOLS.iter().chain(SCH_MORE_SYMBOLS.iter()) {
                    if kit::menu_item(ui, icons::COMPONENT, label, p) {
                        arm_symbol = Some(sym);
                    }
                }
            });
            let _ = more;
            ui.separator();
            ui.label(egui::RichText::new("rótulo").size(10.0).color(p.faint));
            ui.add(
                egui::TextEdit::singleline(&mut self.label_text)
                    .hint_text("GND")
                    .desired_width(70.0),
            );
            if kit::chip(
                ui,
                Some(icons::TYPE),
                "colocar",
                self.sch_tool == SchTool::Label,
                p,
            )
            .clicked()
            {
                arm_label = true;
            }
        });
        if let Some(sym) = arm_symbol {
            self.sch_tool = if self.sch_tool == SchTool::Place(sym) {
                SchTool::Select
            } else {
                self.sch_place_value.clear();
                SchTool::Place(sym)
            };
            self.wire_start = None;
            self.wire_base = None;
        }
        if arm_label {
            if self.label_text.trim().is_empty() {
                self.status = Some("digite o rótulo e clique em «colocar».".into());
            } else {
                self.sch_tool = if self.sch_tool == SchTool::Label {
                    SchTool::Select
                } else {
                    SchTool::Label
                };
                self.wire_start = None;
            }
        }
        crate::kit::hairline(ui, p);

        // body layout
        let full = fill_rect(ui);
        ui.painter().rect_filled(full, 0.0, p.bg);
        let status_h = 20.0;
        let side_w = if self.inspector_open {
            clamp_inspector_w(self.inspector_w)
        } else {
            0.0
        };
        let (body, rail, canvas, side) = stage_rects(full, status_h, side_w);
        let painter = ui.painter().clone();
        painter.vline(
            rail.max.x + 2.0,
            body.y_range(),
            Stroke::new(1.0_f32, p.border),
        );
        if side_w > 0.0 {
            painter.vline(
                side.min.x - 3.0,
                body.y_range(),
                Stroke::new(1.0_f32, p.border),
            );
            let handle = Rect::from_min_max(
                egui::pos2(side.min.x - 6.0, body.min.y),
                egui::pos2(side.min.x, body.max.y),
            );
            let hr = ui.interact(
                handle,
                egui::Id::unique("pcb-inspector-resize-sch"),
                Sense::drag(),
            );
            if hr.hovered() || hr.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if hr.dragged() {
                self.inspector_w = clamp_inspector_w(self.inspector_w - hr.drag_delta().x);
                self.mark_prefs_dirty();
            }
        }
        let active = match self.sch_tool {
            SchTool::Select => Some(0),
            SchTool::Wire => Some(1),
            SchTool::Rotate => Some(2),
            SchTool::Delete => Some(3),
            SchTool::Place(_) | SchTool::Label => None,
        };
        if let Some(i) = ui
            .scope_builder(egui::UiBuilder::new().max_rect(rail), |ui| {
                chrome::tool_rail(
                    ui,
                    &[
                        (icons::MOUSE_POINTER_2, "selecionar"),
                        (icons::SPLINE, "fio (W)"),
                        (icons::ROTATE_CW, "girar (R)"),
                        (icons::TRASH_2, "apagar"),
                    ],
                    active,
                    p,
                )
            })
            .inner
        {
            self.sch_tool = match i {
                1 => SchTool::Wire,
                2 => SchTool::Rotate,
                3 => SchTool::Delete,
                _ => SchTool::Select,
            };
            self.wire_start = None;
            self.wire_base = None;
        }

        painter.rect_filled(canvas, 4.0, canvas_dark());
        // focus request from palette/finding
        if let Some((fx, fy)) = self.focus_sch.take() {
            center_on(
                canvas,
                120.0,
                80.0,
                self.sch_zoom,
                &mut self.sch_pan,
                (fx, fy),
            );
        }
        let resp = ui.interact(
            canvas,
            egui::Id::unique("pcb-sch-canvas"),
            Sense::click_and_drag(),
        );

        // camera: wheel zoom at pointer, middle/space drag pan
        if resp.hovered() {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            if dy.abs() > 0.0 {
                if let Some(pos) = resp.hover_pos() {
                    zoom_at(
                        canvas,
                        120.0,
                        80.0,
                        &mut self.sch_zoom,
                        &mut self.sch_pan,
                        pos,
                        dy,
                    );
                }
            }
        }
        let space_down = ui.input(|i| i.key_down(egui::Key::Space));
        let panning = resp.dragged_by(egui::PointerButton::Middle)
            || (space_down && resp.dragged_by(egui::PointerButton::Primary));
        if panning {
            self.sch_pan += resp.drag_delta();
        }
        if let Some((fx, fy)) = self.focus_sch.take() {
            center_on(
                canvas,
                120.0,
                80.0,
                self.sch_zoom,
                &mut self.sch_pan,
                (fx, fy),
            );
        }
        let s = fit_scale(canvas, 120.0, 80.0, self.sch_zoom);
        let shifted = Rect::from_center_size(canvas.center() + self.sch_pan, canvas.size());

        // grid
        if self.show_grid {
            let grid = Color32::from_rgba_unmultiplied(0xb8, 0xc2, 0xb4, 26);
            let (x0, y0) = to_world(
                canvas,
                120.0,
                80.0,
                self.sch_zoom,
                self.sch_pan,
                canvas.left_top(),
            );
            let (x1, y1) = to_world(
                canvas,
                120.0,
                80.0,
                self.sch_zoom,
                self.sch_pan,
                canvas.right_bottom(),
            );
            let step = 2.5_f32;
            let mut gx = (x0 / step).floor() * step;
            while gx <= x1 {
                let sx = to_screen(canvas, 120.0, 80.0, self.sch_zoom, self.sch_pan, (gx, 0.0)).x;
                painter.vline(sx, canvas.y_range(), Stroke::new(0.6_f32, grid));
                gx += step;
            }
            let mut gy = (y0 / step).floor() * step;
            while gy <= y1 {
                let sy = to_screen(canvas, 120.0, 80.0, self.sch_zoom, self.sch_pan, (0.0, gy)).y;
                painter.hline(canvas.x_range(), sy, Stroke::new(0.6_f32, grid));
                gy += step;
            }
        }
        let clip = ui
            .painter()
            .with_clip_rect(canvas.intersect(ui.clip_rect()));
        // wires
        for w in &self.schematic.wires {
            let a = to_screen(canvas, 120.0, 80.0, self.sch_zoom, self.sch_pan, w.a);
            let b = to_screen(canvas, 120.0, 80.0, self.sch_zoom, self.sch_pan, w.b);
            clip.line_segment([a, b], Stroke::new(1.4_f32, canvas_sch_wire()));
        }
        // labels
        for (i, l) in self.schematic.labels.iter().enumerate() {
            let pos = to_screen(canvas, 120.0, 80.0, self.sch_zoom, self.sch_pan, (l.x, l.y));
            let selected = self.sel_label == Some(i);
            clip.text(
                pos + Vec2::new(6.0, -6.0),
                Align2::LEFT_BOTTOM,
                &l.text,
                FontId::monospace(9.5),
                if selected {
                    canvas_selected()
                } else {
                    canvas_label()
                },
            );
            if selected {
                clip.circle_stroke(pos, 4.0, Stroke::new(1.2_f32, canvas_selected()));
            }
        }
        // components
        for (i, c) in self.schematic.comps.iter().enumerate() {
            let selected = self.sel_comp == Some(i);
            let color = if selected {
                canvas_selected()
            } else {
                canvas_ref()
            };
            draw_symbol(&clip, c, shifted, self.sch_zoom, color);
            let center = to_screen(canvas, 120.0, 80.0, self.sch_zoom, self.sch_pan, (c.x, c.y));
            let off = 5.0 * s + 4.0;
            match c.symbol {
                Symbol::Ground => {
                    clip.text(
                        center + Vec2::new(0.0, off),
                        Align2::CENTER_TOP,
                        &c.reference,
                        FontId::proportional(9.5),
                        color,
                    );
                }
                _ => {
                    clip.text(
                        center - Vec2::new(0.0, off),
                        Align2::CENTER_BOTTOM,
                        &c.reference,
                        FontId::proportional(9.5),
                        color,
                    );
                    if !c.value.is_empty() {
                        clip.text(
                            center + Vec2::new(0.0, off),
                            Align2::CENTER_TOP,
                            &c.value,
                            FontId::proportional(9.5),
                            color,
                        );
                    }
                }
            }
        }
        // selected net pins in schematic
        if let Some(net) = &self.sel_net {
            let pins = self.schematic.pin_nets();
            for c in &self.schematic.comps {
                for (pin, x, y) in c.pins() {
                    if pins
                        .get(&(c.reference.clone(), pin))
                        .is_some_and(|n| n == net)
                    {
                        let pos =
                            to_screen(canvas, 120.0, 80.0, self.sch_zoom, self.sch_pan, (x, y));
                        clip.circle_stroke(pos, 4.0, Stroke::new(1.4_f32, canvas_selected()));
                    }
                }
            }
        }
        if self.schematic.comps.is_empty() {
            clip.text(
                canvas.center() - Vec2::new(0.0, 10.0),
                Align2::CENTER_CENTER,
                "esquema vazio",
                FontId::proportional(16.0),
                canvas_ref(),
            );
            clip.text(
                canvas.center() + Vec2::new(0.0, 14.0),
                Align2::CENTER_CENTER,
                "A abre a biblioteca · ⌘K busca comandos",
                FontId::proportional(10.5),
                canvas_airwire(),
            );
        }

        // pointer world (grid 2.5 mm + pin magnet within 8 screen px)
        let shift_down = ui.input(|i| i.modifiers.shift);
        let cursor_pos = resp.hover_pos().or_else(|| resp.interact_pointer_pos());
        let mut cursor_mm = None;
        let mut m = (0.0_f32, 0.0_f32);
        let mut pin_hit: Option<PinSnap> = None;
        let magnet_tool = matches!(
            self.sch_tool,
            SchTool::Place(_) | SchTool::Label | SchTool::Wire
        );
        if let Some(pos) = cursor_pos.filter(|pos| canvas.contains(*pos)) {
            let (wx, wy) = to_world(canvas, 120.0, 80.0, self.sch_zoom, self.sch_pan, pos);
            cursor_mm = Some((wx, wy));
            let (snapped, pin) =
                snap_sch_point(&self.schematic, wx, wy, s, shift_down || !magnet_tool);
            m = snapped;
            pin_hit = pin;
        }
        // ghost previews + snap feedback
        if resp.hovered() && cursor_mm.is_some() {
            if let Some(pin) = pin_hit {
                let pos = to_screen(
                    canvas,
                    120.0,
                    80.0,
                    self.sch_zoom,
                    self.sch_pan,
                    (pin.x, pin.y),
                );
                clip.circle_stroke(pos, 6.0, Stroke::new(1.5_f32, canvas_selected()));
                clip.circle_filled(pos, 1.8, canvas_selected());
                if let Some(c) = self.schematic.comps.get(pin.comp) {
                    clip.text(
                        pos + Vec2::new(10.0, -9.0),
                        Align2::LEFT_BOTTOM,
                        format!("{}.{}", c.reference, pin.pin),
                        FontId::monospace(9.5),
                        canvas_selected(),
                    );
                }
            }
            match self.sch_tool {
                SchTool::Place(sym) => {
                    let tmp = Comp {
                        reference: "?".into(),
                        value: self.sch_place_value.clone(),
                        symbol: sym,
                        x: m.0,
                        y: m.1,
                        rotation: 0,
                        footprint: String::new(),
                    };
                    let ghost = Color32::from_rgba_unmultiplied(0xff, 0xd1, 0x66, 170);
                    draw_symbol(&clip, &tmp, shifted, self.sch_zoom, ghost);
                    let pos = to_screen(canvas, 120.0, 80.0, self.sch_zoom, self.sch_pan, m);
                    clip.circle_stroke(pos, 2.5, Stroke::new(1.2_f32, canvas_selected()));
                }
                SchTool::Label => {
                    let text = self.label_text.trim();
                    if !text.is_empty() {
                        let pos = to_screen(canvas, 120.0, 80.0, self.sch_zoom, self.sch_pan, m);
                        clip.text(
                            pos + Vec2::new(6.0, -6.0),
                            Align2::LEFT_BOTTOM,
                            text,
                            FontId::monospace(9.5),
                            canvas_label(),
                        );
                    }
                }
                SchTool::Wire => {
                    if let (Some(a), Some(pos)) = (self.wire_start, cursor_pos) {
                        let pts = route45(a, m);
                        for w in pts.windows(2) {
                            let a =
                                to_screen(canvas, 120.0, 80.0, self.sch_zoom, self.sch_pan, w[0]);
                            let b =
                                to_screen(canvas, 120.0, 80.0, self.sch_zoom, self.sch_pan, w[1]);
                            clip.line_segment([a, b], Stroke::new(1.2_f32, canvas_selected()));
                        }
                        clip.circle_stroke(pos, 3.0, Stroke::new(1.0_f32, canvas_selected()));
                    }
                }
                _ => {}
            }
        }
        // finding marker
        if let Some((fx, fy, label)) = &self.finding_marker {
            let pos = to_screen(canvas, 120.0, 80.0, self.sch_zoom, self.sch_pan, (*fx, *fy));
            clip.circle_stroke(pos, 10.0, Stroke::new(1.6_f32, canvas_error()));
            clip.line_segment(
                [pos + Vec2::new(-14.0, 0.0), pos + Vec2::new(14.0, 0.0)],
                Stroke::new(0.8_f32, canvas_error()),
            );
            clip.text(
                pos + Vec2::new(14.0, -12.0),
                Align2::LEFT_BOTTOM,
                label,
                FontId::proportional(9.0),
                canvas_error(),
            );
        }

        // interaction
        if !modal && !panning {
            if resp.clicked_by(egui::PointerButton::Secondary) {
                if self.sch_tool == SchTool::Wire && self.wire_start.is_some() {
                    self.wire_start = None;
                    self.wire_base = None;
                    self.status = Some("fio encerrado.".into());
                } else if let Some(base) = self.wire_base.take() {
                    self.restore_snap(*base);
                    self.wire_start = None;
                    self.status = Some("fio cancelado.".into());
                }
            }
            if let Some(pos) = resp
                .interact_pointer_pos()
                .filter(|pos| canvas.contains(*pos))
            {
                let (wx, wy) = to_world(canvas, 120.0, 80.0, self.sch_zoom, self.sch_pan, pos);
                let magnet = matches!(
                    self.sch_tool,
                    SchTool::Place(_) | SchTool::Label | SchTool::Wire
                );
                let (m, _pin) = snap_sch_point(&self.schematic, wx, wy, s, shift_down || !magnet);
                let comp_tol = 22.0 / s;
                let label_tol = 12.0 / s;
                let drag_step = if shift_down { 1.25 } else { SCH_GRID };
                match self.sch_tool {
                    SchTool::Select => {
                        if resp.clicked() {
                            if let Some(i) = sch_hit_comp_tol(&self.schematic, wx, wy, comp_tol) {
                                self.cross_select_comp(i);
                                self.finding_marker = None;
                                self.status = Some(format!(
                                    "selecionado {}",
                                    self.schematic.comps[i].reference
                                ));
                            } else if let Some(i) =
                                sch_hit_label_tol(&self.schematic, wx, wy, label_tol)
                            {
                                self.sel_label = Some(i);
                                self.sel_comp = None;
                            } else {
                                self.sel_comp = None;
                                self.sel_label = None;
                                self.sel_net = None;
                            }
                        }
                        if resp.drag_started_by(egui::PointerButton::Primary) {
                            if let Some(i) = sch_hit_comp_tol(&self.schematic, wx, wy, comp_tol) {
                                self.remember_pcb_label("mover componente");
                                self.cross_select_comp(i);
                                let c = &self.schematic.comps[i];
                                self.drag_comp = Some((i, pos, c.x, c.y));
                                self.drag_label = None;
                            } else if let Some(i) =
                                sch_hit_label_tol(&self.schematic, wx, wy, label_tol)
                            {
                                self.remember_pcb_label("mover rótulo");
                                self.sel_label = Some(i);
                                let l = &self.schematic.labels[i];
                                self.drag_label = Some((i, pos, l.x, l.y));
                                self.drag_comp = None;
                            }
                        }
                        if resp.dragged() {
                            if let Some((i, start, ox, oy)) = self.drag_comp {
                                let d = pos - start;
                                if let Some(c) = self.schematic.comps.get_mut(i) {
                                    c.x = snap_step(ox + d.x / s, drag_step);
                                    c.y = snap_step(oy + d.y / s, drag_step);
                                }
                                self.sch_dirty = true;
                                self.sim_derived = None;
                                self.checks_stale = true;
                            } else if let Some((i, start, ox, oy)) = self.drag_label {
                                let d = pos - start;
                                if let Some(l) = self.schematic.labels.get_mut(i) {
                                    l.x = snap_step(ox + d.x / s, drag_step);
                                    l.y = snap_step(oy + d.y / s, drag_step);
                                }
                                self.sch_dirty = true;
                                self.checks_stale = true;
                            }
                        }
                        if resp.drag_stopped()
                            && (self.drag_comp.take().is_some() || self.drag_label.take().is_some())
                        {
                            self.sch_dirty = true;
                            self.sim_derived = None;
                            self.pcb_touch();
                            self.recompute_checks();
                            self.pcb_save_now(root);
                            self.status = Some("esquema salvo.".into());
                        }
                    }
                    SchTool::Place(sym) => {
                        if resp.clicked() {
                            self.remember_pcb_label("colocar símbolo");
                            let i = self.schematic.add(sym, m.0, m.1);
                            if !self.sch_place_value.is_empty() {
                                self.schematic.comps[i].value = self.sch_place_value.clone();
                            }
                            self.sel_comp = Some(i);
                            self.sel_label = None;
                            self.sch_dirty = true;
                            self.sim_derived = None;
                            self.pcb_touch();
                            self.recompute_checks();
                            self.pcb_save_now(root);
                            self.status = Some(format!(
                                "{} colocado · {} componentes.",
                                self.schematic.comps[i].reference,
                                self.schematic.comps.len()
                            ));
                        }
                    }
                    SchTool::Label => {
                        if resp.clicked() {
                            let text = self.label_text.trim().to_string();
                            if text.is_empty() {
                                self.status = Some("digite o rótulo antes de colocar.".into());
                            } else {
                                self.remember_pcb_label("colocar rótulo");
                                self.schematic.labels.push(Label {
                                    text: text.clone(),
                                    x: m.0,
                                    y: m.1,
                                });
                                self.sel_label = Some(self.schematic.labels.len() - 1);
                                self.sel_comp = None;
                                self.sch_dirty = true;
                                self.sim_derived = None;
                                self.pcb_touch();
                                self.recompute_checks();
                                self.pcb_save_now(root);
                                self.status = Some(format!(
                                    "rótulo {text} colocado em ({:.1}, {:.1}).",
                                    m.0, m.1
                                ));
                            }
                        }
                    }
                    SchTool::Wire => {
                        if resp.clicked() {
                            match self.wire_start {
                                None => {
                                    self.wire_base = Some(Box::new(self.snap()));
                                    self.remember_pcb_label("desenhar fio");
                                    self.wire_start = Some(m);
                                    self.status = Some(
                                        "clique no próximo ponto; direito encerra, esc cancela."
                                            .into(),
                                    );
                                }
                                Some(a) => {
                                    let pts = route45(a, m);
                                    for w in pts.windows(2) {
                                        if dist2(w[0], w[1]) > 1e-4 {
                                            self.schematic.wires.push(Wire { a: w[0], b: w[1] });
                                        }
                                    }
                                    self.wire_start = Some(m);
                                    self.sch_dirty = true;
                                    self.sim_derived = None;
                                    self.pcb_touch();
                                }
                            }
                        }
                    }
                    SchTool::Rotate => {
                        if resp.clicked() {
                            if let Some(i) = sch_hit_comp_tol(&self.schematic, wx, wy, comp_tol)
                                .or(self.sel_comp)
                            {
                                self.remember_pcb_label("girar componente");
                                if let Some(c) = self.schematic.comps.get_mut(i) {
                                    c.rotation = (c.rotation + 90) % 360;
                                }
                                self.sel_comp = Some(i);
                                self.sch_dirty = true;
                                self.sim_derived = None;
                                self.pcb_touch();
                                self.recompute_checks();
                            }
                        }
                    }
                    SchTool::Delete => {
                        if resp.clicked() {
                            if let Some(i) = sch_hit_comp_tol(&self.schematic, wx, wy, comp_tol) {
                                self.remember_pcb_label("apagar componente");
                                self.schematic.comps.remove(i);
                                self.sel_comp = None;
                                self.sel_label = None;
                                self.drag_label = None;
                                self.sch_dirty = true;
                                self.sim_derived = None;
                                self.pcb_touch();
                                self.recompute_checks();
                                self.pcb_save_now(root);
                            } else if let Some(i) =
                                sch_hit_label_tol(&self.schematic, wx, wy, label_tol)
                            {
                                self.remember_pcb_label("apagar rótulo");
                                self.schematic.labels.remove(i);
                                self.sel_label = None;
                                self.sch_dirty = true;
                                self.sim_derived = None;
                                self.pcb_touch();
                                self.recompute_checks();
                                self.pcb_save_now(root);
                            } else {
                                let wi = self
                                    .schematic
                                    .wires
                                    .iter()
                                    .position(|w| seg_point_dist((wx, wy), w.a, w.b) < 1.5);
                                if let Some(i) = wi {
                                    self.remember_pcb_label("apagar fio");
                                    self.schematic.wires.remove(i);
                                    self.sch_dirty = true;
                                    self.sim_derived = None;
                                    self.pcb_touch();
                                    self.recompute_checks();
                                    self.pcb_save_now(root);
                                }
                            }
                        }
                    }
                }
            }
        }

        // status bar
        let srect =
            egui::Rect::from_min_max(egui::pos2(full.min.x, full.max.y - status_h), full.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(srect), |ui| {
            let left = cursor_mm
                .map(|(x, y)| format!("x {x:6.2}  y {y:6.2} mm · grade 2,5 mm"))
                .unwrap_or_else(|| "x —  y — mm · grade 2,5 mm".into());
            let hint_txt = match self.sch_tool {
                SchTool::Select => {
                    "selecionar · arraste para mover · R gira · W fio · A símbolo · L rótulo"
                }
                SchTool::Place(_) => "clique para colocar · esc cancela",
                SchTool::Wire => "clique nos pontos · direito encerra · esc cancela",
                SchTool::Label => "clique para colocar o rótulo · esc cancela",
                SchTool::Rotate => "clique num componente para girar",
                SchTool::Delete => "clique num componente, fio ou rótulo",
            };
            let right = format!(
                "esquema · {hint_txt} · ímã de pino 8 px (shift: grade pura) · {} comp · {} fios",
                self.schematic.comps.len(),
                self.schematic.wires.len()
            );
            chrome::status_bar(ui, &left, &right, p);
        });
        // inspector
        if self.inspector_open {
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(side.shrink2(Vec2::new(2.0, 6.0))),
                |ui| {
                    self.inspector(ui, root, p);
                },
            );
        }
    }

    // ── palco placa ────────────────────────────────────────────────────────
    fn board_stage(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette, modal: bool) {
        let plain = !modal && !ui.ctx().egui_wants_keyboard_input() && !ui.ctx().any_popup_open();
        let mut key_via = false;
        let mut key_finish = false;
        if plain {
            let mut set_tool: Option<PcbTool> = None;
            let mut toggle_layer: Option<Layer> = None;
            let mut fit = false;
            let mut rotate_sel = false;
            let mut delete_sel = false;
            let mut open_lib = false;
            ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::X) {
                    set_tool = Some(PcbTool::Route);
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::V) {
                    key_via = true;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::A) {
                    open_lib = true;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::F) {
                    fit = true;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::R) {
                    rotate_sel = true;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::PageUp) {
                    toggle_layer = Some(Layer::Top);
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::PageDown) {
                    toggle_layer = Some(Layer::Bottom);
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::E) {
                    self.inspector_tab = 0;
                    self.inspector_open = true;
                    self.inspector_focus = true;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) {
                    key_finish = true;
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
                {
                    delete_sel = true;
                }
            });
            if let Some(t) = set_tool {
                self.pcb_tool = if self.pcb_tool == t {
                    PcbTool::Select
                } else {
                    t
                };
                if self.pcb_tool != PcbTool::Route {
                    self.route_start = None;
                    self.route_base = None;
                }
            }
            if let Some(layer) = toggle_layer {
                self.pcb_layer = layer;
            }
            if fit {
                self.pcb_zoom = 1.0;
                self.pcb_pan = Vec2::ZERO;
            }
            if open_lib {
                self.library_open = true;
            }
            if rotate_sel {
                if let Some((fi, pi)) = self.sel_pad {
                    if pi
                        >= self
                            .pcb
                            .footprints
                            .get(fi)
                            .map(|f| f.pads.len())
                            .unwrap_or(0)
                    {
                        self.sel_pad = None;
                    }
                }
                if let Some(i) = self.sel_fp {
                    if i < self.pcb.footprints.len() {
                        self.remember_pcb_label("girar pegada");
                        self.pcb.footprints[i].rotation =
                            (self.pcb.footprints[i].rotation + 90) % 360;
                        self.pcb_touch();
                        self.recompute_checks();
                        self.pcb_save_now(root);
                    }
                }
            }
            if delete_sel {
                self.delete_board_selection(root);
            }
        }

        // toolbar
        let mut set_layer: Option<Layer> = None;
        let mut open_lib = false;
        let mut open_preview = false;
        let mut prefs_changed = false;
        let mut new_tool: Option<PcbTool> = None;
        ui.horizontal_wrapped(|ui| {
            ui.add_space(2.0);
            for (label, layer) in [("F.Cu", Layer::Top), ("B.Cu", Layer::Bottom)] {
                let on = self.pcb_layer == layer;
                if kit::chip(ui, Some(icons::LAYERS), label, on, p).clicked() {
                    set_layer = Some(layer);
                }
            }
            ui.separator();
            ui.label(egui::RichText::new("trilha").size(10.0).color(p.faint));
            prefs_changed |= ui
                .add(
                    egui::DragValue::new(&mut self.track_width)
                        .speed(0.05)
                        .range(0.1..=4.0)
                        .suffix(" mm"),
                )
                .changed();
            ui.label(egui::RichText::new("via").size(10.0).color(p.faint));
            prefs_changed |= ui
                .add(
                    egui::DragValue::new(&mut self.via_size)
                        .speed(0.05)
                        .range(0.4..=2.0)
                        .suffix(" mm"),
                )
                .changed();
            prefs_changed |= ui
                .add(
                    egui::DragValue::new(&mut self.via_drill)
                        .speed(0.05)
                        .range(0.2..=1.5)
                        .suffix(" mm"),
                )
                .changed();
            ui.separator();
            if kit::chip(ui, Some(icons::LIBRARY), "adicionar pegada", false, p).clicked() {
                open_lib = true;
            }
            ui.separator();
            if kit::chip(ui, Some(icons::IMAGE), "prévia real", false, p)
                .on_hover_text("pré-visualização 2D/3D da placa (⌘⇧P)")
                .clicked()
            {
                open_preview = true;
            }
            if let Some((name, _)) = &self.arm_fp {
                ui.label(
                    egui::RichText::new(format!("colocando {name} · esc cancela"))
                        .size(9.5)
                        .color(ui_warn(p)),
                );
            }
            let _ = &mut new_tool;
        });
        if let Some(layer) = set_layer {
            if self.pcb_tool != PcbTool::Route || self.route_start.is_none() {
                self.pcb_layer = layer;
            }
        }
        if open_lib {
            self.library_open = true;
        }
        if open_preview && !modal {
            self.open_pcb_preview();
            ui.ctx().request_repaint();
        }
        if prefs_changed {
            self.mark_prefs_dirty();
        }
        crate::kit::hairline(ui, p);

        // body layout
        let full = fill_rect(ui);
        ui.painter().rect_filled(full, 0.0, p.bg);
        let status_h = 20.0;
        let side_w = if self.inspector_open {
            clamp_inspector_w(self.inspector_w)
        } else {
            0.0
        };
        let (body, rail, canvas, side) = stage_rects(full, status_h, side_w);
        let painter = ui.painter().clone();
        painter.vline(
            rail.max.x + 2.0,
            body.y_range(),
            Stroke::new(1.0_f32, p.border),
        );
        if side_w > 0.0 {
            painter.vline(
                side.min.x - 3.0,
                body.y_range(),
                Stroke::new(1.0_f32, p.border),
            );
            let handle = Rect::from_min_max(
                egui::pos2(side.min.x - 6.0, body.min.y),
                egui::pos2(side.min.x, body.max.y),
            );
            let hr = ui.interact(
                handle,
                egui::Id::unique("pcb-inspector-resize-board"),
                Sense::drag(),
            );
            if hr.hovered() || hr.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if hr.dragged() {
                self.inspector_w = clamp_inspector_w(self.inspector_w - hr.drag_delta().x);
                self.mark_prefs_dirty();
            }
        }
        let active = match self.pcb_tool {
            PcbTool::Select => 0,
            PcbTool::Route => 1,
            PcbTool::Via => 2,
            PcbTool::Delete => 3,
        };
        if let Some(i) = ui
            .scope_builder(egui::UiBuilder::new().max_rect(rail), |ui| {
                chrome::tool_rail(
                    ui,
                    &[
                        (icons::MOUSE_POINTER_2, "selecionar"),
                        (icons::SPLINE, "trilha (X)"),
                        (icons::CIRCLE_DOT, "via (V)"),
                        (icons::TRASH_2, "apagar"),
                    ],
                    Some(active),
                    p,
                )
            })
            .inner
        {
            self.pcb_tool = match i {
                1 => PcbTool::Route,
                2 => PcbTool::Via,
                3 => PcbTool::Delete,
                _ => PcbTool::Select,
            };
            if self.pcb_tool != PcbTool::Route {
                self.route_start = None;
                self.route_base = None;
            }
        }

        painter.rect_filled(canvas, 4.0, canvas_dark());
        if let Some((fx, fy)) = self.focus_pcb.take() {
            center_on(
                canvas,
                self.pcb.width,
                self.pcb.height,
                self.pcb_zoom,
                &mut self.pcb_pan,
                (fx, fy),
            );
        }
        let resp = ui.interact(
            canvas,
            egui::Id::unique("pcb-board-canvas"),
            Sense::click_and_drag(),
        );
        if resp.hovered() {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            if dy.abs() > 0.0 {
                if let Some(pos) = resp.hover_pos() {
                    zoom_at(
                        canvas,
                        self.pcb.width,
                        self.pcb.height,
                        &mut self.pcb_zoom,
                        &mut self.pcb_pan,
                        pos,
                        dy,
                    );
                }
            }
        }
        let space_down = ui.input(|i| i.key_down(egui::Key::Space));
        let panning = resp.dragged_by(egui::PointerButton::Middle)
            || (space_down && resp.dragged_by(egui::PointerButton::Primary));
        if panning {
            self.pcb_pan += resp.drag_delta();
        }
        if let Some((fx, fy)) = self.focus_pcb.take() {
            center_on(
                canvas,
                self.pcb.width,
                self.pcb.height,
                self.pcb_zoom,
                &mut self.pcb_pan,
                (fx, fy),
            );
        }
        let (bw, bh) = (self.pcb.width, self.pcb.height);
        let s = fit_scale(canvas, bw, bh, self.pcb_zoom);
        let tol = (8.0 / s).max(0.05);
        let clip = ui
            .painter()
            .with_clip_rect(canvas.intersect(ui.clip_rect()));

        // board outline
        let outline_pts: Vec<Pos2> = self
            .pcb
            .outline_points()
            .into_iter()
            .map(|q| to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, q))
            .collect();
        if self.pcb.outline.len() >= 3 {
            clip.add(egui::Shape::convex_polygon(
                outline_pts.clone(),
                board_bg(),
                Stroke::new(
                    1.4_f32,
                    if self.show_edge {
                        canvas_selected()
                    } else {
                        board_bg()
                    },
                ),
            ));
        } else {
            let tl = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, (0.0, 0.0));
            let br = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, (bw, bh));
            let rect = Rect::from_two_pos(tl, br);
            clip.rect_filled(rect, 2.0, board_bg());
            if self.show_edge {
                clip.rect_stroke(
                    rect,
                    2.0,
                    Stroke::new(1.3_f32, canvas_selected()),
                    egui::StrokeKind::Inside,
                );
            }
        }
        if self.show_grid {
            // Minor grid = BOARD_GRID (1.25 mm, same as snap/status); every 4th
            // line (5 mm) is emphasized for readability.
            let grid_minor = Color32::from_rgba_unmultiplied(0xd9, 0xd4, 0xc5, 18);
            let grid_major = Color32::from_rgba_unmultiplied(0xd9, 0xd4, 0xc5, 42);
            let mut i = 0usize;
            let mut gx = 0.0;
            while gx <= bw + 0.01 {
                let x = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, (gx, 0.0)).x;
                let (col, w) = if i % 4 == 0 {
                    (grid_major, 0.7)
                } else {
                    (grid_minor, 0.5)
                };
                clip.vline(x, canvas.y_range(), Stroke::new(w, col));
                gx += BOARD_GRID;
                i += 1;
            }
            let mut i = 0usize;
            let mut gy = 0.0;
            while gy <= bh + 0.01 {
                let y = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, (0.0, gy)).y;
                let (col, w) = if i % 4 == 0 {
                    (grid_major, 0.7)
                } else {
                    (grid_minor, 0.5)
                };
                clip.hline(canvas.x_range(), y, Stroke::new(w, col));
                gy += BOARD_GRID;
                i += 1;
            }
        }

        // ratsnest (only unmatched islands), cached by document revision
        let air = if self.show_ratsnest {
            self.board_airwires().to_vec()
        } else {
            Vec::new()
        };
        for (a, b, net) in &air {
            let pa = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, *a);
            let pb = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, *b);
            let hot = self.sel_net.as_deref() == Some(net.as_str());
            clip.line_segment(
                [pa, pb],
                Stroke::new(
                    if hot { 1.2 } else { 0.7 },
                    if hot {
                        canvas_selected()
                    } else {
                        canvas_airwire()
                    },
                ),
            );
        }

        // footprint body outlines (silk hint) so pads read as one part;
        // F.SilkS and B.SilkS follow their own flags (not show_refs).
        for (fi, f) in self.pcb.footprints.iter().enumerate() {
            let side = self.pcb.footprint_side(&f.reference);
            let silk = if side == Layer::Bottom {
                self.show_silk_bottom
            } else {
                self.show_silk
            };
            if silk {
                if let Some((x0, y0, x1, y1)) = footprint_bounds(f) {
                    let m = 0.7;
                    let a = to_screen(
                        canvas,
                        bw,
                        bh,
                        self.pcb_zoom,
                        self.pcb_pan,
                        (x0 - m, y0 - m),
                    );
                    let b = to_screen(
                        canvas,
                        bw,
                        bh,
                        self.pcb_zoom,
                        self.pcb_pan,
                        (x1 + m, y1 + m),
                    );
                    let selected = self.sel_fps.contains(&fi)
                        || self
                            .sel_fp
                            .and_then(|i| self.pcb.footprints.get(i))
                            .is_some_and(|sf| sf.reference == f.reference);
                    clip.rect_stroke(
                        Rect::from_two_pos(a, b),
                        2.0,
                        Stroke::new(
                            if selected { 1.2 } else { 0.7 },
                            if selected {
                                canvas_selected()
                            } else {
                                Color32::from_rgba_unmultiplied(0xb8, 0xc2, 0xb4, 110)
                            },
                        ),
                        egui::StrokeKind::Outside,
                    );
                }
            }
        }

        // pads
        if self.show_top || self.show_bottom {
            for (fi, f) in self.pcb.footprints.iter().enumerate() {
                let side = self.pcb.footprint_side(&f.reference);
                if (side == Layer::Top && !self.show_top)
                    || (side == Layer::Bottom && !self.show_bottom)
                {
                    continue;
                }
                for (pi, pad) in f.pads.iter().enumerate() {
                    let (wx, wy) = f.pad_world(pad);
                    let c = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, (wx, wy));
                    let selected = self.sel_pad == Some((fi, pi));
                    let net_hot = self
                        .sel_net
                        .as_deref()
                        .is_some_and(|n| n == pad.net && !n.is_empty());
                    let base_col = if side == Layer::Bottom {
                        pad_bottom_color()
                    } else {
                        pad_color()
                    };
                    let corners: Vec<Pos2> = pad_corners(f, pad)
                        .into_iter()
                        .map(|q| to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, q))
                        .collect();
                    if pad.round {
                        let r = (pad.w.min(pad.h) / 2.0 * s).max(1.2);
                        clip.circle_filled(c, r, base_col);
                        if selected || net_hot {
                            clip.circle_stroke(c, r + 1.0, Stroke::new(1.6_f32, canvas_selected()));
                        }
                    } else {
                        clip.add(egui::Shape::convex_polygon(
                            corners.clone(),
                            base_col,
                            Stroke::new(
                                if selected {
                                    1.6
                                } else if net_hot {
                                    1.4
                                } else {
                                    0.6
                                },
                                if selected || net_hot {
                                    canvas_selected()
                                } else {
                                    canvas_ref()
                                },
                            ),
                        ));
                    }
                    if pad.kind != PadKind::Smd && pad.drill > 0.0 {
                        clip.circle_filled(c, (pad.drill / 2.0 * s).max(1.0), canvas_dark());
                    }
                }
            }
        }
        // tracks
        for (i, t) in self.pcb.tracks.iter().enumerate() {
            if (t.layer == Layer::Top && !self.show_top)
                || (t.layer == Layer::Bottom && !self.show_bottom)
            {
                continue;
            }
            let a = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, t.a);
            let b = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, t.b);
            let col = if t.layer == Layer::Top {
                copper_top()
            } else {
                copper_bottom()
            };
            let width = (t.width * s).max(1.3);
            let selected = self.sel_track == Some(i);
            let net_hot = self
                .sel_net
                .as_deref()
                .is_some_and(|n| n == t.net && !n.is_empty());
            if selected || net_hot {
                clip.line_segment([a, b], Stroke::new(width + 3.0, canvas_selected()));
            }
            clip.line_segment([a, b], Stroke::new(width, col));
        }
        // vias
        for (i, v) in self.pcb.vias.iter().enumerate() {
            if !self.show_top && !self.show_bottom {
                break;
            }
            let c = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, (v.x, v.y));
            let selected = self.sel_via == Some(i);
            let net_hot = self
                .sel_net
                .as_deref()
                .is_some_and(|n| n == v.net && !n.is_empty());
            let r = (v.size / 2.0 * s).max(2.2);
            clip.circle_filled(c, r, pad_color());
            if selected || net_hot {
                clip.circle_stroke(c, r + 1.2, Stroke::new(1.6_f32, canvas_selected()));
            }
            clip.circle_filled(c, (v.drill / 2.0 * s).max(1.0), canvas_dark());
        }
        // refs + footprint side fill hint
        if self.show_refs {
            for (fi, f) in self.pcb.footprints.iter().enumerate() {
                let c = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, (f.x, f.y));
                let selected = self.sel_fps.contains(&fi)
                    || self
                        .sel_fp
                        .and_then(|i| self.pcb.footprints.get(i))
                        .is_some_and(|sf| sf.reference == f.reference);
                clip.text(
                    c + Vec2::new(0.0, -3.0),
                    Align2::CENTER_BOTTOM,
                    &f.reference,
                    FontId::proportional(9.5),
                    if selected {
                        canvas_selected()
                    } else {
                        canvas_ref()
                    },
                );
            }
        }

        if self.pcb.footprints.is_empty() {
            clip.text(
                canvas.center() - Vec2::new(0.0, 10.0),
                Align2::CENTER_CENTER,
                "placa vazia",
                FontId::proportional(16.0),
                canvas_ref(),
            );
            clip.text(
                canvas.center() + Vec2::new(0.0, 14.0),
                Align2::CENTER_CENTER,
                "F8 traz as pegadas do esquema · B abre a biblioteca",
                FontId::proportional(10.5),
                canvas_airwire(),
            );
        }

        // pointer / snapped world
        let shift_down = ui.input(|i| i.modifiers.shift);
        let cursor_pos = resp.hover_pos().or_else(|| resp.interact_pointer_pos());
        let mut cursor_mm = None;
        let mut m = (0.0_f32, 0.0_f32);
        if let Some(pos) = cursor_pos.filter(|pos| canvas.contains(*pos)) {
            let (wx, wy) = to_world(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, pos);
            cursor_mm = Some((wx, wy));
            m = (board_snap(wx, shift_down), board_snap(wy, shift_down));
        }
        // ghost footprint placement
        if let Some((name, fp)) = self.arm_fp.clone() {
            if let Some(pos) = cursor_pos.filter(|pos| canvas.contains(*pos)) {
                let (wx, wy) = to_world(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, pos);
                let gx = board_snap(wx, shift_down);
                let gy = board_snap(wy, shift_down);
                let ghost = Color32::from_rgba_unmultiplied(0xff, 0xd1, 0x66, 150);
                for pad in &fp.pads {
                    let (dx, dy) = rot_xy(pad.x, pad.y, fp.rotation as f32);
                    let c = to_screen(
                        canvas,
                        bw,
                        bh,
                        self.pcb_zoom,
                        self.pcb_pan,
                        (gx + dx, gy + dy),
                    );
                    let r = (pad.w.max(pad.h) / 2.0 * s).max(2.0);
                    clip.circle_stroke(c, r, Stroke::new(1.2_f32, ghost));
                }
                let c = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, (gx, gy));
                clip.text(
                    c + Vec2::new(0.0, 8.0),
                    Align2::CENTER_TOP,
                    format!("{name} (clique coloca)"),
                    FontId::proportional(9.5),
                    canvas_selected(),
                );
                let _ = pos;
            }
        }
        // route preview + live readout
        let mut route_preview: Option<(
            (f32, f32),
            Vec<(f32, f32)>,
            Option<(f32, f32, String)>,
            f32,
        )> = None;
        if self.pcb_tool == PcbTool::Route {
            if let Some(a) = self.route_start {
                if let Some(pos) = cursor_pos.filter(|pos| canvas.contains(*pos)) {
                    let (end, target) = route_snap_point(&self.pcb, m, tol, shift_down);
                    let pts = route45(a, end);
                    // start and target markers (snap shows its target before commit)
                    let pa = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, a);
                    clip.circle_stroke(pa, 5.0, Stroke::new(1.4_f32, canvas_selected()));
                    let pe = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, end);
                    if target.is_some() {
                        clip.circle_stroke(pe, 7.0, Stroke::new(1.6_f32, canvas_selected()));
                    } else {
                        clip.circle_stroke(pe, 3.0, Stroke::new(1.0_f32, canvas_ref()));
                    }
                    if let Some(label) = &target {
                        clip.text(
                            pe + Vec2::new(10.0, -9.0),
                            Align2::LEFT_BOTTOM,
                            label,
                            FontId::monospace(9.5),
                            canvas_selected(),
                        );
                    }
                    let conflict = techne_core::eda::checks::segment_conflict(
                        &self.pcb,
                        &pts,
                        &self.route_net,
                        self.pcb_layer,
                        self.track_width,
                        &self.drc_rules,
                    );
                    let len: f32 = pts.windows(2).map(|w| dist2(w[0], w[1])).sum();
                    for w in pts.windows(2) {
                        let pa = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, w[0]);
                        let pb = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, w[1]);
                        let col = if conflict.is_some() {
                            canvas_error()
                        } else {
                            canvas_selected()
                        };
                        clip.line_segment(
                            [pa, pb],
                            Stroke::new((self.track_width * s).max(1.5), col),
                        );
                    }
                    let col = if conflict.is_some() {
                        canvas_error()
                    } else {
                        canvas_ref()
                    };
                    let layer_txt = if self.pcb_layer == Layer::Top {
                        "F.Cu"
                    } else {
                        "B.Cu"
                    };
                    let net_txt = if self.route_net.is_empty() {
                        "sem rede"
                    } else {
                        &self.route_net
                    };
                    let status = match &conflict {
                        Some((_, _, msg)) => format!("! {msg}"),
                        None => "ok".into(),
                    };
                    let target_txt = target
                        .as_deref()
                        .map(|t| format!(" · alvo {t}"))
                        .unwrap_or_default();
                    let info = format!(
                        "{net_txt} · {layer_txt} · {:.2} mm · {len:.2} mm · {status}{target_txt}",
                        self.track_width
                    );
                    let anchor = pos + Vec2::new(14.0, -28.0);
                    let galley = clip.layout_no_wrap(info, FontId::monospace(9.5), col);
                    let bg =
                        Rect::from_min_size(anchor, galley.size()).expand2(Vec2::new(4.0, 3.0));
                    clip.rect_filled(bg, 4.0, Color32::from_rgba_unmultiplied(20, 20, 24, 215));
                    clip.galley(anchor, galley, col);
                    route_preview = Some((a, pts, conflict, len));
                }
            }
        }
        // finding marker
        if let Some((fx, fy, label)) = &self.finding_marker {
            let pos = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, (*fx, *fy));
            clip.circle_stroke(pos, 11.0, Stroke::new(1.6_f32, p.error));
            clip.line_segment(
                [pos + Vec2::new(-15.0, 0.0), pos + Vec2::new(15.0, 0.0)],
                Stroke::new(0.8_f32, p.error),
            );
            clip.text(
                pos + Vec2::new(15.0, -13.0),
                Align2::LEFT_BOTTOM,
                label,
                FontId::proportional(9.0),
                p.error,
            );
        }

        // marquee selection box
        if let Some((a, b)) = self.marquee {
            let r = Rect::from_two_pos(a, b).intersect(canvas);
            if r.width() > 1.0 && r.height() > 1.0 {
                clip.rect_filled(
                    r,
                    0.0,
                    Color32::from_rgba_unmultiplied(0x9b, 0xd3, 0xea, 28),
                );
                clip.rect_stroke(
                    r,
                    0.0,
                    Stroke::new(1.2_f32, canvas_label()),
                    egui::StrokeKind::Inside,
                );
            }
        }

        // keyboard actions that need pointer
        if key_finish && self.route_start.is_some() {
            self.finish_route(root);
        }
        if key_via && !panning && !modal {
            if self.route_start.is_some() {
                if let Some(pos) = cursor_pos.filter(|pos| canvas.contains(*pos)) {
                    let (wx, wy) = to_world(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, pos);
                    let (pv, _) = route_snap_point(&self.pcb, (wx, wy), tol, shift_down);
                    self.pcb.vias.push(Via {
                        x: pv.0,
                        y: pv.1,
                        size: self.via_size,
                        drill: self.via_drill,
                        net: self.route_net.clone(),
                    });
                    self.pcb_layer = if self.pcb_layer == Layer::Top {
                        Layer::Bottom
                    } else {
                        Layer::Top
                    };
                    self.route_start = Some(pv);
                    self.pcb_touch();
                    self.status = Some(format!(
                        "via em ({:.2}, {:.2}) · camada {}",
                        pv.0,
                        pv.1,
                        if self.pcb_layer == Layer::Top {
                            "F.Cu"
                        } else {
                            "B.Cu"
                        }
                    ));
                }
            } else {
                self.pcb_tool = if self.pcb_tool == PcbTool::Via {
                    PcbTool::Select
                } else {
                    PcbTool::Via
                };
            }
        }

        // interaction
        if !modal && !panning {
            if let Some(pos) = resp
                .interact_pointer_pos()
                .filter(|pos| canvas.contains(*pos))
            {
                let (wx, wy) = to_world(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, pos);
                let m = (board_snap(wx, shift_down), board_snap(wy, shift_down));
                if resp.clicked_by(egui::PointerButton::Secondary) {
                    if self.pcb_tool == PcbTool::Route && self.route_start.is_some() {
                        self.finish_route(root);
                    } else if self.arm_fp.is_some() {
                        self.arm_fp = None;
                    }
                }
                if let Some((name, fp)) = self.arm_fp.clone() {
                    if resp.clicked() {
                        self.place_footprint_at(root, &name, fp, m);
                    }
                } else {
                    match self.pcb_tool {
                        PcbTool::Select => {
                            if resp.clicked() {
                                self.finding_marker = None;
                                let cands = board_candidates(
                                    &self.pcb,
                                    m,
                                    tol,
                                    self.show_top,
                                    self.show_bottom,
                                );
                                let pick = if cands.is_empty() {
                                    None
                                } else {
                                    let same = self
                                        .click_pick
                                        .as_ref()
                                        .is_some_and(|(last_pos, _)| last_pos.distance(pos) <= 4.0);
                                    let last = self.click_pick.as_ref().map(|(_, p)| *p);
                                    let idx = if same { cycle_index(&cands, last) } else { 0 };
                                    Some(cands[idx])
                                };
                                match pick {
                                    Some(p) => {
                                        self.apply_board_pick(p);
                                        self.click_pick = Some((pos, p));
                                    }
                                    None => {
                                        self.clear_pcb_selection();
                                        self.click_pick = None;
                                    }
                                }
                            }
                            if resp.drag_started_by(egui::PointerButton::Primary) {
                                self.marquee = None;
                                let alt = ui.input(|i| i.modifiers.alt);
                                if let Some((fi, pi, _)) = pad_at(&self.pcb, m, tol) {
                                    self.apply_board_pick(BoardPick::Pad(fi, pi));
                                    if alt {
                                        self.remember_pcb_label("mover pad");
                                        let pad = &self.pcb.footprints[fi].pads[pi];
                                        self.drag_pad = Some((fi, pi, pos, pad.x, pad.y));
                                        self.drag_track = None;
                                        self.drag_fp = None;
                                        self.drag_via = None;
                                    } else {
                                        // dragging a pad moves the whole footprint
                                        self.remember_pcb_label("mover pegada");
                                        let f = &self.pcb.footprints[fi];
                                        self.drag_fp = Some((fi, pos, f.x, f.y));
                                        self.drag_pad = None;
                                        self.drag_track = None;
                                        self.drag_via = None;
                                    }
                                } else if let Some(vi) = via_at(&self.pcb, m, tol) {
                                    self.apply_board_pick(BoardPick::Via(vi));
                                    self.remember_pcb_label("mover via");
                                    let v = &self.pcb.vias[vi];
                                    self.drag_via = Some((vi, pos, v.x, v.y));
                                    self.drag_pad = None;
                                    self.drag_track = None;
                                    self.drag_fp = None;
                                } else if let Some(ti) =
                                    track_at(&self.pcb, m, tol, self.show_top, self.show_bottom)
                                {
                                    self.apply_board_pick(BoardPick::Track(ti));
                                    self.remember_pcb_label("mover trilha");
                                    let tr = &self.pcb.tracks[ti];
                                    self.drag_track = Some((ti, pos, tr.a, tr.b));
                                    self.drag_pad = None;
                                    self.drag_fp = None;
                                    self.drag_via = None;
                                } else if let Some(fi) = fp_at(&self.pcb, m, tol) {
                                    self.apply_board_pick(BoardPick::Fp(fi));
                                    self.remember_pcb_label("mover pegada");
                                    let f = &self.pcb.footprints[fi];
                                    self.drag_fp = Some((fi, pos, f.x, f.y));
                                    self.drag_pad = None;
                                    self.drag_track = None;
                                    self.drag_via = None;
                                } else {
                                    // empty space: start a marquee; never drag a selected footprint
                                    self.click_pick = None;
                                    self.marquee = Some((pos, pos));
                                }
                            }
                            if resp.dragged() {
                                let step = if shift_down {
                                    BOARD_FINE_GRID
                                } else {
                                    BOARD_GRID
                                };
                                let mut moved = false;
                                if let Some((fi, pi, start, ox, oy)) = self.drag_pad {
                                    let d = pos - start;
                                    let rot = self.pcb.footprints[fi].rotation;
                                    let (dx, dy) = rot_pt(d.x / s, d.y / s, -rot);
                                    if let Some(fp) = self.pcb.footprints.get_mut(fi) {
                                        if let Some(pad) = fp.pads.get_mut(pi) {
                                            pad.x = snap(ox + dx, 0.1);
                                            pad.y = snap(oy + dy, 0.1);
                                        }
                                    }
                                    moved = true;
                                } else if let Some((ti, start, a0, b0)) = self.drag_track {
                                    let d = pos - start;
                                    if let Some(tr) = self.pcb.tracks.get_mut(ti) {
                                        tr.a = (
                                            snap_step(a0.0 + d.x / s, step),
                                            snap_step(a0.1 + d.y / s, step),
                                        );
                                        tr.b = (
                                            snap_step(b0.0 + d.x / s, step),
                                            snap_step(b0.1 + d.y / s, step),
                                        );
                                    }
                                    moved = true;
                                } else if let Some((fi, start, ox, oy)) = self.drag_fp {
                                    let d = pos - start;
                                    if let Some(f) = self.pcb.footprints.get_mut(fi) {
                                        f.x = snap_step(ox + d.x / s, step);
                                        f.y = snap_step(oy + d.y / s, step);
                                    }
                                    moved = true;
                                } else if let Some((vi, start, ox, oy)) = self.drag_via {
                                    let d = pos - start;
                                    if let Some(v) = self.pcb.vias.get_mut(vi) {
                                        v.x = snap_step(ox + d.x / s, step);
                                        v.y = snap_step(oy + d.y / s, step);
                                    }
                                    moved = true;
                                }
                                if moved {
                                    self.bump_pcb_rev();
                                    self.checks_stale = true;
                                }
                                if let Some((start, _)) = self.marquee {
                                    self.marquee = Some((start, pos));
                                }
                            }
                            if resp.drag_stopped() {
                                let dragged = self.drag_pad.take().is_some()
                                    || self.drag_track.take().is_some()
                                    || self.drag_fp.take().is_some()
                                    || self.drag_via.take().is_some();
                                if dragged {
                                    self.pcb_touch();
                                    self.recompute_checks();
                                    self.pcb_save_now(root);
                                    self.status = Some("placa salva.".into());
                                }
                                if let Some((start, end)) = self.marquee.take() {
                                    if start.distance(end) > 3.0 {
                                        let (wx0, wy0) = to_world(
                                            canvas,
                                            bw,
                                            bh,
                                            self.pcb_zoom,
                                            self.pcb_pan,
                                            start,
                                        );
                                        let (wx1, wy1) = to_world(
                                            canvas,
                                            bw,
                                            bh,
                                            self.pcb_zoom,
                                            self.pcb_pan,
                                            end,
                                        );
                                        let rect = (
                                            wx0.min(wx1),
                                            wy0.min(wy1),
                                            wx0.max(wx1),
                                            wy0.max(wy1),
                                        );
                                        let contained = end.x >= start.x;
                                        let picked: Vec<usize> = self
                                            .pcb
                                            .footprints
                                            .iter()
                                            .enumerate()
                                            .filter_map(|(fi, f)| {
                                                footprint_bounds(f)
                                                    .filter(|b| {
                                                        marquee_matches(*b, rect, contained)
                                                    })
                                                    .map(|_| fi)
                                            })
                                            .collect();
                                        self.sel_pad = None;
                                        self.sel_track = None;
                                        self.sel_via = None;
                                        self.sel_net = None;
                                        self.finding_marker = None;
                                        self.click_pick = None;
                                        self.sel_fps.clear();
                                        if picked.len() == 1 {
                                            self.cross_select_fp(picked[0]);
                                            self.status = Some(format!(
                                                "selecionado {}",
                                                self.pcb.footprints[picked[0]].reference
                                            ));
                                        } else if picked.is_empty() {
                                            self.sel_fp = None;
                                            self.sel_comp = None;
                                            self.montagem_sel = None;
                                            self.status = Some("nenhuma pegada na caixa.".into());
                                        } else {
                                            self.sel_fp = None;
                                            self.sel_comp = None;
                                            self.montagem_sel = None;
                                            self.sel_fps = picked.into_iter().collect();
                                            self.inspector_open = true;
                                            if self.inspector_tab != 1 && self.inspector_tab != 3 {
                                                self.inspector_tab = 0;
                                            }
                                            self.status = Some(format!(
                                                "{} pegadas selecionadas (Del apaga, Esc limpa).",
                                                self.sel_fps.len()
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                        PcbTool::Route => {
                            if resp.clicked() {
                                let hit = pad_at(&self.pcb, m, tol);
                                let (end, _target) =
                                    route_snap_point(&self.pcb, m, tol, shift_down);
                                if self.route_start.is_none() {
                                    let base = self.snap();
                                    self.remember_pcb_label("rotear trilha");
                                    self.route_base = Some(Box::new(base));
                                    self.route_net = hit
                                        .and_then(|(fi, pi, _)| {
                                            self.pcb
                                                .footprints
                                                .get(fi)
                                                .and_then(|f| f.pads.get(pi))
                                                .map(|p| p.net.clone())
                                        })
                                        .unwrap_or_default();
                                    self.route_start = Some(end);
                                    self.sel_net = (!self.route_net.is_empty())
                                        .then(|| self.route_net.clone());
                                    self.status = Some("rota iniciada: clique nos pontos; V põe via; direito/Enter encerra; Esc cancela.".into());
                                } else if let Some(a) = self.route_start {
                                    let mut net = self.route_net.clone();
                                    let mut stop = false;
                                    if let Some((fi, pi, _)) = hit {
                                        let pad_net = self
                                            .pcb
                                            .footprints
                                            .get(fi)
                                            .and_then(|f| f.pads.get(pi))
                                            .map(|p| p.net.clone())
                                            .unwrap_or_default();
                                        if net.is_empty() {
                                            net = pad_net.clone();
                                        } else if !pad_net.is_empty() && pad_net != net {
                                            self.status = Some(format!("outra rede: este pad é {pad_net} (rota é {net}); não conectado."));
                                            stop = true;
                                        }
                                    }
                                    if !stop {
                                        let pts = route45(a, end);
                                        if pts.windows(2).all(|w| dist2(w[0], w[1]) < 1e-3) {
                                            stop = true;
                                        } else if let Some((_, _, msg)) =
                                            techne_core::eda::checks::segment_conflict(
                                                &self.pcb,
                                                &pts,
                                                &net,
                                                self.pcb_layer,
                                                self.track_width,
                                                &self.drc_rules,
                                            )
                                        {
                                            self.status = Some(format!("conflito: {msg}"));
                                            stop = true;
                                        }
                                        if !stop {
                                            self.commit_route_path(&pts, &net);
                                            self.route_net = net;
                                            let on_pad = hit.is_some();
                                            self.pcb_touch();
                                            if on_pad {
                                                self.recompute_checks();
                                                self.pcb_save_now(root);
                                                self.route_start = None;
                                                self.route_base = None;
                                                self.status = Some("rota concluída.".into());
                                            } else {
                                                self.route_start = Some(end);
                                                self.pcb_save_now(root);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        PcbTool::Via => {
                            if resp.clicked() {
                                self.remember_pcb_label("colocar via");
                                self.pcb.vias.push(Via {
                                    x: m.0,
                                    y: m.1,
                                    size: self.via_size,
                                    drill: self.via_drill,
                                    net: self.sel_net.clone().unwrap_or_default(),
                                });
                                self.sel_via = Some(self.pcb.vias.len() - 1);
                                self.sel_track = None;
                                self.sel_pad = None;
                                self.pcb_touch();
                                self.recompute_checks();
                                self.pcb_save_now(root);
                                self.status = Some(format!("via em ({:.2}, {:.2}).", m.0, m.1));
                            }
                        }
                        PcbTool::Delete => {
                            if resp.clicked() {
                                let mut removed = false;
                                if let Some(vi) = via_at(&self.pcb, m, tol) {
                                    self.remember_pcb_label("apagar via");
                                    self.pcb.vias.remove(vi);
                                    self.sel_via = None;
                                    removed = true;
                                } else if let Some(ti) =
                                    track_at(&self.pcb, m, tol, self.show_top, self.show_bottom)
                                {
                                    self.remember_pcb_label("apagar trilha");
                                    self.pcb.tracks.remove(ti);
                                    self.sel_track = None;
                                    removed = true;
                                } else if let Some(fi) = fp_at(&self.pcb, m, tol) {
                                    self.remember_pcb_label("apagar pegada");
                                    let r = self.pcb.footprints.remove(fi).reference;
                                    self.pcb.meta.remove(&r);
                                    self.montagem.remove(&r);
                                    self.sel_fp = None;
                                    self.sel_pad = None;
                                    removed = true;
                                }
                                if removed {
                                    self.pcb_touch();
                                    self.recompute_checks();
                                    self.pcb_save_now(root);
                                }
                            }
                        }
                    }
                }
            }
        }
        let _ = route_preview;

        // status bar
        let srect =
            egui::Rect::from_min_max(egui::pos2(full.min.x, full.max.y - status_h), full.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(srect), |ui| {
            let left = cursor_mm
                .map(|(x, y)| format!("x {x:6.2}  y {y:6.2} mm · grade 1,25 mm · shift 0,25"))
                .unwrap_or_else(|| "x —  y — mm · grade 1,25 mm · shift 0,25".into());
            let layer = if self.pcb_layer == Layer::Top { "F.Cu" } else { "B.Cu" };
            let (errors, warnings) = drc_summary(&self.drc);
            let right = format!(
                "{layer} · {:.0}×{:.0} mm · trilha {:.2} mm · {:.0}% · {} trilhas · {} vias · DRC {errors}e/{warnings}a",
                self.pcb.width,
                self.pcb.height,
                self.track_width,
                (self.pcb_zoom * 100.0).round(),
                self.pcb.tracks.len(),
                self.pcb.vias.len()
            );
            chrome::status_bar(ui, &left, &right, p);
        });
        if self.inspector_open {
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(side.shrink2(Vec2::new(2.0, 6.0))),
                |ui| {
                    self.inspector(ui, root, p);
                },
            );
        }
    }

    fn finish_route(&mut self, root: &Path) {
        self.route_start = None;
        self.route_base = None;
        self.route_net.clear();
        self.pcb_touch();
        self.recompute_checks();
        self.pcb_save_now(root);
        self.status = Some("rota encerrada.".into());
    }

    fn commit_route_path(&mut self, pts: &[(f32, f32)], net: &str) {
        for w in pts.windows(2) {
            if dist2(w[0], w[1]) > 1e-4 {
                self.pcb.tracks.push(Track {
                    a: w[0],
                    b: w[1],
                    width: self.track_width,
                    layer: self.pcb_layer,
                    net: net.to_string(),
                });
            }
        }
    }

    fn delete_board_selection(&mut self, root: &Path) {
        // A selected pad is edited/removed in the inspector, never silently
        // deleted (and never deletes its footprint) from the canvas.
        if self.sel_pad.is_some() {
            self.status =
                Some("pad selecionado: edite ou remova no inspetor (o Del não apaga pads).".into());
            return;
        }
        if self.sel_fps.len() > 1 {
            self.remember_pcb_label("apagar pegadas selecionadas");
            let n = self.sel_fps.len();
            let indices: Vec<usize> = self.sel_fps.iter().copied().rev().collect();
            for i in indices {
                if i < self.pcb.footprints.len() {
                    let r = self.pcb.footprints.remove(i).reference;
                    self.pcb.meta.remove(&r);
                    self.montagem.remove(&r);
                }
            }
            self.sel_fps.clear();
            self.sel_fp = None;
            self.sel_pad = None;
            self.montagem_sel = None;
            self.pcb_touch();
            self.recompute_checks();
            self.pcb_save_now(root);
            self.status = Some(format!("{n} pegada(s) apagada(s) (undo restaura)."));
            return;
        }
        let mut removed = false;
        if let Some(i) = self.sel_via {
            if i < self.pcb.vias.len() {
                self.remember_pcb_label("apagar via");
                self.pcb.vias.remove(i);
                self.sel_via = None;
                removed = true;
            }
        } else if let Some(i) = self.sel_track {
            if i < self.pcb.tracks.len() {
                self.remember_pcb_label("apagar trilha");
                self.pcb.tracks.remove(i);
                self.sel_track = None;
                removed = true;
            }
        } else if let Some(i) = self.sel_fp {
            if i < self.pcb.footprints.len() {
                self.remember_pcb_label("apagar pegada");
                let r = self.pcb.footprints.remove(i).reference;
                self.pcb.meta.remove(&r);
                self.montagem.remove(&r);
                self.sel_fp = None;
                self.montagem_sel = None;
                removed = true;
            }
        }
        if removed {
            self.pcb_touch();
            self.recompute_checks();
            self.pcb_save_now(root);
        }
    }

    fn place_footprint_at(&mut self, root: &Path, name: &str, fp: Footprint, at: (f32, f32)) {
        let prefix = board_lib::find_footprint(&self.user_library, name)
            .map(|v| v.prefix)
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| "U".into());
        let reference = self.next_reference(&prefix);
        let mut placed = fp;
        placed.reference = reference.clone();
        placed.x = at.0;
        placed.y = at.1;
        self.remember_pcb_label("colocar pegada");
        self.pcb.footprints.push(placed);
        self.pcb.keep_footprint(&reference, "placa");
        self.pcb.set_footprint_side(&reference, Layer::Top);
        let idx = self.pcb.footprints.len() - 1;
        self.cross_select_fp(idx);
        self.arm_fp = None;
        self.pcb_touch();
        self.recompute_checks();
        self.pcb_save_now(root);
        self.status = Some(format!(
            "{reference} ({name}) colocada em ({:.2}, {:.2}).",
            at.0, at.1
        ));
    }
}

/// Distance from a world point to a pad's rotated rectangle (0 inside).
fn pad_hit_dist(f: &Footprint, p: &Pad, m: (f32, f32)) -> f32 {
    let (cx, cy) = f.pad_world(p);
    let rot = -(f.rotation as f32 + p.rotation);
    let (lx, ly) = rot_xy(m.0 - cx, m.1 - cy, rot);
    let dx = (lx.abs() - p.w / 2.0).max(0.0);
    let dy = (ly.abs() - p.h / 2.0).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

/// Topmost pad under a world point (pixel-based tolerance, rotated rectangle).
fn pad_at(pcb: &Pcb, m: (f32, f32), tol: f32) -> Option<(usize, usize, (f32, f32))> {
    let mut best: Option<(f32, usize, usize, (f32, f32))> = None;
    for (fi, f) in pcb.footprints.iter().enumerate() {
        for (pi, p) in f.pads.iter().enumerate() {
            let d = pad_hit_dist(f, p, m);
            if d <= tol && best.is_none_or(|b| d < b.0) {
                best = Some((d, fi, pi, f.pad_world(p)));
            }
        }
    }
    best.map(|(_, fi, pi, c)| (fi, pi, c))
}

fn via_at(pcb: &Pcb, m: (f32, f32), tol: f32) -> Option<usize> {
    let mut best: Option<(f32, usize)> = None;
    for (i, v) in pcb.vias.iter().enumerate() {
        let d = dist2((v.x, v.y), m);
        if d <= v.size / 2.0 + tol && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, i));
        }
    }
    best.map(|(_, i)| i)
}

fn track_at(
    pcb: &Pcb,
    m: (f32, f32),
    tol: f32,
    show_top: bool,
    show_bottom: bool,
) -> Option<usize> {
    let mut best: Option<(f32, usize)> = None;
    for (i, t) in pcb.tracks.iter().enumerate() {
        if (t.layer == Layer::Top && !show_top) || (t.layer == Layer::Bottom && !show_bottom) {
            continue;
        }
        let d = seg_point_dist(m, t.a, t.b);
        if d <= t.width / 2.0 + tol && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, i));
        }
    }
    best.map(|(_, i)| i)
}

fn fp_at(pcb: &Pcb, m: (f32, f32), tol: f32) -> Option<usize> {
    let mut best: Option<(f32, usize)> = None;
    for (fi, f) in pcb.footprints.iter().enumerate() {
        let hit = if f.pads.is_empty() {
            dist2((f.x, f.y), m) <= tol + 2.0
        } else if let Some((x0, y0, x1, y1)) = footprint_bounds(f) {
            m.0 >= x0 - tol && m.0 <= x1 + tol && m.1 >= y0 - tol && m.1 <= y1 + tol
        } else {
            false
        };
        if hit {
            let d = dist2((f.x, f.y), m);
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, fi));
            }
        }
    }
    best.map(|(_, i)| i)
}

/// Ordered pick candidates under the pointer (pad → via → track → footprint).
fn board_candidates(
    pcb: &Pcb,
    m: (f32, f32),
    tol: f32,
    show_top: bool,
    show_bottom: bool,
) -> Vec<BoardPick> {
    let mut out = Vec::new();
    if let Some((fi, pi, _)) = pad_at(pcb, m, tol) {
        out.push(BoardPick::Pad(fi, pi));
    }
    if let Some(vi) = via_at(pcb, m, tol) {
        out.push(BoardPick::Via(vi));
    }
    if let Some(ti) = track_at(pcb, m, tol, show_top, show_bottom) {
        out.push(BoardPick::Track(ti));
    }
    if let Some(fi) = fp_at(pcb, m, tol) {
        out.push(BoardPick::Fp(fi));
    }
    out
}

/// Marquee selection rule: left→right requires the item inside the box;
/// right→left touches/intersects it (KiCad-style).
fn marquee_matches(
    bounds: (f32, f32, f32, f32),
    rect: (f32, f32, f32, f32),
    contained: bool,
) -> bool {
    let (bx0, by0, bx1, by1) = bounds;
    let (rx0, ry0, rx1, ry1) = rect;
    if contained {
        bx0 >= rx0 && by0 >= ry0 && bx1 <= rx1 && by1 <= ry1
    } else {
        bx1 >= rx0 && bx0 <= rx1 && by1 >= ry0 && by0 <= ry1
    }
}

/// Candidate cycling for repeated clicks on the same point.
fn cycle_index(cands: &[BoardPick], last: Option<BoardPick>) -> usize {
    if cands.is_empty() {
        return 0;
    }
    match last.and_then(|l| cands.iter().position(|c| *c == l)) {
        Some(i) => (i + 1) % cands.len(),
        None => 0,
    }
}

/// Route snap target: pad center → via → track endpoint → grid.
fn route_snap_point(
    pcb: &Pcb,
    m: (f32, f32),
    tol: f32,
    fine: bool,
) -> ((f32, f32), Option<String>) {
    if let Some((fi, pi, center)) = pad_at(pcb, m, tol) {
        let label = pcb
            .footprints
            .get(fi)
            .map(|f| match f.pads.get(pi) {
                Some(p) => format!("{}.{}", f.reference, p.number),
                None => f.reference.clone(),
            })
            .unwrap_or_else(|| "pad".into());
        return (center, Some(label));
    }
    if let Some(vi) = via_at(pcb, m, tol) {
        if let Some(v) = pcb.vias.get(vi) {
            return ((v.x, v.y), Some("via".into()));
        }
    }
    let mut best: Option<(f32, (f32, f32))> = None;
    for t in &pcb.tracks {
        for p in [t.a, t.b] {
            let d = dist2(m, p);
            if d <= tol && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, p));
            }
        }
    }
    if let Some((_, p)) = best {
        return (p, Some("trilha".into()));
    }
    ((board_snap(m.0, fine), board_snap(m.1, fine)), None)
}

// ── bancada multipainel (3D + placa + esquema) ──────────────────────────────
fn split_panes(body: Rect) -> (Rect, Rect, Rect) {
    let gap = 6.0;
    let top_h = ((body.height() - gap) * 0.46).max(140.0);
    let top = Rect::from_min_max(body.min, egui::pos2(body.max.x, body.min.y + top_h));
    let bottom = Rect::from_min_max(egui::pos2(body.min.x, top.max.y + gap), body.max);
    let half_w = (top.width() - gap) / 2.0;
    let left = Rect::from_min_max(top.min, egui::pos2(top.min.x + half_w, top.max.y));
    let right = Rect::from_min_max(egui::pos2(left.max.x + gap, top.min.y), top.max);
    (left, right, bottom)
}

fn split_pane_frame(
    painter: &egui::Painter,
    rect: Rect,
    title: &str,
    hint: &str,
    p: Palette,
) -> Rect {
    let head_h = 22.0;
    painter.rect_filled(rect, 4.0, p.bg_secondary);
    let head = Rect::from_min_size(rect.min, egui::vec2(rect.width(), head_h));
    painter.rect_filled(head, 4.0, p.bg_active);
    painter.text(
        head.left_center() + Vec2::new(8.0, 0.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(11.0),
        p.text,
    );
    painter.text(
        head.right_center() - Vec2::new(8.0, 0.0),
        Align2::RIGHT_CENTER,
        hint,
        FontId::proportional(9.0),
        p.faint,
    );
    Rect::from_min_max(
        egui::pos2(rect.min.x + 2.0, head.max.y + 2.0),
        egui::pos2(rect.max.x - 2.0, rect.max.y - 2.0),
    )
}

impl Dev {
    fn split_stage(&mut self, ui: &mut egui::Ui, _root: &Path, p: Palette, modal: bool) {
        let blocked = modal || ui.ctx().any_popup_open();
        let full = fill_rect(ui);
        ui.painter().rect_filled(full, 0.0, p.bg);
        let status_h = 22.0;
        let body = Rect::from_min_max(
            full.min,
            egui::pos2(full.max.x, (full.max.y - status_h).max(full.min.y + 220.0)),
        );
        let (left, right, bottom) = split_panes(body);
        let painter = ui.painter().clone();
        let left_c = split_pane_frame(
            &painter,
            left,
            "3d",
            "arraste orbita · meio pan · roda zoom",
            p,
        );
        let right_c = split_pane_frame(
            &painter,
            right,
            "placa",
            "clique seleciona · arraste pan · roda zoom",
            p,
        );
        let bottom_c = split_pane_frame(
            &painter,
            bottom,
            "esquema",
            "clique seleciona · arraste pan · roda zoom",
            p,
        );

        // selected reference shared by the three panes
        let selected_ref: Option<String> = self
            .sel_fp
            .and_then(|i| self.pcb.footprints.get(i))
            .map(|f| f.reference.clone())
            .or_else(|| {
                self.sel_comp
                    .and_then(|i| self.schematic.comps.get(i))
                    .map(|c| c.reference.clone())
            })
            .or_else(|| self.montagem_sel.clone());

        // ── 3D pane ─────────────────────────────────────────────────────
        {
            let resp = ui.interact(left_c, egui::Id::unique("pcb-split-3d"), Sense::drag());
            if !blocked && resp.hovered() {
                let dy = ui.input(|i| i.smooth_scroll_delta.y);
                if dy.abs() > 0.0 {
                    self.split_3d_zoom =
                        (self.split_3d_zoom * (dy * 0.0025).exp()).clamp(0.3, 12.0);
                }
            }
            if !blocked && resp.dragged_by(egui::PointerButton::Primary) {
                let d = resp.drag_delta();
                self.split_3d_yaw += d.x * 0.5;
                self.split_3d_pitch = (self.split_3d_pitch + d.y * 0.3).clamp(8.0, 82.0);
            }
            if !blocked && resp.dragged_by(egui::PointerButton::Middle) {
                self.split_3d_pan += resp.drag_delta();
            }
            let clip = ui
                .painter()
                .with_clip_rect(left_c.intersect(ui.clip_rect()));
            clip.rect_filled(left_c, 2.0, canvas_dark());
            draw_assembly_3d(
                &clip,
                left_c,
                &self.pcb,
                &self.montagem,
                selected_ref.as_deref(),
                self.show_refs,
                self.show_top,
                self.show_bottom,
                self.split_3d_zoom,
                self.split_3d_pan,
                self.split_3d_yaw,
                self.split_3d_pitch,
                p,
            );
        }

        // ── Board pane ─────────────────────────────────────────────────
        {
            let (bw, bh) = (self.pcb.width, self.pcb.height);
            let resp = ui.interact(
                right_c,
                egui::Id::unique("pcb-split-board"),
                Sense::click_and_drag(),
            );
            if !blocked && resp.hovered() {
                let dy = ui.input(|i| i.smooth_scroll_delta.y);
                if dy.abs() > 0.0 {
                    if let Some(pos) = resp.hover_pos() {
                        zoom_at(
                            right_c,
                            bw,
                            bh,
                            &mut self.split_board_zoom,
                            &mut self.split_board_pan,
                            pos,
                            dy,
                        );
                    }
                }
            }
            if !blocked && resp.dragged_by(egui::PointerButton::Primary) {
                self.split_board_pan += resp.drag_delta();
            }
            if !blocked && resp.dragged_by(egui::PointerButton::Middle) {
                self.split_board_pan += resp.drag_delta();
            }
            if !blocked && resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let (wx, wy) = to_world(
                        right_c,
                        bw,
                        bh,
                        self.split_board_zoom,
                        self.split_board_pan,
                        pos,
                    );
                    let s = fit_scale(right_c, bw, bh, self.split_board_zoom);
                    let tol = (1.1 / s.max(0.2)).clamp(0.35, 3.0);
                    if let Some((fi, pi, _)) = pad_at(&self.pcb, (wx, wy), tol) {
                        self.cross_select_fp(fi);
                        self.sel_pad = Some((fi, pi));
                    } else if let Some(fi) = fp_at(&self.pcb, (wx, wy), tol) {
                        self.cross_select_fp(fi);
                    } else {
                        self.sel_fp = None;
                        self.sel_comp = None;
                        self.sel_pad = None;
                        self.montagem_sel = None;
                    }
                }
            }
            let clip = ui
                .painter()
                .with_clip_rect(right_c.intersect(ui.clip_rect()));
            clip.rect_filled(right_c, 2.0, canvas_dark());
            let s = fit_scale(right_c, bw, bh, self.split_board_zoom);
            let to_s = |x: f32, y: f32| {
                to_screen(
                    right_c,
                    bw,
                    bh,
                    self.split_board_zoom,
                    self.split_board_pan,
                    (x, y),
                )
            };
            // board copper/mask area
            let outline = self.pcb.outline_points();
            if outline.len() >= 3 {
                let pts: Vec<Pos2> = outline.iter().map(|q| to_s(q.0, q.1)).collect();
                clip.add(egui::Shape::convex_polygon(
                    pts,
                    board_bg(),
                    Stroke::new(1.2_f32, canvas_outline()),
                ));
            } else {
                let r = Rect::from_two_pos(to_s(0.0, 0.0), to_s(bw, bh));
                clip.rect_filled(r, 2.0, board_bg());
                clip.rect_stroke(
                    r,
                    2.0,
                    Stroke::new(1.2_f32, canvas_outline()),
                    egui::StrokeKind::Inside,
                );
            }
            for f in &self.pcb.footprints {
                let side = self.pcb.footprint_side(&f.reference);
                let silk = if side == Layer::Bottom {
                    self.show_silk_bottom
                } else {
                    self.show_silk
                };
                if silk {
                    if let Some((x0, y0, x1, y1)) = footprint_bounds(f) {
                        let m = 0.7;
                        let selected = selected_ref.as_deref() == Some(f.reference.as_str());
                        clip.rect_stroke(
                            Rect::from_two_pos(to_s(x0 - m, y0 - m), to_s(x1 + m, y1 + m)),
                            2.0,
                            Stroke::new(
                                if selected { 1.2 } else { 0.7 },
                                if selected {
                                    canvas_selected()
                                } else {
                                    Color32::from_rgba_unmultiplied(0xb8, 0xc2, 0xb4, 110)
                                },
                            ),
                            egui::StrokeKind::Outside,
                        );
                    }
                }
            }
            // tracks
            for t in &self.pcb.tracks {
                if (t.layer == Layer::Top && !self.show_top)
                    || (t.layer == Layer::Bottom && !self.show_bottom)
                {
                    continue;
                }
                let a = to_s(t.a.0, t.a.1);
                let b = to_s(t.b.0, t.b.1);
                let col = if t.layer == Layer::Top {
                    copper_top()
                } else {
                    copper_bottom()
                };
                clip.line_segment([a, b], Stroke::new((t.width * s).max(1.2), col));
                if self.sel_net.as_deref() == Some(t.net.as_str()) {
                    clip.line_segment(
                        [a, b],
                        Stroke::new((t.width * s).max(1.2) + 2.0, canvas_selected()),
                    );
                }
            }
            // pads
            for (fi, f) in self.pcb.footprints.iter().enumerate() {
                let bottom_side = self.pcb.footprint_side(&f.reference) == Layer::Bottom;
                if (bottom_side && !self.show_bottom) || (!bottom_side && !self.show_top) {
                    continue;
                }
                let col = if bottom_side {
                    pad_bottom_color()
                } else {
                    pad_color()
                };
                let hot = selected_ref.as_deref() == Some(f.reference.as_str())
                    || self.sel_fp == Some(fi);
                for pad in &f.pads {
                    let (wx, wy) = f.pad_world(pad);
                    let c = to_s(wx, wy);
                    let net_hot = self.sel_net.as_deref() == Some(pad.net.as_str());
                    let fill_col = if net_hot { canvas_selected() } else { col };
                    if pad.round {
                        let r = ((pad.w.min(pad.h) / 2.0) * s).max(1.2);
                        clip.circle_filled(c, r, fill_col);
                        if hot {
                            clip.circle_stroke(c, r + 2.2, Stroke::new(1.4_f32, canvas_selected()));
                        }
                    } else {
                        let pts: Vec<Pos2> = pad_corners(f, pad)
                            .into_iter()
                            .map(|q| to_s(q.0, q.1))
                            .collect();
                        clip.add(egui::Shape::convex_polygon(
                            pts.clone(),
                            fill_col,
                            if hot {
                                Stroke::new(1.4_f32, canvas_selected())
                            } else {
                                Stroke::NONE
                            },
                        ));
                    }
                }
            }
            // vias
            if self.show_top || self.show_bottom {
                for v in &self.pcb.vias {
                    let c = to_s(v.x, v.y);
                    let outer = ((v.size / 2.0) * s).max(2.0);
                    clip.circle_filled(c, outer, pad_color());
                    clip.circle_filled(c, ((v.drill / 2.0) * s).max(1.0), canvas_dark());
                    if self.sel_net.as_deref() == Some(v.net.as_str()) {
                        clip.circle_stroke(c, outer + 2.0, Stroke::new(1.4_f32, canvas_selected()));
                    }
                }
            }
            // references
            if self.show_refs {
                for f in &self.pcb.footprints {
                    let c = to_s(f.x, f.y);
                    let hot = selected_ref.as_deref() == Some(f.reference.as_str());
                    clip.text(
                        c + Vec2::new(0.0, -2.0),
                        Align2::CENTER_BOTTOM,
                        &f.reference,
                        FontId::monospace(9.0),
                        if hot { canvas_selected() } else { canvas_ref() },
                    );
                }
            }
        }

        // ── Schematic pane ─────────────────────────────────────────────
        {
            let sw = 120.0_f32;
            let sh = 80.0_f32;
            let resp = ui.interact(
                bottom_c,
                egui::Id::unique("pcb-split-sch"),
                Sense::click_and_drag(),
            );
            if !blocked && resp.hovered() {
                let dy = ui.input(|i| i.smooth_scroll_delta.y);
                if dy.abs() > 0.0 {
                    if let Some(pos) = resp.hover_pos() {
                        zoom_at(
                            bottom_c,
                            sw,
                            sh,
                            &mut self.split_sch_zoom,
                            &mut self.split_sch_pan,
                            pos,
                            dy,
                        );
                    }
                }
            }
            if !blocked && resp.dragged_by(egui::PointerButton::Primary) {
                self.split_sch_pan += resp.drag_delta();
            }
            if !blocked && resp.dragged_by(egui::PointerButton::Middle) {
                self.split_sch_pan += resp.drag_delta();
            }
            if !blocked && resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let (wx, wy) = to_world(
                        bottom_c,
                        sw,
                        sh,
                        self.split_sch_zoom,
                        self.split_sch_pan,
                        pos,
                    );
                    if let Some(ci) = sch_hit_comp(&self.schematic, wx, wy) {
                        self.cross_select_comp(ci);
                    } else if let Some(li) = sch_hit_label(&self.schematic, wx, wy) {
                        self.sel_label = Some(li);
                        self.sel_comp = None;
                    } else {
                        self.sel_comp = None;
                        self.sel_fp = None;
                        self.sel_label = None;
                        self.montagem_sel = None;
                    }
                }
            }
            let clip = ui
                .painter()
                .with_clip_rect(bottom_c.intersect(ui.clip_rect()));
            clip.rect_filled(bottom_c, 2.0, canvas_dark());
            let s = fit_scale(bottom_c, sw, sh, self.split_sch_zoom);
            let shifted =
                Rect::from_center_size(bottom_c.center() + self.split_sch_pan, bottom_c.size());
            for w in &self.schematic.wires {
                let a = to_screen(
                    bottom_c,
                    sw,
                    sh,
                    self.split_sch_zoom,
                    self.split_sch_pan,
                    w.a,
                );
                let b = to_screen(
                    bottom_c,
                    sw,
                    sh,
                    self.split_sch_zoom,
                    self.split_sch_pan,
                    w.b,
                );
                clip.line_segment([a, b], Stroke::new(1.4_f32, canvas_sch_wire()));
            }
            for (i, l) in self.schematic.labels.iter().enumerate() {
                let pos = to_screen(
                    bottom_c,
                    sw,
                    sh,
                    self.split_sch_zoom,
                    self.split_sch_pan,
                    (l.x, l.y),
                );
                let selected = self.sel_label == Some(i);
                clip.text(
                    pos + Vec2::new(6.0, -6.0),
                    Align2::LEFT_BOTTOM,
                    &l.text,
                    FontId::monospace(9.5),
                    if selected {
                        canvas_selected()
                    } else {
                        canvas_label()
                    },
                );
                if selected {
                    clip.circle_stroke(pos, 4.0, Stroke::new(1.2_f32, canvas_selected()));
                }
            }
            for (i, c) in self.schematic.comps.iter().enumerate() {
                let selected = self.sel_comp == Some(i)
                    || selected_ref.as_deref() == Some(c.reference.as_str());
                let color = if selected {
                    canvas_selected()
                } else {
                    canvas_ref()
                };
                draw_symbol(&clip, c, shifted, self.split_sch_zoom, color);
                let center = to_screen(
                    bottom_c,
                    sw,
                    sh,
                    self.split_sch_zoom,
                    self.split_sch_pan,
                    (c.x, c.y),
                );
                let off = 5.0 * s + 4.0;
                match c.symbol {
                    Symbol::Ground => {
                        clip.text(
                            center + Vec2::new(0.0, off),
                            Align2::CENTER_TOP,
                            &c.reference,
                            FontId::proportional(9.5),
                            color,
                        );
                    }
                    _ => {
                        clip.text(
                            center - Vec2::new(0.0, off),
                            Align2::CENTER_BOTTOM,
                            &c.reference,
                            FontId::proportional(9.5),
                            color,
                        );
                        if !c.value.is_empty() {
                            clip.text(
                                center + Vec2::new(0.0, off),
                                Align2::CENTER_TOP,
                                &c.value,
                                FontId::proportional(9.5),
                                color,
                            );
                        }
                    }
                }
            }
            if let Some(net) = &self.sel_net {
                let pins = self.schematic.pin_nets();
                for c in &self.schematic.comps {
                    for (pin, x, y) in c.pins() {
                        if pins
                            .get(&(c.reference.clone(), pin))
                            .is_some_and(|n| n == net)
                        {
                            let pos = to_screen(
                                bottom_c,
                                sw,
                                sh,
                                self.split_sch_zoom,
                                self.split_sch_pan,
                                (x, y),
                            );
                            clip.circle_stroke(pos, 4.0, Stroke::new(1.4_f32, canvas_selected()));
                        }
                    }
                }
            }
        }

        // bottom status strip
        let sel_txt = match &selected_ref {
            Some(r) => format!("selecionado: {r} (destaque nos três painéis)"),
            None => "clique numa peça em qualquer painel para destacar nos outros".into(),
        };
        painter.text(
            egui::pos2(full.left() + 10.0, full.bottom() - 5.0),
            Align2::LEFT_BOTTOM,
            sel_txt,
            FontId::proportional(9.5),
            p.muted,
        );
        let right_txt = format!(
            "{} pegadas · {} trilhas · {} vias · {} componentes",
            self.pcb.footprints.len(),
            self.pcb.tracks.len(),
            self.pcb.vias.len(),
            self.schematic.comps.len()
        );
        painter.text(
            egui::pos2(full.right() - 10.0, full.bottom() - 5.0),
            Align2::RIGHT_BOTTOM,
            right_txt,
            FontId::proportional(9.5),
            p.faint,
        );
    }
}

// ── palco montagem ──────────────────────────────────────────────────────────
impl Dev {
    fn montage_toggle(&mut self, root: &Path, reference: &str) {
        let now = !self.montagem.get(reference).copied().unwrap_or(false);
        self.remember_pcb_label(if now {
            "marcar soldado"
        } else {
            "desmarcar soldado"
        });
        self.montagem.insert(reference.to_string(), now);
        let doc = serde_json::json!({ "soldados": self.montagem });
        let _ = write_atomic(
            &root.join("Dev/montagem.json"),
            &serde_json::to_string_pretty(&doc).unwrap_or_default(),
        );
        self.sheet_msg = None;
        self.status = Some(if now {
            format!("{reference} marcado como soldado.")
        } else {
            format!("{reference} desmarcado.")
        });
    }

    fn montage_reset(&mut self, root: &Path) {
        self.remember_pcb_label("reiniciar montagem");
        self.montagem.clear();
        self.montagem_sel = None;
        self.montagem_reset_armed = false;
        let doc = serde_json::json!({ "soldados": self.montagem });
        let _ = write_atomic(
            &root.join("Dev/montagem.json"),
            &serde_json::to_string_pretty(&doc).unwrap_or_default(),
        );
        self.sheet_msg = None;
        self.status = Some("montagem reiniciada (0 soldados).".into());
    }

    fn montage_stage(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette, modal: bool) {
        let plain = !modal && !ui.ctx().egui_wants_keyboard_input() && !ui.ctx().any_popup_open();
        // filtered list, deterministic order: front then back, by reference
        let mut items: Vec<(usize, bool)> = self
            .pcb
            .footprints
            .iter()
            .enumerate()
            .map(|(i, f)| (i, self.pcb.footprint_side(&f.reference) == Layer::Bottom))
            .collect();
        items.sort_by(|a, b| {
            a.1.cmp(&b.1).then_with(|| {
                self.pcb.footprints[a.0]
                    .reference
                    .cmp(&self.pcb.footprints[b.0].reference)
            })
        });
        let q = fold_case(&self.montagem_query);
        let items: Vec<(usize, bool)> = items
            .into_iter()
            .filter(|(i, _)| {
                let f = &self.pcb.footprints[*i];
                q.is_empty()
                    || fold_case(&f.reference).contains(&q)
                    || fold_case(&f.value).contains(&q)
            })
            .collect();
        let mut toggle: Option<String> = None;
        let mut select: Option<(usize, (f32, f32))> = None;
        if plain {
            let cur = self.montagem_sel.as_ref().and_then(|r| {
                items
                    .iter()
                    .position(|(i, _)| &self.pcb.footprints[*i].reference == r)
            });
            let mut next: Option<usize> = None;
            ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                    next = Some(
                        cur.map(|c| (c + 1).min(items.len().saturating_sub(1)))
                            .unwrap_or(0),
                    );
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                    next = Some(cur.map(|c| c.saturating_sub(1)).unwrap_or(0));
                }
            });
            if let Some(n) = next {
                if let Some((i, _)) = items.get(n) {
                    let f = &self.pcb.footprints[*i];
                    select = Some((*i, (f.x, f.y)));
                }
            }
            let mut space = false;
            ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::Space) {
                    space = true;
                }
            });
            if space {
                if let Some(r) = self.montagem_sel.clone() {
                    toggle = Some(r);
                }
            }
            let mut fit = false;
            ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::F) {
                    fit = true;
                }
            });
            if fit {
                self.pcb_zoom = 1.0;
                self.pcb_pan = Vec2::ZERO;
                self.montage_yaw = -35.0;
                self.montage_pitch = 38.0;
            }
        }

        // 2D / 3D toolbar
        let mut set_3d: Option<bool> = None;
        ui.horizontal_wrapped(|ui| {
            ui.add_space(2.0);
            if kit::chip(ui, Some(icons::GRID_2X2), "2d", !self.montage_3d, p).clicked() {
                set_3d = Some(false);
            }
            if kit::chip(ui, Some(icons::DIAMOND), "3d", self.montage_3d, p).clicked() {
                set_3d = Some(true);
            }
            if self.montage_3d {
                ui.label(
                    egui::RichText::new(
                        "arraste para orbitar · roda: zoom · botão do meio: pan · F: enquadrar",
                    )
                    .size(9.5)
                    .color(p.faint),
                );
            }
        });
        if let Some(v) = set_3d {
            self.montage_3d = v;
            self.save_pcb_prefs(root);
        }
        kit::hairline(ui, p);

        let full = fill_rect(ui);
        ui.painter().rect_filled(full, 0.0, p.bg);
        let status_h = 20.0;
        let body = egui::Rect::from_min_max(
            full.min,
            egui::pos2(full.max.x, (full.max.y - status_h).max(full.min.y + 120.0)),
        );
        let side_w = 310.0;
        let side = egui::Rect::from_min_max(egui::pos2(body.max.x - side_w, body.min.y), body.max);
        let canvas = egui::Rect::from_min_max(
            egui::pos2(body.min.x + 8.0, body.min.y),
            egui::pos2(side.min.x - 8.0, body.max.y),
        );
        let painter = ui.painter().clone();
        painter.vline(
            side.min.x - 3.0,
            body.y_range(),
            Stroke::new(1.0_f32, p.border),
        );
        painter.rect_filled(canvas, 4.0, canvas_dark());
        if let Some((fx, fy)) = self.focus_pcb.take() {
            center_on(
                canvas,
                self.pcb.width,
                self.pcb.height,
                self.pcb_zoom,
                &mut self.pcb_pan,
                (fx, fy),
            );
        }
        let resp = ui.interact(
            canvas,
            egui::Id::unique("pcb-montage-canvas"),
            Sense::click_and_drag(),
        );
        if resp.hovered() {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            if dy.abs() > 0.0 {
                if self.montage_3d {
                    self.pcb_zoom = (self.pcb_zoom * (dy * 0.0025).exp()).clamp(0.3, 20.0);
                } else if let Some(pos) = resp.hover_pos() {
                    zoom_at(
                        canvas,
                        self.pcb.width,
                        self.pcb.height,
                        &mut self.pcb_zoom,
                        &mut self.pcb_pan,
                        pos,
                        dy,
                    );
                }
            }
        }
        if resp.dragged_by(egui::PointerButton::Middle) {
            self.pcb_pan += resp.drag_delta();
        }
        if self.montage_3d && resp.dragged_by(egui::PointerButton::Primary) {
            let d = resp.drag_delta();
            self.montage_yaw += d.x * 0.5;
            self.montage_pitch = (self.montage_pitch + d.y * 0.3).clamp(8.0, 82.0);
        }
        let (bw, bh) = (self.pcb.width, self.pcb.height);
        let s = fit_scale(canvas, bw, bh, self.pcb_zoom);
        // Click selection on the 2D canvas (reciprocal with the side list).
        if !modal && !self.montage_3d && resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos().filter(|p| canvas.contains(*p)) {
                let (wx, wy) = to_world(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, pos);
                let tol = (10.0 / s).max(0.2);
                let hit = pad_at(&self.pcb, (wx, wy), tol)
                    .map(|(fi, _, _)| fi)
                    .or_else(|| fp_at(&self.pcb, (wx, wy), tol));
                if let Some(fi) = hit {
                    if let Some(f) = self.pcb.footprints.get(fi) {
                        let reference = f.reference.clone();
                        self.montagem_sel = Some(reference.clone());
                        self.sel_fp = Some(fi);
                        if let Some(ci) = self
                            .schematic
                            .comps
                            .iter()
                            .position(|c| c.reference == reference)
                        {
                            self.sel_comp = Some(ci);
                        }
                    }
                }
            }
        }
        let clip = ui
            .painter()
            .with_clip_rect(canvas.intersect(ui.clip_rect()));
        if self.montage_3d {
            draw_assembly_3d(
                &clip,
                canvas,
                &self.pcb,
                &self.montagem,
                self.montagem_sel.as_deref(),
                self.show_refs,
                self.show_top,
                self.show_bottom,
                self.pcb_zoom,
                self.pcb_pan,
                self.montage_yaw,
                self.montage_pitch,
                p,
            );
        } else {
            if self.pcb.outline.len() >= 3 {
                let pts: Vec<Pos2> = self
                    .pcb
                    .outline_points()
                    .into_iter()
                    .map(|q| to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, q))
                    .collect();
                clip.add(egui::Shape::convex_polygon(
                    pts,
                    board_bg(),
                    if self.show_edge {
                        Stroke::new(1.2_f32, canvas_outline())
                    } else {
                        Stroke::NONE
                    },
                ));
            } else {
                let tl = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, (0.0, 0.0));
                let br = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, (bw, bh));
                let r = Rect::from_two_pos(tl, br);
                clip.rect_filled(r, 2.0, board_bg());
                if self.show_edge {
                    clip.rect_stroke(
                        r,
                        2.0,
                        Stroke::new(1.2_f32, canvas_outline()),
                        egui::StrokeKind::Inside,
                    );
                }
            }
            // tracks / pads / vias (respect visible layers)
            for t in &self.pcb.tracks {
                if (t.layer == Layer::Top && !self.show_top)
                    || (t.layer == Layer::Bottom && !self.show_bottom)
                {
                    continue;
                }
                let a = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, t.a);
                let b = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, t.b);
                let col = if t.layer == Layer::Top {
                    copper_top()
                } else {
                    copper_bottom()
                };
                clip.line_segment([a, b], Stroke::new((t.width * s).max(1.2), col));
            }
            for f in &self.pcb.footprints {
                let side_bottom = self.pcb.footprint_side(&f.reference) == Layer::Bottom;
                if (side_bottom && !self.show_bottom) || (!side_bottom && !self.show_top) {
                    continue;
                }
                let col = if side_bottom {
                    pad_bottom_color()
                } else {
                    pad_color()
                };
                for pad in &f.pads {
                    let (wx, wy) = f.pad_world(pad);
                    let c = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, (wx, wy));
                    if pad.round {
                        clip.circle_filled(c, (pad.w.min(pad.h) / 2.0 * s).max(1.2), col);
                    } else {
                        let corners: Vec<Pos2> = pad_corners(f, pad)
                            .into_iter()
                            .map(|q| to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, q))
                            .collect();
                        clip.add(egui::Shape::convex_polygon(corners, col, Stroke::NONE));
                    }
                }
            }
            if self.show_top || self.show_bottom {
                for v in &self.pcb.vias {
                    let c = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, (v.x, v.y));
                    clip.circle_filled(c, (v.size / 2.0 * s).max(2.0), pad_color());
                    clip.circle_filled(c, (v.drill / 2.0 * s).max(1.0), canvas_dark());
                }
            }
            for f in &self.pcb.footprints {
                let c = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, (f.x, f.y));
                let selected = self.montagem_sel.as_deref() == Some(f.reference.as_str());
                let soldado = self.montagem.get(&f.reference).copied().unwrap_or(false);
                let col = if selected {
                    canvas_selected()
                } else if soldado {
                    canvas_ok()
                } else {
                    canvas_ref()
                };
                if selected {
                    // ring around all pads of the footprint
                    for pad in &f.pads {
                        let (wx, wy) = f.pad_world(pad);
                        let pc = to_screen(canvas, bw, bh, self.pcb_zoom, self.pcb_pan, (wx, wy));
                        clip.circle_stroke(
                            pc,
                            (pad.w.max(pad.h) / 2.0 * s + 3.0).max(5.0),
                            Stroke::new(1.6_f32, canvas_selected()),
                        );
                    }
                    clip.circle_stroke(c, 4.0, Stroke::new(1.4_f32, canvas_selected()));
                }
                if self.show_refs {
                    clip.text(
                        c + Vec2::new(0.0, -3.0),
                        Align2::CENTER_BOTTOM,
                        &f.reference,
                        FontId::proportional(9.5),
                        col,
                    );
                }
            }
        }
        // side list
        let filtered_refs = items.clone();
        let all_count = self.pcb.footprints.len();
        let soldados = self
            .pcb
            .footprints
            .iter()
            .filter(|f| self.montagem.get(&f.reference).copied().unwrap_or(false))
            .count();
        let mut front_total = 0usize;
        let mut front_sold = 0usize;
        let mut back_total = 0usize;
        let mut back_sold = 0usize;
        for f in &self.pcb.footprints {
            let bottom = self.pcb.footprint_side(&f.reference) == Layer::Bottom;
            let sold = self.montagem.get(&f.reference).copied().unwrap_or(false);
            if bottom {
                back_total += 1;
                back_sold += usize::from(sold);
            } else {
                front_total += 1;
                front_sold += usize::from(sold);
            }
        }
        let mut reset_montagem = false;
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(side.shrink2(Vec2::new(2.0, 6.0))),
            |ui| {
                chrome::panel_head(ui, Some(icons::COMPONENT), "montagem", p);
                if all_count == 0 {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(
                            "a placa ainda não tem pegadas · F8 atualiza a partir do esquema",
                        )
                        .size(10.5)
                        .color(p.faint),
                    );
                } else {
                    let frac = soldados as f32 / all_count as f32;
                    kit::progress(ui, frac, &format!("{soldados} de {all_count} soldados"), p);
                    ui.label(
                        egui::RichText::new(format!(
                            "frente {front_sold}/{front_total} · verso {back_sold}/{back_total}"
                        ))
                        .size(9.5)
                        .color(p.muted),
                    );
                    kit::search_field(ui, &mut self.montagem_query, "buscar peça", p);
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("pcb-montage-list")
                        .show(ui, |ui| {
                            let mut last_side: Option<bool> = None;
                            for (i, bottom) in &filtered_refs {
                                let f = &self.pcb.footprints[*i];
                                if last_side != Some(*bottom) {
                                    last_side = Some(*bottom);
                                    crate::kit::section(
                                        ui,
                                        if *bottom { "verso" } else { "frente" },
                                        p,
                                    );
                                }
                                let selected =
                                    self.montagem_sel.as_deref() == Some(f.reference.as_str());
                                let soldado =
                                    self.montagem.get(&f.reference).copied().unwrap_or(false);
                                ui.horizontal(|ui| {
                                    if kit::quiet(
                                        ui,
                                        Some(if soldado { icons::CHECK } else { icons::CIRCLE }),
                                        if soldado { "soldado" } else { "marcar" },
                                        p,
                                    )
                                    .on_hover_text(if soldado {
                                        "desmarcar como não soldado"
                                    } else {
                                        "marcar como soldado"
                                    })
                                    .clicked()
                                    {
                                        toggle = Some(f.reference.clone());
                                    }
                                    let label = format!("{} · {}", f.reference, f.value);
                                    let resp =
                                        ui.selectable_label(
                                            selected,
                                            egui::RichText::new(label)
                                                .size(10.5)
                                                .color(if soldado { p.muted } else { p.text }),
                                        );
                                    if resp.clicked() {
                                        select = Some((*i, (f.x, f.y)));
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{} pad{}",
                                                    f.pads.len(),
                                                    if f.pads.len() == 1 { "" } else { "s" }
                                                ))
                                                .monospace()
                                                .size(9.0)
                                                .color(p.muted),
                                            );
                                        },
                                    );
                                });
                            }
                            if filtered_refs.is_empty() {
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "nenhuma peça com «{}».",
                                        self.montagem_query.trim()
                                    ))
                                    .size(10.5)
                                    .color(p.muted),
                                );
                                if kit::quiet(ui, None, "limpar busca", p).clicked() {
                                    self.montagem_query.clear();
                                }
                            }
                        });
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        hint(ui, "espaço", "marcar soldado", p);
                        hint(ui, "↑↓", "navegar", p);
                    });
                    if soldados > 0 {
                        ui.add_space(4.0);
                        let label = if self.montagem_reset_armed {
                            "confirmar reinício?"
                        } else {
                            "reiniciar montagem"
                        };
                        if kit::quiet(ui, Some(icons::REFRESH_CW), label, p).clicked() {
                            if self.montagem_reset_armed {
                                reset_montagem = true;
                            } else {
                                self.montagem_reset_armed = true;
                            }
                        }
                        if self.montagem_reset_armed
                            && kit::quiet(ui, None, "cancelar", p).clicked()
                        {
                            self.montagem_reset_armed = false;
                        }
                    }
                }
            },
        );
        // status
        let srect =
            egui::Rect::from_min_max(egui::pos2(full.min.x, full.max.y - status_h), full.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(srect), |ui| {
            chrome::status_bar(
                ui,
                &format!("montagem · {soldados}/{all_count} soldados"),
                if self.montage_3d {
                    "3d isométrico · arraste para orbitar · espaço marca soldado"
                } else {
                    "clique numa peça para destacar · espaço marca soldado"
                },
                p,
            );
        });

        if let Some((i, at)) = select {
            let f = &self.pcb.footprints[i];
            self.montagem_sel = Some(f.reference.clone());
            self.sel_fp = Some(i);
            if let Some(ci) = self
                .schematic
                .comps
                .iter()
                .position(|c| c.reference == f.reference)
            {
                self.sel_comp = Some(ci);
            }
            self.focus_pcb = Some(at);
        }
        if let Some(r) = toggle {
            self.montage_toggle(root, &r);
        }
        if reset_montagem {
            self.montage_reset(root);
        }
    }
}

fn fold_case(s: &str) -> String {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

// ── inspetor (abas objeto / redes / camadas / verificação) ─────────────────
impl Dev {
    fn inspector(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let tabs = [
            ("", "objeto"),
            ("", "redes"),
            ("", "camadas"),
            ("", "verificação"),
        ];
        if let Some(i) = kit::tabs(ui, &tabs, self.inspector_tab as usize, p) {
            self.inspector_tab = i as u8;
        }
        kit::hairline(ui, p);
        ui.add_space(2.0);
        match self.inspector_tab {
            0 => self.inspector_object(ui, root, p),
            1 => self.inspector_nets(ui, root, p),
            2 => self.inspector_layers(ui, root, p),
            _ => self.inspector_checks(ui, root, p),
        }
    }

    fn inspector_object(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let stage = self.placa_view.stage();
        if stage == PlacaView::Montagem {
            self.inspector_board_summary(ui, root, p);
            return;
        }
        if stage == PlacaView::Esquema {
            let Some(i) = self.sel_comp else {
                self.inspector_schematic_summary(ui, root, p);
                return;
            };
            let Some(comp) = self.schematic.comps.get(i).cloned() else {
                self.sel_comp = None;
                return;
            };
            chrome::panel_head(ui, Some(icons::COMPONENT), "componente", p);
            ui.add_space(3.0);
            // reference
            let mut reference = comp.reference.clone();
            let mut resp = None;
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("ref").size(10.0).color(p.faint));
                resp = Some(ui.add(egui::TextEdit::singleline(&mut reference).desired_width(70.0)));
            });
            if let Some(r) = resp {
                if self.inspector_focus {
                    r.request_focus();
                    self.inspector_focus = false;
                }
                if r.gained_focus() {
                    self.pcb_field_focus("editar referência");
                }
                if r.changed() {
                    self.pcb_field_changed("editar referência");
                    let old = self.schematic.comps[i].reference.clone();
                    let new = reference.trim().to_string();
                    if !new.is_empty() {
                        self.schematic.comps[i].reference = new.clone();
                        self.rename_board_ref(&old, &new);
                    }
                    self.sch_dirty = true;
                    self.sim_derived = None;
                }
                if r.lost_focus() {
                    self.pcb_field_blur(root);
                }
            }
            // value
            let mut value = comp.value.clone();
            let mut resp = None;
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("valor").size(10.0).color(p.faint));
                resp = Some(ui.add(egui::TextEdit::singleline(&mut value).desired_width(110.0)));
            });
            if let Some(r) = resp {
                if r.gained_focus() {
                    self.pcb_field_focus("editar valor");
                }
                if r.changed() {
                    self.pcb_field_changed("editar valor");
                    if let Some(c) = self.schematic.comps.get_mut(i) {
                        c.value = value.clone();
                    }
                    self.sch_dirty = true;
                    self.sim_derived = None;
                    self.checks_stale = true;
                }
                if r.lost_focus() {
                    self.pcb_field_blur(root);
                }
            }
            // footprint assignment
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("pegada").size(10.0).color(p.faint));
                let names: Vec<String> = board_lib::footprint_views(&self.user_library)
                    .into_iter()
                    .map(|v| v.name)
                    .collect();
                let current = if comp.footprint.is_empty() {
                    "genérica".to_string()
                } else {
                    comp.footprint.clone()
                };
                let mut chosen = comp.footprint.clone();
                egui::ComboBox::from_id_salt(("pcb-comp-fp", i))
                    .width(140.0)
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(chosen.is_empty(), "genérica (pads do símbolo)")
                            .clicked()
                        {
                            chosen.clear();
                        }
                        for n in &names {
                            if ui.selectable_label(chosen == *n, n).clicked() {
                                chosen = n.clone();
                            }
                        }
                    });
                if chosen != comp.footprint {
                    self.remember_pcb_label("atribuir pegada");
                    if let Some(c) = self.schematic.comps.get_mut(i) {
                        c.footprint = chosen.clone();
                    }
                    self.sch_dirty = true;
                    self.sim_derived = None;
                    self.pcb_touch();
                    self.recompute_checks();
                    self.pcb_save_now(root);
                    self.status = Some(if chosen.is_empty() {
                        format!("{}: pegada genérica.", comp.reference)
                    } else {
                        format!(
                            "{}: pegada {chosen} (atualize a placa para aplicar).",
                            comp.reference
                        )
                    });
                }
            });
            // position + rotation
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("x").size(10.0).color(p.faint));
                let mut x = comp.x;
                let rx = ui.add(egui::DragValue::new(&mut x).speed(0.5).suffix(" mm"));
                ui.label(egui::RichText::new("y").size(10.0).color(p.faint));
                let mut y = comp.y;
                let ry = ui.add(egui::DragValue::new(&mut y).speed(0.5).suffix(" mm"));
                for (r, val, what) in [(rx, x, "x"), (ry, y, "y")] {
                    if r.gained_focus() {
                        self.pcb_field_focus("mover componente");
                    }
                    if r.changed() {
                        self.pcb_field_changed("mover componente");
                        if let Some(c) = self.schematic.comps.get_mut(i) {
                            if what == "x" {
                                c.x = snap(val, 1.25);
                            } else {
                                c.y = snap(val, 1.25);
                            }
                        }
                        self.sch_dirty = true;
                        self.sim_derived = None;
                        self.checks_stale = true;
                    }
                    if r.lost_focus() {
                        self.pcb_field_blur(root);
                    }
                }
            });
            ui.horizontal(|ui| {
                if kit::quiet(ui, Some(icons::ROTATE_CW), "90°", p).clicked() {
                    self.remember_pcb_label("girar componente");
                    if let Some(c) = self.schematic.comps.get_mut(i) {
                        c.rotation = (c.rotation + 90) % 360;
                    }
                    self.sch_dirty = true;
                    self.sim_derived = None;
                    self.pcb_touch();
                    self.recompute_checks();
                    self.pcb_save_now(root);
                }
                ui.label(
                    egui::RichText::new(format!("{}°", comp.rotation))
                        .monospace()
                        .size(9.5)
                        .color(p.faint),
                );
                let has_fp = self
                    .pcb
                    .footprints
                    .iter()
                    .any(|f| f.reference == comp.reference);
                if has_fp && kit::quiet(ui, Some(icons::TARGET), "ir à placa", p).clicked() {
                    self.placa_view = PlacaView::Placa;
                    if let Some(fi) = self
                        .pcb
                        .footprints
                        .iter()
                        .position(|f| f.reference == comp.reference)
                    {
                        self.sel_fp = Some(fi);
                        let f = &self.pcb.footprints[fi];
                        self.focus_pcb = Some((f.x, f.y));
                    }
                }
            });
            if kit::quiet(ui, Some(icons::TRASH_2), "apagar componente", p).clicked() {
                self.remember_pcb_label("apagar componente");
                self.schematic.comps.remove(i);
                self.sel_comp = None;
                self.sch_dirty = true;
                self.sim_derived = None;
                self.pcb_touch();
                self.recompute_checks();
                self.pcb_save_now(root);
            }
            // pins / nets of the selected component
            let nets = self.schematic.pin_nets();
            ui.add_space(6.0);
            kit::section(ui, "pinos", p);
            for (pin, _, _) in comp.symbol.pins() {
                let net = nets
                    .get(&(comp.reference.clone(), *pin))
                    .cloned()
                    .unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("{}.{pin}", comp.reference))
                            .monospace()
                            .size(9.5)
                            .color(p.text),
                    );
                    ui.label(
                        egui::RichText::new(if net.is_empty() { "—" } else { &net })
                            .size(9.5)
                            .color(if net.is_empty() {
                                p.faint
                            } else {
                                p.accent_strong
                            }),
                    );
                });
            }
            return;
        }

        // board stage object
        if self.sel_fps.len() > 1 {
            chrome::panel_head(ui, Some(icons::COMPONENT), "seleção", p);
            ui.label(
                egui::RichText::new(format!("{} pegadas selecionadas", self.sel_fps.len()))
                    .size(10.5)
                    .color(p.text),
            );
            ui.label(
                egui::RichText::new(
                    "marquee: arraste da esquerda para a direita para conter, da direita para a esquerda para tocar; R gira a primeira, Del apaga todas.",
                )
                .size(9.5)
                .color(p.muted),
            );
            ui.add_space(4.0);
            if kit::quiet(ui, Some(icons::TRASH_2), "apagar selecionadas", p).clicked() {
                self.delete_board_selection(root);
            }
            return;
        }
        if let Some(vi) = self.sel_via {
            if let Some(v) = self.pcb.vias.get(vi).cloned() {
                chrome::panel_head(ui, Some(icons::CIRCLE_DOT), "via", p);
                let mut net = v.net.clone();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("rede").size(10.0).color(p.faint));
                    let r = ui.add(egui::TextEdit::singleline(&mut net).desired_width(120.0));
                    if r.gained_focus() {
                        self.pcb_field_focus("editar via");
                    }
                    if r.changed() {
                        self.pcb_field_changed("editar via");
                        if let Some(x) = self.pcb.vias.get_mut(vi) {
                            x.net = net.clone();
                        }
                        self.schedule_checks();
                    }
                    if r.lost_focus() {
                        self.pcb_field_blur(root);
                    }
                });
                board_num_row(
                    self,
                    ui,
                    root,
                    "diâmetro",
                    v.size,
                    0.05,
                    0.2,
                    3.0,
                    "editar via",
                    |dev, val| {
                        if let Some(x) = dev.pcb.vias.get_mut(vi) {
                            x.size = val;
                        }
                    },
                );
                board_num_row(
                    self,
                    ui,
                    root,
                    "furo",
                    v.drill,
                    0.05,
                    0.1,
                    2.5,
                    "editar via",
                    |dev, val| {
                        if let Some(x) = dev.pcb.vias.get_mut(vi) {
                            x.drill = val;
                        }
                    },
                );
                board_num_row(
                    self,
                    ui,
                    root,
                    "x",
                    v.x,
                    0.25,
                    -1000.0,
                    1000.0,
                    "mover via",
                    |dev, val| {
                        if let Some(x) = dev.pcb.vias.get_mut(vi) {
                            x.x = snap(val, 0.05);
                        }
                    },
                );
                board_num_row(
                    self,
                    ui,
                    root,
                    "y",
                    v.y,
                    0.25,
                    -1000.0,
                    1000.0,
                    "mover via",
                    |dev, val| {
                        if let Some(x) = dev.pcb.vias.get_mut(vi) {
                            x.y = snap(val, 0.05);
                        }
                    },
                );
                if kit::quiet(ui, Some(icons::TRASH_2), "apagar via", p).clicked() {
                    self.remember_pcb_label("apagar via");
                    self.pcb.vias.remove(vi);
                    self.sel_via = None;
                    self.pcb_touch();
                    self.recompute_checks();
                    self.pcb_save_now(root);
                }
                return;
            }
        }
        if let Some(ti) = self.sel_track {
            if let Some(t) = self.pcb.tracks.get(ti).cloned() {
                chrome::panel_head(ui, Some(icons::SPLINE), "trilha", p);
                ui.label(
                    egui::RichText::new(format!(
                        "{} → {} · {:.2} mm",
                        fmt_pt(t.a),
                        fmt_pt(t.b),
                        dist2(t.a, t.b)
                    ))
                    .monospace()
                    .size(9.5)
                    .color(p.muted),
                );
                let mut net = t.net.clone();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("rede").size(10.0).color(p.faint));
                    let r = ui.add(egui::TextEdit::singleline(&mut net).desired_width(120.0));
                    if r.gained_focus() {
                        self.pcb_field_focus("editar trilha");
                    }
                    if r.changed() {
                        self.pcb_field_changed("editar trilha");
                        if let Some(x) = self.pcb.tracks.get_mut(ti) {
                            x.net = net.clone();
                        }
                        self.schedule_checks();
                    }
                    if r.lost_focus() {
                        self.pcb_field_blur(root);
                    }
                });
                board_num_row(
                    self,
                    ui,
                    root,
                    "largura",
                    t.width,
                    0.01,
                    0.05,
                    8.0,
                    "editar trilha",
                    |dev, val| {
                        if let Some(x) = dev.pcb.tracks.get_mut(ti) {
                            x.width = val;
                        }
                    },
                );
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("camada").size(10.0).color(p.faint));
                    let mut layer = t.layer;
                    if kit::chip(ui, None, "F.Cu", layer == Layer::Top, p).clicked() {
                        layer = Layer::Top;
                    }
                    if kit::chip(ui, None, "B.Cu", layer == Layer::Bottom, p).clicked() {
                        layer = Layer::Bottom;
                    }
                    if layer != t.layer {
                        self.remember_pcb_label("editar trilha");
                        if let Some(x) = self.pcb.tracks.get_mut(ti) {
                            x.layer = layer;
                        }
                        self.pcb_touch();
                        self.recompute_checks();
                    }
                });
                if kit::quiet(ui, Some(icons::TRASH_2), "apagar trilha", p).clicked() {
                    self.remember_pcb_label("apagar trilha");
                    self.pcb.tracks.remove(ti);
                    self.sel_track = None;
                    self.pcb_touch();
                    self.recompute_checks();
                    self.pcb_save_now(root);
                }
                return;
            }
        }
        if let Some((fi, pi)) = self.sel_pad {
            if let Some(f) = self.pcb.footprints.get(fi).cloned() {
                if let Some(pad) = f.pads.get(pi).cloned() {
                    chrome::panel_head(ui, Some(icons::SQUARE_CHECK), "pad", p);
                    ui.label(
                        egui::RichText::new(format!("{}.{}", f.reference, pad.number))
                            .monospace()
                            .size(10.5)
                            .color(p.text),
                    );
                    let mut net = pad.net.clone();
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("rede").size(10.0).color(p.faint));
                        let r = ui.add(egui::TextEdit::singleline(&mut net).desired_width(120.0));
                        if r.gained_focus() {
                            self.pcb_field_focus("editar pad");
                        }
                        if r.changed() {
                            self.pcb_field_changed("editar pad");
                            if let Some(x) = self
                                .pcb
                                .footprints
                                .get_mut(fi)
                                .and_then(|f| f.pads.get_mut(pi))
                            {
                                x.net = net.clone();
                            }
                            self.schedule_checks();
                        }
                        if r.lost_focus() {
                            self.pcb_field_blur(root);
                        }
                    });
                    board_num_row(
                        self,
                        ui,
                        root,
                        "largura",
                        pad.w,
                        0.05,
                        0.2,
                        10.0,
                        "editar pad",
                        |dev, val| {
                            if let Some(x) = dev
                                .pcb
                                .footprints
                                .get_mut(fi)
                                .and_then(|f| f.pads.get_mut(pi))
                            {
                                x.w = val;
                            }
                        },
                    );
                    board_num_row(
                        self,
                        ui,
                        root,
                        "altura",
                        pad.h,
                        0.05,
                        0.2,
                        10.0,
                        "editar pad",
                        |dev, val| {
                            if let Some(x) = dev
                                .pcb
                                .footprints
                                .get_mut(fi)
                                .and_then(|f| f.pads.get_mut(pi))
                            {
                                x.h = val;
                            }
                        },
                    );
                    ui.horizontal(|ui| {
                        if kit::chip(ui, None, "redondo", pad.round, p).clicked() {
                            self.remember_pcb_label("editar pad");
                            if let Some(x) = self
                                .pcb
                                .footprints
                                .get_mut(fi)
                                .and_then(|f| f.pads.get_mut(pi))
                            {
                                x.round = !x.round;
                            }
                            self.pcb_touch();
                            self.recompute_checks();
                        }
                        if kit::quiet(ui, Some(icons::TARGET), "ver pegada", p).clicked() {
                            self.sel_pad = None;
                        }
                    });
                    ui.add_space(4.0);
                    if kit::quiet(ui, Some(icons::TRASH_2), "remover pad", p).clicked() {
                        self.remember_pcb_label("apagar pad");
                        self.pcb.footprints[fi].pads.remove(pi);
                        self.sel_pad = None;
                        self.pcb_touch();
                        self.recompute_checks();
                        self.pcb_save_now(root);
                    }
                    return;
                }
            }
        }
        if let Some(fi) = self.sel_fp {
            if let Some(f) = self.pcb.footprints.get(fi).cloned() {
                chrome::panel_head(ui, Some(icons::COMPONENT), "pegada", p);
                let mut reference = f.reference.clone();
                let mut resp = None;
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("ref").size(10.0).color(p.faint));
                    resp = Some(
                        ui.add(egui::TextEdit::singleline(&mut reference).desired_width(70.0)),
                    );
                });
                if let Some(r) = resp {
                    if r.gained_focus() {
                        self.pcb_field_focus("editar referência");
                    }
                    if r.changed() {
                        self.pcb_field_changed("editar referência");
                        let new = reference.trim().to_string();
                        if !new.is_empty() && new != self.pcb.footprints[fi].reference {
                            let old = self.pcb.footprints[fi].reference.clone();
                            self.pcb.footprints[fi].reference = new.clone();
                            if let Some(m) = self.pcb.meta.remove(&old) {
                                self.pcb.meta.insert(new.clone(), m);
                            }
                            if self.montagem.remove(&old).is_some() {
                                self.montagem.insert(new, true);
                            }
                        }
                    }
                    if r.lost_focus() {
                        self.pcb_field_blur(root);
                    }
                }
                let mut value = f.value.clone();
                let mut resp = None;
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("valor").size(10.0).color(p.faint));
                    resp =
                        Some(ui.add(egui::TextEdit::singleline(&mut value).desired_width(120.0)));
                });
                if let Some(r) = resp {
                    if r.gained_focus() {
                        self.pcb_field_focus("editar valor");
                    }
                    if r.changed() {
                        self.pcb_field_changed("editar valor");
                        if let Some(x) = self.pcb.footprints.get_mut(fi) {
                            x.value = value.clone();
                        }
                    }
                    if r.lost_focus() {
                        self.pcb_field_blur(root);
                    }
                }
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("x").size(10.0).color(p.faint));
                    let mut x = f.x;
                    let rx = ui.add(egui::DragValue::new(&mut x).speed(0.5).suffix(" mm"));
                    ui.label(egui::RichText::new("y").size(10.0).color(p.faint));
                    let mut y = f.y;
                    let ry = ui.add(egui::DragValue::new(&mut y).speed(0.5).suffix(" mm"));
                    for (r, val, is_x) in [(rx, x, true), (ry, y, false)] {
                        if r.gained_focus() {
                            self.pcb_field_focus("mover pegada");
                        }
                        if r.changed() {
                            self.pcb_field_changed("mover pegada");
                            if let Some(x) = self.pcb.footprints.get_mut(fi) {
                                if is_x {
                                    x.x = snap(val, 1.25);
                                } else {
                                    x.y = snap(val, 1.25);
                                }
                            }
                            self.checks_stale = true;
                        }
                        if r.lost_focus() {
                            self.pcb_field_blur(root);
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("rot").size(10.0).color(p.faint));
                    let mut rot = f.rotation;
                    let r = ui.add(egui::DragValue::new(&mut rot).speed(1.0).suffix("°"));
                    if r.gained_focus() {
                        self.pcb_field_focus("girar pegada");
                    }
                    if r.changed() {
                        self.pcb_field_changed("girar pegada");
                        if let Some(x) = self.pcb.footprints.get_mut(fi) {
                            x.rotation = rot.rem_euclid(360);
                        }
                    }
                    if r.lost_focus() {
                        self.pcb_field_blur(root);
                    }
                    let side = self.pcb.footprint_side(&f.reference);
                    if kit::chip(ui, None, "frente", side == Layer::Top, p).clicked()
                        && side != Layer::Top
                    {
                        self.remember_pcb_label("trocar lado");
                        self.pcb.set_footprint_side(&f.reference, Layer::Top);
                        self.pcb_touch();
                        self.recompute_checks();
                        self.pcb_save_now(root);
                    }
                    if kit::chip(ui, None, "verso", side == Layer::Bottom, p).clicked()
                        && side != Layer::Bottom
                    {
                        self.remember_pcb_label("trocar lado");
                        self.pcb.set_footprint_side(&f.reference, Layer::Bottom);
                        self.pcb_touch();
                        self.recompute_checks();
                        self.pcb_save_now(root);
                    }
                });
                ui.horizontal(|ui| {
                    if let Some(ci) = self
                        .schematic
                        .comps
                        .iter()
                        .position(|c| c.reference == f.reference)
                    {
                        if kit::quiet(ui, Some(icons::TARGET), "ir ao esquema", p).clicked() {
                            self.placa_view = PlacaView::Esquema;
                            self.sel_comp = Some(ci);
                            let c = &self.schematic.comps[ci];
                            self.focus_sch = Some((c.x, c.y));
                        }
                    }
                    if kit::quiet(ui, Some(icons::TRASH_2), "apagar pegada", p).clicked() {
                        self.remember_pcb_label("apagar pegada");
                        let r = self.pcb.footprints.remove(fi).reference;
                        self.pcb.meta.remove(&r);
                        self.montagem.remove(&r);
                        self.sel_fp = None;
                        self.montagem_sel = None;
                        self.pcb_touch();
                        self.recompute_checks();
                        self.pcb_save_now(root);
                    }
                });
                ui.add_space(4.0);
                kit::section(ui, "pads", p);
                for pad in &f.pads {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} · {:.1}×{:.1} mm · {}",
                            pad.number,
                            pad.w,
                            pad.h,
                            if pad.net.is_empty() {
                                "sem rede"
                            } else {
                                &pad.net
                            }
                        ))
                        .monospace()
                        .size(9.0)
                        .color(p.muted),
                    );
                }
                return;
            }
        }
        self.inspector_board_summary(ui, root, p);
    }

    fn rename_board_ref(&mut self, old: &str, new: &str) {
        if old == new || new.is_empty() {
            return;
        }
        if let Some(f) = self.pcb.footprints.iter_mut().find(|f| f.reference == old) {
            f.reference = new.to_string();
        }
        if let Some(m) = self.pcb.meta.remove(old) {
            self.pcb.meta.insert(new.to_string(), m);
        }
        if let Some(v) = self.montagem.remove(old) {
            self.montagem.insert(new.to_string(), v);
        }
        if self.montagem_sel.as_deref() == Some(old) {
            self.montagem_sel = Some(new.to_string());
        }
    }

    fn inspector_schematic_summary(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        chrome::panel_head(ui, Some(icons::NETWORK), "esquema", p);
        ui.label(
            egui::RichText::new(format!(
                "{} componentes · {} fios · {} rótulos",
                self.schematic.comps.len(),
                self.schematic.wires.len(),
                self.schematic.labels.len()
            ))
            .size(10.0)
            .color(p.muted),
        );
        ui.add_space(6.0);
        ui.label(egui::RichText::new("clique num componente para editar referência, valor e pegada. `A` abre a biblioteca; `W` desenha fio; `L` põe rótulo; `F8` atualiza a placa.").size(10.0).color(p.faint));
        ui.add_space(6.0);
        if !self.sch_dirty && self.erc_report.errors() == 0 {
            ui.label(
                egui::RichText::new("em dia com a placa · sem erros de ERC")
                    .size(10.0)
                    .color(ui_ok(p)),
            );
        } else if self.sch_dirty {
            ui.label(
                egui::RichText::new("há mudanças no esquema ainda não aplicadas à placa")
                    .size(10.0)
                    .color(ui_warn(p)),
            );
            if kit::primary(ui, "atualizar placa", p).clicked() {
                self.open_sync();
            }
        }
        let _ = root;
    }

    fn inspector_board_summary(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        chrome::panel_head(ui, Some(icons::COMPONENT), "placa", p);
        let pads = self.pcb.pad_worlds().len();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            stat_tile(ui, &self.pcb.footprints.len().to_string(), "pegadas", p);
            stat_tile(ui, &pads.to_string(), "pads", p);
            stat_tile(ui, &self.pcb.tracks.len().to_string(), "trilhas", p);
            stat_tile(ui, &self.pcb.vias.len().to_string(), "vias", p);
        });
        ui.add_space(8.0);
        kit::section(ui, "documento", p);
        // name + size
        let old_name = self.pcb.name.clone();
        let mut name = old_name.clone();
        let mut r = None;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("nome").size(10.0).color(p.faint));
            r = Some(ui.add(egui::TextEdit::singleline(&mut name).desired_width(170.0)));
        });
        if let Some(resp) = r {
            if self.inspector_focus {
                resp.request_focus();
                self.inspector_focus = false;
            }
            if resp.gained_focus() {
                self.pcb_field_focus("editar placa");
            }
            if resp.changed() {
                self.pcb_field_changed("editar placa");
                let n = name.trim();
                if !n.is_empty() {
                    self.pcb.name = n.to_string();
                }
            }
            if resp.lost_focus() {
                self.pcb_field_blur(root);
            }
        }
        board_num_row(
            self,
            ui,
            root,
            "largura",
            self.pcb.width,
            1.0,
            10.0,
            2000.0,
            "editar placa",
            |dev, val| {
                dev.pcb.width = val.max(10.0);
            },
        );
        board_num_row(
            self,
            ui,
            root,
            "altura",
            self.pcb.height,
            1.0,
            10.0,
            2000.0,
            "editar placa",
            |dev, val| {
                dev.pcb.height = val.max(10.0);
            },
        );
        ui.add_space(8.0);
        let warnings_cache = self.board_airwires().to_vec();
        let air = warnings_cache.len();
        let empty = self.pcb.footprints.is_empty();
        let checks_stale = self.checks_stale || self.pcb_check_due.is_some();
        let health = board_drc::board_health(
            &self.pcb,
            &self.erc_report,
            &self.drc_report,
            &self.parity_report,
            checks_stale,
            self.sch_dirty,
        );
        ui.horizontal_wrapped(|ui| {
            let (tag, col) = if empty {
                ("placa vazia", ui_warn(p))
            } else if self.sch_dirty {
                ("placa exige atualização", ui_warn(p))
            } else if checks_stale {
                ("verificação desatualizada", ui_warn(p))
            } else if health.errors > 0 || health.open_connections > 0 {
                ("requer atenção", ui_warn(p))
            } else if health.warnings > 0 || air > 0 {
                ("ok com avisos", ui_warn(p))
            } else {
                ("pronta para fabricar", ui_ok(p))
            };
            ui.label(egui::RichText::new(tag).font(kit::medium(10.5)).color(col));
            ui.label(
                egui::RichText::new(format!(
                    "{air} airwires (visual) · {} conexões abertas (regra DRC) · {} erros · {} avisos",
                    health.open_connections, health.errors, health.warnings
                ))
                .size(9.5)
                .color(p.muted),
            );
        });
        ui.add_space(6.0);
        // next-step callout: what to do now, with one clear primary action
        let mut act_sync = false;
        let mut act_nets = false;
        let mut act_route = false;
        let mut act_checks = false;
        let mut act_fab = false;
        let mut act_lib = false;
        egui::Frame::new()
            .fill(p.bg_secondary)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::same(9))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("próximo passo")
                        .font(kit::medium(10.5))
                        .color(p.text),
                );
                ui.add_space(2.0);
                if empty {
                    ui.label(
                        egui::RichText::new(
                            "a placa ainda não tem pegadas: traga do esquema com F8 ou coloque uma peça pela biblioteca.",
                        )
                        .size(9.5)
                        .color(p.muted),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if kit::primary(ui, "atualizar do esquema", p).clicked() {
                            act_sync = true;
                        }
                        if kit::quiet(ui, Some(icons::LIBRARY), "biblioteca", p).clicked() {
                            act_lib = true;
                        }
                    });
                } else if self.sch_dirty {
                    ui.label(
                        egui::RichText::new(
                            "o esquema mudou desde a última atualização da placa; revise o que muda antes de aplicar.",
                        )
                        .size(9.5)
                        .color(p.muted),
                    );
                    ui.add_space(4.0);
                    if kit::primary(ui, "atualizar placa", p).clicked() {
                        act_sync = true;
                    }
                } else if checks_stale {
                    ui.label(
                        egui::RichText::new(
                            "a verificação ainda não rodou depois da última edição; rode para confiar no resultado.",
                        )
                        .size(9.5)
                        .color(p.muted),
                    );
                    ui.add_space(4.0);
                    if kit::button(ui, Some(icons::REFRESH_CW), "rodar verificação", p).clicked() {
                        act_checks = true;
                    }
                } else if air > 0 {
                    ui.label(
                        egui::RichText::new(format!(
                            "{air} conexões ainda sem cobre. roteie ou veja as redes ilhadas."
                        ))
                        .size(9.5)
                        .color(p.muted),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if kit::button(ui, Some(icons::SPLINE), "rotear com X", p).clicked() {
                            act_route = true;
                        }
                        if kit::quiet(ui, None, "ver redes", p).clicked() {
                            act_nets = true;
                        }
                    });
                } else if health.errors > 0 {
                    ui.label(
                        egui::RichText::new("há erros de DRC/ERC/paridade; abra a verificação e clique no achado para ir até ele.")
                            .size(9.5)
                            .color(p.muted),
                    );
                    ui.add_space(4.0);
                    if kit::primary(ui, "abrir verificação", p).clicked() {
                        act_checks = true;
                    }
                } else {
                    ui.label(
                        egui::RichText::new("sem conexões abertas nem erros de DRC: pode gerar o pacote de fabricação.")
                            .size(9.5)
                            .color(p.muted),
                    );
                    ui.add_space(4.0);
                    if kit::primary(ui, "fabricar…", p).clicked() {
                        act_fab = true;
                    }
                }
            });
        if act_sync {
            self.open_sync();
        }
        if act_nets {
            self.inspector_tab = 1;
        }
        if act_route {
            self.placa_view = PlacaView::Placa;
            self.pcb_tool = PcbTool::Route;
            self.route_start = None;
            self.route_base = None;
        }
        if act_checks {
            self.inspector_tab = 3;
            self.recompute_checks();
        }
        if act_fab {
            if self.checks_stale || self.pcb_check_due.is_some() {
                self.recompute_checks();
            }
            self.fab_open = true;
            self.fab_report = None;
            self.sheet_msg = None;
            self.pcb_preview.fab_status = None;
            self.pcb_preview.fab_error = None;
        }
        if act_lib {
            self.library_open = true;
        }
        ui.add_space(10.0);
        kit::section(ui, "atalhos do palco", p);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            hint(ui, "X", "rotear", p);
            hint(ui, "V", "via", p);
            hint(ui, "R", "girar", p);
            hint(ui, "F", "enquadrar", p);
            hint(ui, "Del", "apagar", p);
            hint(ui, "PgUp/PgDn", "camada", p);
        });
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("clique num pad, trilha, via ou pegada para editar.")
                .size(9.0)
                .color(p.faint),
        );
    }

    fn inspector_nets(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let _ = root;
        let stage = self.placa_view.stage();
        chrome::panel_head(ui, Some(icons::NETWORK), "redes", p);
        kit::search_field(ui, &mut self.net_query, "buscar rede", p);
        ui.add_space(4.0);
        let q = fold_case(self.net_query.trim());
        let mut click: Option<String> = None;
        let mut focus: Option<(f32, f32)> = None;
        if stage == PlacaView::Placa || stage == PlacaView::Montagem {
            let nets = self.board_net_metrics();
            if nets.is_empty() {
                ui.label(
                    egui::RichText::new(
                        "a placa não tem pads com rede · atualize a partir do esquema.",
                    )
                    .size(10.0)
                    .color(p.faint),
                );
            }
            egui::ScrollArea::vertical()
                .id_salt("pcb-nets-board")
                .show(ui, |ui| {
                    for (name, count, islands, len) in &nets {
                        if !q.is_empty() && !fold_case(name).contains(&q) {
                            continue;
                        }
                        let selected = self.sel_net.as_deref() == Some(name.as_str());
                        let islands = *islands;
                        let resp = ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "{name}  ·  {count} pad{}  ·  {len:.1} mm{}",
                                    if *count == 1 { "" } else { "s" },
                                    if islands > 1 {
                                        format!("  ·  {islands} ilhas")
                                    } else {
                                        String::new()
                                    }
                                ))
                                .monospace()
                                .size(9.5)
                                .color(if selected {
                                    p.accent_strong
                                } else if islands > 1 {
                                    ui_warn(p)
                                } else {
                                    p.text
                                }),
                            )
                            .sense(egui::Sense::click()),
                        );
                        if resp.clicked() {
                            click = Some(name.clone());
                            if let Some((x, y)) = self
                                .pcb
                                .pad_worlds()
                                .into_iter()
                                .find(|(_, _, pad, _)| &pad.net == name)
                                .map(|(x, y, _, _)| (x, y))
                            {
                                focus = Some((x, y));
                            }
                        }
                    }
                });
        } else {
            let nets = self.schematic.netlist().nets;
            if nets.is_empty() {
                ui.label(
                    egui::RichText::new("o esquema ainda não tem redes.")
                        .size(10.0)
                        .color(p.faint),
                );
            }
            egui::ScrollArea::vertical()
                .id_salt("pcb-nets-sch")
                .show(ui, |ui| {
                    for net in &nets {
                        if !q.is_empty() && !fold_case(&net.name).contains(&q) {
                            continue;
                        }
                        let selected = self.sel_net.as_deref() == Some(net.name.as_str());
                        let pins = net
                            .pins
                            .iter()
                            .map(|(r, pin)| format!("{r}.{pin}"))
                            .collect::<Vec<_>>()
                            .join(", ");
                        let resp = ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!("{}  ·  {}", net.name, pins))
                                    .monospace()
                                    .size(9.5)
                                    .color(if selected {
                                        p.accent_strong
                                    } else if net.name == "GND" {
                                        p.muted
                                    } else {
                                        p.text
                                    }),
                            )
                            .sense(egui::Sense::click()),
                        );
                        if resp.clicked() {
                            click = Some(net.name.clone());
                        }
                    }
                });
        }
        if let Some(name) = click {
            if self.sel_net.as_deref() == Some(name.as_str()) {
                self.sel_net = None;
            } else {
                self.sel_net = Some(name);
            }
        }
        if let Some(pos) = focus {
            if self.sel_net.is_some() {
                self.focus_pcb = Some(pos);
            }
        }
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(
                "clique numa rede para destacar nos dois palcos; clique de novo para limpar.",
            )
            .size(9.5)
            .color(p.faint),
        );
    }

    fn inspector_layers(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let _ = root;
        chrome::panel_head(ui, Some(icons::LAYERS), "camadas e vista", p);
        let stage = self.placa_view.stage();
        if stage != PlacaView::Placa {
            ui.label(
                egui::RichText::new(
                    "a visibilidade de camadas vale para o palco placa, montagem e bancada.",
                )
                .size(9.5)
                .color(p.faint),
            );
        }
        let mut toggles: Vec<(&str, bool)> = Vec::new();
        for (name, color, on) in [
            ("F.Cu", copper_top(), self.show_top),
            ("B.Cu", copper_bottom(), self.show_bottom),
            (
                "F.SilkS",
                Color32::from_rgb(0xd9, 0xd4, 0xc5),
                self.show_silk,
            ),
            (
                "B.SilkS",
                Color32::from_rgb(0xb9, 0xb4, 0xa6),
                self.show_silk_bottom,
            ),
            ("Edge.Cuts", p.faint, self.show_edge),
        ] {
            ui.horizontal(|ui| {
                chrome::swatch(ui, color);
                ui.label(egui::RichText::new(name).size(11.0).color(p.text));
                if stage == PlacaView::Placa && (name == "F.Cu" || name == "B.Cu") {
                    let active = (name == "F.Cu" && self.pcb_layer == Layer::Top)
                        || (name == "B.Cu" && self.pcb_layer == Layer::Bottom);
                    if kit::chip(ui, None, "ativa", active, p).clicked() {
                        self.pcb_layer = if name == "F.Cu" {
                            Layer::Top
                        } else {
                            Layer::Bottom
                        };
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if chrome::eye(ui, on, p).clicked() {
                        toggles.push((name, !on));
                    }
                });
            });
        }
        for (name, next) in toggles {
            match name {
                "F.Cu" => self.show_top = next,
                "B.Cu" => self.show_bottom = next,
                "F.SilkS" => self.show_silk = next,
                "B.SilkS" => self.show_silk_bottom = next,
                _ => self.show_edge = next,
            }
            self.mark_prefs_dirty();
        }
        ui.add_space(6.0);
        kit::section(ui, "sobreposições", p);
        let mut overlay_changed = false;
        for (label, on) in [
            ("ratsnest", &mut self.show_ratsnest),
            ("referências", &mut self.show_refs),
            ("grade", &mut self.show_grid),
        ] {
            ui.horizontal(|ui| {
                if kit::toggle(ui, on, p).changed() {
                    overlay_changed = true;
                }
                ui.label(egui::RichText::new(label).size(10.5).color(p.muted));
            });
        }
        if overlay_changed {
            self.mark_prefs_dirty();
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("zoom").size(10.5).color(p.faint));
            if stage == PlacaView::Esquema {
                ui.add(egui::Slider::new(&mut self.sch_zoom, 0.3..=20.0));
            } else {
                ui.add(egui::Slider::new(&mut self.pcb_zoom, 0.3..=20.0));
            }
        });
        if kit::quiet(ui, Some(icons::MAXIMIZE), "enquadrar (F)", p).clicked() {
            if stage == PlacaView::Esquema {
                self.sch_zoom = 1.0;
                self.sch_pan = Vec2::ZERO;
            } else {
                self.pcb_zoom = 1.0;
                self.pcb_pan = Vec2::ZERO;
            }
        }
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(
                "roda: zoom no ponteiro · botão do meio ou espaço+arrastar: pan · F: enquadrar · ⌘\\ recolhe o inspetor",
            )
            .size(9.5)
            .color(p.faint),
        );
    }

    fn inspector_checks(&mut self, ui: &mut egui::Ui, root: &Path, p: Palette) {
        let mut excl_edit = self.excl_edit.take();
        let esum = CheckSummary::from_errors(&self.erc_report.violations);
        let dsum = CheckSummary::from_errors(&self.drc_report.violations);
        let psum = CheckSummary::from_errors(&self.parity_report.violations);
        let total_e = esum.errors + dsum.errors + psum.errors;
        let total_w = esum.warnings + dsum.warnings + psum.warnings;
        ui.horizontal(|ui| {
            chrome::panel_head(ui, Some(icons::TRIANGLE_ALERT), "verificação", p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::quiet(ui, Some(icons::REFRESH_CW), "rodar", p).clicked() {
                    self.recompute_checks();
                }
                let (txt, col) = if self.pcb_check_due.is_some() {
                    ("verificando…".to_string(), ui_warn(p))
                } else if self.checks_stale {
                    ("desatualizado".to_string(), ui_warn(p))
                } else if total_e == 0 && total_w == 0 {
                    ("✓ tudo em ordem".to_string(), ui_ok(p))
                } else {
                    (
                        format!(
                            "{total_e} erro{} · {total_w} aviso{}",
                            if total_e == 1 { "" } else { "s" },
                            if total_w == 1 { "" } else { "s" }
                        ),
                        if total_e > 0 { p.error } else { ui_warn(p) },
                    )
                };
                ui.label(egui::RichText::new(txt).size(9.5).color(col));
            });
        });
        ui.add_space(3.0);
        let labels = [("esquema", 0u8), ("placa", 1), ("paridade", 2)];
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (label, idx) in labels {
                if kit::chip(ui, None, label, self.check_tab == idx, p).clicked() {
                    self.check_tab = idx;
                }
            }
        });
        ui.add_space(2.0);
        if self.checks_stale || self.pcb_check_due.is_some() {
            ui.label(egui::RichText::new("editado depois da última verificação; os resultados abaixo podem estar velhos.").size(9.5).color(ui_warn(p)));
        }
        if self.check_tab == 1 && self.pcb.preserved.iter().any(|n| n.contains("(zone")) {
            ui.label(egui::RichText::new("relatório parcial: zonas importadas são preservadas, não preenchidas nem verificadas.").size(9.5).color(ui_warn(p)));
        }
        let raw_violations: Vec<DrcError> = match self.check_tab {
            0 => self.erc_report.violations.clone(),
            2 => self.parity_report.violations.clone(),
            _ => self.drc_report.violations.clone(),
        };
        if !raw_violations.is_empty() {
            ui.add_space(2.0);
            kit::search_field(ui, &mut self.check_query, "filtrar achados", p);
            ui.add_space(2.0);
        }
        let q = fold_case(self.check_query.trim());
        let violations: Vec<DrcError> = raw_violations
            .into_iter()
            .filter(|e| {
                q.is_empty()
                    || fold_case(&format!(
                        "{} {} {} {}",
                        techne_core::eda::checks::rule_label(&e.rule),
                        e.rule,
                        e.text,
                        e.net
                    ))
                    .contains(&q)
            })
            .collect();
        let mut ask_exclude: Option<DrcError> = None;
        let mut apply_fix: Option<DrcError> = None;
        let mut confirm_excl = false;
        let mut cancel_excl = false;
        if let Some((err, comment)) = excl_edit.as_mut() {
            egui::Frame::new()
                .fill(p.bg_secondary)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!("excluir achado: {}", err.text))
                            .size(9.5)
                            .color(p.text),
                    );
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("comentário").size(9.5).color(p.faint));
                        ui.add(
                            egui::TextEdit::singleline(comment)
                                .desired_width(170.0)
                                .hint_text("por que este achado é aceito?"),
                        );
                    });
                    ui.horizontal(|ui| {
                        let ok = !comment.trim().is_empty();
                        let clicked = ui
                            .add_enabled_ui(ok, |ui| kit::primary(ui, "excluir", p).clicked())
                            .inner;
                        if clicked {
                            confirm_excl = true;
                        }
                        if kit::quiet(ui, None, "cancelar", p).clicked() {
                            cancel_excl = true;
                        }
                    });
                    if comment.trim().is_empty() {
                        ui.label(
                            egui::RichText::new(
                                "escreva o motivo: a exclusão fica registrada no relatório.",
                            )
                            .size(9.0)
                            .color(p.faint),
                        );
                    }
                });
            ui.add_space(4.0);
        }
        if confirm_excl {
            if let Some((err, comment)) = excl_edit.take() {
                let comment = comment.trim().to_string();
                if !comment.is_empty() {
                    self.remember_pcb_label("excluir achado");
                    let ex = DrcExclusion {
                        rule: err.rule.clone(),
                        side: err.side.clone(),
                        net: err.net.clone(),
                        refs: err.refs.clone(),
                        text: err.text.clone(),
                        comment,
                    };
                    if !self.drc_rules.exclusions.contains(&ex) {
                        self.drc_rules.exclusions.push(ex);
                    }
                    self.pcb_touch();
                    self.recompute_checks();
                    self.pcb_save_now(root);
                    self.status = Some(
                        "achado excluído com comentário (undo restaura; lista em regras drc)."
                            .into(),
                    );
                }
            }
        }
        if cancel_excl {
            excl_edit = None;
        }
        if violations.is_empty() && !q.is_empty() {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(format!("nenhum achado para «{}».", self.check_query.trim()))
                    .size(10.5)
                    .color(p.muted),
            );
            if kit::quiet(ui, None, "limpar filtro", p).clicked() {
                self.check_query.clear();
            }
        } else if violations.is_empty() {
            ui.add_space(8.0);
            let (msg, col) = if self.checks_stale || self.pcb_check_due.is_some() {
                ("sem resultados ainda · rode a verificação", p.faint)
            } else if self.check_tab == 0 {
                ("nenhum problema elétrico no esquema", ui_ok(p))
            } else if self.check_tab == 2 {
                (
                    "esquema e placa concordam em peças, redes e valores",
                    ui_ok(p),
                )
            } else {
                ("nenhum problema de DRC", ui_ok(p))
            };
            ui.label(egui::RichText::new(msg).size(10.5).color(col));
        } else {
            // group by rule, worst first
            let mut groups: Vec<(String, Vec<DrcError>)> = Vec::new();
            for e in &violations {
                if let Some(g) = groups.iter_mut().find(|g| g.0 == e.rule) {
                    g.1.push(e.clone());
                } else {
                    groups.push((e.rule.clone(), vec![e.clone()]));
                }
            }
            groups.sort_by_key(|g| !g.1.iter().any(|e| e.error));
            let mut jump: Option<DrcError> = None;
            egui::ScrollArea::vertical()
                .id_salt("pcb-checks-list")
                .max_height((ui.available_height() - 40.0).max(140.0))
                .show(ui, |ui| {
                    for (rule, items) in &groups {
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "{} ({})",
                                techne_core::eda::checks::rule_label(rule),
                                items.len()
                            ))
                            .size(10.0)
                            .color(p.muted),
                        );
                        for e in items {
                            let mark = if e.error { "✕" } else { "!" };
                            let col = if e.error { p.error } else { ui_warn(p) };
                            ui.horizontal(|ui| {
                                let resp = ui
                                    .add(
                                        egui::Label::new(
                                            egui::RichText::new(format!("  {mark} {}", e.text))
                                                .size(10.0)
                                                .color(col),
                                        )
                                        .sense(egui::Sense::click()),
                                    )
                                    .on_hover_text("ir para o problema (clique)");
                                if resp.clicked() {
                                    jump = Some(e.clone());
                                }
                                if e.fix.is_some()
                                    && kit::quiet(ui, None, "corrigir", p)
                                        .on_hover_text("aplica a correção segura e revalida")
                                        .clicked()
                                {
                                    apply_fix = Some(e.clone());
                                }
                                if kit::quiet(ui, None, "excluir", p)
                                    .on_hover_text("excluir este achado com comentário")
                                    .clicked()
                                {
                                    ask_exclude = Some(e.clone());
                                }
                            });
                        }
                    }
                });
            if let Some(e) = jump {
                self.go_to_finding(&e);
            }
        }
        if let Some(e) = apply_fix {
            if let Some(fix) = e.fix.clone() {
                self.remember_pcb_label("corrigir achado");
                if techne_core::eda::checks::apply_fix(&mut self.pcb, &fix) {
                    self.pcb_touch();
                    self.recompute_checks();
                    self.pcb_save_now(root);
                    self.status = Some(format!("corrigido: {}", e.text));
                } else {
                    // stale target: drop the snapshot that was just pushed
                    self.pcb_undo.pop();
                    self.status = Some("o achado mudou; rode a verificação de novo.".into());
                }
            }
        }
        if let Some(e) = ask_exclude {
            excl_edit = Some((e, String::new()));
        }
        ui.add_space(6.0);
        kit::hairline(ui, p);
        // rules
        let mut rules = self.drc_rules.clone();
        let mut changed = false;
        let mut sev_change: Option<(String, RuleSeverity)> = None;
        let mut remove_excl: Option<usize> = None;
        let mut export_report = false;
        egui::CollapsingHeader::new("regras drc")
            .id_salt("pcb-drc-rules")
            .default_open(false)
            .show(ui, |ui| {
                for (label, val, speed, max) in [
                    ("clearance", &mut rules.clearance, 0.01, 5.0),
                    ("trilha mín.", &mut rules.min_track_width, 0.01, 5.0),
                    ("via mín.", &mut rules.min_via_size, 0.02, 5.0),
                    ("furo mín.", &mut rules.min_via_drill, 0.01, 5.0),
                    ("anel mín.", &mut rules.min_annular_ring, 0.01, 2.0),
                    ("pad mín.", &mut rules.min_pad_size, 0.01, 5.0),
                    ("borda", &mut rules.edge_clearance, 0.01, 5.0),
                    ("furo-furo", &mut rules.min_hole_clearance, 0.01, 5.0),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(label).size(9.5).color(p.faint));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            changed |= ui
                                .add(
                                    egui::DragValue::new(val)
                                        .speed(speed)
                                        .range(0.0..=max)
                                        .suffix(" mm"),
                                )
                                .changed();
                        });
                    });
                }
                ui.add_space(4.0);
                kit::section(ui, "severidade por regra", p);
                for rule in techne_core::eda::checks::RULE_IDS {
                    let cur = rules
                        .severity
                        .get(*rule)
                        .copied()
                        .unwrap_or(techne_core::eda::checks::default_severity(rule));
                    let label = techne_core::eda::checks::rule_label(rule);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(label).size(9.5).color(p.faint));
                        for (sev, name) in [
                            (RuleSeverity::Error, "erro"),
                            (RuleSeverity::Warning, "aviso"),
                            (RuleSeverity::Off, "desligada"),
                        ] {
                            if kit::chip(ui, None, name, cur == sev, p).clicked() {
                                sev_change = Some(((*rule).to_string(), sev));
                            }
                        }
                    });
                }
                if !rules.exclusions.is_empty() {
                    ui.add_space(4.0);
                    kit::section(ui, "exclusões ativas", p);
                    for (i, ex) in rules.exclusions.iter().enumerate() {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} — \"{}\"",
                                    ex.describe(),
                                    ex.comment
                                ))
                                .size(9.0)
                                .color(p.muted),
                            );
                            if kit::quiet(ui, Some(icons::X), "remover", p)
                                .on_hover_text("remover esta exclusão")
                                .clicked()
                            {
                                remove_excl = Some(i);
                            }
                        });
                    }
                }
            });
        if let Some((rule, sev)) = sev_change {
            self.remember_pcb_label("severidade da regra");
            if sev == techne_core::eda::checks::default_severity(&rule) {
                self.drc_rules.severity.remove(&rule);
            } else {
                self.drc_rules.severity.insert(rule, sev);
            }
            self.pcb_touch();
            self.recompute_checks();
            self.pcb_save_now(root);
        }
        if let Some(i) = remove_excl {
            if i < self.drc_rules.exclusions.len() {
                self.remember_pcb_label("remover exclusão");
                self.drc_rules.exclusions.remove(i);
                self.pcb_touch();
                self.recompute_checks();
                self.pcb_save_now(root);
                self.status = Some("exclusão removida.".into());
            }
        }
        if changed {
            if !self.edit_changed {
                self.edit_changed = true;
                let before = self.snap();
                self.push_pcb_snapshot(before, "editar regras");
            }
            self.drc_rules = rules;
            self.pcb_touch();
            self.schedule_checks();
        }
        if self.edit_changed && ui.input(|i| i.pointer.any_released()) {
            self.edit_changed = false;
            self.pcb_save_now(root);
            self.recompute_checks();
        }
        ui.horizontal(|ui| {
            let label = if self.rules_reset_armed {
                "confirmar padrão?"
            } else {
                "restaurar padrão"
            };
            if kit::quiet(ui, Some(icons::REFRESH_CW), label, p).clicked() {
                if self.rules_reset_armed {
                    self.remember_pcb_label("restaurar regras");
                    self.drc_rules = DrcRules::default();
                    self.rules_reset_armed = false;
                    self.pcb_touch();
                    self.recompute_checks();
                    self.pcb_save_now(root);
                } else {
                    self.rules_reset_armed = true;
                }
            }
            if self.rules_reset_armed && kit::quiet(ui, None, "cancelar", p).clicked() {
                self.rules_reset_armed = false;
            }
            if kit::quiet(ui, Some(icons::DOWNLOAD), "exportar relatório", p).clicked() {
                export_report = true;
            }
        });
        if export_report {
            let md = techne_core::eda::checks::report_markdown(
                &self.pcb.name,
                &self.erc_report,
                &self.drc_report,
                &self.parity_report,
                &self.drc_rules,
            );
            match write_atomic(&root.join("Dev/relatorio-verificacao.md"), &md) {
                Ok(()) => {
                    self.status = Some("relatório salvo em Dev/relatorio-verificacao.md".into())
                }
                Err(e) => self.status = Some(format!("não consegui salvar o relatório: {e}")),
            }
        }
        self.excl_edit = excl_edit;
    }
}

/// Numeric field row for the inspector with focus-based undo and commit.
#[allow(clippy::too_many_arguments)]
fn board_num_row(
    dev: &mut Dev,
    ui: &mut egui::Ui,
    root: &Path,
    label: &str,
    value: f32,
    speed: f32,
    min: f32,
    max: f32,
    edit_label: &str,
    apply: impl FnOnce(&mut Dev, f32),
) {
    let mut v = value;
    let mut resp = None;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .size(10.0)
                .color(ui.visuals().weak_text_color()),
        );
        resp = Some(
            ui.add(
                egui::DragValue::new(&mut v)
                    .speed(speed)
                    .range(min..=max)
                    .suffix(" mm"),
            ),
        );
    });
    if let Some(r) = resp {
        if r.gained_focus() {
            dev.pcb_field_focus(edit_label);
        }
        if r.changed() {
            dev.pcb_field_changed(edit_label);
            apply(dev, v);
            dev.checks_stale = true;
            dev.schedule_checks();
        }
        if r.lost_focus() {
            dev.pcb_field_blur(root);
        }
    }
}

// ── busca unificada (⌘K) ────────────────────────────────────────────────────
#[cfg(test)]
thread_local! {
    static PALETTE_EVALS: std::cell::Cell<usize> = std::cell::Cell::new(0);
}

fn subseq_span(q: &str, t: &str) -> Option<usize> {
    let mut want = q.chars().peekable();
    let mut first: Option<usize> = None;
    for (pos, c) in t.chars().enumerate() {
        if want.peek() == Some(&c) {
            want.next();
            if first.is_none() {
                first = Some(pos);
            }
            if want.peek().is_none() {
                return Some(pos - first.unwrap_or(pos) + 1);
            }
        }
    }
    None
}

/// Ranking for the unified palette: exact > prefix > substring > subsequence,
/// case/accent-insensitive. Lower tuple is better (class, tie-breaker).
fn palette_score(query: &str, title: &str, detail: &str) -> Option<(u8, usize)> {
    let q = fold_case(query.trim());
    if q.is_empty() {
        return Some((0, 0));
    }
    let t = fold_case(title);
    let d = fold_case(detail);
    if t == q {
        return Some((0, t.len()));
    }
    if t.starts_with(&q) {
        return Some((1, t.len()));
    }
    if let Some(i) = t.find(&q) {
        return Some((2, i));
    }
    if let Some(span) = subseq_span(&q, &t) {
        return Some((3, span));
    }
    if d == q {
        return Some((4, d.len()));
    }
    if d.starts_with(&q) {
        return Some((5, d.len()));
    }
    if let Some(i) = d.find(&q) {
        return Some((6, i));
    }
    if let Some(span) = subseq_span(&q, &d) {
        return Some((7, span));
    }
    let hay = format!("{t} {d}");
    if let Some(i) = hay.find(&q) {
        return Some((8, i));
    }
    subseq_span(&q, &hay).map(|span| (9, span))
}

#[derive(Clone)]
enum PalAct {
    Save,
    Undo,
    Redo,
    NewProject,
    ImportKicad,
    Sync,
    Fab,
    Gerber,
    Preview,
    History,
    Ibom,
    ImportLib,
    Library,
    NewFootprint,
    NewSymbol,
    Split,
    Sim,
    Fit,
    Stage(PlacaView),
    Comp(usize),
    Fp(usize),
    Net(String),
    Finding(DrcError),
    PcbTool(PcbTool),
    SchTool(SchTool),
    ToggleChecks,
    RunChecks,
}

#[derive(Clone)]
struct PalItem {
    title: String,
    detail: String,
    icon: &'static str,
    act: PalAct,
}

impl Dev {
    fn palette_items(&mut self) -> Vec<PalItem> {
        #[cfg(test)]
        PALETTE_EVALS.with(|c| c.set(c.get() + 1));
        let stage = self.placa_view.stage();
        let raw = self.pcb_palette_query.trim().to_string();
        let (prefix, rest) = match raw.chars().next() {
            Some(c @ ('>' | '@' | '#' | '!' | '/')) => {
                (Some(c), raw[c.len_utf8()..].trim().to_string())
            }
            _ => (None, raw.clone()),
        };
        let q = fold_case(&rest);
        let want = |cat: char| {
            prefix.is_none() || prefix == Some(cat) || (cat == '>' && prefix == Some('/'))
        };
        let mut scored: Vec<((u8, usize), usize, PalItem)> = Vec::new();
        let mut push = |title: String,
                        detail: String,
                        icon: &'static str,
                        kind: char,
                        pinned: bool,
                        act: PalAct| {
            if !want(kind) {
                return;
            }
            let score = if prefix.is_none() && q.is_empty() {
                if !pinned || kind != '>' {
                    return;
                }
                (0u8, 0usize)
            } else if q.is_empty() {
                (0, 0)
            } else {
                match palette_score(&q, &title, &detail) {
                    Some(score) => score,
                    None => return,
                }
            };
            let order = scored.len();
            scored.push((
                score,
                order,
                PalItem {
                    title,
                    detail,
                    icon,
                    act,
                },
            ));
        };
        // commands (pinned per stage when the query is empty)
        let pinned_cmd = |name: &str| -> bool {
            match stage {
                PlacaView::Esquema => matches!(
                    name,
                    "adicionar símbolo" | "fio" | "rótulo" | "atualizar placa" | "verificação"
                ),
                PlacaView::Placa => matches!(
                    name,
                    "trilha" | "via" | "atualizar placa" | "verificação" | "fabricar"
                ),
                _ => matches!(name, "ir para placa" | "verificação" | "fabricar"),
            }
        };
        let mut cmd = |name: &str, detail: &str, icon: &'static str, act: PalAct| {
            push(
                name.to_string(),
                detail.to_string(),
                icon,
                '>',
                pinned_cmd(name),
                act,
            );
        };
        if stage == PlacaView::Esquema {
            cmd(
                "adicionar símbolo",
                "abre a biblioteca (B)",
                icons::LIBRARY,
                PalAct::Library,
            );
            cmd(
                "fio",
                "W · clique nos pontos",
                icons::SPLINE,
                PalAct::SchTool(SchTool::Wire),
            );
            cmd(
                "rótulo",
                "L · digita e clica",
                icons::TYPE,
                PalAct::SchTool(SchTool::Label),
            );
        } else if stage == PlacaView::Placa {
            cmd(
                "trilha",
                "X · rota com 45° e via",
                icons::SPLINE,
                PalAct::PcbTool(PcbTool::Route),
            );
            cmd(
                "via",
                "V · fura a placa",
                icons::CIRCLE_DOT,
                PalAct::PcbTool(PcbTool::Via),
            );
        }
        cmd(
            "atualizar placa",
            "F8 · revisa o que muda antes de aplicar",
            icons::REFRESH_CW,
            PalAct::Sync,
        );
        cmd(
            "verificação",
            "ERC · DRC · paridade",
            icons::TRIANGLE_ALERT,
            PalAct::ToggleChecks,
        );
        cmd(
            "rodar verificação",
            "recalcula agora",
            icons::REFRESH_CW,
            PalAct::RunChecks,
        );
        cmd(
            "fabricar",
            "pré-voo e pacote completo",
            icons::DOWNLOAD,
            PalAct::Fab,
        );
        cmd(
            "visualizador Gerber",
            "ver e conferir o pacote de fabricação",
            icons::IMAGE,
            PalAct::Gerber,
        );
        cmd(
            "pré-visualização da placa",
            "prévia real 2D/3D (GPU/CPU · raytracing Kelvin) e ZIP de fabricação · ⌘⇧P",
            icons::IMAGE,
            PalAct::Preview,
        );
        cmd(
            "histórico de versões",
            "revisões em Dev/historico/ para restaurar (entra no undo)",
            icons::CLOCK,
            PalAct::History,
        );
        cmd(
            "nova pegada",
            "editor de pads para a biblioteca do projeto",
            icons::PLUS,
            PalAct::NewFootprint,
        );
        cmd(
            "novo símbolo",
            "glifo, valor e nome na biblioteca do projeto",
            icons::PLUS,
            PalAct::NewSymbol,
        );
        cmd(
            "abrir bancada",
            "3D + placa + esquema juntos, câmeras independentes",
            icons::GRID_2X2,
            PalAct::Split,
        );
        cmd(
            "exportar iBOM HTML",
            "BOM interativa offline do pacote de fabricação",
            icons::TABLE,
            PalAct::Ibom,
        );
        cmd(
            "importar biblioteca KiCad",
            ".kicad_mod e .kicad_sym para a biblioteca do projeto",
            icons::UPLOAD,
            PalAct::ImportLib,
        );
        cmd("desfazer", "⌘Z", icons::UNDO_2, PalAct::Undo);
        cmd("refazer", "⇧⌘Z", icons::REDO_2, PalAct::Redo);
        cmd("salvar", "⌘S", icons::SAVE, PalAct::Save);
        cmd(
            "novo projeto",
            "cria esquema e placa vazios",
            icons::FILE_PLUS,
            PalAct::NewProject,
        );
        cmd(
            "importar kicad",
            "abre .kicad_pcb com relatório",
            icons::UPLOAD,
            PalAct::ImportKicad,
        );
        cmd(
            "biblioteca",
            "B · símbolos e pegadas",
            icons::LIBRARY,
            PalAct::Library,
        );
        if stage == PlacaView::Esquema {
            cmd(
                "simulação",
                "F6 · circuito derivado do esquema",
                icons::SIGMA,
                PalAct::Sim,
            );
        }
        cmd("enquadrar", "F", icons::MAXIMIZE, PalAct::Fit);
        cmd(
            "ir para esquema",
            "palco de captura",
            icons::NETWORK,
            PalAct::Stage(PlacaView::Esquema),
        );
        cmd(
            "ir para placa",
            "palco de layout",
            icons::COMPONENT,
            PalAct::Stage(PlacaView::Placa),
        );
        cmd(
            "ir para montagem",
            "lista de solda",
            icons::LIST_CHECKS,
            PalAct::Stage(PlacaView::Montagem),
        );
        // components
        if want('@') {
            match stage {
                PlacaView::Esquema => {
                    for (i, c) in self.schematic.comps.iter().enumerate() {
                        push(
                            format!("{} · {}", c.reference, c.value),
                            format!("{} · {} pinos", c.symbol.label(), c.symbol.pins().len()),
                            icons::COMPONENT,
                            '@',
                            true,
                            PalAct::Comp(i),
                        );
                    }
                }
                _ => {
                    for (i, f) in self.pcb.footprints.iter().enumerate() {
                        push(
                            format!("{} · {}", f.reference, f.value),
                            format!(
                                "{} · {} pads · {}",
                                self.pcb
                                    .meta
                                    .get(&f.reference)
                                    .map(|m| m.library_id.as_str())
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or("genérica"),
                                f.pads.len(),
                                if self.pcb.footprint_side(&f.reference) == Layer::Top {
                                    "frente"
                                } else {
                                    "verso"
                                }
                            ),
                            icons::COMPONENT,
                            '@',
                            true,
                            PalAct::Fp(i),
                        );
                    }
                }
            }
        }
        // nets
        if want('#') {
            if stage == PlacaView::Esquema {
                for net in self.schematic.netlist().nets {
                    push(
                        net.name.clone(),
                        format!(
                            "{} pino{}",
                            net.pins.len(),
                            if net.pins.len() == 1 { "" } else { "s" }
                        ),
                        icons::NETWORK,
                        '#',
                        true,
                        PalAct::Net(net.name),
                    );
                }
            } else {
                for (name, count, islands, _) in self.board_net_metrics() {
                    push(
                        name.clone(),
                        format!("{count} pads · {islands} ilhas"),
                        icons::NETWORK,
                        '#',
                        true,
                        PalAct::Net(name),
                    );
                }
            }
        }
        // findings
        if want('!') {
            let sources: [(&str, &Vec<DrcError>); 3] = [
                ("esquema", &self.erc_report.violations),
                ("placa", &self.drc_report.violations),
                ("paridade", &self.parity_report.violations),
            ];
            for (side, list) in sources {
                for e in list {
                    push(
                        e.text.clone(),
                        format!("{side} · {}", techne_core::eda::checks::rule_label(&e.rule)),
                        if e.error {
                            icons::TRIANGLE_ALERT
                        } else {
                            icons::TRIANGLE_ALERT
                        },
                        '!',
                        true,
                        PalAct::Finding(e.clone()),
                    );
                }
            }
        }
        scored.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut out: Vec<PalItem> = scored.into_iter().map(|(_, _, it)| it).collect();
        out.truncate(PALETTE_LIMIT);
        out
    }

    fn run_palette_action(&mut self, root: &Path, act: PalAct) {
        match act {
            PalAct::Save => {
                if self.pcb_save_now(root) {
                    self.status = Some("Techne EDA salvo.".into());
                }
            }
            PalAct::Undo => {
                self.undo_pcb(root);
            }
            PalAct::Redo => {
                self.redo_pcb(root);
            }
            PalAct::NewProject => {
                self.new_project_open = true;
                self.sheet_msg = None;
                self.new_name = self.pcb.name.clone();
                self.new_w = format!("{:.0}", self.pcb.width);
                self.new_h = format!("{:.0}", self.pcb.height);
            }
            PalAct::ImportKicad => self.pick_import_kicad(root),
            PalAct::Sync => self.open_sync(),
            PalAct::Fab => {
                if self.checks_stale || self.pcb_check_due.is_some() {
                    self.recompute_checks();
                }
                self.fab_open = true;
                self.fab_report = None;
                self.sheet_msg = None;
                self.pcb_preview.fab_status = None;
                self.pcb_preview.fab_error = None;
            }
            PalAct::Gerber => self.open_gerber(root),
            PalAct::Preview => self.open_pcb_preview(),
            PalAct::History => {
                self.history_open = true;
                self.history_sel = None;
                self.sheet_msg = None;
            }
            PalAct::NewFootprint => {
                self.library_open = true;
                self.open_part_editor(false);
            }
            PalAct::NewSymbol => {
                self.library_open = true;
                self.open_part_editor(true);
            }
            PalAct::Split => self.split_open = !self.split_open,
            PalAct::Ibom => match fab::write_ibom(root, &self.pcb, &self.montagem) {
                Ok(rel) => self.status = Some(format!("iBOM salvo em {rel}")),
                Err(e) => self.status = Some(format!("não consegui exportar o iBOM: {e}")),
            },
            PalAct::ImportLib => self.pick_import_kicad_lib(root),
            PalAct::Library => self.library_open = true,
            PalAct::Sim => {
                self.placa_view = PlacaView::Esquema;
                self.sim_open = true;
                self.sim_derived = None;
            }
            PalAct::Fit => {
                if self.placa_view.stage() == PlacaView::Esquema {
                    self.sch_zoom = 1.0;
                    self.sch_pan = Vec2::ZERO;
                } else {
                    self.pcb_zoom = 1.0;
                    self.pcb_pan = Vec2::ZERO;
                }
            }
            PalAct::Stage(s) => {
                self.placa_view = s.stage();
                self.finding_marker = None;
            }
            PalAct::Comp(i) => {
                self.placa_view = PlacaView::Esquema;
                if i < self.schematic.comps.len() {
                    self.cross_select_comp(i);
                    let c = &self.schematic.comps[i];
                    self.focus_sch = Some((c.x, c.y));
                    self.inspector_tab = 0;
                }
            }
            PalAct::Fp(i) => {
                self.placa_view = PlacaView::Placa;
                if i < self.pcb.footprints.len() {
                    self.cross_select_fp(i);
                    let f = &self.pcb.footprints[i];
                    self.focus_pcb = Some((f.x, f.y));
                    self.inspector_tab = 0;
                }
            }
            PalAct::Net(name) => {
                self.inspector_tab = 1;
                let pos = if self.placa_view.stage() == PlacaView::Esquema {
                    let pins = self.schematic.pin_nets();
                    self.schematic.comps.iter().find_map(|c| {
                        c.pins()
                            .into_iter()
                            .find(|(p, _, _)| {
                                pins.get(&(c.reference.clone(), *p))
                                    .is_some_and(|n| n == &name)
                            })
                            .map(|(_, x, y)| (x, y))
                    })
                } else {
                    self.pcb
                        .pad_worlds()
                        .into_iter()
                        .find(|(_, _, p, _)| p.net == name)
                        .map(|(x, y, _, _)| (x, y))
                };
                self.sel_net = Some(name);
                if let Some((x, y)) = pos {
                    if self.placa_view.stage() == PlacaView::Esquema {
                        self.focus_sch = Some((x, y));
                    } else {
                        self.focus_pcb = Some((x, y));
                    }
                }
            }
            PalAct::Finding(e) => self.go_to_finding(&e),
            PalAct::PcbTool(t) => {
                self.placa_view = PlacaView::Placa;
                self.pcb_tool = t;
                if t != PcbTool::Route {
                    self.route_start = None;
                    self.route_base = None;
                }
            }
            PalAct::SchTool(t) => {
                self.placa_view = PlacaView::Esquema;
                if t == SchTool::Label && self.label_text.trim().is_empty() {
                    self.label_text = "GND".into();
                }
                self.sch_tool = t;
                self.wire_start = None;
                self.wire_base = None;
            }
            PalAct::ToggleChecks => {
                self.inspector_tab = 3;
                self.recompute_checks();
            }
            PalAct::RunChecks => {
                self.inspector_tab = 3;
                self.recompute_checks();
                self.status = Some("verificação recalculada.".into());
            }
        }
    }

    fn palette_window(&mut self, ctx: &egui::Context, root: &Path, p: Palette) {
        let mut exec: Option<PalAct> = None;
        let mut close = false;
        let mut esc = false;
        let size = sheet_size(ctx, 560.0, 420.0);
        let win = egui::Window::new("busca")
            .id(egui::Id::unique("pcb-palette"))
            .anchor(egui::Align2::CENTER_TOP, [0.0, 64.0])
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_size(size)
            .frame(sheet_frame(p))
            .show(ctx, |ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.pcb_palette_query)
                        .hint_text("comando, peça (@), rede (#), problema (!), menu (/)…")
                        .desired_width(f32::INFINITY)
                        .font(egui::TextStyle::Monospace),
                );
                if ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                if r.changed() {
                    self.pcb_palette_sel = 0;
                }
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("> comando   @ peça   # rede   ! problema   / menu")
                            .size(9.5)
                            .color(p.faint),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        hint(ui, "↑↓", "navegar", p);
                        hint(ui, "enter", "abrir", p);
                        hint(ui, "esc", "fechar", p);
                    });
                });
                kit::hairline(ui, p);
                // Computed once per frame (after the query edit).
                let items = self.palette_items();
                let cur = self
                    .pcb_palette_sel
                    .min(items.len().saturating_sub(1));
                let mut sel = cur;
                let mut down = false;
                let mut up = false;
                let mut page_down = false;
                let mut page_up = false;
                let mut home = false;
                let mut end = false;
                let mut enter = false;
                ui.input_mut(|i| {
                    down = i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown);
                    up = i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp);
                    page_down = i.consume_key(egui::Modifiers::NONE, egui::Key::PageDown);
                    page_up = i.consume_key(egui::Modifiers::NONE, egui::Key::PageUp);
                    home = i.consume_key(egui::Modifiers::NONE, egui::Key::Home);
                    end = i.consume_key(egui::Modifiers::NONE, egui::Key::End);
                    enter = i.consume_key(egui::Modifiers::NONE, egui::Key::Enter);
                    esc = i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
                });
                if !items.is_empty() {
                    if down {
                        sel = (cur + 1).min(items.len() - 1);
                    }
                    if up {
                        sel = cur.saturating_sub(1);
                    }
                    if page_down {
                        sel = (cur + 8).min(items.len() - 1);
                    }
                    if page_up {
                        sel = cur.saturating_sub(8);
                    }
                    if home {
                        sel = 0;
                    }
                    if end {
                        sel = items.len() - 1;
                    }
                    self.pcb_palette_sel = sel;
                }
                let list_h = (ui.available_height() - 22.0).max(100.0);
                egui::ScrollArea::vertical()
                    .id_salt("pcb-palette-list")
                    .max_height(list_h)
                    .show(ui, |ui| {
                        for (i, it) in items.iter().enumerate() {
                            let r = kit::Row::new(&it.title)
                                .icon(it.icon)
                                .selected(i == sel)
                                .trailing(it.detail.clone())
                                .show(ui, p)
                                .on_hover_text(format!("{}\n{}", it.title, it.detail));
                            r.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::Role::Button,
                                    true,
                                    i == sel,
                                    format!("{} — {}", it.title, it.detail),
                                )
                            });
                            if r.has_focus() {
                                ui.painter().rect_stroke(
                                    r.rect.shrink(1.0),
                                    6.0,
                                    Stroke::new(2.0_f32, p.accent),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            if i == sel {
                                r.scroll_to_me(Some(egui::Align::Center));
                            }
                            if r.clicked() {
                                exec = Some(it.act.clone());
                                close = true;
                            }
                        }
                        if items.len() >= PALETTE_LIMIT {
                            ui.label(
                                egui::RichText::new(format!(
                                    "mostrando {PALETTE_LIMIT} resultados — digite mais para refinar"
                                ))
                                .size(9.5)
                                .color(p.muted),
                            );
                        }
                        if items.is_empty() {
                            let q = self.pcb_palette_query.trim();
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new(if q.is_empty() {
                                    "digite para buscar comandos, peças, redes ou problemas."
                                        .to_string()
                                } else {
                                    format!(
                                        "nada para «{q}» — tente @R1, #GND, !curto ou >fabricar"
                                    )
                                })
                                .size(10.5)
                                .color(p.faint),
                            );
                        }
                    });
                if enter && !items.is_empty() {
                    exec = Some(items[sel.min(items.len() - 1)].act.clone());
                    close = true;
                }
                if esc {
                    close = true;
                }
            });
        let clicked_outside = win.as_ref().is_some_and(|w| {
            let rect = w.response.rect;
            ctx.input(|i| {
                i.pointer.any_click()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|pos| !rect.contains(pos))
            })
        });
        if let Some(act) = exec {
            self.run_palette_action(root, act);
            ctx.request_repaint();
        }
        if close || esc || clicked_outside {
            self.pcb_palette_open = false;
        }
    }

    // ── drawer biblioteca ──────────────────────────────────────────────────
    fn remember_library(&mut self, name: &str) {
        self.library_recent.retain(|n| n != name);
        self.library_recent.insert(0, name.to_string());
        self.library_recent.truncate(6);
    }

    fn library_drawer(&mut self, ctx: &egui::Context, root: &Path, p: Palette) {
        let syms = board_lib::symbol_views(&self.user_library);
        let fps = board_lib::footprint_views(&self.user_library);
        let recents = self.library_recent.clone();
        let mut pick_sym: Option<(Symbol, String, String)> = None;
        let mut pick_fp: Option<String> = None;
        let mut import = false;
        let mut close = false;
        let mut open_editor: Option<bool> = None;
        let msg = self.sheet_msg.clone();
        let desired_h = (ctx.content_rect().height() - 156.0).max(300.0);
        let size = sheet_rect(ctx.content_rect(), [334.0, desired_h], [300.0, 240.0]);
        let h = size[1];
        egui::Window::new("biblioteca")
            .id(egui::Id::unique("pcb-library-drawer"))
            .anchor(egui::Align2::LEFT_TOP, [64.0, 118.0])
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_size(size)
            .vscroll(true)
            .frame(sheet_frame(p))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    chrome::panel_head(ui, Some(icons::LIBRARY), "biblioteca", p);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::quiet(ui, Some(icons::X), "fechar", p).clicked() {
                            close = true;
                        }
                    });
                });
                let sr =
                    kit::search_field(ui, &mut self.library_query, "buscar símbolo ou pegada", p);
                if !self.library_focus {
                    sr.request_focus();
                    self.library_focus = true;
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    close = true;
                }
                if !recents.is_empty() {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new("recentes").size(9.0).color(p.faint));
                    ui.horizontal_wrapped(|ui| {
                        for name in &recents {
                            if kit::chip(ui, None, name, false, p).clicked() {
                                if let Some(s) = syms.iter().find(|s| &s.name == name) {
                                    pick_sym = Some((s.symbol, s.value.clone(), s.name.clone()));
                                } else if let Some(f) = fps.iter().find(|f| &f.name == name) {
                                    pick_fp = Some(f.name.clone());
                                }
                            }
                        }
                    });
                }
                ui.add_space(4.0);
                let q = self.library_query.clone();
                egui::ScrollArea::vertical()
                    .id_salt("pcb-lib-scroll")
                    .max_height((h - 150.0).max(120.0))
                    .show(ui, |ui| {
                        kit::section(ui, "símbolos", p);
                        ui.horizontal_wrapped(|ui| {
                            let mut any = false;
                            for entry in &syms {
                                if !library_match(&q, &entry.name, &entry.tags) {
                                    continue;
                                }
                                any = true;
                                let (rect, r) =
                                    ui.allocate_exact_size(egui::vec2(132.0, 86.0), Sense::click());
                                r.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::Role::Button,
                                        true,
                                        format!("colocar símbolo {}", entry.name),
                                    )
                                });
                                let fill = if r.hovered() {
                                    p.bg_hover
                                } else {
                                    p.bg_secondary
                                };
                                ui.painter().rect(
                                    rect,
                                    7.0,
                                    fill,
                                    Stroke::new(
                                        1.0_f32,
                                        if r.hovered() || r.has_focus() {
                                            p.border_strong
                                        } else {
                                            p.border
                                        },
                                    ),
                                    egui::StrokeKind::Inside,
                                );
                                if r.has_focus() {
                                    ui.painter().rect_stroke(
                                        rect.shrink(1.0),
                                        6.0,
                                        Stroke::new(2.0_f32, p.accent),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                if entry.custom {
                                    ui.painter().text(
                                        rect.right_top() + Vec2::new(-5.0, 4.0),
                                        Align2::RIGHT_TOP,
                                        "minha",
                                        FontId::monospace(8.5),
                                        p.accent_strong,
                                    );
                                }
                                let comp = Comp {
                                    reference: entry.symbol.label().into(),
                                    value: entry.value.clone(),
                                    symbol: entry.symbol,
                                    x: 60.0,
                                    y: 40.0,
                                    rotation: 0,
                                    footprint: String::new(),
                                };
                                draw_symbol(ui.painter(), &comp, rect.shrink(10.0), 2.0, p.text);
                                ui.painter().text(
                                    rect.center_bottom() - Vec2::new(0.0, 7.0),
                                    Align2::CENTER_BOTTOM,
                                    format!("{} · {}", entry.name, entry.value),
                                    FontId::monospace(9.0),
                                    p.muted,
                                );
                                let activated = r.clicked()
                                    || (r.has_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                                if activated {
                                    pick_sym = Some((
                                        entry.symbol,
                                        entry.value.clone(),
                                        entry.name.clone(),
                                    ));
                                }
                                r.on_hover_text(format!("colocar {} no esquema", entry.name));
                            }
                            if !any {
                                ui.label(
                                    egui::RichText::new("nenhum símbolo com esse nome.")
                                        .size(10.0)
                                        .color(p.faint),
                                );
                            }
                        });
                        ui.add_space(6.0);
                        kit::section(ui, "pegadas", p);
                        ui.horizontal_wrapped(|ui| {
                            let mut any = false;
                            for entry in &fps {
                                if !library_match(&q, &entry.name, &entry.tags) {
                                    continue;
                                }
                                any = true;
                                let (rect, r) =
                                    ui.allocate_exact_size(egui::vec2(142.0, 78.0), Sense::click());
                                r.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::Role::Button,
                                        true,
                                        format!("colocar pegada {}", entry.name),
                                    )
                                });
                                let fill = if r.hovered() {
                                    p.bg_hover
                                } else {
                                    p.bg_secondary
                                };
                                ui.painter().rect(
                                    rect,
                                    7.0,
                                    fill,
                                    Stroke::new(
                                        1.0_f32,
                                        if r.hovered() || r.has_focus() {
                                            p.border_strong
                                        } else {
                                            p.border
                                        },
                                    ),
                                    egui::StrokeKind::Inside,
                                );
                                if r.has_focus() {
                                    ui.painter().rect_stroke(
                                        rect.shrink(1.0),
                                        6.0,
                                        Stroke::new(2.0_f32, p.accent),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                if entry.custom {
                                    ui.painter().text(
                                        rect.right_top() + Vec2::new(-5.0, 4.0),
                                        Align2::RIGHT_TOP,
                                        "minha",
                                        FontId::monospace(8.5),
                                        p.accent_strong,
                                    );
                                }
                                let draw = rect.shrink2(Vec2::new(18.0, 16.0));
                                let cx = draw.center().x;
                                let cy = draw.center().y - 5.0;
                                let scale =
                                    (draw.width() / 12.0).min(draw.height() / 10.0).max(1.0);
                                for pad in &entry.pads {
                                    let c = egui::pos2(cx + pad.x * scale, cy + pad.y * scale);
                                    let sz =
                                        egui::vec2(pad.w.max(0.6) * scale, pad.h.max(0.6) * scale);
                                    let pr = Rect::from_center_size(c, sz);
                                    if pad.round {
                                        ui.painter().circle_filled(
                                            pr.center(),
                                            sz.x.min(sz.y) / 2.0,
                                            p.accent,
                                        );
                                    } else {
                                        ui.painter().rect_filled(pr, 1.0, p.accent);
                                    }
                                }
                                ui.painter().text(
                                    rect.center_bottom() - Vec2::new(0.0, 7.0),
                                    Align2::CENTER_BOTTOM,
                                    format!("{} · {} pads", entry.name, entry.pads.len()),
                                    FontId::monospace(9.0),
                                    p.muted,
                                );
                                let activated = r.clicked()
                                    || (r.has_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                                if activated {
                                    pick_fp = Some(entry.name.clone());
                                }
                                r.on_hover_text(format!("colocar {} na placa", entry.name));
                            }
                            if !any {
                                ui.label(
                                    egui::RichText::new("nenhuma pegada com esse nome.")
                                        .size(10.0)
                                        .color(p.faint),
                                );
                            }
                        });
                    });
                ui.add_space(4.0);
                sheet_feedback(ui, msg.as_ref(), p);
                kit::hairline(ui, p);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("minha biblioteca")
                            .size(9.0)
                            .color(p.faint),
                    );
                    if kit::quiet(ui, Some(icons::PLUS), "nova pegada", p)
                        .on_hover_text("abre o editor de pads e salva em Dev/biblioteca.json")
                        .clicked()
                    {
                        open_editor = Some(false);
                    }
                    if kit::quiet(ui, Some(icons::PLUS), "novo símbolo", p)
                        .on_hover_text("escolhe glifo/valor e salva em Dev/biblioteca.json")
                        .clicked()
                    {
                        open_editor = Some(true);
                    }
                });
                ui.horizontal(|ui| {
                    if kit::quiet(
                        ui,
                        Some(icons::UPLOAD),
                        "importar KiCad (.kicad_mod/.kicad_sym)…",
                        p,
                    )
                    .on_hover_text("importa pegadas e símbolos para Dev/biblioteca.json")
                    .clicked()
                    {
                        import = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        hint(ui, "clique", "arma a colocação no canvas", p);
                    });
                });
            });
        if close {
            self.library_open = false;
            self.library_focus = false;
            self.sheet_msg = None;
        }
        if let Some(symbol) = open_editor {
            self.sheet_msg = None;
            self.open_part_editor(symbol);
        }
        if import {
            self.pick_import_kicad_lib(root);
        }
        if let Some((sym, value, name)) = pick_sym {
            self.remember_library(&name);
            self.save_pcb_prefs(root);
            self.sheet_msg = None;
            self.placa_view = PlacaView::Esquema;
            self.sch_tool = SchTool::Place(sym);
            self.sch_place_value = value;
            self.arm_fp = None;
            self.library_open = false;
            self.library_focus = false;
            self.status = Some(format!(
                "clique no esquema para colocar {name} · esc cancela"
            ));
        }
        if let Some(name) = pick_fp {
            if let Some(view) = board_lib::find_footprint(&self.user_library, &name) {
                let fp = board_lib::make_footprint(&view, "?", 0.0, 0.0);
                self.remember_library(&name);
                self.save_pcb_prefs(root);
                self.sheet_msg = None;
                self.placa_view = PlacaView::Placa;
                self.sch_tool = SchTool::Select;
                self.arm_fp = Some((name.clone(), fp));
                self.library_open = false;
                self.library_focus = false;
                self.status = Some(format!("clique na placa para colocar {name} · esc cancela"));
            }
        }
    }

    // ── drawer simulação ───────────────────────────────────────────────────
    fn run_sim(&mut self, circuit: &Circuit, root: &Path) {
        match board_spice::run(circuit, &self.sim_setup) {
            Ok(outcome) => {
                self.circuit_error = None;
                match outcome {
                    AnalysisResult::Dc(s) => {
                        self.solution = Some(s);
                        self.sim_lines.clear();
                        self.sim_plot = None;
                    }
                    AnalysisResult::Tran(tr) => {
                        self.solution = None;
                        self.sim_lines =
                            board_spice::summary_lines(&AnalysisResult::Tran(tr.clone()));
                        let series = (0..tr.volts.first().map(|v| v.len()).unwrap_or(0))
                            .map(|node| {
                                (
                                    format!("nó {node}"),
                                    tr.volts
                                        .iter()
                                        .map(|v| v.get(node).copied().unwrap_or(0.0))
                                        .collect::<Vec<_>>(),
                                )
                            })
                            .collect();
                        self.sim_plot = Some(SimPlot {
                            title: "transiente · tensão (V) × tempo (s)".into(),
                            x: tr.times.clone(),
                            series,
                        });
                    }
                    AnalysisResult::Sweep(sw) => {
                        self.solution = None;
                        self.sim_lines =
                            board_spice::summary_lines(&AnalysisResult::Sweep(sw.clone()));
                        let nodes = sw.solutions.first().map(|s| s.volts.len()).unwrap_or(0);
                        let series = (0..nodes)
                            .map(|node| {
                                (
                                    format!("nó {node}"),
                                    sw.solutions
                                        .iter()
                                        .map(|s| s.volts.get(node).copied().unwrap_or(0.0))
                                        .collect::<Vec<_>>(),
                                )
                            })
                            .collect();
                        self.sim_plot = Some(SimPlot {
                            title: "varredura · tensão (V) × valor".into(),
                            x: sw.values.clone(),
                            series,
                        });
                    }
                }
            }
            Err(e) => {
                self.circuit_error = Some(e);
                self.solution = None;
                self.sim_lines.clear();
                self.sim_plot = None;
            }
        }
        let _ = root;
    }

    fn sim_drawer(&mut self, ctx: &egui::Context, root: &Path, p: Palette) {
        let derived = match &self.sim_derived {
            Some(d) => d.clone(),
            None => {
                let d = sim::derive_circuit(&self.schematic);
                self.sim_derived = Some(d.clone());
                d
            }
        };
        let mut close = false;
        let mut run = false;
        let mut toggle_manual = false;
        let mut export = false;
        let mut import = false;
        let mut manual = self.circuit.clone();
        let mut manual_changed = false;
        let screen = ctx.content_rect();
        let width = (screen.width() - 32.0).clamp(480.0_f32.min(screen.width() - 32.0), 840.0);
        let height = 330.0_f32.min((screen.height() - 32.0).max(200.0));
        egui::Window::new("simulação")
            .id(egui::Id::unique("pcb-sim-drawer"))
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -14.0])
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_size([width, height])
            .vscroll(true)
            .frame(sheet_frame(p))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    chrome::panel_head(ui, Some(icons::SIGMA), "simulação", p);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::quiet(ui, Some(icons::X), "fechar", p).clicked() {
                            close = true;
                        }
                        if kit::chip(
                            ui,
                            None,
                            if self.sim_manual {
                                "manual"
                            } else {
                                "do esquema"
                            },
                            self.sim_manual,
                            p,
                        )
                        .on_hover_text(
                            "alterna entre o circuito derivado do esquema e o circuito manual",
                        )
                        .clicked()
                        {
                            toggle_manual = true;
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    for mode in board_spice::SimMode::all() {
                        if kit::chip(ui, None, mode.label(), self.sim_setup.mode == mode, p)
                            .clicked()
                        {
                            self.sim_setup.mode = mode;
                        }
                    }
                    ui.separator();
                    match self.sim_setup.mode {
                        board_spice::SimMode::Dc => {}
                        board_spice::SimMode::Tran => {
                            ui.label(egui::RichText::new("dt (s)").size(10.0).color(p.faint));
                            ui.add(
                                egui::DragValue::new(&mut self.sim_setup.dt)
                                    .speed(1e-5)
                                    .range(1e-9..=1.0),
                            );
                            ui.label(egui::RichText::new("passos").size(10.0).color(p.faint));
                            ui.add(
                                egui::DragValue::new(&mut self.sim_setup.steps).range(1..=200_000),
                            );
                        }
                        board_spice::SimMode::Sweep => {
                            let names: Vec<String> = (if self.sim_manual {
                                &manual
                            } else {
                                &derived.circuit
                            })
                            .parts
                            .iter()
                            .enumerate()
                            .map(|(i, part)| format!("#{} {}", i + 1, part.label()))
                            .collect();
                            let sel = names
                                .get(self.sim_setup.part)
                                .cloned()
                                .unwrap_or_else(|| "—".into());
                            egui::ComboBox::from_id_salt("pcb-sim-sweep-part")
                                .width(140.0)
                                .selected_text(sel)
                                .show_ui(ui, |ui| {
                                    for (i, name) in names.iter().enumerate() {
                                        if ui
                                            .selectable_label(self.sim_setup.part == i, name)
                                            .clicked()
                                        {
                                            self.sim_setup.part = i;
                                        }
                                    }
                                });
                            ui.label(egui::RichText::new("de").size(10.0).color(p.faint));
                            ui.add(egui::DragValue::new(&mut self.sim_setup.from).speed(0.1));
                            ui.label(egui::RichText::new("até").size(10.0).color(p.faint));
                            ui.add(egui::DragValue::new(&mut self.sim_setup.to).speed(0.1));
                            ui.label(egui::RichText::new("passo").size(10.0).color(p.faint));
                            ui.add(
                                egui::DragValue::new(&mut self.sim_setup.step)
                                    .speed(0.05)
                                    .range(1e-6..=1e6),
                            );
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::quiet(ui, Some(icons::UPLOAD), "abrir .cir", p).clicked() {
                            import = true;
                        }
                        if kit::quiet(ui, Some(icons::DOWNLOAD), "exportar .cir", p).clicked() {
                            export = true;
                        }
                        if kit::primary(ui, "rodar", p).clicked() {
                            run = true;
                        }
                    });
                });
                ui.add_space(3.0);
                if !self.sim_manual {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "do esquema: {} componentes · {} no circuito · {} não suportado{}",
                                self.schematic.comps.len(),
                                derived.circuit.parts.len(),
                                derived.unsupported.len(),
                                if derived.unsupported.len() == 1 {
                                    ""
                                } else {
                                    "s"
                                }
                            ))
                            .size(10.0)
                            .color(p.muted),
                        );
                        for u in &derived.unsupported {
                            ui.label(
                                egui::RichText::new(format!("{}: {}", u.reference, u.reason))
                                    .size(9.5)
                                    .color(ui_warn(p)),
                            );
                        }
                        for w in &derived.warnings {
                            ui.label(
                                egui::RichText::new(format!("! {w}"))
                                    .size(9.5)
                                    .color(ui_warn(p)),
                            );
                        }
                    });
                } else {
                    ui.label(
                        egui::RichText::new("circuito manual — não acompanha o esquema")
                            .size(9.5)
                            .color(ui_warn(p)),
                    );
                    egui::ScrollArea::vertical()
                        .id_salt("pcb-sim-manual")
                        .max_height(92.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("nós").size(10.0).color(p.faint));
                                let mut nodes = manual.nodes;
                                if ui
                                    .add(egui::DragValue::new(&mut nodes).range(2..=16))
                                    .changed()
                                {
                                    manual.nodes = nodes;
                                    manual_changed = true;
                                }
                            });
                            let max_node = manual.nodes.saturating_sub(1);
                            let mut remove = None;
                            for (i, part) in manual.parts.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!("#{}", i + 1))
                                            .monospace()
                                            .size(9.0)
                                            .color(p.faint),
                                    );
                                    let label = part.label();
                                    egui::ComboBox::from_id_salt(("pcb-sim-kind", i))
                                        .width(110.0)
                                        .selected_text(label)
                                        .show_ui(ui, |ui| {
                                            for kind in Part::kinds() {
                                                if ui
                                                    .selectable_label(label == *kind, *kind)
                                                    .clicked()
                                                    && label != *kind
                                                {
                                                    let (a, b) = part.nodes();
                                                    if let Some(np) = Part::from_kind(kind, a, b) {
                                                        *part = np;
                                                        manual_changed = true;
                                                    }
                                                }
                                            }
                                        });
                                    let (mut a, mut b) = part.nodes();
                                    if ui
                                        .add(egui::DragValue::new(&mut a).range(0..=max_node))
                                        .changed()
                                    {
                                        part.set_nodes(a, b);
                                        manual_changed = true;
                                    }
                                    if ui
                                        .add(egui::DragValue::new(&mut b).range(0..=max_node))
                                        .changed()
                                    {
                                        part.set_nodes(a, b);
                                        manual_changed = true;
                                    }
                                    let mut v = part.value();
                                    let unit = part.unit();
                                    let speed = match part {
                                        Part::Resistor { .. } => 10.0,
                                        Part::Corrente { .. } => 0.001,
                                        Part::Capacitor { .. } => 1e-7,
                                        Part::Indutor { .. } => 1e-4,
                                        _ => 0.1,
                                    };
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut v)
                                                .speed(speed)
                                                .suffix(format!(" {unit}")),
                                        )
                                        .changed()
                                    {
                                        let v = if matches!(
                                            part,
                                            Part::Resistor { .. }
                                                | Part::Capacitor { .. }
                                                | Part::Indutor { .. }
                                        ) {
                                            v.max(1e-9)
                                        } else {
                                            v
                                        };
                                        part.set_value(v);
                                        manual_changed = true;
                                    }
                                    if ui.button("×").clicked() {
                                        remove = Some(i);
                                    }
                                });
                            }
                            if let Some(i) = remove {
                                manual.parts.remove(i);
                                manual_changed = true;
                            }
                            ui.horizontal_wrapped(|ui| {
                                for (label, part) in [
                                    (
                                        "resistor",
                                        Part::Resistor {
                                            a: 1,
                                            b: 0,
                                            ohms: 1000.0,
                                        },
                                    ),
                                    (
                                        "fonte",
                                        Part::Fonte {
                                            a: 1,
                                            b: 0,
                                            volts: 5.0,
                                        },
                                    ),
                                    (
                                        "corrente",
                                        Part::Corrente {
                                            a: 0,
                                            b: 1,
                                            amps: 0.001,
                                        },
                                    ),
                                    (
                                        "capacitor",
                                        Part::Capacitor {
                                            a: 1,
                                            b: 0,
                                            farads: 1e-6,
                                        },
                                    ),
                                    (
                                        "indutor",
                                        Part::Indutor {
                                            a: 1,
                                            b: 2.min(manual.nodes.saturating_sub(1)),
                                            henrys: 1e-3,
                                        },
                                    ),
                                ] {
                                    if kit::quiet(ui, Some(icons::PLUS), label, p).clicked() {
                                        manual.parts.push(part);
                                        manual_changed = true;
                                    }
                                }
                            });
                        });
                }
                if let Some(e) = &self.circuit_error {
                    ui.label(
                        egui::RichText::new(format!("! {e}"))
                            .size(10.0)
                            .color(p.error),
                    );
                }
                ui.add_space(2.0);
                if let Some(s) = &self.solution {
                    ui.horizontal_wrapped(|ui| {
                        for (i, v) in s.volts.iter().enumerate() {
                            let name = derived
                                .node_names
                                .get(i)
                                .map(|n| n.as_str())
                                .unwrap_or("nó");
                            ui.label(
                                egui::RichText::new(format!("{name}: {v:.3} V"))
                                    .monospace()
                                    .size(10.5)
                                    .color(p.text),
                            );
                            ui.add_space(8.0);
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        for (i, part) in (if self.sim_manual {
                            &manual
                        } else {
                            &derived.circuit
                        })
                        .parts
                        .iter()
                        .enumerate()
                        {
                            if let (Some(a), Some(w)) = (s.amps.get(i), s.watts.get(i)) {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "#{} {} {:.4} A {:.4} W",
                                        i + 1,
                                        part.label(),
                                        a,
                                        w
                                    ))
                                    .monospace()
                                    .size(9.5)
                                    .color(p.muted),
                                );
                            }
                        }
                    });
                }
                if let Some(plot) = &self.sim_plot {
                    sim_plot_ui(ui, plot, p);
                }
                if !self.sim_lines.is_empty() {
                    egui::ScrollArea::vertical()
                        .id_salt("pcb-sim-lines")
                        .max_height(80.0)
                        .show(ui, |ui| {
                            for line in &self.sim_lines {
                                ui.label(
                                    egui::RichText::new(line)
                                        .monospace()
                                        .size(9.5)
                                        .color(p.muted),
                                );
                            }
                        });
                }
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    hint(ui, "F6", "abre/fecha", p);
                    hint(ui, "rode", "roda o circuito", p);
                    hint(ui, "manual", "circuito próprio", p);
                });
            });
        if toggle_manual {
            self.sim_manual = !self.sim_manual;
            self.solution = None;
            self.sim_lines.clear();
            self.sim_plot = None;
            self.circuit_error = None;
        }
        if manual_changed {
            self.circuit = manual;
            self.solution = None;
            self.sim_lines.clear();
            self.sim_plot = None;
            self.circuit_error = None;
            self.pcb_touch();
        }
        if close {
            self.sim_open = false;
        }
        if run {
            let circuit = if self.sim_manual {
                self.circuit.clone()
            } else {
                derived.circuit.clone()
            };
            if circuit.parts.is_empty() {
                self.circuit_error = Some(if self.sim_manual {
                    "o circuito manual está vazio: adicione um resistor e uma fonte.".into()
                } else {
                    "o esquema ainda não tem componentes lineares para simular.".into()
                });
                self.solution = None;
                self.sim_lines.clear();
                self.sim_plot = None;
            } else {
                self.run_sim(&circuit, root);
            }
        }
        if export {
            let circuit = if self.sim_manual {
                self.circuit.clone()
            } else {
                derived.circuit.clone()
            };
            match board_spice::export_file(root, &circuit, &self.sim_setup) {
                Ok(rel) => self.status = Some(format!("netlist salva em {rel}")),
                Err(e) => self.status = Some(format!("não consegui exportar: {e}")),
            }
        }
        if import {
            if let Some(f) = rfd::FileDialog::new()
                .add_filter("SPICE netlist", &["cir", "sp", "net"])
                .pick_file()
            {
                match std::fs::read_to_string(&f)
                    .map_err(|e| e.to_string())
                    .and_then(|t| board_spice::import_text(&t))
                {
                    Ok(parsed) => {
                        board_spice::apply_directive(&mut self.sim_setup, &parsed);
                        self.circuit = parsed.circuit;
                        self.sim_manual = true;
                        self.solution = None;
                        self.sim_lines.clear();
                        self.sim_plot = None;
                        self.circuit_error = None;
                        self.pcb_touch();
                        self.status = Some(format!(
                            "netlist importada: {} componentes (modo manual)",
                            self.circuit.parts.len()
                        ));
                    }
                    Err(e) => self.circuit_error = Some(e),
                }
            }
        }
    }
}

fn sim_plot_ui(ui: &mut egui::Ui, plot: &SimPlot, p: Palette) {
    if plot.x.len() < 2 || plot.series.is_empty() {
        return;
    }
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 96.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, p.bg_secondary);
    painter.text(
        rect.left_top() + Vec2::new(6.0, 4.0),
        Align2::LEFT_TOP,
        &plot.title,
        FontId::proportional(9.0),
        p.faint,
    );
    let (mut xmin, mut xmax) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut ymin, mut ymax) = (f64::INFINITY, f64::NEG_INFINITY);
    for &x in &plot.x {
        if x.is_finite() {
            xmin = xmin.min(x);
            xmax = xmax.max(x);
        }
    }
    for (_, ys) in &plot.series {
        for &y in ys {
            if y.is_finite() {
                ymin = ymin.min(y);
                ymax = ymax.max(y);
            }
        }
    }
    if !(xmin.is_finite() && xmax.is_finite() && ymin.is_finite() && ymax.is_finite())
        || (xmax - xmin).abs() < 1e-12
    {
        return;
    }
    if (ymax - ymin).abs() < 1e-9 {
        ymin -= 1.0;
        ymax += 1.0;
    }
    let inner = rect.shrink2(Vec2::new(8.0, 18.0));
    let map = |x: f64, y: f64| -> Pos2 {
        let fx = ((x - xmin) / (xmax - xmin)) as f32;
        let fy = ((y - ymin) / (ymax - ymin)) as f32;
        Pos2::new(
            inner.left() + fx * inner.width(),
            inner.bottom() - fy * inner.height(),
        )
    };
    let colors = [
        p.accent_strong,
        copper_top(),
        copper_bottom(),
        ui_ok(p),
        p.error,
    ];
    for (si, (_, ys)) in plot.series.iter().enumerate() {
        let pts: Vec<Pos2> = plot
            .x
            .iter()
            .zip(ys.iter())
            .map(|(x, y)| map(*x, *y))
            .collect();
        painter.add(egui::Shape::line(
            pts,
            Stroke::new(1.2_f32, colors[si % colors.len()]),
        ));
    }
    painter.text(
        inner.left_bottom() + Vec2::new(0.0, 3.0),
        Align2::LEFT_TOP,
        format!("{xmin:.3}"),
        FontId::monospace(8.0),
        p.faint,
    );
    painter.text(
        inner.right_bottom() + Vec2::new(0.0, 3.0),
        Align2::RIGHT_TOP,
        format!("{xmax:.3}"),
        FontId::monospace(8.0),
        p.faint,
    );
    painter.text(
        inner.left_top() + Vec2::new(0.0, -2.0),
        Align2::LEFT_BOTTOM,
        format!("{ymax:.2} V"),
        FontId::monospace(8.0),
        p.faint,
    );
    painter.text(
        inner.left_bottom() + Vec2::new(30.0, -1.0),
        Align2::LEFT_BOTTOM,
        format!("{ymin:.2} V"),
        FontId::monospace(8.0),
        p.faint,
    );
    // Legend: each series named (not only colour-coded).
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        for (si, (name, _)) in plot.series.iter().enumerate() {
            let col = colors[si % colors.len()];
            ui.label(
                egui::RichText::new(format!("— {name}"))
                    .monospace()
                    .size(9.0)
                    .color(col),
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paleta_vazia_mostra_so_comandos_fixados() {
        let mut dev = Dev::default();
        dev.placa_view = PlacaView::Esquema;
        let items = dev.palette_items();
        assert!(!items.is_empty());
        assert!(
            items.len() <= 5,
            "Hick: no máximo 5 fixados: {:?}",
            items.iter().map(|i| &i.title).collect::<Vec<_>>()
        );
        assert!(items.iter().all(|i| !matches!(
            &i.act,
            PalAct::Comp(_) | PalAct::Fp(_) | PalAct::Net(_) | PalAct::Finding(_)
        )));
        dev.placa_view = PlacaView::Placa;
        let items = dev.palette_items();
        assert!(items.iter().any(|i| i.title == "trilha"));
        assert!(items.iter().any(|i| i.title == "fabricar"));
    }

    #[test]
    fn paleta_acha_peca_rede_e_problema_pelos_prefixos() {
        let mut dev = Dev::default();
        dev.pcb_palette_query = "@R1".into();
        let items = dev.palette_items();
        assert!(
            items.iter().any(|i| matches!(&i.act, PalAct::Fp(_))),
            "@R1 acha a pegada"
        );
        dev.pcb_palette_query = "#GND".into();
        let items = dev.palette_items();
        assert!(
            items.iter().any(|i| i.act_as_net() == Some("GND")),
            "#GND acha a rede"
        );
        dev.pcb_palette_query = "!".into();
        let items = dev.palette_items();
        assert!(
            items.iter().any(|i| matches!(&i.act, PalAct::Finding(_))),
            "! acha problemas"
        );
        dev.pcb_palette_query = "fabricar".into();
        assert!(dev
            .palette_items()
            .iter()
            .any(|i| matches!(&i.act, PalAct::Fab)));
    }

    #[test]
    fn paleta_e_estado_abrem_e_fecham_previa_da_placa() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        assert!(!dev.pcb_preview.is_open());
        dev.pcb_palette_query = "prévia".into();
        assert!(dev
            .palette_items()
            .iter()
            .any(|i| matches!(&i.act, PalAct::Preview)));
        dev.run_palette_action(d.path(), PalAct::Preview);
        assert!(dev.pcb_preview.is_open());
        assert!(dev.pcb_preview.rendering);
        dev.pcb_preview.close();
        assert!(!dev.pcb_preview.is_open());
        assert!(!dev.pcb_preview.rendering);
    }

    #[test]
    fn sincronizar_mostra_revisao_e_so_aplica_depois() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        let before = dev.pcb.footprints.len();
        let i = dev.schematic.add(Symbol::Resistor, 20.0, 20.0);
        dev.schematic.comps[i].value = "10k".into();
        dev.sch_dirty = true;
        dev.open_sync();
        let Some((next, report)) = dev.sync_preview.clone() else {
            panic!("abriu revisão");
        };
        assert!(report.added.len() >= 1);
        assert_eq!(
            dev.pcb.footprints.len(),
            before,
            "não aplica antes de confirmar"
        );
        assert_eq!(next.footprints.len(), before + 1);
        dev.apply_sync(d.path(), next, report);
        assert_eq!(dev.pcb.footprints.len(), before + 1);
        assert!(!dev.sch_dirty);
        assert!(dev.sync_preview.is_none());
        assert!(d.path().join("Dev/placa.json").is_file());
        assert!(dev.undo_pcb(d.path()), "undo desfaz o sync");
        assert_eq!(dev.pcb.footprints.len(), before);
    }

    #[test]
    fn backup_copia_o_pcb_antes_de_substituir() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        assert!(dev.pcb_save_now(d.path()));
        let rel = dev.backup_pcb(d.path()).unwrap();
        assert!(rel.starts_with("Dev/backups/"));
        let dir = d.path().join(&rel);
        assert!(dir.join("Dev_placa.json").is_file());
        assert!(dir.join("Dev_esquema.json").is_file());
    }

    #[test]
    fn ir_para_o_problema_troca_de_palco_e_marca_o_lugar() {
        let mut dev = Dev::default();
        let err = DrcError {
            error: true,
            text: "teste".into(),
            rule: "borda".into(),
            x: 12.0,
            y: 34.0,
            refs: vec!["R1".into()],
            net: "GND".into(),
            layer: "F.Cu".into(),
            side: "placa".into(),
            fix: None,
        };
        dev.placa_view = PlacaView::Esquema;
        dev.go_to_finding(&err);
        assert_eq!(dev.placa_view, PlacaView::Placa);
        assert_eq!(dev.focus_pcb, Some((12.0, 34.0)));
        assert_eq!(dev.inspector_tab, 3);
        assert_eq!(dev.sel_net.as_deref(), Some("GND"));
        assert_eq!(
            dev.sel_fp
                .and_then(|i| dev.pcb.footprints.get(i))
                .map(|f| f.reference.as_str()),
            Some("R1")
        );
        assert!(dev.finding_marker.is_some());
    }

    #[test]
    fn exclusao_com_comentario_esconde_achado_e_salva_relatorio() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        dev.recompute_checks();
        let before = dev.drc_report.count("conexoes_abertas");
        assert!(
            before > 0,
            "o projeto demo tem conexões abertas: {:?}",
            dev.drc_report.violations
        );
        dev.drc_rules.exclusions.push(DrcExclusion {
            rule: "conexoes_abertas".into(),
            side: "placa".into(),
            comment: "revisado no teste".into(),
            ..Default::default()
        });
        dev.recompute_checks();
        assert_eq!(dev.drc_report.count("conexoes_abertas"), 0);
        assert!(dev.pcb_save_now(d.path()));
        let saved = std::fs::read_to_string(d.path().join("Dev/drc-regras.json")).unwrap();
        assert!(saved.contains("revisado no teste"), "{saved}");
        let md = techne_core::eda::checks::report_markdown(
            &dev.pcb.name,
            &dev.erc_report,
            &dev.drc_report,
            &dev.parity_report,
            &dev.drc_rules,
        );
        assert!(md.contains("exclusões ativas"), "{md}");
        assert!(md.contains("revisado no teste"), "{md}");
    }

    #[test]
    fn regra_alterada_entra_no_undo_mesmo_com_placa_igual() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        dev.remember_pcb_label("editar regras");
        dev.drc_rules
            .severity
            .insert("borda".into(), RuleSeverity::Warning);
        dev.remember_pcb_label("editar regras");
        assert_eq!(
            dev.pcb_undo.len(),
            2,
            "a mudança só de regra também empilha"
        );
        assert!(dev.undo_pcb(d.path()));
        assert_eq!(
            dev.drc_rules.severity.get("borda"),
            Some(&RuleSeverity::Warning)
        );
        assert!(dev.undo_pcb(d.path()));
        assert!(dev.drc_rules.severity.is_empty());
    }

    #[test]
    fn mudanca_externa_avisa_e_recarrega_ou_mantem() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        dev.pcb_rel = Some("Dev/placa.json".into());
        assert!(dev.pcb_save_now(d.path()));
        let mut ext = dev.pcb.clone();
        ext.name = "externa".into();
        std::fs::write(
            d.path().join("Dev/placa.json"),
            serde_json::to_string_pretty(&ext).unwrap(),
        )
        .unwrap();
        assert!(dev.check_external_change(d.path()));
        let ch = dev.external_change.clone().unwrap();
        assert!(
            ch.files.contains(&"Dev/placa.json".to_string()),
            "{:?}",
            ch.files
        );
        assert_eq!(ch.pcb.as_ref().unwrap().name, "externa");
        assert!(ch.errors.is_empty(), "{:?}", ch.errors);

        // "manter o meu" acknowledges the disk state without touching the buffer
        dev.keep_external_change();
        assert!(dev.external_change.is_none());
        assert_ne!(dev.pcb.name, "externa");
        assert!(!dev.check_external_change(d.path()));

        // a newer external edit: reload applies and undo restores the old board
        let mut ext2 = ext.clone();
        ext2.name = "externa2".into();
        std::fs::write(
            d.path().join("Dev/placa.json"),
            serde_json::to_string_pretty(&ext2).unwrap(),
        )
        .unwrap();
        assert!(dev.check_external_change(d.path()));
        dev.reload_external_change(d.path());
        assert_eq!(dev.pcb.name, "externa2");
        assert!(dev.external_change.is_none());
        assert!(dev.undo_pcb(d.path()));
        assert_ne!(dev.pcb.name, "externa2");

        // invalid JSON cannot reload; the sheet keeps the error visible
        std::fs::write(d.path().join("Dev/placa.json"), "{ quebrado").unwrap();
        assert!(dev.check_external_change(d.path()));
        let ch = dev.external_change.clone().unwrap();
        assert!(!ch.errors.is_empty(), "{:?}", ch.errors);
        dev.reload_external_change(d.path());
        assert!(dev.external_change.is_some());
        assert_ne!(dev.pcb.name, "externa2");
        dev.keep_external_change();
        assert!(dev.external_change.is_none());
    }

    #[test]
    fn editor_de_peca_salva_pegada_e_simbolo_na_biblioteca() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        dev.open_part_editor(false);
        let mut ed = dev.part_editor.take().unwrap();
        ed.name = "MINHA-X".into();
        ed.prefix = "J".into();
        let msg = dev.save_part_editor(d.path(), &ed).unwrap();
        assert!(msg.contains("MINHA-X") && msg.contains("2 pads"), "{msg}");
        assert!(board_lib::find_footprint(&dev.user_library, "MINHA-X").is_some());
        assert!(d.path().join("Dev/biblioteca.json").is_file());

        dev.open_part_editor(true);
        let mut sym = dev.part_editor.take().unwrap();
        sym.name = "MEU-CI".into();
        sym.value = "LM358".into();
        sym.glyph = Symbol::Ic;
        let msg = dev.save_part_editor(d.path(), &sym).unwrap();
        assert!(msg.contains("MEU-CI"), "{msg}");
        assert!(board_lib::find_symbol(&dev.user_library, "MEU-CI").is_some());

        // duplicates and empty names are refused without overwriting
        assert!(dev.save_part_editor(d.path(), &sym).is_err());
        let mut empty = sym.clone();
        empty.name = "  ".into();
        assert!(dev.save_part_editor(d.path(), &empty).is_err());
        let mut no_pads = ed.clone();
        no_pads.name = "VAZIA".into();
        no_pads.pads.clear();
        assert!(dev.save_part_editor(d.path(), &no_pads).is_err());
    }

    #[test]
    fn historico_grava_e_restaura_versao_com_undo() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        assert!(dev.pcb_save_now(d.path()));
        dev.pcb.name = "v2".into();
        dev.pcb_touch();
        assert!(dev.pcb_save_now(d.path()));
        let files = Dev::history_files(d.path());
        assert_eq!(files.len(), 2, "{files:?}");
        let oldest = files.last().unwrap().clone();
        dev.restore_history(d.path(), &oldest).unwrap();
        assert_ne!(dev.pcb.name, "v2");
        assert!(dev.undo_pcb(d.path()));
        assert_eq!(dev.pcb.name, "v2");
        assert!(Dev::history_files(d.path()).len() >= 2);
    }

    #[test]
    fn undo_restaura_estado_de_montagem() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        dev.remember_pcb_label("marcar soldado");
        dev.montagem.insert("R1".into(), true);
        assert_eq!(dev.montagem.get("R1"), Some(&true));
        assert!(dev.undo_pcb(d.path()));
        assert!(dev.montagem.get("R1").copied().unwrap_or(false) == false);
    }

    #[test]
    fn modelos_de_projeto_criam_componentes_e_redes() {
        assert!(template_schematic(0).comps.is_empty());
        for kind in [1u8, 2, 3] {
            let s = template_schematic(kind);
            assert!(!s.comps.is_empty(), "modelo {kind} sem componentes");
            assert!(!s.wires.is_empty(), "modelo {kind} sem fios");
            assert!(!s.netlist().nets.is_empty(), "modelo {kind} sem redes");
        }
    }

    #[test]
    fn bancada_divide_paineis_sem_sobreposicao() {
        let body = egui::Rect::from_min_max(egui::pos2(10.0, 20.0), egui::pos2(1010.0, 620.0));
        let (a, b, c) = split_panes(body);
        assert!(!a.intersects(b), "{a:?} {b:?}");
        assert!(!a.intersects(c), "{a:?} {c:?}");
        assert!(!b.intersects(c), "{b:?} {c:?}");
        assert!(a.width() > 300.0 && b.width() > 300.0 && c.width() > 900.0);
        assert!(c.top() > a.bottom() && b.top() == a.top());
        assert!(body.contains_rect(a) && body.contains_rect(b) && body.contains_rect(c));
    }

    #[test]
    fn visualizador_gerber_carrega_pacote_e_confere() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        fab::write_fab_package(d.path(), &dev.pcb, &dev.pcb.name, 0, 0).unwrap();
        dev.open_gerber(d.path());
        assert!(dev.gerber_open);
        assert_eq!(dev.gerber_layers.len(), 7);
        assert!(
            dev.gerber_layers.iter().any(|l| l.kind() == "silk_top")
                && dev.gerber_layers.iter().any(|l| l.kind() == "silk_bottom")
        );
        assert!(dev.gerber_visible.iter().all(|v| *v));
        assert!(dev.gerber_verify.is_some(), "{:?}", dev.gerber_msg);
        dev.pcb_palette_query = "gerber".into();
        assert!(dev
            .palette_items()
            .iter()
            .any(|i| matches!(i.act, PalAct::Gerber)));
    }

    fn test_palette() -> Palette {
        Palette::new(&crate::config::Appearance::default())
    }

    fn key_event(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn pcb_key_dispatcher_mapeia_atalhos_globais_sem_conflito() {
        let plain = egui::Modifiers::NONE;
        let cmd = egui::Modifiers::COMMAND;
        let shift_cmd = egui::Modifiers {
            command: true,
            shift: true,
            ..Default::default()
        };
        let alt = egui::Modifiers::ALT;
        assert_eq!(
            pcb_key_action(egui::Key::K, cmd, PlacaView::Placa),
            Some(PcbKey::Palette)
        );
        assert_eq!(
            pcb_key_action(egui::Key::P, shift_cmd, PlacaView::Placa),
            Some(PcbKey::Preview)
        );
        assert_eq!(
            pcb_key_action(egui::Key::Z, cmd, PlacaView::Placa),
            Some(PcbKey::Undo)
        );
        assert_eq!(
            pcb_key_action(egui::Key::Z, shift_cmd, PlacaView::Placa),
            Some(PcbKey::Redo)
        );
        assert_eq!(
            pcb_key_action(egui::Key::S, cmd, PlacaView::Placa),
            Some(PcbKey::Save)
        );
        assert_eq!(
            pcb_key_action(egui::Key::F8, plain, PlacaView::Placa),
            Some(PcbKey::Sync)
        );
        assert_eq!(
            pcb_key_action(egui::Key::B, plain, PlacaView::Placa),
            Some(PcbKey::Library)
        );
        assert_eq!(
            pcb_key_action(egui::Key::F6, plain, PlacaView::Esquema),
            Some(PcbKey::SimToggle)
        );
        assert_eq!(pcb_key_action(egui::Key::F6, plain, PlacaView::Placa), None);
        assert_eq!(
            pcb_key_action(egui::Key::C, alt, PlacaView::Placa),
            Some(PcbKey::ChecksToggle)
        );
        assert_eq!(
            pcb_key_action(egui::Key::Backslash, cmd, PlacaView::Placa),
            Some(PcbKey::ToggleInspector)
        );
        assert_eq!(
            pcb_key_action(egui::Key::Escape, plain, PlacaView::Placa),
            Some(PcbKey::Cancel)
        );
        // Tool keys are stage-owned and never eaten by the global dispatcher.
        for key in [
            egui::Key::W,
            egui::Key::L,
            egui::Key::X,
            egui::Key::V,
            egui::Key::R,
        ] {
            assert_eq!(pcb_key_action(key, plain, PlacaView::Placa), None);
        }
    }

    #[test]
    fn esc_dois_estagios_prioriza_gesto_ferramenta_selecao_e_drawer() {
        let mut st = EscState::default();
        st.library_open = true;
        assert_eq!(pcb_esc_action(&st), EscAction::CloseLibrary);
        st.selection = true;
        assert_eq!(pcb_esc_action(&st), EscAction::ClearSelection);
        st.stage_tool_active = true;
        assert_eq!(pcb_esc_action(&st), EscAction::ToolToSelect);
        st.arm_fp = true;
        assert_eq!(pcb_esc_action(&st), EscAction::DisarmFootprint);
        st.wire_active = true;
        assert_eq!(pcb_esc_action(&st), EscAction::CancelWire);
        st.route_active = true;
        assert_eq!(pcb_esc_action(&st), EscAction::CancelRoute);
    }

    #[test]
    fn esc_cancela_rota_antes_de_ferramenta_e_selecao_e_fecha_biblioteca() {
        let ctx = egui::Context::default();
        let mut dev = Dev::default();
        dev.library_open = true;
        dev.sel_fp = Some(0);
        let base = dev.snap();
        dev.remember_pcb_label("rotear trilha");
        dev.route_base = Some(Box::new(base));
        dev.route_start = Some((10.0, 10.0));
        dev.pcb.tracks.push(Track {
            a: (10.0, 10.0),
            b: (20.0, 10.0),
            width: 0.25,
            layer: Layer::Top,
            net: "x".into(),
        });
        let tracks = dev.pcb.tracks.len();
        dev.pcb_cancel_esc(&ctx);
        assert!(dev.route_start.is_none(), "Esc cancela a rota");
        assert_eq!(dev.pcb.tracks.len(), tracks - 1, "snapshot restaurado");
        assert!(dev.library_open, "biblioteca não fechou no primeiro Esc");
        assert!(dev.sel_fp.is_some(), "seleção preservada no primeiro Esc");
        dev.pcb_cancel_esc(&ctx);
        assert!(dev.sel_fp.is_none(), "segundo Esc limpa a seleção");
        assert!(dev.library_open);
        dev.pcb_cancel_esc(&ctx);
        assert!(!dev.library_open, "só o terceiro Esc fecha a biblioteca");
        // Library alone closes on the first Esc.
        dev.library_open = true;
        dev.pcb_cancel_esc(&ctx);
        assert!(!dev.library_open);
    }

    #[test]
    fn esc_pelo_teclado_cancela_rota_e_nao_dispara_com_texto_focado() {
        let root = Path::new(".");
        let p = test_palette();
        let ctx = egui::Context::default();
        let mut dev = Dev::default();
        let base = dev.snap();
        dev.remember_pcb_label("rotear trilha");
        dev.route_base = Some(Box::new(base));
        dev.route_start = Some((10.0, 10.0));
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
            ..Default::default()
        };
        raw.events
            .push(key_event(egui::Key::Escape, egui::Modifiers::NONE));
        let _ = crate::testutil::run_ui(&ctx, raw, |ui| {
            dev.handle_pcb_keys(ui, root, p);
        });
        assert!(
            dev.route_start.is_none(),
            "Esc vindo do teclado cancela a rota"
        );

        // With a focused text field, the same Esc does not trigger shortcuts.
        let mut dev = Dev::default();
        let base = dev.snap();
        dev.remember_pcb_label("rotear trilha");
        dev.route_base = Some(Box::new(base));
        dev.route_start = Some((10.0, 10.0));
        let id = egui::Id::unique("pcb-test-text-field");
        let mut text = String::new();
        let filter = egui::EventFilter {
            escape: true,
            ..Default::default()
        };
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
            ..Default::default()
        };
        // Duas passagens para o campo ganhar foco e registrar o filtro de
        // eventos (escape=true) no FocusWidget antes do Esc chegar.
        for _ in 0..2 {
            let _ = crate::testutil::run_ui(&ctx, raw.clone(), |ui| {
                ui.memory_mut(|m| m.request_focus(id));
                ui.put(
                    Rect::from_min_size(Pos2::ZERO, egui::vec2(140.0, 24.0)),
                    egui::TextEdit::singleline(&mut text)
                        .id(id)
                        .event_filter(filter),
                );
            });
        }
        raw.events
            .push(key_event(egui::Key::Escape, egui::Modifiers::NONE));
        let _ = crate::testutil::run_ui(&ctx, raw, |ui| {
            ui.put(
                Rect::from_min_size(Pos2::ZERO, egui::vec2(140.0, 24.0)),
                egui::TextEdit::singleline(&mut text)
                    .id(id)
                    .event_filter(filter),
            );
            dev.handle_pcb_keys(ui, root, p);
        });
        assert!(dev.route_start.is_some(), "texto focado recebe Esc normal");
    }

    #[test]
    fn fio_alcanca_pino_de_fonte_fora_da_grade() {
        let mut s = Schematic::default();
        let v = s.add(Symbol::Source, 30.0, 30.0);
        let r = s.add(Symbol::Resistor, 45.0, 30.0);
        let scale = 4.0_f32;
        // Source pins are at y=24 and y=36 (not multiples of the 2.5 mm grid).
        let (a, pin_a) = snap_sch_point(&s, 30.4, 24.3, scale, false);
        let (b, pin_b) = snap_sch_point(&s, 40.5, 29.8, scale, false);
        assert!(pin_a.is_some() && pin_b.is_some());
        assert_eq!(a, (30.0, 24.0));
        assert_eq!(b, (40.0, 30.0));
        for w in route45(a, b).windows(2) {
            if dist2(w[0], w[1]) > 1e-4 {
                s.wires.push(Wire { a: w[0], b: w[1] });
            }
        }
        let pins = s.pin_nets();
        let va = pins[&(s.comps[v].reference.clone(), 1)].clone();
        let ra = pins[&(s.comps[r].reference.clone(), 1)].clone();
        assert_eq!(va, ra, "fio ligado ao pino elétrico fora da grade");
        // Plain grid snaps to 2.5 and Shift disables the magnet.
        let (grid, pin) = snap_sch_point(&s, 30.4, 24.3, scale, true);
        assert!(pin.is_none());
        assert_eq!(grid, (30.0, 25.0));
    }

    #[test]
    fn pin_snap_prefere_pino_mais_proximo_e_hit_escala_em_pixels() {
        let mut s = Schematic::default();
        let _a = s.add(Symbol::Source, 30.0, 30.0);
        let _b = s.add(Symbol::Source, 60.0, 30.0);
        let snap = pin_snap(&s, 30.2, 24.1, 1.0).unwrap();
        assert_eq!((snap.comp, snap.pin), (0, 1));
        // Pixel tolerance does not grow in world metres with zoom.
        let c = &s.comps[0];
        let tol_zoomed_in = 20.0 / 10.0;
        let tol_zoomed_out = 20.0 / 2.0;
        assert!(sch_hit_comp_tol(&s, c.x + 5.0, c.y, tol_zoomed_in).is_none());
        assert!(sch_hit_comp_tol(&s, c.x + 5.0, c.y, tol_zoomed_out).is_some());
    }

    #[test]
    fn arrastar_vazio_nao_move_pegada_selecionada_e_del_nao_remove_pad() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        dev.recompute_checks();
        let fp = dev.pcb.footprints.get(0).cloned().unwrap();
        let pad = fp.pads.get(0).cloned().unwrap();
        let (px, py) = fp.pad_world(&pad);
        let pads_before = dev.pcb.footprints[0].pads.len();
        let fps_before = dev.pcb.footprints.len();
        dev.sel_fp = Some(0);
        dev.sel_pad = Some((0, 0));
        // A far empty point has no candidates; selection alone never starts a drag.
        let far = (dev.pcb.width - 1.0, dev.pcb.height - 1.0);
        assert!(board_candidates(&dev.pcb, far, 0.5, true, true).is_empty());
        // On the pad the candidate list prefers the pad (then its footprint).
        let cands = board_candidates(&dev.pcb, (px, py), 0.2, true, true);
        assert_eq!(cands.first().copied(), Some(BoardPick::Pad(0, 0)));
        assert!(cands.contains(&BoardPick::Fp(0)));
        // Del on a pad is refused (no silent pad/footprint deletion).
        dev.delete_board_selection(d.path());
        assert_eq!(dev.pcb.footprints.len(), fps_before);
        assert_eq!(dev.pcb.footprints[0].pads.len(), pads_before);
        assert!(dev.sel_pad.is_some());
        // Without the pad selected, Del removes the footprint with undo.
        dev.sel_pad = None;
        dev.delete_board_selection(d.path());
        assert_eq!(dev.pcb.footprints.len(), fps_before - 1);
        assert!(dev.undo_pcb(d.path()));
        assert_eq!(dev.pcb.footprints.len(), fps_before);
    }

    #[test]
    fn candidato_alterna_no_mesmo_ponto_e_grade_e_1_25() {
        assert_eq!(BOARD_GRID, 1.25);
        assert!((board_snap(2.0, false) - 2.5).abs() < 1e-6);
        assert!((board_snap(2.0, true) - 2.0).abs() < 1e-6);
        let cands = [BoardPick::Pad(0, 0), BoardPick::Fp(0)];
        assert_eq!(cycle_index(&cands, None), 0);
        assert_eq!(cycle_index(&cands, Some(BoardPick::Pad(0, 0))), 1);
        assert_eq!(cycle_index(&cands, Some(BoardPick::Fp(0))), 0);
        assert_eq!(
            cycle_index(&[BoardPick::Via(1)], Some(BoardPick::Via(1))),
            0
        );
    }

    #[test]
    fn marquee_esq_dir_contem_dir_esq_toca() {
        let boxr = (0.0, 0.0, 10.0, 10.0);
        let inside = (2.0, 2.0, 8.0, 8.0);
        let crossing = (5.0, 5.0, 12.0, 12.0);
        let outside = (20.0, 20.0, 30.0, 30.0);
        assert!(marquee_matches(inside, boxr, true));
        assert!(!marquee_matches(crossing, boxr, true));
        assert!(marquee_matches(crossing, boxr, false));
        assert!(!marquee_matches(outside, boxr, false));
    }

    #[test]
    fn del_com_multisselecao_nao_apaga_pad() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        let fps = dev.pcb.footprints.len();
        assert!(fps >= 2);
        dev.sel_fps = [0usize, 1].into_iter().collect();
        dev.sel_pad = Some((0, 0));
        dev.delete_board_selection(d.path());
        assert_eq!(dev.pcb.footprints.len(), fps, "pad selecionado protege");
        dev.sel_pad = None;
        dev.delete_board_selection(d.path());
        assert_eq!(dev.pcb.footprints.len(), fps - 2);
        assert!(dev.undo_pcb(d.path()));
        assert_eq!(dev.pcb.footprints.len(), fps);
    }

    #[test]
    fn camadas_separam_silk_de_referencias_e_persistem() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        assert!(dev.show_silk && dev.show_refs && dev.show_silk_bottom);
        dev.show_silk = false;
        dev.show_silk_bottom = false;
        dev.show_refs = true;
        assert!(dev.show_refs, "silk não controla referências");
        dev.show_refs = false;
        assert!(!dev.show_silk && !dev.show_refs);
        dev.mark_prefs_dirty();
        dev.flush_pcb_prefs(d.path(), true);
        let mut back = Dev::default();
        back.refresh(d.path());
        assert!(!back.show_silk);
        assert!(!back.show_silk_bottom);
        assert!(!back.show_refs);
    }

    #[test]
    fn folha_responsiva_cabe_em_640x400_e_lista_14_arquivos_com_silk() {
        let r640 = Rect::from_min_size(Pos2::ZERO, egui::vec2(640.0, 400.0));
        assert_eq!(
            sheet_rect(r640, [820.0, 650.0], [300.0, 220.0]),
            [608.0, 368.0]
        );
        let r1280 = Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 820.0));
        assert_eq!(
            sheet_rect(r1280, [820.0, 650.0], [300.0, 220.0]),
            [820.0, 650.0]
        );
        let rbig = Rect::from_min_size(Pos2::ZERO, egui::vec2(2940.0, 1836.0));
        assert_eq!(
            sheet_rect(rbig, [560.0, 430.0], [300.0, 220.0]),
            [560.0, 430.0]
        );
        let dev = Dev::default();
        let slug = techne_core::techne::slug(&dev.pcb.name);
        let files = fab_file_list(&dev.pcb, &slug);
        assert_eq!(files.len(), 14, "{files:?}");
        assert!(files.iter().any(|f| f == "F_SilkS.gbr"));
        assert!(files.iter().any(|f| f == "B_SilkS.gbr"));
        let desc = fab_output_description(&dev.pcb, &slug);
        assert!(
            desc.contains("F.SilkS") && desc.contains("B.SilkS"),
            "{desc}"
        );
        assert!(desc.contains("14 arquivos"), "{desc}");
    }

    #[test]
    fn import_com_backup_falho_mantem_folha_e_erro_inline() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("Dev")).unwrap();
        // A regular file where the backup directory should be makes backup fail.
        std::fs::write(d.path().join("Dev/backups"), "bloqueado").unwrap();
        let mut dev = Dev::default();
        let pcb = dev.pcb.clone();
        let report = kicad::ImportReport {
            footprints: 0,
            pads: 0,
            tracks: 0,
            vias: 0,
            nets: 0,
            outline: String::new(),
            preserved: Vec::new(),
            unsupported: Vec::new(),
            warnings: Vec::new(),
        };
        dev.import_preview = Some((pcb.clone(), report, "teste.kicad_pcb".into()));
        let report2 = kicad::ImportReport {
            footprints: 0,
            pads: 0,
            tracks: 0,
            vias: 0,
            nets: 0,
            outline: String::new(),
            preserved: Vec::new(),
            unsupported: Vec::new(),
            warnings: Vec::new(),
        };
        dev.apply_import(d.path(), pcb, report2, "teste.kicad_pcb");
        assert!(dev.import_preview.is_some(), "folha continua aberta");
        assert_eq!(dev.pcb.name, "placa", "placa antiga intacta");
        assert!(
            dev.sheet_msg
                .as_ref()
                .is_some_and(|(m, err)| *err && m.contains("backup")),
            "{:?}",
            dev.sheet_msg
        );
    }

    #[test]
    fn undo_restaura_biblioteca_e_pcb_sujo_pede_salvar() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        assert!(!dev.has_unsaved_work());
        dev.pcb_touch();
        assert!(
            dev.has_unsaved_work(),
            "PCB sujo conta como trabalho não salvo"
        );
        assert!(dev.pcb_save_now(d.path()));
        assert!(!dev.has_unsaved_work());

        let before = dev.user_library.clone();
        dev.remember_pcb_label("importar biblioteca");
        dev.user_library
            .add_footprint(board_lib::CustomFootprint {
                name: "MINHA-UNDO".into(),
                prefix: "J".into(),
                tags: "teste".into(),
                pads: vec![board_lib::PadSpec {
                    x: 0.0,
                    y: 0.0,
                    w: 1.0,
                    h: 1.0,
                    round: false,
                }],
            })
            .unwrap();
        assert!(board_lib::find_footprint(&dev.user_library, "MINHA-UNDO").is_some());
        assert!(dev.undo_pcb(d.path()));
        assert_eq!(dev.user_library, before, "undo restaura a biblioteca");
        assert!(board_lib::find_footprint(&dev.user_library, "MINHA-UNDO").is_none());
        assert!(dev.redo_pcb(d.path()));
        assert!(board_lib::find_footprint(&dev.user_library, "MINHA-UNDO").is_some());
    }

    #[test]
    fn marcar_soldado_e_desfazer_com_undo() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        dev.montage_toggle(d.path(), "R1");
        assert_eq!(dev.montagem.get("R1"), Some(&true));
        assert!(dev.undo_pcb(d.path()));
        assert!(dev.montagem.get("R1").copied().unwrap_or(false) == false);
        assert!(dev.redo_pcb(d.path()));
        assert_eq!(dev.montagem.get("R1"), Some(&true));
        dev.montage_reset(d.path());
        assert!(dev.montagem.is_empty());
        assert!(dev.undo_pcb(d.path()));
        assert_eq!(dev.montagem.get("R1"), Some(&true));
    }

    #[test]
    fn prefs_nao_gravam_por_tique() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        let path = d.path().join("Dev/preferencias-pcb.json");
        dev.track_width = 0.5;
        dev.mark_prefs_dirty();
        assert!(!path.exists(), "tique não grava na hora");
        dev.flush_pcb_prefs(d.path(), false);
        assert!(!path.exists(), "debounce ainda não venceu");
        dev.flush_pcb_prefs(d.path(), true);
        assert!(path.exists(), "flush grava ao soltar/sair");
        assert!(!dev.prefs_dirty);
        let raw: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw["track_width"].as_f64(), Some(0.5));
    }

    #[test]
    fn board_health_concorda_com_topo_preflight_e_avisa_relatorio_velho() {
        fn health_of(dev: &Dev) -> board_drc::BoardHealth {
            board_drc::board_health(
                &dev.pcb,
                &dev.erc_report,
                &dev.drc_report,
                &dev.parity_report,
                dev.checks_stale,
                dev.sch_dirty,
            )
        }
        let mut dev = Dev::default();
        dev.recompute_checks();
        let h = health_of(&dev);
        let items = fab::preflight_with(&dev.pcb, h.errors, h.open_connections, h.stale);
        assert_eq!(items[0].label, "DRC");
        assert_eq!(items[0].ok, h.errors == 0);
        assert_eq!(items[1].ok, h.open_connections == 0);
        if h.errors == 0 {
            assert!(items[0].detail.contains("sem erros de verificação"));
        } else {
            assert!(
                items[0].detail.contains("erro(s) de verificação"),
                "{:?}",
                items[0]
            );
        }
        // Off/exclusion on conexoes_abertas agrees across health and preflight.
        dev.drc_rules
            .severity
            .insert("conexoes_abertas".into(), RuleSeverity::Off);
        dev.recompute_checks();
        let h2 = health_of(&dev);
        assert_eq!(h2.open_connections, 0);
        let items2 = fab::preflight_with(&dev.pcb, h2.errors, h2.open_connections, h2.stale);
        assert!(items2[1].ok, "{items2:?}");
        // The visual airwires count can still exist, displayed separately.
        assert!(dev.board_airwires().len() > 0);
        // A stale report is flagged instead of trusting old counts.
        let stale = fab::preflight_with(&dev.pcb, 0, 0, true);
        assert!(!stale[0].ok);
        assert!(stale[0].detail.contains("desatualizada"), "{stale:?}");
    }

    #[test]
    fn pacote_gerber_desatualizado_gera_aviso() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        let slug = techne_core::techne::slug(&dev.pcb.name);
        fab::write_fab_package(d.path(), &dev.pcb, &dev.pcb.name, 0, 0).unwrap();
        assert!(package_matches_pcb(d.path(), &dev.pcb, &slug));
        dev.open_gerber(d.path());
        assert!(!dev.gerber_stale);
        dev.pcb.tracks.push(Track {
            a: (1.0, 1.0),
            b: (5.0, 1.0),
            width: 0.25,
            layer: Layer::Top,
            net: String::new(),
        });
        assert!(!package_matches_pcb(d.path(), &dev.pcb, &slug));
        dev.open_gerber(d.path());
        assert!(dev.gerber_stale, "pacote antigo avisa");
    }

    #[test]
    fn paleta_ranqueia_exato_antes_de_substring_e_normaliza_acentos() {
        let exact = palette_score("fabricar", "fabricar", "pré-voo").unwrap();
        let prefix = palette_score("fabricar", "fabricar pacote", "x").unwrap();
        let substring = palette_score("fabricar", "ver fabricar", "x").unwrap();
        let subseq = palette_score("fabricar", "f a b r i c a r", "x").unwrap();
        assert!(exact < prefix && prefix < substring && substring < subseq);
        assert!(palette_score("pre-visualizacao", "pré-visualização da placa", "").is_some());
        let mut dev = Dev::default();
        dev.pcb_palette_query = "fabricar".into();
        let items = dev.palette_items();
        assert_eq!(items.first().map(|i| i.title.as_str()), Some("fabricar"));

        dev.pcb_palette_query = "R1".into();
        let items = dev.palette_items();
        assert!(
            matches!(items.first().map(|i| &i.act), Some(PalAct::Fp(_))),
            "peça vem antes de comandos: {:?}",
            items.iter().take(5).map(|i| &i.title).collect::<Vec<_>>()
        );
        dev.pcb_palette_query = "pre-visualizacao".into();
        assert!(dev
            .palette_items()
            .iter()
            .any(|i| matches!(i.act, PalAct::Preview)));
    }

    #[test]
    fn paleta_calcula_uma_vez_por_quadro() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        dev.pcb_palette_open = true;
        dev.pcb_palette_query = "fabricar".into();
        let p = test_palette();
        let ctx = egui::Context::default();
        PALETTE_EVALS.with(|c| c.set(0));
        let _ = crate::testutil::run_pass(
            &ctx,
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))),
                ..Default::default()
            },
            |ctx| {
                dev.palette_window(ctx, d.path(), p);
            },
        );
        assert_eq!(
            PALETTE_EVALS.with(|c| c.get()),
            1,
            "palette_items avaliado uma vez por quadro"
        );
    }

    #[test]
    fn inspetor_largura_clampa_e_persiste() {
        assert_eq!(clamp_inspector_w(100.0), 260.0);
        assert_eq!(clamp_inspector_w(999.0), 420.0);
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        dev.inspector_w = 380.0;
        dev.inspector_open = false;
        dev.mark_prefs_dirty();
        dev.flush_pcb_prefs(d.path(), true);
        let mut back = Dev::default();
        back.refresh(d.path());
        assert!((back.inspector_w - 380.0).abs() < 0.01);
        assert!(!back.inspector_open);
    }

    #[test]
    fn preview_nao_reexporta_placa_sem_mudanca() {
        let mut dev = Dev::default();
        let first = dev.preview_board_text();
        assert!(first.contains("(kicad_pcb"), "{first}");
        dev.preview_text = "SENTINELA".into();
        assert_eq!(dev.preview_board_text(), "SENTINELA");
        dev.bump_pcb_rev();
        let fresh = dev.preview_board_text();
        assert!(fresh.contains("(kicad_pcb"), "{fresh}");
    }

    impl PalItem {
        fn act_as_net(&self) -> Option<&str> {
            match &self.act {
                PalAct::Net(n) => Some(n.as_str()),
                _ => None,
            }
        }
    }
}

#[cfg(test)]
mod prefs_tests {
    use super::*;

    #[test]
    fn preferencias_do_pcb_persistem() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        dev.track_width = 0.4;
        dev.via_size = 1.0;
        dev.via_drill = 0.5;
        dev.inspector_tab = 2;
        dev.library_recent = vec!["0805".into(), "resistor".into()];
        assert!(dev.pcb_save_now(d.path()));
        assert!(d.path().join("Dev/preferencias-pcb.json").is_file());
        let mut back = Dev::default();
        back.refresh(d.path());
        assert!((back.track_width - 0.4).abs() < 1e-6);
        assert!((back.via_size - 1.0).abs() < 1e-6);
        assert!((back.via_drill - 0.5).abs() < 1e-6);
        assert_eq!(back.inspector_tab, 2);
        assert_eq!(
            back.library_recent,
            vec!["0805".to_string(), "resistor".to_string()]
        );
    }

    #[test]
    fn severidade_de_regra_desliga_achado_no_painel() {
        let d = tempfile::tempdir().unwrap();
        let mut dev = Dev::default();
        dev.pcb.tracks.push(Track {
            a: (5.0, 5.0),
            b: (20.0, 5.0),
            width: 0.05,
            layer: Layer::Top,
            net: "x".into(),
        });
        dev.recompute_checks();
        assert!(dev.drc_report.count("largura_trilha") >= 1);
        dev.drc_rules
            .severity
            .insert("largura_trilha".into(), RuleSeverity::Off);
        dev.recompute_checks();
        assert_eq!(dev.drc_report.count("largura_trilha"), 0);
        assert!(!dev.drc.iter().any(|e| e.rule == "largura_trilha"));
        dev.drc_rules
            .severity
            .insert("largura_trilha".into(), RuleSeverity::Warning);
        dev.recompute_checks();
        let e = dev
            .drc_report
            .violations
            .iter()
            .find(|e| e.rule == "largura_trilha")
            .unwrap();
        assert!(!e.error, "virou aviso");
        dev.pcb_save_now(d.path());
        let mut back = Dev::default();
        back.refresh(d.path());
        assert_eq!(
            back.drc_rules.severity.get("largura_trilha"),
            Some(&RuleSeverity::Warning)
        );
    }
}

// ── vista 3D isométrica simples do palco montagem ──────────────────────────
/// Rotates a model point (mm) and returns `(screen_x, screen_y, depth)` in
/// projected units. Z is up; the board lies on z = 0 with thickness downwards.
fn project3(
    x: f32,
    y: f32,
    z: f32,
    board_w: f32,
    board_h: f32,
    yaw_deg: f32,
    pitch_deg: f32,
) -> (f32, f32, f32) {
    let yaw = yaw_deg.to_radians();
    let pitch = pitch_deg.to_radians();
    let dx = x - board_w / 2.0;
    let dy = y - board_h / 2.0;
    let xr = dx * yaw.cos() - dy * yaw.sin();
    let rotated_y = dx * yaw.sin() + dy * yaw.cos();
    let sy = rotated_y * pitch.sin() - z * pitch.cos();
    (xr, sy, rotated_y)
}

#[allow(clippy::too_many_arguments)]
fn draw_assembly_3d(
    painter: &egui::Painter,
    rect: Rect,
    pcb: &Pcb,
    montagem: &BTreeMap<String, bool>,
    selected: Option<&str>,
    show_refs: bool,
    show_top: bool,
    show_bottom: bool,
    zoom: f32,
    pan: Vec2,
    yaw: f32,
    pitch: f32,
    p: Palette,
) {
    let thickness = 1.6_f32;
    let base = (rect.width() / (pcb.width * 1.55).max(1.0))
        .min(rect.height() / (pcb.height * 1.35 + 6.0).max(1.0))
        * 0.92
        * zoom;
    let to2 = |x: f32, y: f32, z: f32| -> Pos2 {
        let (px, py, _) = project3(x, y, z, pcb.width, pcb.height, yaw, pitch);
        Pos2::new(
            rect.center().x + pan.x + px * base,
            rect.center().y + pan.y + py * base,
        )
    };
    let outline = pcb.outline_points();
    // bottom face
    let bottom: Vec<Pos2> = outline.iter().map(|q| to2(q.0, q.1, -thickness)).collect();
    painter.add(egui::Shape::convex_polygon(
        bottom,
        Color32::from_rgb(0x09, 0x27, 0x1e),
        Stroke::new(0.8_f32, p.border),
    ));
    // slab sides
    for i in 0..outline.len() {
        let j = (i + 1) % outline.len();
        let quad = vec![
            to2(outline[i].0, outline[i].1, 0.0),
            to2(outline[j].0, outline[j].1, 0.0),
            to2(outline[j].0, outline[j].1, -thickness),
            to2(outline[i].0, outline[i].1, -thickness),
        ];
        painter.add(egui::Shape::convex_polygon(
            quad,
            Color32::from_rgb(0x0c, 0x30, 0x24),
            Stroke::new(0.6_f32, Color32::from_rgb(0x1a, 0x45, 0x36)),
        ));
    }
    // top face
    let top: Vec<Pos2> = outline.iter().map(|q| to2(q.0, q.1, 0.0)).collect();
    painter.add(egui::Shape::convex_polygon(
        top,
        board_bg(),
        Stroke::new(1.2_f32, canvas_selected()),
    ));
    // copper on both faces (visible layers only)
    for t in &pcb.tracks {
        let (z, col) = match t.layer {
            Layer::Top if show_top => (0.05, copper_top()),
            Layer::Bottom if show_bottom => (-thickness - 0.05, copper_bottom()),
            _ => continue,
        };
        let a = to2(t.a.0, t.a.1, z);
        let b = to2(t.b.0, t.b.1, z);
        painter.line_segment([a, b], Stroke::new((t.width * base).max(1.2), col));
    }
    for v in pcb.vias.iter().filter(|_| show_top || show_bottom) {
        let outer: Vec<Pos2> = (0..12)
            .map(|k| {
                let a = k as f32 / 12.0 * std::f32::consts::TAU;
                to2(
                    v.x + v.size / 2.0 * a.cos(),
                    v.y + v.size / 2.0 * a.sin(),
                    0.07,
                )
            })
            .collect();
        painter.add(egui::Shape::convex_polygon(
            outer,
            pad_color(),
            Stroke::new(0.5_f32, p.text),
        ));
        let hole: Vec<Pos2> = (0..10)
            .map(|k| {
                let a = k as f32 / 10.0 * std::f32::consts::TAU;
                to2(
                    v.x + v.drill / 2.0 * a.cos(),
                    v.y + v.drill / 2.0 * a.sin(),
                    0.075,
                )
            })
            .collect();
        painter.add(egui::Shape::convex_polygon(
            hole,
            canvas_dark(),
            Stroke::NONE,
        ));
    }
    // pads (top and bottom faces of the slab)
    for f in &pcb.footprints {
        let bottom_side = pcb.footprint_side(&f.reference) == Layer::Bottom;
        if (bottom_side && !show_bottom) || (!bottom_side && !show_top) {
            continue;
        }
        let z = if bottom_side { -thickness - 0.06 } else { 0.06 };
        let hot = selected == Some(f.reference.as_str());
        let col = if bottom_side {
            pad_bottom_color()
        } else {
            pad_color()
        };
        let stroke = if hot {
            Stroke::new(1.2_f32, canvas_selected())
        } else {
            Stroke::new(0.4_f32, p.text)
        };
        for pad in &f.pads {
            if pad.round {
                let (cx, cy) = f.pad_world(pad);
                let r = pad.w.min(pad.h) / 2.0;
                let pts: Vec<Pos2> = (0..10)
                    .map(|k| {
                        let a = k as f32 / 10.0 * std::f32::consts::TAU;
                        to2(cx + r * a.cos(), cy + r * a.sin(), z)
                    })
                    .collect();
                painter.add(egui::Shape::convex_polygon(pts, col, stroke));
            } else {
                let corners = pad_corners(f, pad);
                let pts: Vec<Pos2> = corners.iter().map(|q| to2(q.0, q.1, z)).collect();
                painter.add(egui::Shape::convex_polygon(pts, col, stroke));
            }
        }
    }
    // component bodies, far to near
    let mut bodies: Vec<(usize, f32)> = pcb
        .footprints
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let (_, _, depth) = project3(f.x, f.y, 0.8, pcb.width, pcb.height, yaw, pitch);
            (i, depth)
        })
        .collect();
    bodies.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    for (i, _) in bodies {
        let f = &pcb.footprints[i];
        let bottom_side = pcb.footprint_side(&f.reference) == Layer::Bottom;
        let mut x0 = f32::MAX;
        let mut y0 = f32::MAX;
        let mut x1 = f32::MIN;
        let mut y1 = f32::MIN;
        for pad in &f.pads {
            let (wx, wy) = f.pad_world(pad);
            let hw = pad.w.max(pad.h) / 2.0;
            x0 = x0.min(wx - hw);
            y0 = y0.min(wy - hw);
            x1 = x1.max(wx + hw);
            y1 = y1.max(wy + hw);
        }
        if f.pads.is_empty() {
            x0 = f.x - 1.5;
            y0 = f.y - 1.5;
            x1 = f.x + 1.5;
            y1 = f.y + 1.5;
        }
        let cx = (x0 + x1) / 2.0;
        let cy = (y0 + y1) / 2.0;
        if x1 - x0 < 2.5 {
            x0 = cx - 1.25;
            x1 = cx + 1.25;
        }
        if y1 - y0 < 2.0 {
            y0 = cy - 1.0;
            y1 = cy + 1.0;
        }
        let (z0, z1) = if bottom_side {
            (-thickness - 0.15, -thickness - 1.45)
        } else {
            (0.15, 1.45)
        };
        let hot = selected == Some(f.reference.as_str());
        let soldado = montagem.get(&f.reference).copied().unwrap_or(false);
        let top_fill = if hot {
            Color32::from_rgb(0x5c, 0x4c, 0x22)
        } else if soldado {
            Color32::from_rgb(0x1f, 0x4a, 0x38)
        } else if bottom_side {
            Color32::from_rgb(0x33, 0x38, 0x3d)
        } else {
            Color32::from_rgb(0x25, 0x2c, 0x30)
        };
        let side_fill = if hot {
            Color32::from_rgb(0x3a, 0x31, 0x1a)
        } else if bottom_side {
            Color32::from_rgb(0x23, 0x26, 0x2a)
        } else {
            Color32::from_rgb(0x1a, 0x21, 0x25)
        };
        let edge = if hot {
            Stroke::new(1.8_f32, canvas_selected())
        } else if soldado {
            Stroke::new(1.1_f32, canvas_ok())
        } else {
            Stroke::new(
                0.8_f32,
                Color32::from_rgba_unmultiplied(0xb8, 0xc2, 0xb4, 150),
            )
        };
        let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
        for e in 0..4 {
            let j = (e + 1) % 4;
            let quad = vec![
                to2(corners[e].0, corners[e].1, z1),
                to2(corners[j].0, corners[j].1, z1),
                to2(corners[j].0, corners[j].1, z0),
                to2(corners[e].0, corners[e].1, z0),
            ];
            painter.add(egui::Shape::convex_polygon(
                quad,
                side_fill,
                Stroke::new(0.5_f32, p.border),
            ));
        }
        let top_pts: Vec<Pos2> = corners.iter().map(|q| to2(q.0, q.1, z1)).collect();
        painter.add(egui::Shape::convex_polygon(top_pts, top_fill, edge));
        if show_refs {
            let tc = to2(cx, cy, z1 + 0.05);
            painter.text(
                tc + Vec2::new(0.0, -2.0),
                Align2::CENTER_BOTTOM,
                &f.reference,
                FontId::proportional(8.5),
                if hot {
                    canvas_selected()
                } else if soldado {
                    canvas_ok()
                } else {
                    canvas_ref()
                },
            );
        }
        if soldado {
            let tc = to2(cx, cy, z1 + 0.05);
            painter.text(
                tc + Vec2::new(0.0, 2.0),
                Align2::CENTER_TOP,
                "✓",
                FontId::proportional(8.0),
                canvas_ok(),
            );
        }
    }
}

#[cfg(test)]
mod iso_tests {
    use super::*;

    #[test]
    fn projecao_isometrica_sobe_com_z_e_gira_com_yaw() {
        let a = project3(20.0, 10.0, 0.0, 100.0, 80.0, -35.0, 38.0);
        let b = project3(20.0, 10.0, 5.0, 100.0, 80.0, -35.0, 38.0);
        assert!(b.1 < a.1, "z maior sobe na tela: {a:?} {b:?}");
        assert_eq!(a.2, b.2);
        let c = project3(20.0, 10.0, 0.0, 100.0, 80.0, 25.0, 38.0);
        assert!((c.0 - a.0).abs() > 1.0, "yaw gira em torno de z");
        assert!(a.0.is_finite() && a.1.is_finite());
    }
}
