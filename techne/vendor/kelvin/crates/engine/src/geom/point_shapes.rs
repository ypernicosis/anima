use super::shape_line_chain::SHAPES_ARE_PT;

type Entry = (isize, isize);

static PLAIN: Entry = SHAPES_ARE_PT;

#[derive(Clone)]
enum Stored {
    Plain(usize),
    Mixed(Vec<Entry>),
}

#[derive(Clone)]
pub struct PointShapes(Stored);

impl Default for PointShapes {
    fn default() -> PointShapes {
        PointShapes(Stored::Plain(0))
    }
}

impl PointShapes {
    pub fn plain(len: usize) -> PointShapes {
        PointShapes(Stored::Plain(len))
    }

    pub fn len(&self) -> usize {
        match &self.0 {
            Stored::Plain(len) => *len,
            Stored::Mixed(entries) => entries.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn is_compact(&self) -> bool {
        matches!(self.0, Stored::Plain(_))
    }

    pub fn heap_bytes(&self) -> usize {
        match &self.0 {
            Stored::Plain(_) => 0,
            Stored::Mixed(entries) => entries.capacity() * std::mem::size_of::<Entry>(),
        }
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Entry> + ExactSizeIterator {
        (0..self.len()).map(move |i| &self[i])
    }

    pub fn to_vec(&self) -> Vec<Entry> {
        self.iter().copied().collect()
    }

    pub fn all_mut(&mut self) -> &mut [Entry] {
        self.mixed()
    }

    pub fn arc_entries_mut(&mut self) -> &mut [Entry] {
        match &mut self.0 {
            Stored::Plain(_) => &mut [],
            Stored::Mixed(entries) => entries,
        }
    }

    fn mixed(&mut self) -> &mut Vec<Entry> {
        if let Stored::Plain(len) = self.0 {
            self.0 = Stored::Mixed(vec![SHAPES_ARE_PT; len]);
        }
        match &mut self.0 {
            Stored::Mixed(entries) => entries,
            Stored::Plain(_) => unreachable!("made mixed above"),
        }
    }

    pub fn compact(&mut self) {
        if let Stored::Mixed(entries) = &self.0 {
            if entries.iter().all(|&entry| entry == SHAPES_ARE_PT) {
                self.0 = Stored::Plain(entries.len());
            }
        }
    }

    pub fn reserve(&mut self, additional: usize) {
        if let Stored::Mixed(entries) = &mut self.0 {
            entries.reserve(additional);
        }
    }

    pub fn shrink_to_fit(&mut self) {
        if let Stored::Mixed(entries) = &mut self.0 {
            entries.shrink_to_fit();
        }
    }

    pub fn set(&mut self, index: usize, entry: Entry) {
        assert!(index < self.len(), "shape index {index} of {}", self.len());
        if self[index] != entry {
            self.mixed()[index] = entry;
        }
    }

    pub fn push(&mut self, entry: Entry) {
        match &mut self.0 {
            Stored::Plain(len) if entry == SHAPES_ARE_PT => *len += 1,
            _ => self.mixed().push(entry),
        }
    }

    pub fn pop(&mut self) -> Option<Entry> {
        match &mut self.0 {
            Stored::Plain(0) => None,
            Stored::Plain(len) => {
                *len -= 1;
                Some(SHAPES_ARE_PT)
            }
            Stored::Mixed(entries) => entries.pop(),
        }
    }

    pub fn insert(&mut self, index: usize, entry: Entry) {
        match &mut self.0 {
            Stored::Plain(len) if entry == SHAPES_ARE_PT => {
                assert!(index <= *len, "shape insert at {index} of {len}");
                *len += 1;
            }
            _ => self.mixed().insert(index, entry),
        }
    }

    pub fn insert_all(&mut self, at: usize, entries: impl IntoIterator<Item = Entry>) {
        assert!(at <= self.len(), "shape insert at {at} of {}", self.len());
        let entries: Vec<Entry> = entries.into_iter().collect();
        match &mut self.0 {
            Stored::Plain(len) if entries.iter().all(|&entry| entry == SHAPES_ARE_PT) => *len += entries.len(),
            _ => {
                self.mixed().splice(at..at, entries);
            }
        }
    }

    pub fn remove(&mut self, index: usize) -> Entry {
        match &mut self.0 {
            Stored::Plain(len) => {
                assert!(index < *len, "shape removal at {index} of {len}");
                *len -= 1;
                SHAPES_ARE_PT
            }
            Stored::Mixed(entries) => entries.remove(index),
        }
    }

    pub fn remove_range(&mut self, range: std::ops::Range<usize>) {
        match &mut self.0 {
            Stored::Plain(len) => {
                assert!(range.start <= range.end && range.end <= *len, "shape removal of {range:?} of {len}");
                *len -= range.len();
            }
            Stored::Mixed(entries) => {
                entries.drain(range);
            }
        }
    }

    pub fn clear(&mut self) {
        self.0 = Stored::Plain(0);
    }

    pub fn reverse(&mut self) {
        if let Stored::Mixed(entries) = &mut self.0 {
            entries.reverse();
        }
    }

    pub fn rotate_right(&mut self, by: usize) {
        assert!(by <= self.len(), "shape rotation of {by} in {}", self.len());
        if let Stored::Mixed(entries) = &mut self.0 {
            entries.rotate_right(by);
        }
    }
}

impl std::ops::Index<usize> for PointShapes {
    type Output = Entry;

    fn index(&self, index: usize) -> &Entry {
        match &self.0 {
            Stored::Plain(len) => {
                assert!(index < *len, "shape index {index} of {len}");
                &PLAIN
            }
            Stored::Mixed(entries) => &entries[index],
        }
    }
}

impl std::ops::IndexMut<usize> for PointShapes {
    fn index_mut(&mut self, index: usize) -> &mut Entry {
        &mut self.mixed()[index]
    }
}

impl From<Vec<Entry>> for PointShapes {
    fn from(entries: Vec<Entry>) -> PointShapes {
        let mut shapes = PointShapes(Stored::Mixed(entries));
        shapes.compact();
        shapes
    }
}

impl PartialEq for PointShapes {
    fn eq(&self, other: &PointShapes) -> bool {
        self.len() == other.len() && self.iter().eq(other.iter())
    }
}

impl std::fmt::Debug for PointShapes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_answers_as_a_vector_of_shape_pairs_does_through_random_edits() {
        for seed in 1..400u64 {
            let mut state = seed;
            let mut next = move |n: usize| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state % n as u64) as usize
            };
            let mut vector: Vec<Entry> = Vec::new();
            let mut shapes = PointShapes::default();
            for _ in 0..60 {
                let entry = if next(4) == 0 { (next(3) as isize, next(3) as isize - 1) } else { SHAPES_ARE_PT };
                let at = next(vector.len() + 1);
                let inside = at.min(vector.len().saturating_sub(1));
                match next(12) {
                    0 | 1 => (vector.push(entry), shapes.push(entry)).0,
                    2 => (vector.insert(at, entry), shapes.insert(at, entry)).0,
                    3 => assert_eq!(vector.pop(), shapes.pop()),
                    4 if !vector.is_empty() => assert_eq!(vector.remove(inside), shapes.remove(inside)),
                    5 if !vector.is_empty() => {
                        vector[inside] = entry;
                        shapes.set(inside, entry);
                    }
                    6 if !vector.is_empty() => {
                        vector[inside].1 = entry.0;
                        shapes[inside].1 = entry.0;
                    }
                    7 => {
                        let end = at + next(vector.len() - at + 1);
                        vector.drain(at..end);
                        shapes.remove_range(at..end);
                    }
                    8 => (vector.reverse(), shapes.reverse()).0,
                    9 => (vector.rotate_right(at), shapes.rotate_right(at)).0,
                    10 => {
                        vector.splice(at..at, [entry, SHAPES_ARE_PT]);
                        shapes.insert_all(at, [entry, SHAPES_ARE_PT]);
                    }
                    11 if next(8) == 0 => {
                        vector.iter_mut().for_each(|shape| shape.0 = -1);
                        shapes.all_mut().iter_mut().for_each(|shape| shape.0 = -1);
                    }
                    _ => shapes.compact(),
                }
                assert_eq!(shapes.to_vec(), vector);
                assert_eq!(format!("{shapes:?}"), format!("{vector:?}"));
                assert_eq!(shapes, PointShapes::from(vector.clone()));
                if shapes.is_compact() {
                    assert_eq!(shapes.heap_bytes(), 0);
                    assert!(vector.iter().all(|&shape| shape == SHAPES_ARE_PT));
                }
            }
        }
    }
}
