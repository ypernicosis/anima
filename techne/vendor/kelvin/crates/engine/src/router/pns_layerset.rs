// Port of KiCad 10.0.8 pcbnew/router/pns_layerset.h.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PnsLayerRange {
    start: i32,
    end: i32,
}

impl Default for PnsLayerRange {
    fn default() -> PnsLayerRange {
        PnsLayerRange { start: -1, end: -1 }
    }
}

impl PnsLayerRange {
    pub fn new(start: i32, end: i32) -> PnsLayerRange {
        if start > end {
            PnsLayerRange { start: end, end: start }
        } else {
            PnsLayerRange { start, end }
        }
    }

    pub fn single(layer: i32) -> PnsLayerRange {
        PnsLayerRange { start: layer, end: layer }
    }

    pub fn overlaps(&self, other: &PnsLayerRange) -> bool {
        if self.start < 0 || self.end < 0 || other.start < 0 || other.end < 0 {
            return false;
        }
        self.end >= other.start && self.start <= other.end
    }

    pub fn overlaps_layer(&self, layer: i32) -> bool {
        if self.start < 0 || self.end < 0 || layer < 0 {
            return false;
        }
        layer >= self.start && layer <= self.end
    }

    pub fn is_multilayer(&self) -> bool {
        self.start != self.end
    }

    pub fn start(&self) -> i32 {
        self.start
    }

    pub fn end(&self) -> i32 {
        self.end
    }

    pub fn merge(&mut self, other: &PnsLayerRange) {
        if self.start < 0 || self.end < 0 {
            self.start = other.start;
            self.end = other.end;
            return;
        }
        if other.start < self.start {
            self.start = other.start;
        }
        if other.end > self.end {
            self.end = other.end;
        }
    }

    pub fn intersection(&self, other: &PnsLayerRange) -> PnsLayerRange {
        let end = if self.end < 0 {
            other.end
        } else if other.end < 0 {
            self.end
        } else {
            self.end.min(other.end)
        };
        PnsLayerRange { start: self.start.max(other.start), end }
    }

    pub fn all() -> PnsLayerRange {
        PnsLayerRange::new(0, 256)
    }
}
