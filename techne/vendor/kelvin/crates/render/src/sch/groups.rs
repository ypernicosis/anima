// Port of KiCad 10.0.8 eeschema/sch_painter.cpp (draw( SCH_GROUP )) and eeschema/sch_group.cpp (ViewGetLayers): the frame
// of a group and the tab with its name. KiCad draws the frame only for a selected or an entered group; the selection
// belongs to the app, which shows the frame of a group when it is one of those and hides it otherwise.

use kelvin_engine::font::{self, Angle, TextAttributes};
use kelvin_engine::font::strings::printable_char_count;
use kelvin_engine::geom::util::ki_round;
use kelvin_engine::geom::{V2, V2D};
use kelvin_engine::sch::format::mils_to_iu;
use kelvin_engine::sch::items::Group;
use kelvin_engine::settings::layer_ids::LAYER_SCHEMATIC_ANCHOR;

use super::gal::Prim;
use super::inputs::ItemState;
use super::painter::{ColorKey, Painter};
use super::text::stroke_text;

const OUTLINE_WIDTH: f64 = 1.0;
const NAME_POINT_SIZE: i32 = 12;

impl Painter<'_> {
    pub fn draw_group(&self, out: &mut Vec<Prim>, item: usize, group: &Group, layer: i32) {
        if layer != LAYER_SCHEMATIC_ANCHOR {
            return;
        }
        let Some(bbox) = self.conn.group_boxes.get(&group.uuid) else { return };
        let color = self.render_color(&ColorKey::Plain, LAYER_SCHEMATIC_ANCHOR, ItemState::default(), false, false, false);
        let mut gal = self.gal(out, layer, item);
        gal.stroke_color = color;
        gal.line_width = OUTLINE_WIDTH * 2.0;
        let top_left = bbox.origin();
        let width = V2::new(bbox.width() as i32, 0);
        let height = V2::new(0, bbox.height() as i32);
        let at = |p: V2| V2D::from(p);
        gal.draw_line(at(top_left), at(top_left + width));
        gal.draw_line(at(top_left + width), at(top_left + width + height));
        gal.draw_line(at(top_left + width + height), at(top_left + height));
        gal.draw_line(at(top_left + height), at(top_left));
        if group.name.is_empty() {
            return;
        }
        let scaled = ki_round(self.settings.world_per_pixel * f64::from(NAME_POINT_SIZE)).abs();
        let unscaled = mils_to_iu(f64::from(NAME_POINT_SIZE));
        let text_size = (scaled + unscaled * 2) / 3;
        let text_offset = V2::new(ki_round(f64::from(width.x) / 2.0), ki_round(-f64::from(text_size) * 0.5));
        let title_height = V2::new(0, ki_round(f64::from(text_size) * 2.0));
        if i64::from(printable_char_count(&group.name)) * i64::from(text_size) >= bbox.width() {
            return;
        }
        gal.draw_line(at(top_left), at(top_left - title_height));
        gal.draw_line(at(top_left - title_height), at(top_left + width - title_height));
        gal.draw_line(at(top_left + width - title_height), at(top_left + width));
        let attrs = TextAttributes {
            italic: true,
            halign: font::HAlign::Center,
            valign: font::VAlign::Bottom,
            angle: Angle::ZERO,
            size: V2::new(text_size, text_size),
            stroke_width: kelvin_engine::font::text::pen_size_for_normal(text_size),
            ..TextAttributes::default()
        };
        let face = font::get_font("", false, false, &[]);
        stroke_text(&mut gal, &face, &group.name, top_left + text_offset, &attrs);
    }
}
