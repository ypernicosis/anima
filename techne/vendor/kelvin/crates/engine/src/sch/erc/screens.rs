// Port of KiCad 10.0.8 eeschema/sch_screen.cpp (SCH_SCREEN::Append of an SCH_MARKER), eeschema/sch_rtree.h (EE_TYPE)
// and common/marker_base.cpp (GetBoundingBoxMarker).

use crate::geom::V2;
use crate::geom::rtree::{Cursor, RTree};
use crate::sch::tree::FIRST_MARKER_INDEX;

use super::item::Marker;

pub use crate::sch::bbox::{
    SCH_DIRECTIVE_LABEL_T, SCH_GLOBAL_LABEL_T, SCH_HIER_LABEL_T, SCH_LABEL_T, SCH_LINE_T, SCH_MARKER_T, SCH_SHEET_T,
    SCH_SYMBOL_T,
};

const MARKER_SIZE: i32 = 13 * 1500;

pub struct Screens {
    trees: Vec<RTree<usize, i32, 3>>,
    item_counts: Vec<usize>,
    pub markers: Vec<Marker>,
}

impl Screens {
    pub fn new(trees: Vec<RTree<usize, i32, 3>>, item_counts: Vec<usize>) -> Screens {
        Screens { trees, item_counts, markers: Vec::new() }
    }

    pub fn add(&mut self, marker: Marker) {
        let screen = marker.screen;
        let id = self.item_counts[screen] + self.markers.len();
        let p = marker.position;
        self.trees[screen].insert([SCH_MARKER_T, p.x, p.y], [SCH_MARKER_T, p.x + MARKER_SIZE, p.y + MARKER_SIZE], id);
        self.markers.push(marker);
    }

    pub fn of_type(&self, screen: usize, kind: i32) -> Cursor<i32, 3> {
        self.trees[screen].cursor([kind, i32::MIN, i32::MIN], [kind, i32::MAX, i32::MAX])
    }

    pub fn all(&self, screen: usize) -> Cursor<i32, 3> {
        self.trees[screen].cursor([i32::MIN; 3], [i32::MAX; 3])
    }

    pub fn current(&self, screen: usize, cursor: &Cursor<i32, 3>) -> Option<Option<usize>> {
        let data = self.trees[screen].current(cursor)?;
        Some((data < self.item_counts[screen]).then_some(data))
    }

    pub fn advance(&self, screen: usize, cursor: &mut Cursor<i32, 3>) {
        self.trees[screen].advance(cursor);
    }

    pub fn items_of_type(&self, screen: usize, kind: i32) -> Vec<usize> {
        self.collect(screen, self.of_type(screen, kind))
    }

    pub fn items(&self, screen: usize) -> Vec<usize> {
        self.collect(screen, self.all(screen))
    }

    pub fn overlapping(&self, screen: usize, kind: i32, point: V2) -> Vec<usize> {
        self.collect(screen, self.trees[screen].cursor([kind, point.x, point.y], [kind, point.x, point.y]))
    }

    fn collect(&self, screen: usize, mut cursor: Cursor<i32, 3>) -> Vec<usize> {
        let mut out = Vec::new();
        while let Some(item) = self.current(screen, &cursor) {
            out.extend(item);
            self.advance(screen, &mut cursor);
        }
        out
    }

    pub fn into_markers(mut self, loaded: impl Fn(usize) -> Option<Marker>) -> Vec<Marker> {
        let mut order = Vec::with_capacity(self.markers.len());
        for screen in 0..self.trees.len() {
            let mut cursor = self.of_type(screen, SCH_MARKER_T);
            while let Some(data) = self.trees[screen].current(&cursor) {
                order.push((screen, data));
                self.advance(screen, &mut cursor);
            }
        }
        let mut slots: Vec<Option<Marker>> = self.markers.drain(..).map(Some).collect();
        order
            .into_iter()
            .filter_map(|(screen, data)| match data.checked_sub(FIRST_MARKER_INDEX) {
                Some(index) => loaded(index),
                None => slots[data - self.item_counts[screen]].take(),
            })
            .collect()
    }
}
