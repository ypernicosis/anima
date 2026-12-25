// Port of KiCad 10.0.8 pcbnew/router/pns_utils.h and pns_utils.cpp.

use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2};

use crate::geom::box2::Box2I;
use crate::geom::seg::Seg;
use crate::geom::shape::ShapeRef;
use crate::geom::shape_arc::ShapeArc;
use crate::geom::shape_line_chain::{Intersection, ShapeLineChain};
use crate::geom::shape_poly_set::ShapePolySet;
use crate::geom::shape_rect::ShapeRect;
use crate::geom::shape_segment::ShapeSegment;
use crate::geom::shape_simple::ShapeSimple;
use crate::geom::util::ki_round;
use crate::geom::V2;
use super::pns_item::ItemRef;
use super::pns_line::Line;

pub const HULL_MARGIN: i32 = 10;

pub fn octagonal_hull(p0: V2, size: V2, clearance: i32, chamfer: i32) -> ShapeLineChain {
    let mut s = ShapeLineChain::new();
    s.set_closed(true);
    s.append_xy(p0.x - clearance, p0.y - clearance + chamfer);
    if chamfer != 0 {
        s.append_xy(p0.x - clearance + chamfer, p0.y - clearance);
    }
    s.append_xy(p0.x + size.x + clearance - chamfer, p0.y - clearance);
    if chamfer != 0 {
        s.append_xy(p0.x + size.x + clearance, p0.y - clearance + chamfer);
    }
    s.append_xy(p0.x + size.x + clearance, p0.y + size.y + clearance - chamfer);
    if chamfer != 0 {
        s.append_xy(p0.x + size.x + clearance - chamfer, p0.y + size.y + clearance);
    }
    s.append_xy(p0.x - clearance + chamfer, p0.y + size.y + clearance);
    if chamfer != 0 {
        s.append_xy(p0.x - clearance, p0.y + size.y + clearance - chamfer);
    }
    s
}

pub fn arc_hull(arc: &ShapeArc, clearance: i32, walkaround_thickness: i32) -> ShapeLineChain {
    let cl = clearance + (walkaround_thickness + 1) / 2;

    if arc.central_angle().as_degrees() > 180.0 && arc.chord().length() < cl {
        let r = arc.radius() as i32;
        return octagonal_hull(
            arc.center() - V2::new(r, r),
            V2::new(2 * r, 2 * r),
            cl,
            (2.0 * (1.0 - FRAC_1_SQRT_2) * (r + cl) as f64) as i32,
        );
    }

    let max_error = ShapeArc::default_accuracy_for_pcb();
    let d = arc.width() / 2 + cl + max_error;
    let x = (2.0 / (1.0 + SQRT_2) * d as f64) as i32 / 2;
    let line = arc.convert_to_polyline(max_error, None);
    let mut s = ShapeLineChain::new();
    s.set_closed(true);
    let mut reverse_line = Vec::new();

    let mut seg = line.segment(0);
    let mut dir = seg.b - seg.a;
    let mut p0 = -dir.perpendicular().resize(d);
    let mut ds = -dir.perpendicular().resize(x);
    let mut pd = dir.resize(x);
    let mut dp = dir.resize(d);

    s.append(seg.a + p0 - pd, false);
    s.append(seg.a - dp + ds, false);
    s.append(seg.a - dp - ds, false);
    s.append(seg.a - p0 - pd, false);

    for i in 1..line.segment_count() {
        let pp = (line.csegment(i - 1).b - line.csegment(i - 1).a).perpendicular().resize(d);
        let pp2 = (line.csegment(i).b - line.csegment(i).a).perpendicular().resize(d);
        let mut sa_out = line.csegment(i - 1);
        let mut sa_in = line.csegment(i - 1);
        let mut sb_out = line.csegment(i);
        let mut sb_in = line.csegment(i);
        sa_out.a += pp;
        sa_out.b += pp;
        sb_out.a += pp2;
        sb_out.b += pp2;
        sa_in.a -= pp;
        sa_in.b -= pp;
        sb_in.a -= pp2;
        sb_in.b -= pp2;
        let ip_out = sa_out.intersect_lines(&sb_out);
        let ip_in = sa_in.intersect_lines(&sb_in);
        s.append(ip_out.expect("arc hull offset segments are parallel"), false);
        reverse_line.push(ip_in.expect("arc hull offset segments are parallel"));
    }

    seg = line.csegment(-1);
    dir = seg.b - seg.a;
    p0 = -dir.perpendicular().resize(d);
    ds = -dir.perpendicular().resize(x);
    pd = dir.resize(x);
    dp = dir.resize(d);
    s.append(seg.b - p0 + pd, false);
    s.append(seg.b + dp - ds, false);
    s.append(seg.b + dp + ds, false);
    s.append(seg.b + p0 + pd, false);

    for p in reverse_line.iter().rev() {
        s.append(*p, false);
    }

    if s.csegment(0).side(line.segment(0).a) < 0 {
        s.reverse()
    } else {
        s
    }
}

