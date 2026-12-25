// Port of KiCad 10.0.8 eeschema/sch_painter.cpp: the colour, width and font helpers and the item dispatch.

use kelvin_engine::font::{self, Font};
use kelvin_engine::kiid::Kiid;
use kelvin_engine::sch::common::{Color, EdaText, FillType};
use kelvin_engine::sch::format::mils_to_iu;
use kelvin_engine::settings::color4d::Color4d;
use kelvin_engine::settings::layer_ids::*;

use super::context::SheetContext;
use super::gal::{Gal, Prim};
use super::inputs::{Connectivity, ItemState};
use super::settings::{SchRenderSettings, SchematicSettings};

pub const MIN_PEN_WIDTH: i32 = 212;

pub fn color4d(color: Color) -> Color4d {
    Color4d::new(color.r, color.g, color.b, color.a)
}

pub fn is_background_layer(layer: i32) -> bool {
    matches!(layer, LAYER_DEVICE_BACKGROUND | LAYER_NOTES_BACKGROUND | LAYER_SHAPES_BACKGROUND | LAYER_SHEET_BACKGROUND)
}

pub enum ColorKey {
    Plain,
    Line(Color4d),
    Sheet { border: Color4d, background: Color4d },
    Shape { stroke: Color4d, fill: FillType, fill_color: Color4d, rule_area: bool, symbol_child: bool },
    Label { text: Color4d, net: Color4d },
    Field(Color4d),
    TextBox { text: Color4d, fill: Color4d, symbol_child: bool },
    Text { text: Color4d, symbol_child: bool },
}

pub struct Painter<'a> {
    pub settings: &'a SchRenderSettings,
    pub schematic: &'a SchematicSettings,
    pub conn: &'a Connectivity,
    pub sheet: &'a SheetContext<'a>,
    pub dangling: &'a super::dangling::Dangling,
}

impl<'a> Painter<'a> {
    pub fn gal<'o>(&self, out: &'o mut Vec<Prim>, layer: i32, item: usize) -> Gal<'o> {
        Gal::new(out, layer, item)
    }

    pub fn state(&self, uuid: Kiid) -> ItemState {
        self.conn.state(uuid)
    }

    pub fn shadow_width(&self, for_highlight: bool) -> f64 {
        let mils = if for_highlight { self.settings.highlight_thickness_mils } else { self.settings.selection_thickness_mils };
        (self.settings.world_per_pixel * f64::from(mils)).abs() + f64::from(mils_to_iu(f64::from(mils)))
    }

    pub fn render_color(&self, key: &ColorKey, layer: i32, state: ItemState, shadows: bool, dimmed: bool, ignore_nets: bool) -> Color4d {
        let s = self.settings;
        let mut color = s.layer_color(layer);
        if !s.override_item_colors {
            match key {
                ColorKey::Plain => {}
                ColorKey::Line(c) => color = c.clone(),
                ColorKey::Sheet { border, background } => {
                    color = if is_background_layer(layer) { background.clone() } else { border.clone() };
                }
                ColorKey::Shape { stroke, fill, fill_color, rule_area, symbol_child } => {
                    if is_background_layer(layer) {
                        match fill {
                            FillType::None => {}
                            FillType::Outline => color = stroke.clone(),
                            FillType::Hatch | FillType::ReverseHatch | FillType::CrossHatch | FillType::Color => {
                                color = fill_color.clone()
                            }
                            FillType::Background => color = s.layer_color(LAYER_DEVICE_BACKGROUND),
                        }
                        if *fill != FillType::None && color == Color4d::UNSPECIFIED {
                            color = if *rule_area {
                                s.layer_color(LAYER_RULE_AREAS)
                            } else if *symbol_child {
                                s.layer_color(LAYER_DEVICE)
                            } else {
                                s.layer_color(LAYER_NOTES)
                            };
                        }
                    } else {
                        color = stroke.clone();
                    }
                }
                ColorKey::Label { text, net } => {
                    color = if *text != Color4d::UNSPECIFIED {
                        text.clone()
                    } else if ignore_nets {
                        s.layer_color(layer)
                    } else {
                        net.clone()
                    };
                }
                ColorKey::Field(c) => color = c.clone(),
                ColorKey::TextBox { text, fill, symbol_child } => {
                    if is_background_layer(layer) {
                        color = fill.clone();
                    } else if !*symbol_child || *text != Color4d::UNSPECIFIED {
                        color = text.clone();
                    }
                }
                ColorKey::Text { text, symbol_child } => {
                    if !*symbol_child || *text != Color4d::UNSPECIFIED {
                        color = text.clone();
                    }
                }
            }
        } else if is_background_layer(layer) {
            match key {
                ColorKey::Shape { fill: FillType::Color, fill_color, .. } => color = fill_color.clone(),
                ColorKey::Sheet { background, .. } => color = background.clone(),
                _ => {}
            }
        }
        if color == Color4d::UNSPECIFIED {
            color = s.layer_color(layer);
        }
        if state.brightened {
            color = s.layer_color(LAYER_BRIGHTENED);
            if shadows {
                color = if state.selected { s.layer_color(LAYER_SELECTION_SHADOWS) } else { color.with_alpha(0.15) };
            } else if is_background_layer(layer) {
                color = color.with_alpha(0.2);
            }
        } else if state.selected && shadows {
            color = s.layer_color(LAYER_SELECTION_SHADOWS);
        } else if state.selected && is_background_layer(layer) {
            color = color.with_alpha(0.5);
        }
        if s.show_disabled || (s.show_graphics_disabled && !matches!(key, ColorKey::Field(_))) {
            color = color.darkened(0.5);
        }
        if dimmed && !(state.selected && shadows) {
            let sheet_colour = s.layer_color(LAYER_SCHEMATIC_BACKGROUND);
            color.desaturate();
            color = color.mix(&sheet_colour, 0.5);
        }
        color
    }

    pub fn line_width(&self, pen: i32, state: ItemState, shadows: bool) -> f64 {
        let mut width = f64::from(pen);
        if (state.brightened || state.selected) && shadows {
            width += self.shadow_width(state.brightened);
        }
        width
    }

    pub fn effective_pen_width(&self, pen: i32, symbol_child: bool) -> i32 {
        if pen < 0 {
            0
        } else if pen == 0 {
            if symbol_child { mils_to_iu(6.0).max(MIN_PEN_WIDTH) } else { self.settings.default_pen_width.max(MIN_PEN_WIDTH) }
        } else {
            pen.max(MIN_PEN_WIDTH)
        }
    }

    pub fn font(&self, text: &EdaText) -> Font {
        let name = if text.font.is_empty() { self.settings.default_font.as_str() } else { text.font.as_str() };
        font::get_font(name, text.bold, text.italic, &[])
    }

    pub fn default_font(&self) -> Font {
        font::get_font(&self.settings.default_font, false, false, &[])
    }
}
