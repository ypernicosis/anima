// Port of KiCad 10.0.8 libs/kimath/include/geometry/shape_index_list.h.

use super::box2::Box2I;

pub struct ShapeIndexList<T: Copy + PartialEq> {
    shapes: Vec<(T, Box2I)>,
}

impl<T: Copy + PartialEq> Default for ShapeIndexList<T> {
    fn default() -> ShapeIndexList<T> {
        ShapeIndexList { shapes: Vec::new() }
    }
}

impl<T: Copy + PartialEq> ShapeIndexList<T> {
    pub fn add(&mut self, item: T, bbox: Box2I) {
        self.shapes.push((item, bbox));
    }

    pub fn remove(&mut self, item: T) {
        if let Some(i) = self.shapes.iter().position(|(parent, _)| *parent == item) {
            self.shapes.remove(i);
        }
    }

    pub fn size(&self) -> usize {
        self.shapes.len()
    }

    pub fn clear(&mut self) {
        self.shapes.clear();
    }
}