fn is_segment_45_degree(s: &Seg) -> bool {
    let dir = s.b - s.a;
    if dir.x.abs() <= 1 || dir.y.abs() <= 1 {
        return true;
    }
    let delta = dir.x.abs() - dir.y.abs();
    (-1..=1).contains(&delta)
}

fn sgn(val: i32) -> i32 {
    (0 < val) as i32 - (val < 0) as i32
}

pub fn segment_hull(seg: &ShapeSegment, clearance: i32, walkaround_thickness: i32) -> ShapeLineChain {
    let kink_threshold = clearance / 10;
    let mut cl = clearance + walkaround_thickness / 2;
    let d = seg.width() as f64 / 2.0 + cl as f64;
    let x = 2.0 / (1.0 + SQRT_2) * d;
    let dr = ki_round(d);
    let xr2 = ki_round(x / 2.0);
    let a = seg.get_seg().a;
    let mut b = seg.get_seg().b;
    let len = seg.get_seg().length();
    let mut w = b.x - a.x;
    let mut h = b.y - a.y;

    if a != b {
        if !is_segment_45_degree(seg.get_seg()) {
            if len <= kink_threshold && len > 0 {
                let ll = w.abs().max(h.abs());
                b = a + V2::new(sgn(w) * ll, sgn(h) * ll);
            }
        } else if len <= kink_threshold {
            let delta45 = (w.abs() - h.abs()).abs();
            if w.abs() <= 1 {
                w = 0;
                cl += 1;
            } else if h.abs() <= 1 {
                h = 0;
                cl += 1;
            } else if delta45 <= 2 {
                let new_w = sgn(w) * w.abs().max(h.abs());
                let new_h = sgn(h) * w.abs().max(h.abs());
                w = new_w;
                h = new_h;
                cl += 2;
            }
            b.x = a.x + w;
            b.y = a.y + h;
        }
    }

    if a == b {
        let xx2 = ki_round(2.0 * (1.0 - FRAC_1_SQRT_2) * d);
        return octagonal_hull(
            a - V2::new(seg.width() / 2, seg.width() / 2),
            V2::new(seg.width(), seg.width()),
            cl,
            xx2,
        );
    }

    let dir = b - a;
    let p0 = dir.perpendicular().resize(dr);
    let ds = dir.perpendicular().resize(xr2);
    let pd = dir.resize(xr2);
    let dp = dir.resize(dr);

    let mut s = ShapeLineChain::new();
    s.set_closed(true);
    s.append(b + p0 + pd, false);
    s.append(b + dp + ds, false);
    s.append(b + dp - ds, false);
    s.append(b - p0 + pd, false);
    s.append(a - p0 - pd, false);
    s.append(a - dp - ds, false);
    s.append(a - dp + ds, false);
    s.append(a + p0 - pd, false);

    if s.csegment(0).side(a) < 0 {
        s.reverse()
    } else {
        s
    }
}

fn move_diagonal(diagonal: &mut Seg, vertices: &ShapeLineChain, clearance: i32) {
    let mut dist = 0;
    vertices.nearest_point_seg(diagonal, &mut dist);
    let move_by = (diagonal.a - diagonal.b).perpendicular().resize(dist - clearance);
    diagonal.a += move_by;
    diagonal.b += move_by;
}

pub fn convex_hull(convex: &ShapeSimple, clearance: i32) -> ShapeLineChain {
    let mut bbox = convex.bbox(clearance);
    bbox.normalize();
    let (x, y, w, h) = (bbox.x(), bbox.y(), bbox.width() as i32, bbox.height() as i32);

    let topline = Seg::new(V2::new(x, y + h), V2::new(x + w, y + h));
    let rightline = Seg::new(V2::new(x + w, y + h), V2::new(x + w, y));
    let bottomline = Seg::new(V2::new(x + w, y), bbox.origin());
    let leftline = Seg::new(bbox.origin(), V2::new(x, y + h));

    let vertices = convex.vertices();

    let mut corner = bbox.origin() + V2::new(w, h);
    let mut toprightline = Seg::new(corner, corner + V2::new(h, -h));
    move_diagonal(&mut toprightline, vertices, clearance);

    corner = bbox.origin() + V2::new(w, 0);
    let mut bottomrightline = Seg::new(corner + V2::new(h, h), corner);
    move_diagonal(&mut bottomrightline, vertices, clearance);

    corner = bbox.origin();
    let mut bottomleftline = Seg::new(corner, corner + V2::new(-h, h));
    move_diagonal(&mut bottomleftline, vertices, clearance);

    corner = bbox.origin() + V2::new(0, h);
    let mut topleftline = Seg::new(corner + V2::new(-h, -h), corner);
    move_diagonal(&mut topleftline, vertices, clearance);

    let ip = |a: &Seg, b: &Seg| a.intersect_lines(b).expect("convex hull octagon sides are parallel");
    let mut octagon = ShapeLineChain::new();
    octagon.set_closed(true);
    octagon.append(ip(&leftline, &bottomleftline), false);
    octagon.append(ip(&bottomline, &bottomleftline), false);
    octagon.append(ip(&bottomline, &bottomrightline), false);
    octagon.append(ip(&rightline, &bottomrightline), false);
    octagon.append(ip(&rightline, &toprightline), false);
    octagon.append(ip(&topline, &toprightline), false);
    octagon.append(ip(&topline, &topleftline), false);
    octagon.append(ip(&leftline, &topleftline), false);
    octagon
}

