// Port of KiCad 10.0.8 libs/kimath/src/geometry/roundrect.cpp (ROUNDRECT::TransformToPolygon).

use crate::geom::roundrect::RoundRect;
use crate::geom::shape_poly_set::ShapePolySet;
use crate::geom::shape_rect::ShapeRect;
use crate::geom::V2;

use super::polyline::LineChain;
use super::shape::PolySet;

pub fn rect_to_polygon(p0: V2, width: i32, height: i32) -> PolySet {
    let (mut p0, mut w, mut h) = (p0, width, height);
    if w < 0 {
        p0.x += w;
        w = -w;
    }
    if h < 0 {
        p0.y += h;
        h = -h;
    }
    let mut outline = LineChain::default();
    outline.set_closed(true);
    if w > 0 && h > 0 {
        outline.append(p0);
        outline.append(p0 + V2 { x: w, y: 0 });
        outline.append(p0 + V2 { x: w, y: h });
        outline.append(p0 + V2 { x: 0, y: h });
    }
    outline.set_closed(true);
    vec![vec![outline]]
}

pub fn rounded_rect_to_polygon(p0: V2, width: i32, height: i32, radius: i32, max_error: i32) -> PolySet {
    if radius <= 0 {
        return rect_to_polygon(p0, width, height);
    }
    let round_rect = RoundRect::new(ShapeRect::new(p0.x, p0.y, width, height), radius, false);
    let mut set = ShapePolySet::new();
    round_rect.transform_to_polygon(&mut set, max_error);
    set.cpolygons()
        .iter()
        .map(|polygon| {
            polygon
                .iter()
                .map(|contour| {
                    let mut chain = LineChain::default();
                    for point in contour.cpoints() {
                        chain.append(*point);
                    }
                    chain.set_closed(true);
                    chain
                })
                .collect()
        })
        .collect()
}
