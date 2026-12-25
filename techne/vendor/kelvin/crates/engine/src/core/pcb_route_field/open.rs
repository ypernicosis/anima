use std::cmp::Reverse;
use std::collections::BinaryHeap;

const SPAN: u32 = 8;
const BIAS: i32 = 1 << 27;
const AXIS: u32 = 28;
const MASK: u128 = (1 << AXIS) - 1;

#[derive(Default)]
pub(super) struct Open {
    near: BinaryHeap<Reverse<u128>>,
    far: Vec<Vec<Reverse<u128>>>,
    at: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Entry {
    pub(super) priority: u32,
    pub(super) estimate: u32,
    pub(super) layer: u8,
    pub(super) x: i32,
    pub(super) y: i32,
}

impl Entry {
    fn pack(self) -> u128 {
        (u128::from(self.priority) << 96) | (u128::from(self.estimate) << 64) | (u128::from(self.layer) << (2 * AXIS)) | (((self.x + BIAS) as u128) << AXIS) | (self.y + BIAS) as u128
    }

    fn unpack(key: u128) -> Entry {
        let axis = |value: u128| (value & MASK) as i32 - BIAS;
        Entry { priority: (key >> 96) as u32, estimate: (key >> 64) as u32, layer: (key >> (2 * AXIS)) as u8, x: axis(key >> AXIS), y: axis(key) }
    }
}

impl Open {
    pub(super) fn push(&mut self, entry: Entry) {
        let key = Reverse(entry.pack());
        let bucket = (entry.priority >> SPAN) as usize;
        if bucket < self.at {
            let held = std::mem::take(&mut self.near).into_vec();
            self.put_away(self.at, held);
            self.at = bucket;
        }
        if bucket == self.at {
            self.near.push(key);
        } else {
            self.put_away(bucket, [key]);
        }
    }

    fn put_away(&mut self, bucket: usize, keys: impl IntoIterator<Item = Reverse<u128>>) {
        if bucket >= self.far.len() {
            self.far.resize_with(bucket + 1, Vec::new);
        }
        self.far[bucket].extend(keys);
    }

    pub(super) fn pop(&mut self) -> Option<Entry> {
        loop {
            if let Some(Reverse(key)) = self.near.pop() {
                return Some(Entry::unpack(key));
            }
            if self.at + 1 >= self.far.len() {
                return None;
            }
            self.at += 1;
            self.near = BinaryHeap::from(std::mem::take(&mut self.far[self.at]));
        }
    }
}
