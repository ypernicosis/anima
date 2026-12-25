// Port of KiCad 10.0.8 pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr.cpp (formatRenderCache through
// EDA_TEXT::GetRenderCache and CALLBACK_GAL) and pcbnew/pcb_textbox.cpp (GetDrawPos).

use crate::font::{get_font, Glyph, Metrics};
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::shape_poly_set::ShapePolySet;
use crate::geom::V2;
use crate::pcb::board::Board;
use crate::pcb::footprint::Footprint;
use crate::pcb::item::Drawing;
use crate::pcb::text::{EdaText, HAlign, RenderCache, VAlign};
use crate::pcb::textbox::TextBox;
use crate::pcb::text_polygons::{attributes, draw_rotation};
use crate::pcb::text_vars::{field_shown_text, shown_text, textbox_shown_text};
use crate::pcb::textbox_geom::corners_in_sequence;
use crate::pcb::trigo::{rotate_point, EdaAngle};

use super::chain::line_chain;

fn render_cache(text: &EdaText, shown: String, draw_pos: V2, angle: EdaAngle) -> Option<RenderCache> {
    if !text.is_outline_font() {
        return None;
    }
    let font = get_font(&text.font_name, text.bold, text.italic, &[]);
    let mut glyphs = Vec::new();
    for glyph in font.get_lines_as_glyphs(&shown, draw_pos, &attributes(text, angle), &Metrics::DEFAULT) {
        let Glyph::Outline(outline) = glyph else { continue };
        let mut set = ShapePolySet::new();
        for polygon in &outline.polygons {
            let index = set.add_outline(&ShapeLineChain::from_points(&polygon.outline, true));
            for hole in &polygon.holes {
                set.add_hole(&ShapeLineChain::from_points(hole, true), index);
            }
        }
        if set.has_holes() {
            set.fracture(true);
        }
        glyphs.push((0..set.outline_count()).map(|index| vec![line_chain(set.coutline(index))]).collect());
    }
    Some(RenderCache { text: shown, angle, glyphs })
}

fn textbox_draw_pos(textbox: &TextBox) -> V2 {
    let text = &textbox.text;
    let corners = corners_in_sequence(&textbox.shape, 0, text.angle);
    let h_align = match (text.mirrored, text.h_align) {
        (true, HAlign::Left) => HAlign::Right,
        (true, HAlign::Right) => HAlign::Left,
        (_, h_align) => h_align,
    };
    let anchor = match (h_align, text.v_align) {
        (HAlign::Left, VAlign::Top) => corners[0],
        (HAlign::Center, VAlign::Top) => (corners[0] + corners[1]) / 2.0,
        (HAlign::Right, VAlign::Top) => corners[1],
        (HAlign::Left, VAlign::Center) => (corners[0] + corners[3]) / 2.0,
        (HAlign::Center, VAlign::Center) => (corners[0] + corners[1] + corners[2] + corners[3]) / 4.0,
        (HAlign::Right, VAlign::Center) => (corners[1] + corners[2]) / 2.0,
        (HAlign::Left, VAlign::Bottom) => corners[3],
        (HAlign::Center, VAlign::Bottom) => (corners[3] + corners[2]) / 2.0,
        (HAlign::Right, VAlign::Bottom) => corners[2],
    };
    let offset_x = match h_align {
        HAlign::Left => textbox.margin_left,
        HAlign::Center => 0,
        HAlign::Right => -textbox.margin_right,
    };
    let offset_y = match text.v_align {
        VAlign::Top => textbox.margin_top,
        VAlign::Center => 0,
        VAlign::Bottom => -textbox.margin_bottom,
    };
    anchor + rotate_point(V2::new(offset_x, offset_y), text.angle)
}

fn textbox_render_cache(board: &Board, footprint: Option<&Footprint>, textbox: &TextBox) -> Option<RenderCache> {
    let shown = textbox_shown_text(board, footprint, textbox, 0);
    render_cache(&textbox.text, shown, textbox_draw_pos(textbox), textbox.text.angle)
}

fn drawing_render_cache(board: &Board, footprint: Option<&Footprint>, drawing: &Drawing) -> Option<Option<RenderCache>> {
    let in_footprint = footprint.is_some();
    match drawing {
        Drawing::Text(text) => {
            let angle = draw_rotation(&text.base, in_footprint);
            Some(render_cache(&text.base, shown_text(board, footprint, text, 0), text.base.pos, angle))
        }
        Drawing::Dimension(dimension) => {
            let text = &dimension.text;
            let angle = draw_rotation(&text.base, in_footprint);
            Some(render_cache(&text.base, shown_text(board, footprint, text, 0), text.base.pos, angle))
        }
        Drawing::TextBox(textbox) => Some(textbox_render_cache(board, footprint, textbox)),
        _ => None,
    }
}

fn set_drawing_render_cache(drawing: &mut Drawing, cache: Option<RenderCache>) {
    match drawing {
        Drawing::Text(text) => text.base.render_cache = cache,
        Drawing::Dimension(dimension) => dimension.text.base.render_cache = cache,
        Drawing::TextBox(textbox) => textbox.text.render_cache = cache,
        _ => {}
    }
}

pub fn fill_footprint_render_caches(board: &Board, footprint: &mut Footprint) {
    for index in 0..footprint.fields.len() {
        let field = &footprint.fields[index];
        let angle = draw_rotation(&field.text.base, true);
        let cache = render_cache(&field.text.base, field_shown_text(board, footprint, field, 0), field.text.base.pos, angle);
        footprint.fields[index].text.base.render_cache = cache;
    }
    for index in 0..footprint.drawings.len() {
        if let Some(cache) = drawing_render_cache(board, Some(footprint), &footprint.drawings[index]) {
            set_drawing_render_cache(&mut footprint.drawings[index], cache);
        }
    }
}

pub fn fill_drawing_render_cache(board: &Board, drawing: &mut Drawing) {
    if let Some(cache) = drawing_render_cache(board, None, drawing) {
        set_drawing_render_cache(drawing, cache);
    }
}

pub fn fill_render_caches(board: &mut Board) {
    let full = board.clone();
    for drawing in &mut board.drawings {
        fill_drawing_render_cache(&full, drawing);
    }
    for footprint in &mut board.footprints {
        fill_footprint_render_caches(&full, footprint);
    }
}
