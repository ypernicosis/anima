//! A bounding-volume hierarchy over triangles, for the bake's visibility rays and the reference
//! path tracer.
//!
//! Built top-down with a binned surface-area heuristic (the expected cost of a ray test is
//! proportional to each child's surface area times its triangle count, so splitting to
//! minimise that sum gives near-optimal trees), flattened depth-first so the left child
//! follows its parent in memory. Traversal visits the nearer child first and skips boxes
//! farther than the closest hit found so far.
use crate::mesh::{v3, Mesh, V3};

/// A ray: origin and unit direction.
#[derive(Debug, Clone, Copy)]
pub struct Ray {
    /// Origin.
    pub o: V3,
    /// Direction (unit).
    pub d: V3,
}

/// The closest hit along a ray.
#[derive(Debug, Clone, Copy)]
pub struct Hit {
    /// Distance.
    pub t: f32,
    /// Triangle index in the source mesh.
    pub tri: u32,
    /// Barycentric weight of vertex 1.
    pub u: f32,
    /// Barycentric weight of vertex 2.
    pub v: f32,
}

#[derive(Debug, Clone, Copy)]
struct Node {
    lo: V3,
    hi: V3,
    /// Leaf: first triangle; inner: index of the right child (left is next).
    start: u32,
    /// Leaf: triangle count; inner: 0.
    count: u32,
}

/// Triangle BVH. Keeps its own copy of the triangle corners for cache-friendly tests.
#[derive(Debug, Clone)]
pub struct Bvh {
    nodes: Vec<Node>,
    /// Per leaf slot: (v0, e1, e2) of the triangle.
    tri: Vec<[V3; 3]>,
    /// Per leaf slot: original triangle id.
    ids: Vec<u32>,
}

#[derive(Clone, Copy)]
struct Bin {
    lo: V3,
    hi: V3,
    n: u32,
}

impl Default for Bin {
    fn default() -> Self {
        Bin { lo: V3::splat(f32::MAX), hi: V3::splat(f32::MIN), n: 0 }
    }
}

fn area(lo: V3, hi: V3) -> f32 {
    let d = (hi - lo).max(V3::default());
    2.0 * (d.x * d.y + d.y * d.z + d.z * d.x)
}

impl Bvh {
    /// Build over every triangle of `m`.
    pub fn new(m: &Mesh) -> Bvh {
        let n = m.tris.len();
        let corners: Vec<[V3; 3]> = m.tris.iter().map(|t| t.map(|i| m.pos[i as usize])).collect();
        let cent: Vec<V3> = corners.iter().map(|c| (c[0] + c[1] + c[2]) / 3.0).collect();
        let mut idx: Vec<u32> = (0..n as u32).collect();
        let mut nodes = Vec::with_capacity(2 * n / 2 + 1);
        Self::build(&corners, &cent, &mut idx, 0, n, &mut nodes);
        let tri = idx.iter().map(|&i| {
            let c = corners[i as usize];
            [c[0], c[1] - c[0], c[2] - c[0]]
        });
        Bvh { nodes, tri: tri.collect(), ids: idx }
    }

    fn build(corners: &[[V3; 3]], cent: &[V3], idx: &mut [u32], start: usize, end: usize, nodes: &mut Vec<Node>) -> usize {
        let me = nodes.len();
        let (mut lo, mut hi) = (V3::splat(f32::MAX), V3::splat(f32::MIN));
        let (mut clo, mut chi) = (V3::splat(f32::MAX), V3::splat(f32::MIN));
        for &i in &idx[start..end] {
            for c in corners[i as usize] {
                lo = lo.min(c);
                hi = hi.max(c);
            }
            clo = clo.min(cent[i as usize]);
            chi = chi.max(cent[i as usize]);
        }
        nodes.push(Node { lo, hi, start: start as u32, count: (end - start) as u32 });
        let count = end - start;
        if count <= 4 {
            return me;
        }
        // Binned SAH over the widest centroid axis... and the other two (cheap at 12 bins).
        const B: usize = 12;
        let mut best = (f32::MAX, 0usize, 0usize);
        for axis in 0..3 {
            let (a0, a1) = (clo.get(axis), chi.get(axis));
            if a1 - a0 < 1e-9 {
                continue;
            }
            let mut bins = [Bin::default(); B];
            let k = B as f32 / (a1 - a0);
            for &i in &idx[start..end] {
                let b = (((cent[i as usize].get(axis) - a0) * k) as usize).min(B - 1);
                bins[b].n += 1;
                for c in corners[i as usize] {
                    bins[b].lo = bins[b].lo.min(c);
                    bins[b].hi = bins[b].hi.max(c);
                }
            }
            // Sweep from the right to get suffix areas.
            let mut right_area = [0.0f32; B];
            let mut right_n = [0u32; B];
            let mut acc = Bin::default();
            for b in (1..B).rev() {
                acc.lo = acc.lo.min(bins[b].lo);
                acc.hi = acc.hi.max(bins[b].hi);
                acc.n += bins[b].n;
                right_area[b] = area(acc.lo, acc.hi);
                right_n[b] = acc.n;
            }
            let mut left = Bin::default();
            for b in 0..B - 1 {
                left.lo = left.lo.min(bins[b].lo);
                left.hi = left.hi.max(bins[b].hi);
                left.n += bins[b].n;
                if left.n == 0 || right_n[b + 1] == 0 {
                    continue;
                }
                let cost = area(left.lo, left.hi) * left.n as f32 + right_area[b + 1] * right_n[b + 1] as f32;
                if cost < best.0 {
                    best = (cost, axis, b);
                }
            }
        }
        // Stop when no split exists, or a small leaf is cheaper than any split.
        if best.0 == f32::MAX || (best.0 >= area(lo, hi) * count as f32 && count <= 16) {
            return me;
        }
        let mid = if best.0 < f32::MAX {
            let (axis, b) = (best.1, best.2);
            let (a0, a1) = (clo.get(axis), chi.get(axis));
            let k = B as f32 / (a1 - a0);
            let slice = &mut idx[start..end];
            let mut l = 0;
            for r in 0..slice.len() {
                let bin = (((cent[slice[r] as usize].get(axis) - a0) * k) as usize).min(B - 1);
                if bin <= b {
                    slice.swap(l, r);
                    l += 1;
                }
            }
            start + l
        } else {
            start + count / 2
        };
        let mid = if mid == start || mid == end { start + count / 2 } else { mid };
        Self::build(corners, cent, idx, start, mid, nodes);
        let right = Self::build(corners, cent, idx, mid, end, nodes);
        nodes[me].start = right as u32;
        nodes[me].count = 0;
        me
    }

