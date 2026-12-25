// Port of KiCad 10.0.8 eeschema/sch_painter.cpp (drawLocalPowerIcon, drawAltPinModesIcon) and eeschema/sch_symbol.cpp
// (BuildLocalPowerIconShape).

use kelvin_engine::geom::eda_angle::{EdaAngle, ANGLE_0, ANGLE_180, ANGLE_270, ANGLE_90};
use kelvin_engine::geom::trigo::rotate_point_around;
use kelvin_engine::geom::{V2, V2D};
use kelvin_engine::settings::color4d::Color4d;

use super::gal::Prim;
use super::painter::Painter;

fn round(p: V2D) -> V2 {
    p.round()
}

impl Painter<'_> {
    #[allow(clippy::too_many_arguments)]
    pub fn draw_local_power_icon(&self, out: &mut Vec<Prim>, item: usize, layer: i32, pos: V2D, size: f64, rotate: bool, color: &Color4d, shadows: bool, brightened: bool) {
        let mut line_width = size / 10.0;
        if shadows {
            line_width += self.shadow_width(brightened);
        }
        let x_right = size / 1.6180339887;
        let x_middle = x_right / 2.0;
        let bottom = round(V2D::new(x_middle, 0.0));
        let left = round(V2D::new(0.0, 2.0 * -size / 3.0));
        let right = round(V2D::new(x_right, 2.0 * -size / 3.0));
        let bottom_anchor = round(V2D::new(x_middle, -size / 4.0));
        let left_anchor1 = round(V2D::new(0.0, -size / 2.5));
        let left_anchor2 = round(V2D::new(0.0, -size * 1.15));
        let right_anchor1 = round(V2D::new(x_right, -size / 2.5));
        let right_anchor2 = round(V2D::new(x_right, -size * 1.15));
        let place = |p: V2| {
            let mut p = p;
            if rotate {
                rotate_point_around(&mut p, V2::ZERO, ANGLE_90);
            }
            V2D::from(p + round(pos))
        };
        let mut gal = self.gal(out, layer, item);
        gal.line_width = line_width;
        gal.is_stroke = true;
        gal.stroke_color = color.clone();
        gal.fill_color = color.clone();
        gal.is_fill = false;
        for [a, b, c, d] in [[bottom, bottom_anchor, left_anchor1, left], [left, left_anchor2, right_anchor2, right], [right, right_anchor1, bottom_anchor, bottom]] {
            gal.draw_curve(place(a), place(b), place(c), place(d), 0.0);
        }
        gal.is_fill = true;
        let center = place(round((V2D::from(left) + V2D::from(right)) / 2.0));
        gal.draw_circle(center, f64::from((size / 15.0) as i32));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_alt_pin_modes_icon(&self, out: &mut Vec<Prim>, item: usize, layer: i32, pos: V2D, size: f64, base_selected: bool, rotate: bool, extra_line_width: i32, color: &Color4d) {
        let turn = if rotate { ANGLE_270 } else { ANGLE_0 };
        let place = |p: V2D| {
            let (s, c) = (turn.sin(), turn.cos());
            V2D::new(pos.x + p.x * c - p.y * s, pos.y + p.x * s + p.y * c)
        };
        let mut gal = self.gal(out, layer, item);
        gal.is_fill = false;
        gal.is_stroke = true;
        gal.line_width = size / 10.0 + f64::from(extra_line_width);
        gal.stroke_color = color.clone();
        let line_y_offset = size / 4.0;
        let arrow_head = size / 8.0;
        let top = V2D::new(size / 2.0, -line_y_offset);
        let bottom = V2D::new(size / 2.0, line_y_offset);
        let mut line = |a: V2D, b: V2D| gal.draw_line(place(a), place(b));
        if base_selected {
            line(top, top - V2D::new(size, 0.0));
        } else {
            line(top, top - V2D::new(size / 2.0, 0.0));
            line(top - V2D::new(size, 0.0), top - V2D::new(size * 0.7, 0.0));
        }
        line(top, top - V2D::new(arrow_head * 1.2, arrow_head));
        line(top, top - V2D::new(arrow_head * 1.2, -arrow_head));
        line(bottom, bottom - V2D::new(size / 2.0, 0.0));
        line(bottom, bottom - V2D::new(arrow_head * 1.2, arrow_head));
        line(bottom, bottom - V2D::new(arrow_head * 1.2, -arrow_head));
        let mut arc = |center: V2D, start: EdaAngle| gal.draw_arc(place(center), line_y_offset, start + turn, -ANGLE_90);
        if !base_selected {
            arc(top - V2D::new(size, -line_y_offset), ANGLE_0);
        }
        arc(top - V2D::new(size - line_y_offset * 2.0, -line_y_offset), ANGLE_180);
    }
}
