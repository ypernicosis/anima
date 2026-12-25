// Port of KiCad 10.0.8 libs/kimath/include/geometry/point_types.h.

use super::vector2d::V2;

pub const PT_NONE: i32 = 0;
pub const PT_CENTER: i32 = 1 << 0;
pub const PT_END: i32 = 1 << 1;
pub const PT_MID: i32 = 1 << 2;
pub const PT_QUADRANT: i32 = 1 << 3;
pub const PT_CORNER: i32 = 1 << 4;
pub const PT_INTERSECTION: i32 = 1 << 5;
pub const PT_ON_ELEMENT: i32 = 1 << 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypedPoint2I {
    pub point: V2,
    pub types: i32,
}

impl TypedPoint2I {
    pub fn new(point: V2, types: i32) -> TypedPoint2I {
        TypedPoint2I { point, types }
    }
}