    /// Triangle count.
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// True when empty.
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    #[inline]
    fn slab(n: &Node, o: V3, inv: V3, tmax: f32) -> f32 {
        let t0 = (n.lo - o).hmul(inv);
        let t1 = (n.hi - o).hmul(inv);
        let tn = t0.min(t1);
        let tf = t0.max(t1);
        let a = tn.x.max(tn.y).max(tn.z).max(0.0);
        let b = tf.x.min(tf.y).min(tf.z).min(tmax);
        if a <= b { a } else { f32::INFINITY }
    }

    /// Moller-Trumbore; returns (t, u, v) if hit in (0, tmax).
    #[inline]
    fn tri_hit(t: &[V3; 3], r: &Ray, tmax: f32) -> Option<(f32, f32, f32)> {
        let p = r.d.cross(t[2]);
        let det = t[1].dot(p);
        if det.abs() < 1e-12 {
            return None;
        }
        let inv = 1.0 / det;
        let s = r.o - t[0];
        let u = s.dot(p) * inv;
        if !(0.0..=1.0).contains(&u) {
            return None;
        }
        let q = s.cross(t[1]);
        let v = r.d.dot(q) * inv;
        if v < 0.0 || u + v > 1.0 {
            return None;
        }
        let d = t[2].dot(q) * inv;
        if d > 0.0 && d < tmax { Some((d, u, v)) } else { None }
    }

    fn walk(&self, r: &Ray, mut tmax: f32, any: bool) -> Option<Hit> {
        // An empty mesh still has a root node with no triangles: nothing to hit.
        if self.nodes.is_empty() || self.is_empty() {
            return None;
        }
        let inv = v3(1.0 / r.d.x, 1.0 / r.d.y, 1.0 / r.d.z);
        let mut stack = [0u32; 64];
        let mut sp = 0;
        let mut node = 0usize;
        let mut best: Option<Hit> = None;
        if Self::slab(&self.nodes[0], r.o, inv, tmax) == f32::INFINITY {
            return None;
        }
        loop {
            let n = &self.nodes[node];
            if n.count > 0 {
                for k in n.start..n.start + n.count {
                    if let Some((t, u, v)) = Self::tri_hit(&self.tri[k as usize], r, tmax) {
                        tmax = t;
                        best = Some(Hit { t, tri: self.ids[k as usize], u, v });
                        if any {
                            return best;
                        }
                    }
                }
            } else {
                let (l, rr) = (node + 1, n.start as usize);
                let tl = Self::slab(&self.nodes[l], r.o, inv, tmax);
                let tr = Self::slab(&self.nodes[rr], r.o, inv, tmax);
                let (near, far, tn, tf) = if tl <= tr { (l, rr, tl, tr) } else { (rr, l, tr, tl) };
                if tn != f32::INFINITY {
                    if tf != f32::INFINITY {
                        stack[sp] = far as u32;
                        sp += 1;
                    }
                    node = near;
                    continue;
                }
            }
            // Pop, skipping boxes now beyond the closest hit.
            loop {
                if sp == 0 {
                    return best;
                }
                sp -= 1;
                let c = stack[sp] as usize;
                if Self::slab(&self.nodes[c], r.o, inv, tmax) != f32::INFINITY {
                    node = c;
                    break;
                }
            }
        }
    }

    /// Closest hit within `tmax`.
    pub fn hit(&self, r: &Ray, tmax: f32) -> Option<Hit> {
        self.walk(r, tmax, false)
    }

    /// True if anything is hit within `tmax` (shadow / visibility rays: stops at the first).
    pub fn occluded(&self, r: &Ray, tmax: f32) -> bool {
        self.walk(r, tmax, true).is_some()
    }
}
