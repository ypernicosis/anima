pub(super) struct MaxHeap4<T> {
    data: Vec<T>,
}

impl<T> Default for MaxHeap4<T> {
    fn default() -> Self {
        MaxHeap4 { data: Vec::new() }
    }
}

impl<T: Copy> MaxHeap4<T> {
    #[inline]
    pub(super) fn clear(&mut self) {
        self.data.clear();
    }

    #[inline]
    pub(super) fn peek(&self) -> Option<&T> {
        self.data.first()
    }

    #[inline]
    pub(super) fn push(&mut self, item: T, mut key: impl FnMut(&T) -> i64) {
        let mut idx = self.data.len();
        self.data.push(item);
        let k = key(&item);
        while idx > 0 {
            let parent = (idx - 1) >> 2;
            let p_item = self.data[parent];
            if key(&p_item) >= k {
                break;
            }
            self.data[idx] = p_item;
            idx = parent;
        }
        self.data[idx] = item;
    }

    #[inline]
    pub(super) fn pop(&mut self, mut key: impl FnMut(&T) -> i64) -> Option<T> {
        let len = self.data.len();
        if len == 0 {
            return None;
        }
        let top = self.data[0];
        let last = self.data.pop().unwrap();
        let new_len = len - 1;
        if new_len > 0 {
            let k = key(&last);
            let mut idx = 0usize;
            loop {
                let c0 = (idx << 2) + 1;
                if c0 >= new_len {
                    break;
                }
                let mut best = c0;
                let mut best_k = key(&self.data[c0]);
                let end = (c0 + 4).min(new_len);
                let mut c = c0 + 1;
                while c < end {
                    let ck = key(&self.data[c]);
                    if ck > best_k {
                        best_k = ck;
                        best = c;
                    }
                    c += 1;
                }
                if k >= best_k {
                    break;
                }
                self.data[idx] = self.data[best];
                idx = best;
            }
            self.data[idx] = last;
        }
        Some(top)
    }
}
