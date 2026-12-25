// Port of KiCad 10.0.8 the parent swaps of the WriteCache methods of 3d-viewer/3d_cache/sg (scenegraph.cpp,
// sg_shape.cpp, sg_faceset.cpp) and SGNODE::SwapParent (sg_node.cpp).

use super::sg::{Link, Scene};

const TRANSFORM: usize = 0;
const SHAPE: usize = 1;
const APPEARANCE: usize = 2;
const FACE_SET: usize = 3;
const COORDS: usize = 4;
const NORMALS: usize = 5;
const COLORS: usize = 6;

fn owned(links: &[Link]) -> Vec<usize> {
    links.iter().filter_map(|l| if let Link::Child(i) = l { Some(*i) } else { None }).collect()
}

fn referenced(links: &[Link]) -> Vec<usize> {
    links.iter().filter_map(|l| if let Link::Ref(i) = l { Some(*i) } else { None }).collect()
}

struct CacheWriter<'a> {
    scene: &'a mut Scene,
    owner: [Vec<Option<usize>>; 7],
    written: [Vec<bool>; 7],
}

impl Scene {
    pub fn swap_parents_as_cached(&mut self) {
        if self.transforms.is_empty() {
            return;
        }
        let sizes = [
            self.transforms.len(),
            self.shapes.len(),
            self.appearances.len(),
            self.face_sets.len(),
            self.coords.len(),
            self.normals.len(),
            self.colors.len(),
        ];
        let mut owner = sizes.map(|n| vec![None; n]);
        for (t, transform) in self.transforms.iter().enumerate() {
            for c in owned(&transform.transforms) {
                owner[TRANSFORM][c] = Some(t);
            }
            for s in owned(&transform.shapes) {
                owner[SHAPE][s] = Some(t);
            }
        }
        for (s, shape) in self.shapes.iter().enumerate() {
            for (kind, slot) in [(APPEARANCE, shape.appearance), (FACE_SET, shape.face_set)] {
                if let Some(Link::Child(i)) = slot {
                    owner[kind][i] = Some(s);
                }
            }
        }
        for (f, face_set) in self.face_sets.iter().enumerate() {
            for (kind, slot) in [(COORDS, face_set.coords), (NORMALS, face_set.normals), (COLORS, face_set.colors)] {
                if let Some(Link::Child(i)) = slot {
                    owner[kind][i] = Some(f);
                }
            }
        }
        let mut writer = CacheWriter { scene: self, owner, written: sizes.map(|n| vec![false; n]) };
        writer.transform(0);
    }
}

impl CacheWriter<'_> {
    fn list(&mut self, kind: usize, transform: usize) -> &mut Vec<Link> {
        let transform = &mut self.scene.transforms[transform];
        if kind == TRANSFORM { &mut transform.transforms } else { &mut transform.shapes }
    }

    fn slot(&mut self, kind: usize, parent: usize) -> &mut Option<Link> {
        match kind {
            APPEARANCE => &mut self.scene.shapes[parent].appearance,
            FACE_SET => &mut self.scene.shapes[parent].face_set,
            COORDS => &mut self.scene.face_sets[parent].coords,
            NORMALS => &mut self.scene.face_sets[parent].normals,
            _ => &mut self.scene.face_sets[parent].colors,
        }
    }

    fn swap_in_transform(&mut self, kind: usize, node: usize, new_parent: usize) {
        let Some(old_parent) = self.owner[kind][node].filter(|&p| p != new_parent) else { return };
        self.list(kind, old_parent).retain(|&l| l != Link::Child(node));
        let list = self.list(kind, new_parent);
        list.retain(|&l| l != Link::Ref(node));
        list.push(Link::Child(node));
        self.list(kind, old_parent).push(Link::Ref(node));
        self.owner[kind][node] = Some(new_parent);
    }

    fn swap_in_slot(&mut self, kind: usize, node: usize, new_parent: usize) {
        let Some(old_parent) = self.owner[kind][node].filter(|&p| p != new_parent) else { return };
        *self.slot(kind, old_parent) = Some(Link::Ref(node));
        *self.slot(kind, new_parent) = Some(Link::Child(node));
        self.owner[kind][node] = Some(new_parent);
    }

    fn transform(&mut self, t: usize) {
        for kind in [TRANSFORM, SHAPE] {
            for r in referenced(self.list(kind, t)) {
                if !self.written[kind][r] {
                    self.swap_in_transform(kind, r, t);
                }
            }
        }
        let count = owned(&self.scene.transforms[t].transforms).len();
        for i in 0..count {
            let Some(&child) = owned(&self.scene.transforms[t].transforms).get(i) else { break };
            self.transform(child);
        }
        for s in owned(&self.scene.transforms[t].shapes) {
            self.shape(s);
        }
        self.written[TRANSFORM][t] = true;
    }

    fn shape(&mut self, s: usize) {
        for kind in [APPEARANCE, FACE_SET] {
            if let Some(Link::Ref(r)) = *self.slot(kind, s) {
                if !self.written[kind][r] {
                    self.swap_in_slot(kind, r, s);
                }
            }
        }
        if let Some(Link::Child(a)) = self.scene.shapes[s].appearance {
            self.written[APPEARANCE][a] = true;
        }
        if let Some(Link::Child(f)) = self.scene.shapes[s].face_set {
            self.face_set(f);
        }
        self.written[SHAPE][s] = true;
    }

    fn face_set(&mut self, f: usize) {
        for kind in [COORDS, NORMALS, COLORS] {
            if let Some(Link::Ref(r)) = *self.slot(kind, f) {
                if !self.written[kind][r] {
                    self.swap_in_slot(kind, r, f);
                }
            }
        }
        for kind in [COORDS, NORMALS, COLORS] {
            if let Some(Link::Child(c)) = *self.slot(kind, f) {
                self.written[kind][c] = true;
            }
        }
        self.written[FACE_SET][f] = true;
    }
}
