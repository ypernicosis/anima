// Port of KiCad 10.0.8 common/eda_text.cpp (EDA_TEXT::GetRenderCache) and common/callback_gal.cpp (CALLBACK_GAL::DrawGlyph, outline glyphs).
use crate::font::{get_font, Glyph, Metrics};
use crate::geom::convert_basic_shapes_to_polygon::transform_oval_to_polygon;
use crate::geom::shape::ErrorLoc;
use crate::geom::shape_line_chain::ShapeLineChain;
use crate::geom::shape_poly_set::ShapePolySet;
use crate::geom::V2;

use super::polyline::LineChain;
use super::text::EdaText;
use super::text_polygons::attributes;
use super::trigo::EdaAngle;

fn line_chain(points: &[V2]) -> LineChain {
    let mut chain = LineChain::default();
    for &point in points {
        chain.append(point);
    }
    chain.set_closed(true);
    chain
}

pub fn render_cache_polygons(text: &EdaText, shown: &str, draw_rotation: EdaAngle) -> Vec<LineChain> {
    let font = get_font(&text.font_name, text.bold, text.italic, &[]);
    let mut polygons = Vec::new();
    for glyph in font.get_lines_as_glyphs(shown, text.pos, &attributes(text, draw_rotation), &Metrics::DEFAULT) {
        let Glyph::Outline(outline_glyph) = &glyph else {
            for segment in glyph.stroke_segments() {
                let mut oval = ShapePolySet::new();
                transform_oval_to_polygon(&mut oval, segment.start, segment.end, text.stroke_width, text.stroke_width / 180, ErrorLoc::Inside, 0);
                polygons.push(line_chain(oval.coutline(0).cpoints()));
            }
            continue;
        };
        let mut set = ShapePolySet::new();
        for polygon in &outline_glyph.polygons {
            let outline = set.add_outline(&ShapeLineChain::from_points(&polygon.outline, true));
            for hole in &polygon.holes {
                set.add_hole(&ShapeLineChain::from_points(hole, true), outline);
            }
        }
        if set.has_holes() {
            set.fracture(true);
        }
        for index in 0..set.outline_count() {
            polygons.push(line_chain(set.coutline(index).cpoints()));
        }
    }
    polygons
}

#[cfg(all(test, windows))]
mod tests {
    const BOLD_MIRRORED_BAHNSCHRIFT: &str = r#"(kicad_pcb (version 20241229) (generator "pcbnew")
  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (7 "B.SilkS" user "B.Silkscreen"))
  (gr_text "Kelvin font test" (at 20 7 0) (layer "B.SilkS") (uuid "00000000-0000-0000-0000-000000000002")
    (effects (font (face "Bahnschrift") (size 2.5 2.5) (thickness 0.15) (bold yes)) (justify mirror)))
)"#;

    #[test]
    fn issue_22_bold_text_in_a_variable_font_matches_kicad_render_cache() {
        let board = crate::pcb::parse_board(BOLD_MIRRORED_BAHNSCHRIFT).unwrap();
        let saved = crate::pcb::write_board(&board);
        let cache = &saved[saved.find("(render_cache").unwrap()..];
        let points: Vec<(i64, i64)> = cache
            .split("(xy ")
            .skip(1)
            .map(|rest| {
                let mut fields = rest.split([' ', ')']).map(|field| (field.parse::<f64>().unwrap() * 1e6).round() as i64);
                (fields.next().unwrap(), fields.next().unwrap())
            })
            .collect();
        let x_sum: i64 = points.iter().map(|point| point.0).sum();
        let y_sum: i64 = points.iter().map(|point| point.1).sum();
        let x_range = (points.iter().map(|point| point.0).min().unwrap(), points.iter().map(|point| point.0).max().unwrap());
        assert_eq!((cache.matches("(polygon").count(), points.len(), x_range, x_sum, y_sum), (23, 436, (8_379_688, 31_517_576), 7_941_132_728, 3_074_471_433));
    }
}
