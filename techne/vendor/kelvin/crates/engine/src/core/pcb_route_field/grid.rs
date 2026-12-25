use super::TILE;

#[derive(Clone, Copy)]
pub(super) struct Window {
    pub(super) min_x: i32,
    pub(super) max_x: i32,
    pub(super) min_y: i32,
    pub(super) max_y: i32,
}

pub(super) struct Grid {
    left: i32,
    top: i32,
    wide: usize,
    layers: usize,
    slots: Vec<u32>,
}

const EMPTY: u32 = u32::MAX;

impl Grid {
    pub(super) fn new(window: Window, layers: usize) -> Grid {
        let (left, top) = (window.min_x.div_euclid(TILE), window.min_y.div_euclid(TILE));
        let wide = (window.max_x.div_euclid(TILE) - left + 1) as usize;
        let high = (window.max_y.div_euclid(TILE) - top + 1) as usize;
        Grid { left, top, wide, layers, slots: vec![EMPTY; wide * high * layers] }
    }

    pub(super) fn place(&self, layer: u8, tx: i32, ty: i32) -> usize {
        ((ty - self.top) as usize * self.wide + (tx - self.left) as usize) * self.layers + layer as usize
    }

    pub(super) fn get(&self, place: usize) -> Option<usize> {
        let slot = self.slots[place];
        (slot != EMPTY).then_some(slot as usize)
    }

    pub(super) fn set(&mut self, place: usize, slot: usize) {
        self.slots[place] = slot as u32;
    }
}
