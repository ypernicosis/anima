// Port of KiCad 10.0.8 thirdparty/clipper2/Clipper2Lib/include/clipper2/clipper.engine.h (PolyPath64, PolyPathD).
// Clipper2 is copyright Angus Johnson 2010-2024 and is under the Boost Software License 1.0 (https://www.boost.org/LICENSE_1_0.txt).

use super::core::{Path64, PathD, Paths64, PathsD, area, area_d};

pub struct PolyPath<P> {
    pub parent: Option<usize>,
    pub childs: Vec<usize>,
    pub polygon: P,
}

pub struct PolyTree<P> {
    nodes: Vec<PolyPath<P>>,
}

pub type PolyTree64 = PolyTree<Path64>;
pub type PolyTreeD = PolyTree<PathD>;

impl<P: Default> Default for PolyTree<P> {
    fn default() -> Self {
        PolyTree::new()
    }
}

impl<P: Default> PolyTree<P> {
    pub const ROOT: usize = 0;

    pub fn new() -> PolyTree<P> {
        PolyTree { nodes: vec![PolyPath { parent: None, childs: Vec::new(), polygon: P::default() }] }
    }

    pub fn clear(&mut self) {
        self.nodes.truncate(1);
        self.nodes[0].childs.clear();
    }

    pub fn add_child(&mut self, parent: usize, polygon: P) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(PolyPath { parent: Some(parent), childs: Vec::new(), polygon });
        self.nodes[parent].childs.push(idx);
        idx
    }
}

impl<P> PolyTree<P> {
    pub fn node(&self, idx: usize) -> &PolyPath<P> {
        &self.nodes[idx]
    }

    pub fn childs(&self, idx: usize) -> &[usize] {
        &self.nodes[idx].childs
    }

    pub fn count(&self, idx: usize) -> usize {
        self.nodes[idx].childs.len()
    }

    pub fn polygon(&self, idx: usize) -> &P {
        &self.nodes[idx].polygon
    }

    pub fn level(&self, idx: usize) -> u32 {
        let mut result = 0;
        let mut p = self.nodes[idx].parent;
        while let Some(i) = p {
            result += 1;
            p = self.nodes[i].parent;
        }
        result
    }

    pub fn is_hole(&self, idx: usize) -> bool {
        let lvl = self.level(idx);
        lvl != 0 && lvl & 1 == 0
    }

    pub(super) fn map<Q>(&self, f: impl Fn(&P) -> Q) -> PolyTree<Q> {
        PolyTree {
            nodes: self
                .nodes
                .iter()
                .map(|n| PolyPath { parent: n.parent, childs: n.childs.clone(), polygon: f(&n.polygon) })
                .collect(),
        }
    }
}

impl PolyTree64 {
    pub fn area(&self, idx: usize) -> f64 {
        self.nodes[idx].childs.iter().fold(area(&self.nodes[idx].polygon), |a, &c| a + self.area(c))
    }
}

impl PolyTreeD {
    pub fn area(&self, idx: usize) -> f64 {
        self.nodes[idx].childs.iter().fold(area_d(&self.nodes[idx].polygon), |a, &c| a + self.area(c))
    }
}

fn poly_path_to_paths<P: Clone>(tree: &PolyTree<P>, idx: usize, paths: &mut Vec<P>) {
    paths.push(tree.polygon(idx).clone());
    for &child in tree.childs(idx) {
        poly_path_to_paths(tree, child, paths);
    }
}

pub fn poly_tree_to_paths64(polytree: &PolyTree64) -> Paths64 {
    let mut result = Paths64::new();
    for &child in polytree.childs(PolyTree64::ROOT) {
        poly_path_to_paths(polytree, child, &mut result);
    }
    result
}

pub fn poly_tree_to_paths_d(polytree: &PolyTreeD) -> PathsD {
    let mut result = PathsD::new();
    for &child in polytree.childs(PolyTreeD::ROOT) {
        poly_path_to_paths(polytree, child, &mut result);
    }
    result
}
