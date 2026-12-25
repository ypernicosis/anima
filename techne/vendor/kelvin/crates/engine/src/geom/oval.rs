// Port of KiCad 10.0.8 libs/kimath/src/geometry/oval.cpp and include/geometry/oval.h.

use super::eda_angle::{ANGLE_90, ANGLE_180};
use super::point_types::{PT_CENTER, PT_END, PT_MID, PT_QUADRANT, TypedPoint2I};
use super::shape_arc::ShapeArc;
use super::shape_line_chain::ShapeLineChain;
use super::shape_segment::ShapeSegment;
use super::trigo::{get_rotated, rotate_point};
use super::vector2d::V2;

pub const OVAL_CENTER: u32 = 1 << 0;
pub const OVAL_CAP_TIPS: u32 = 1 << 1;
pub const OVAL_CAP_CENTERS: u32 = 1 << 2;
pub const OVAL_SIDE_MIDPOINTS: u32 = 1 << 3;
pub const OVAL_SIDE_ENDS: u32 = 1 << 4;
pub const OVAL_CARDINAL_EXTREMES: u32 = 1 << 5;
pub const OVAL_ALL_KEY_POINTS: u32 = 0xFF;

pub fn convert_to_chain(oval: &ShapeSegment) -> ShapeLineChain {
    let seg = oval.get_seg();
    let perp = get_rotated(seg.b - seg.a, ANGLE_90).resize(oval.width() / 2);
    let mut chain = ShapeLineChain::new();
    chain.append(seg.a - perp, false);
    chain.append_arc(&ShapeArc::from_center(seg.a, seg.a - perp, ANGLE_180, 0));
    chain.append(seg.b + perp, false);
    chain.append_arc(&ShapeArc::from_center(seg.b, seg.b + perp, ANGLE_180, 0));
    chain.set_closed(true);
    chain
}

pub fn get_oval_key_points(oval: &ShapeSegment, flags: u32) -> Vec<TypedPoint2I> {
    let half_width = oval.width() / 2;
    let half_len = oval.get_total_length() / 2;
    let rotation = oval.get_angle() - ANGLE_90;
    let mut pts = Vec::new();
    if flags & OVAL_CENTER != 0 {
        pts.push(TypedPoint2I::new(V2::new(0, 0), PT_CENTER));
    }
    if flags & OVAL_SIDE_MIDPOINTS != 0 {
        pts.push(TypedPoint2I::new(V2::new(half_width, 0), PT_MID));
        pts.push(TypedPoint2I::new(V2::new(-half_width, 0), PT_MID));
    }
    if flags & OVAL_CAP_TIPS != 0 {
        let pt_type = if rotation.is_cardinal() { PT_QUADRANT } else { PT_END };
        pts.push(TypedPoint2I::new(V2::new(0, half_len), pt_type));
        pts.push(TypedPoint2I::new(V2::new(0, -half_len), pt_type));
    }
    let d_centre_to_cap_centre = half_len - half_width;
    if flags & OVAL_CAP_CENTERS != 0 {
        pts.push(TypedPoint2I::new(V2::new(0, d_centre_to_cap_centre), PT_CENTER));
        pts.push(TypedPoint2I::new(V2::new(0, -d_centre_to_cap_centre), PT_CENTER));
    }
    if flags & OVAL_SIDE_ENDS != 0 {
        for (x, y) in [
            (half_width, d_centre_to_cap_centre),
            (half_width, -d_centre_to_cap_centre),
            (-half_width, d_centre_to_cap_centre),
            (-half_width, -d_centre_to_cap_centre),
        ] {
            pts.push(TypedPoint2I::new(V2::new(x, y), PT_END));
        }
    }
    if flags & OVAL_CARDINAL_EXTREMES != 0 && !rotation.is_cardinal() {
        let cap_radial = V2::new(0, half_width);
        let mut radial_line_rotation = rotation;
        radial_line_rotation.normalize90();
        let mut cap_radial_to_x_axis = cap_radial;
        rotate_point(&mut cap_radial_to_x_axis, radial_line_rotation);
        radial_line_rotation -= ANGLE_90;
        radial_line_rotation.normalize90();
        let mut cap_radial_to_y_axis = cap_radial;
        rotate_point(&mut cap_radial_to_y_axis, radial_line_rotation);
        let cap_centre = V2::new(0, d_centre_to_cap_centre);
        let opposite_cap_centre = V2::new(0, -d_centre_to_cap_centre);
        pts.push(TypedPoint2I::new(cap_centre + cap_radial_to_y_axis, PT_QUADRANT));
        pts.push(TypedPoint2I::new(cap_centre + cap_radial_to_x_axis, PT_QUADRANT));
        pts.push(TypedPoint2I::new(opposite_cap_centre - cap_radial_to_y_axis, PT_QUADRANT));
        pts.push(TypedPoint2I::new(opposite_cap_centre - cap_radial_to_x_axis, PT_QUADRANT));
    }
    for pt in &mut pts {
        rotate_point(&mut pt.point, -rotation);
        pt.point += oval.get_center();
    }
    pts
}
