// Port of KiCad 10.0.8 eeschema/sch_rule_area.cpp (RefreshContainedItemsAndDirectives) and the collision tests of
// libs/kimath/src/geometry/shape_poly_set.cpp and seg.cpp that it calls.

use crate::font::outline::point_inside;
use crate::geom::V2;
use crate::sch::connectivity::items::{GraphItem, ItemType, seg_squared_distance};
use crate::sch::label::{Label, LabelKind};
use crate::sch::screen::SchItem;

pub struct RuleArea<'a> {
    pub area: &'a crate::sch::items::RuleArea,
    outline: &'a [V2],
    pub directives: Vec<&'a Label>,
}

pub fn screen_rule_areas(items: &[SchItem]) -> Vec<RuleArea<'_>> {
    items
        .iter()
        .filter_map(|item| match item {
            SchItem::RuleArea(area) => Some(area),
            _ => None,
        })
        .map(|area| {
            let outline = area.polyline.points.as_slice();
            let directives = items
                .iter()
                .filter_map(|item| match item {
                    SchItem::Label(label) if label.kind == LabelKind::Directive && collide_edge(outline, label.text.pos, 5) => Some(label),
                    _ => None,
                })
                .collect();
            RuleArea { area, outline, directives }
        })
        .collect()
}

impl RuleArea<'_> {
    pub fn contains(&self, g: &GraphItem, items: &[SchItem]) -> bool {
        match g.ty {
            ItemType::Wire | ItemType::Bus => {
                let SchItem::Line(line) = &items[g.index] else {
                    panic!("item {} of screen {} is a line", g.index, g.screen);
                };
                collide_segment(self.outline, line.start, line.end, line.stroke.width / 2)
            }
            ItemType::Pin | ItemType::Label(LabelKind::Local | LabelKind::Global | LabelKind::Hierarchical) => {
                collide_point(self.outline, g.position())
            }
            _ => false,
        }
    }

    pub fn collides_box(&self, min: V2, max: V2) -> bool {
        let corners = [min, V2 { x: max.x, y: min.y }, max, V2 { x: min.x, y: max.y }];
        corners.iter().any(|&corner| collide_point(self.outline, corner))
            || self.outline.iter().any(|p| (min.x..=max.x).contains(&p.x) && (min.y..=max.y).contains(&p.y))
            || edges(self.outline).any(|(a, b)| (0..4).any(|i| intersects(a, b, corners[i], corners[(i + 1) % 4])))
    }
}

fn edges(outline: &[V2]) -> impl Iterator<Item = (V2, V2)> + '_ {
    (0..outline.len()).map(move |i| (outline[i], outline[(i + 1) % outline.len()]))
}

fn collide_edge(outline: &[V2], point: V2, clearance: i64) -> bool {
    edges(outline).any(|(a, b)| seg_squared_distance(a, b, point) <= clearance * clearance)
}

fn collide_point(outline: &[V2], point: V2) -> bool {
    !outline.is_empty() && (point_inside(outline, point) || edges(outline).any(|(a, b)| seg_squared_distance(a, b, point) == 0))
}

fn collide_segment(outline: &[V2], start: V2, end: V2, extra: i32) -> bool {
    let distance = if point_inside(outline, start) && point_inside(outline, end) {
        0
    } else {
        edges(outline).map(|(a, b)| seg_to_seg_squared_distance(a, b, start, end)).min().unwrap_or(i64::MAX)
    };
    distance == 0 || distance < i64::from(extra) * i64::from(extra)
}

fn cross(a: (i64, i64), b: (i64, i64)) -> i64 {
    a.0 * b.1 - a.1 * b.0
}

fn diff(a: V2, b: V2) -> (i64, i64) {
    (i64::from(a.x) - i64::from(b.x), i64::from(a.y) - i64::from(b.y))
}

fn seg_to_seg_squared_distance(a: V2, b: V2, c: V2, d: V2) -> i64 {
    if a == b {
        return seg_squared_distance(c, d, a);
    }
    if c == d {
        return seg_squared_distance(a, b, c);
    }
    if intersects(a, b, c, d) {
        return 0;
    }
    [(nearest_point(c, d, a), a), (nearest_point(c, d, b), b), (nearest_point(a, b, c), c), (nearest_point(a, b, d), d)]
        .into_iter()
        .map(|(nearest, point)| {
            let (x, y) = diff(nearest, point);
            x * x + y * y
        })
        .min()
        .expect("four distances")
}

fn intersects(a: V2, b: V2, c: V2, d: V2) -> bool {
    if a.x.max(b.x) < c.x.min(d.x) || c.x.max(d.x) < a.x.min(b.x) || a.y.max(b.y) < c.y.min(d.y) || c.y.max(d.y) < a.y.min(b.y) {
        return false;
    }
    let dir1 = diff(b, a);
    let dir2 = diff(d, c);
    let offset = diff(c, a);
    let determinant = cross(dir2, dir1);
    if determinant == 0 {
        if cross(dir1, offset) != 0 {
            return false;
        }
        let (first, second) = if dir1.0.abs() >= dir1.1.abs() { ((a.x, b.x), (c.x, d.x)) } else { ((a.y, b.y), (c.y, d.y)) };
        return first.0.max(first.1) >= second.0.min(second.1) && second.0.max(second.1) >= first.0.min(first.1);
    }
    let param2 = cross(dir2, offset);
    let param1 = cross(dir1, offset);
    if determinant > 0 {
        !(param1 < 0 || param1 > determinant || param2 < 0 || param2 > determinant)
    } else {
        !(param1 > 0 || param1 < determinant || param2 > 0 || param2 < determinant)
    }
}

fn nearest_point(a: V2, b: V2, point: V2) -> V2 {
    let d = diff(b, a);
    let l_squared = d.0 * d.0 + d.1 * d.1;
    if l_squared == 0 {
        return a;
    }
    let pa = diff(point, a);
    let t = d.0 * pa.0 + d.1 * pa.1;
    if t < 0 {
        return a;
    }
    if t > l_squared {
        return b;
    }
    V2 { x: (i64::from(a.x) + rescale(t, d.0, l_squared)) as i32, y: (i64::from(a.y) + rescale(t, d.1, l_squared)) as i32 }
}

fn rescale(numerator: i64, value: i64, denominator: i64) -> i64 {
    let product = i128::from(numerator) * i128::from(value);
    let denominator = i128::from(denominator);
    let rounded = if (product < 0) ^ (denominator < 0) { (product - denominator / 2) / denominator } else { (product + denominator / 2) / denominator };
    rounded as i64
}
