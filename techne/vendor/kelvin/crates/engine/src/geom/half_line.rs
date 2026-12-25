// Port of KiCad 10.0.8 libs/kimath/include/geometry/half_line.h and src/geometry/half_line.cpp.

use super::line::nearest_point_on_line;
use super::seg::Seg;
use super::vector2d::V2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HalfLine {
    seg: Seg,
}

fn vectors_in_same_quadrant(a: V2, b: V2) -> bool {
    ((a.x >= 0) == (b.x >= 0)) && ((a.y >= 0) == (b.y >= 0))
}

impl HalfLine {
    pub fn from_seg(seg: Seg) -> HalfLine {
        HalfLine { seg }
    }

    pub fn new(start: V2, other_contained_point: V2) -> HalfLine {
        HalfLine { seg: Seg::new(start, other_contained_point) }
    }

    pub fn get_start(&self) -> V2 {
        self.seg.a
    }

    pub fn get_contained_seg(&self) -> &Seg {
        &self.seg
    }

    pub fn contains(&self, p: V2) -> bool {
        if !vectors_in_same_quadrant(self.seg.b - self.seg.a, p - self.seg.a) {
            return false;
        }
        self.seg.line_distance(p, false) <= 1
    }

    pub fn intersect_seg(&self, seg: &Seg) -> Option<V2> {
        let intersection = seg.intersect(&self.seg, false, true)?;
        if !vectors_in_same_quadrant(self.seg.b - self.seg.a, intersection - self.seg.a) {
            return None;
        }
        if !seg.contains(intersection) {
            return None;
        }
        Some(intersection)
    }

    pub fn intersect_half_line(&self, other: &HalfLine) -> Option<V2> {
        let intersection = self.seg.intersect(&other.seg, false, true)?;
        if !vectors_in_same_quadrant(self.seg.b - self.seg.a, intersection - self.seg.a)
            || !vectors_in_same_quadrant(other.seg.b - other.seg.a, intersection - other.seg.a)
        {
            return None;
        }
        Some(intersection)
    }

    pub fn nearest_point(&self, p: V2) -> V2 {
        nearest_point_on_line(&self.seg, p, true)
    }
}