pub fn approximate_segment_as_rect(seg: &ShapeSegment) -> ShapeRect {
    let delta = V2::new(seg.width() / 2, seg.width() / 2);
    let p0 = seg.get_seg().a - delta;
    let p1 = seg.get_seg().b + delta;
    ShapeRect::new(p0.x.min(p1.x), p0.y.min(p1.y), (p1.x - p0.x).abs(), (p1.y - p0.y).abs())
}

pub fn changed_area(item_a: ItemRef<'_>, item_b: ItemRef<'_>) -> Option<Box2I> {
    if let (Some(va), Some(vb)) = (item_a.as_via(), item_b.as_via()) {
        return va.changed_area(vb);
    }
    if let (Some(la), Some(lb)) = (item_a.as_line(), item_b.as_line()) {
        return la.changed_area(lb);
    }
    None
}

pub fn changed_area_lines(line_a: &Line, line_b: &Line) -> Option<Box2I> {
    line_a.changed_area(line_b)
}

pub fn hull_intersection(hull: &ShapeLineChain, line: &ShapeLineChain, ips: &mut Vec<Intersection>) {
    let mut ips_raw = Vec::new();
    if line.point_count() < 2 {
        return;
    }
    hull.intersect_chain(line, &mut ips_raw, false, None);

    for p in ips_raw.iter_mut() {
        let mut ipp = *p;
        ipp.valid = false;

        if !p.is_corner_our && !p.is_corner_their {
            ipp.valid = true;
            ips.push(ipp);
            continue;
        }

        if p.index_our >= hull.segment_count() {
            p.index_our -= hull.segment_count();
        }

        let mut d1 = Vec::with_capacity(2);
        let mut d2 = Vec::with_capacity(2);
        d1.push(hull.csegment(p.index_our));
        if p.is_corner_our {
            d1.push(hull.csegment(p.index_our - 1));
        }

        if p.is_corner_their {
            if p.index_their > 0 {
                d2.push(line.csegment(p.index_their - 1).a);
            }
            if p.index_their < line.point_count() - 1 {
                d2.push(line.csegment(p.index_their).b);
            }
        } else {
            d2.push(line.csegment(p.index_their).a);
            d2.push(line.csegment(p.index_their).b);
        }

        for s in &d1 {
            for pt in &d2 {
                if s.side(*pt) > 0 {
                    ipp.valid = true;
                }
            }
        }

        if ipp.valid {
            ips.push(ipp);
        }
    }
}

pub fn build_hull_for_primitive_shape(shape: &ShapeRef<'_>, clearance: i32, walkaround_thickness: i32) -> ShapeLineChain {
    let cl = clearance + (walkaround_thickness + 1) / 2;
    match shape {
        ShapeRef::Rect(rect) => octagonal_hull(rect.get_position(), rect.get_size(), cl, 0),
        ShapeRef::Circle(circle) => {
            let r = circle.radius();
            octagonal_hull(
                circle.center() - V2::new(r, r),
                V2::new(2 * r, 2 * r),
                cl,
                (2.0 * (1.0 - FRAC_1_SQRT_2) * (r + cl) as f64) as i32,
            )
        }
        ShapeRef::Segment(seg) => segment_hull(seg, clearance, walkaround_thickness),
        ShapeRef::Arc(arc) => arc_hull(arc, clearance, walkaround_thickness),
        ShapeRef::Simple(convex) => convex_hull(convex, cl),
        _ => ShapeLineChain::new(),
    }
}

pub fn build_hull(shape: &ShapeRef<'_>, clearance: i32, walkaround_thickness: i32) -> ShapeLineChain {
    let ShapeRef::Compound(cmpnd) = shape else {
        return build_hull_for_primitive_shape(shape, clearance, walkaround_thickness);
    };
    if cmpnd.shapes().len() == 1 {
        return build_hull_for_primitive_shape(&cmpnd.shapes()[0].as_ref(), clearance, walkaround_thickness);
    }
    let mut hull_set = ShapePolySet::new();
    for s in cmpnd.shapes() {
        hull_set.add_outline(&build_hull_for_primitive_shape(&s.as_ref(), clearance, walkaround_thickness));
    }
    hull_set.simplify();
    hull_set.coutline(0).clone()
}

