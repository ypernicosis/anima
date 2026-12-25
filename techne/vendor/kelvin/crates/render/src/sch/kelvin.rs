use kelvin_engine::settings::builtin_color_themes::default_theme;
use kelvin_engine::settings::color4d::Color4d;
use kelvin_engine::settings::layer_ids::*;

use crate::pcb::kelvin::{oklch, oklcha};

type Lch = (f64, f64, f64);

struct Sheet {
    ground: Lch,
    wire: Lch,
    bus: Lch,
    ink: Lch,
    ink_muted: Lch,
    accent: Lch,
    error: Lch,
    warning: Lch,
    body: Lch,
    body_fill: Lch,
    quiet: Lch,
    global: Lch,
    hierarchical: Lch,
    frame: Lch,
    notes: Lch,
    private_notes: Lch,
    drawing_sheet: Lch,
    page_limits: Lch,
    hidden: Lch,
    selection_alpha: f64,
}

const COLD: Sheet = Sheet {
    ground: (0.20, 0.013, 258.0),
    wire: (0.78, 0.1, 160.0),
    bus: (0.72, 0.11, 262.0),
    ink: (0.935, 0.006, 258.0),
    ink_muted: (0.715, 0.014, 258.0),
    accent: (0.74, 0.12, 48.0),
    error: (0.7, 0.16, 22.0),
    warning: (0.82, 0.13, 82.0),
    body: (0.74, 0.025, 250.0),
    body_fill: (0.245, 0.014, 258.0),
    quiet: (0.6, 0.014, 258.0),
    global: (0.8, 0.07, 70.0),
    hierarchical: (0.78, 0.07, 300.0),
    frame: (0.62, 0.02, 258.0),
    notes: (0.72, 0.05, 230.0),
    private_notes: (0.66, 0.05, 280.0),
    drawing_sheet: (0.5, 0.015, 258.0),
    page_limits: (0.3, 0.012, 258.0),
    hidden: (0.45, 0.01, 258.0),
    selection_alpha: 0.7,
};

const PORCELAIN: Sheet = Sheet {
    ground: (0.972, 0.004, 85.0),
    wire: (0.52, 0.12, 155.0),
    bus: (0.5, 0.13, 262.0),
    ink: (0.215, 0.006, 85.0),
    ink_muted: (0.52, 0.008, 85.0),
    accent: (0.62, 0.135, 48.0),
    error: (0.55, 0.19, 25.0),
    warning: (0.62, 0.13, 70.0),
    body: (0.36, 0.02, 255.0),
    body_fill: (0.945, 0.012, 88.0),
    quiet: (0.6, 0.008, 85.0),
    global: (0.5, 0.11, 62.0),
    hierarchical: (0.5, 0.13, 300.0),
    frame: (0.5, 0.02, 255.0),
    notes: (0.5, 0.08, 240.0),
    private_notes: (0.52, 0.08, 285.0),
    drawing_sheet: (0.62, 0.006, 85.0),
    page_limits: (0.84, 0.005, 85.0),
    hidden: (0.74, 0.005, 85.0),
    selection_alpha: 0.45,
};

pub fn kelvin_sheet_theme(dark: bool) -> Vec<(i32, Color4d)> {
    let s = if dark { &COLD } else { &PORCELAIN };
    let of = |(l, c, h): Lch| oklch(l, c, h);
    let faded = |(l, c, h): Lch, alpha: f64| oklcha(l, c, h, alpha);
    let clear = Color4d::new(0.0, 0.0, 0.0, 0.0);
    let severity = if dark { 1.0 } else { 0.8 };
    let overrides = [
        (LAYER_SCHEMATIC_BACKGROUND, of(s.ground)),
        (LAYER_WIRE, of(s.wire)),
        (LAYER_JUNCTION, of(s.wire)),
        (LAYER_BUS, of(s.bus)),
        (LAYER_BUS_JUNCTION, of(s.bus)),
        (LAYER_NOCONNECT, of(s.bus)),
        (LAYER_DEVICE, of(s.body)),
        (LAYER_PIN, of(s.body)),
        (LAYER_DEVICE_BACKGROUND, of(s.body_fill)),
        (LAYER_PINNUM, of(s.quiet)),
        (LAYER_PINNAM, of(s.ink_muted)),
        (LAYER_REFERENCEPART, of(s.ink)),
        (LAYER_VALUEPART, of(s.ink_muted)),
        (LAYER_FIELDS, of(s.quiet)),
        (LAYER_LOCLABEL, of(s.ink)),
        (LAYER_GLOBLABEL, of(s.global)),
        (LAYER_HIERLABEL, of(s.hierarchical)),
        (LAYER_INTERSHEET_REFS, of(s.quiet)),
        (LAYER_NETCLASS_REFS, of(s.quiet)),
        (LAYER_SHEET, of(s.frame)),
        (LAYER_SHEET_BACKGROUND, clear.clone()),
        (LAYER_SHEETNAME, of(s.ink)),
        (LAYER_SHEETFILENAME, of(s.ink_muted)),
        (LAYER_SHEETLABEL, of(s.hierarchical)),
        (LAYER_SHEETFIELDS, of(s.quiet)),
        (LAYER_NOTES, of(s.notes)),
        (LAYER_PRIVATE_NOTES, of(s.private_notes)),
        (LAYER_NOTES_BACKGROUND, clear),
        (LAYER_SCHEMATIC_DRAWINGSHEET, of(s.drawing_sheet)),
        (LAYER_SCHEMATIC_PAGE_LIMITS, of(s.page_limits)),
        (LAYER_SELECTION_SHADOWS, faded(s.accent, s.selection_alpha)),
        (LAYER_BRIGHTENED, of(s.accent)),
        (LAYER_HOVERED, of(s.accent)),
        (LAYER_SCHEMATIC_ANCHOR, of(s.accent)),
        (LAYER_HIDDEN, of(s.hidden)),
        (LAYER_SCHEMATIC_AUX_ITEMS, of(s.ink_muted)),
        (LAYER_EXCLUDED_FROM_SIM, faded(s.hidden, 0.95)),
        (LAYER_ERC_ERR, faded(s.error, severity)),
        (LAYER_ERC_WARN, faded(s.warning, severity)),
        (LAYER_ERC_EXCLUSION, faded(s.quiet, 0.8)),
        (LAYER_DNP_MARKER, faded(s.error, 0.85)),
        (LAYER_RULE_AREAS, of(s.error)),
    ];
    let mut theme = default_theme();
    for (layer, color) in overrides {
        match theme.iter_mut().find(|(l, _)| *l == layer) {
            Some(entry) => entry.1 = color,
            None => theme.push((layer, color)),
        }
    }
    theme
}
