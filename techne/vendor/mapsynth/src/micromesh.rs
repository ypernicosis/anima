//! Micro-geometry: turn a grown height field into a real displaced triangle mesh, dense where
//! the surface turns (stone edges, bevels, joints) and sparse on flat crowns, cut into
//! meshlets small enough for a cluster renderer (Foreplay's Tessera packs up to 64 vertices
//! and 64 triangles in a 128-byte block).
//!
//! Parallax mapping on a flat quad can fake depth inside the quad, but the quad's outline,
//! depth and shadows stay flat: a raised stone cannot break the horizon, sink a ball between
//! its neighbours or shade the boot next to it. Real geometry can.
//!
//! The mesh is a right-triangulated irregular network (RTIN, as in Evans, Kirkpatrick and
//! Townsend 2001, "Right-Triangulated Irregular Networks"; the bottom-up error pass follows
//! Agafonkin's Martini). Each right triangle splits at its hypotenuse's midpoint when the
//! height there is off by more than the tolerance; a split's error is carried up to its
//! parents, so neighbours always split together and the mesh has no cracks. Triangles near a
//! stone edge (from the stone's signed edge distance) are forced down to a small size so the
//! arrises stay crisp. The tile's border is split to every texel so tiles meet exactly.
use crate::field::Field;
use crate::mesh::{v3, Mesh};

/// A meshlet: a run of triangles (`tris[start..start+count]`) on one stone (0 = joint).
#[derive(Debug, Clone, Copy)]
pub struct Meshlet {
    /// Stone id (0 = joint).
    pub stone: u32,
    /// First triangle in `MicroMesh::tris`.
    pub start: u32,
    /// Triangles (<= 64).
    pub count: u32,
    /// Distinct vertices (<= 64).
    pub verts: u32,
    /// Bounds (metres).
    pub lo: [f32; 3],
    /// Bounds (metres).
    pub hi: [f32; 3],
}

/// The displaced tile.
#[derive(Debug, Clone)]
pub struct MicroMesh {
    /// Positions in metres: x across, y down the image, z up (height).
    pub pos: Vec<[f32; 3]>,
    /// Texture coordinates of each vertex (0..1, v down).
    pub uv: Vec<[f32; 2]>,
    /// Triangles, grouped by meshlet, counter-clockwise seen from above.
    pub tris: Vec<[u32; 3]>,
    /// Meshlets in order.
    pub meshlets: Vec<Meshlet>,
}

/// How to cut the mesh.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Largest allowed height error in metres.
    pub tol: f32,
    /// Within this distance of a stone edge (metres), triangle legs are cut down to `edge_leg`.
    pub edge_band: f32,
    /// Leg length near edges, texels.
    pub edge_leg: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options { tol: 0.0003, edge_band: 0.004, edge_leg: 2 }
    }
}

/// Build the micro-mesh of an `n x n` tiling height field (metres; `n` a power of two) over a
/// tile `size_m` metres wide. `stone` and `sdf` (from `masonry::grow_stack`) are optional:
/// with them, edges are kept crisp and meshlets follow stones.
pub fn build(h: &Field, size_m: f32, stone: Option<&[u32]>, sdf: Option<&[f32]>, o: Options) -> MicroMesh {
    let n = h.n;
    assert!(n.is_power_of_two(), "micromesh: tile side must be a power of two");
    let g = n + 1;
    let hv = |x: usize, y: usize| h.d[(y % n) * n + x % n];
    let near_edge = |x: usize, y: usize| sdf.map(|s| s[(y % n) * n + x % n].abs() < o.edge_band).unwrap_or(false);
    // Bottom-up errors at every hypotenuse midpoint.
    let num_tris = n * n * 2 - 2;
    let num_parents = num_tris - n * n;
    let mut err = vec![0.0f32; g * g];
    let big = f32::MAX / 4.0;
    for i in (0..num_tris).rev() {
        let mut id = i + 2;
        let (mut ax, mut ay, mut bx, mut by, mut cx, mut cy) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
        if id & 1 == 1 {
            bx = n;
            by = n;
            cx = n;
        } else {
            ax = n;
            ay = n;
            cy = n;
        }
        loop {
            id >>= 1;
            if id <= 1 {
                break;
            }
            let (mx, my) = ((ax + bx) >> 1, (ay + by) >> 1);
            if id & 1 == 1 {
                bx = ax;
                by = ay;
                ax = cx;
                ay = cy;
            } else {
                ax = bx;
                ay = by;
                bx = cx;
                by = cy;
            }
            cx = mx;
            cy = my;
        }
        let (mx, my) = ((ax + bx) >> 1, (ay + by) >> 1);
        let mi = my * g + mx;
        let mut e = ((hv(ax, ay) + hv(bx, by)) * 0.5 - hv(mx, my)).abs();
        let leg = ax.abs_diff(cx) + ay.abs_diff(cy);
        // Tile border: split to every texel so neighbouring tiles share every vertex.
        let border = (ax == bx && (ax == 0 || ax == n)) || (ay == by && (ay == 0 || ay == n));
        if border && leg > 1 {
            e = big;
        }
        if leg > o.edge_leg as usize && (near_edge(mx, my) || near_edge(ax, ay) || near_edge(bx, by)) {
            e = e.max(o.tol * 2.0);
        }
        err[mi] = err[mi].max(e);
        if i < num_parents {
            let l = ((ay + cy) >> 1) * g + ((ax + cx) >> 1);
            let r = ((by + cy) >> 1) * g + ((bx + cx) >> 1);
            err[mi] = err[mi].max(err[l]).max(err[r]);
        }
    }
    // Extract.
    let mut index = vec![u32::MAX; g * g];
    let mut gpos: Vec<(usize, usize)> = Vec::new();
    let mut tris: Vec<[u32; 3]> = Vec::new();
    let mut stack = vec![(0usize, 0usize, n, n, n, 0usize), (n, n, 0, 0, 0, n)];
    while let Some((ax, ay, bx, by, cx, cy)) = stack.pop() {
        let (mx, my) = ((ax + bx) >> 1, (ay + by) >> 1);
        if ax.abs_diff(cx) + ay.abs_diff(cy) > 1 && err[my * g + mx] > o.tol {
            stack.push((cx, cy, ax, ay, mx, my));
            stack.push((bx, by, cx, cy, mx, my));
        } else {
            let mut vi = |x: usize, y: usize| {
                let k = y * g + x;
                if index[k] == u32::MAX {
                    index[k] = gpos.len() as u32;
                    gpos.push((x, y));
                }
                index[k]
            };
            let (a, b, c) = (vi(ax, ay), vi(bx, by), vi(cx, cy));
            tris.push([a, b, c]);
        }
    }
    let texel = size_m / n as f32;
    let pos: Vec<[f32; 3]> = gpos.iter().map(|&(x, y)| [x as f32 * texel, y as f32 * texel, hv(x, y)]).collect();
    let uv: Vec<[f32; 2]> = gpos.iter().map(|&(x, y)| [x as f32 / n as f32, y as f32 / n as f32]).collect();
    // Wind counter-clockwise seen from +z.
    for t in tris.iter_mut() {
        let (p0, p1, p2) = (pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]);
        let cz = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p1[1] - p0[1]) * (p2[0] - p0[0]);
        // x right, y down the image: seen from +z (a right-handed x, y, z), positive cz is
        // counter-clockwise.
        if cz < 0.0 {
            t.swap(1, 2);
        }
    }
    // Meshlets: group triangles by the stone under their centroid, order each group along a
    // Morton curve, then cut greedily at 64 triangles or 64 vertices.
    let stone_of = |t: &[u32; 3]| -> u32 {
        let Some(s) = stone else { return 0 };
        let (x, y) = t.iter().fold((0usize, 0usize), |a, &v| (a.0 + gpos[v as usize].0, a.1 + gpos[v as usize].1));
        s[((y / 3) % n) * n + (x / 3) % n]
    };
    let morton = |t: &[u32; 3]| -> u64 {
        let (x, y) = t.iter().fold((0u64, 0u64), |a, &v| (a.0 + gpos[v as usize].0 as u64, a.1 + gpos[v as usize].1 as u64));
        let spread = |mut v: u64| {
            v &= 0xFFFF_FFFF;
            v = (v | (v << 16)) & 0x0000_FFFF_0000_FFFF;
            v = (v | (v << 8)) & 0x00FF_00FF_00FF_00FF;
            v = (v | (v << 4)) & 0x0F0F_0F0F_0F0F_0F0F;
            v = (v | (v << 2)) & 0x3333_3333_3333_3333;
            (v | (v << 1)) & 0x5555_5555_5555_5555
        };
        spread(x) | (spread(y) << 1)
    };
    let mut keyed: Vec<(u32, u64, [u32; 3])> = tris.iter().map(|t| (stone_of(t), morton(t), *t)).collect();
    keyed.sort_unstable_by_key(|k| (k.0, k.1));
    let mut out_tris = Vec::with_capacity(keyed.len());
    let mut meshlets = Vec::new();
    let mut i = 0;
    while i < keyed.len() {
        let stone = keyed[i].0;
        let start = out_tris.len() as u32;
        let mut seen: Vec<u32> = Vec::with_capacity(64);
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        while i < keyed.len() && keyed[i].0 == stone && out_tris.len() as u32 - start < 64 {
            let t = keyed[i].2;
            let new = t.iter().filter(|v| !seen.contains(v)).count();
            if seen.len() + new > 64 {
                break;
            }
            for v in t {
                if !seen.contains(&v) {
                    seen.push(v);
                }
                for k in 0..3 {
                    lo[k] = lo[k].min(pos[v as usize][k]);
                    hi[k] = hi[k].max(pos[v as usize][k]);
                }
            }
            out_tris.push(t);
            i += 1;
        }
        meshlets.push(Meshlet { stone, start, count: out_tris.len() as u32 - start, verts: seen.len() as u32, lo, hi });
    }
    MicroMesh { pos, uv, tris: out_tris, meshlets }
}

impl MicroMesh {
    /// As a y-up `Mesh` (x, height, y) for the ray tracer, shifted by `(ox, oz)` metres.
    pub fn to_mesh(&self, ox: f32, oz: f32) -> Mesh {
        let mut m = Mesh::default();
        for (p, uv) in self.pos.iter().zip(&self.uv) {
            m.pos.push(v3(p[0] + ox, p[2], p[1] + oz));
            m.nrm.push(v3(0.0, 1.0, 0.0));
            m.uv.push(*uv);
        }
        // (x, y_img, z) -> (x, z, y_img) flips handedness: swap to keep +y-up faces outward.
        m.tris = self.tris.iter().map(|t| [t[0], t[2], t[1]]).collect();
        m
    }

    /// Largest height error against the field, sampled at every texel (metres).
    pub fn max_error(&self, h: &Field, size_m: f32) -> f32 {
        let n = h.n;
        let texel = size_m / n as f32;
        let mut worst = 0.0f32;
        for t in &self.tris {
            let p = t.map(|v| self.pos[v as usize]);
            let (x0, x1) = (p.iter().map(|q| q[0]).fold(f32::MAX, f32::min), p.iter().map(|q| q[0]).fold(f32::MIN, f32::max));
            let (y0, y1) = (p.iter().map(|q| q[1]).fold(f32::MAX, f32::min), p.iter().map(|q| q[1]).fold(f32::MIN, f32::max));
            let d = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
            if d.abs() < 1e-12 {
                continue;
            }
            let mut y = (y0 / texel).round() as usize;
            while y as f32 * texel <= y1 + 1e-6 {
                let mut x = (x0 / texel).round() as usize;
                while x as f32 * texel <= x1 + 1e-6 {
                    let (px, py) = (x as f32 * texel, y as f32 * texel);
                    let l1 = ((p[1][0] - px) * (p[2][1] - py) - (p[2][0] - px) * (p[1][1] - py)) / d;
                    let l2 = ((p[2][0] - px) * (p[0][1] - py) - (p[0][0] - px) * (p[2][1] - py)) / d;
                    let l3 = 1.0 - l1 - l2;
                    if l1 >= -1e-4 && l2 >= -1e-4 && l3 >= -1e-4 {
                        let z = l1 * p[0][2] + l2 * p[1][2] + l3 * p[2][2];
                        worst = worst.max((z - h.d[(y % n) * n + x % n]).abs());
                    }
                    x += 1;
                }
                y += 1;
            }
        }
        worst
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mesh_is_within_tolerance_and_tiles() {
        let n = 64;
        let h = Field::from_fn(n, |x, y| {
            let (u, v) = (x as f32 / n as f32 * std::f32::consts::TAU, y as f32 / n as f32 * std::f32::consts::TAU);
            0.01 * (2.0 * u).sin() * (3.0 * v).cos() + if (x / 16 + y / 16) % 2 == 0 { 0.005 } else { 0.0 }
        });
        let o = Options { tol: 0.0005, ..Default::default() };
        let m = build(&h, 1.0, None, None, o);
        assert!(m.max_error(&h, 1.0) <= 0.0005 + 1e-6, "error {}", m.max_error(&h, 1.0));
        assert!(m.tris.len() < n * n * 2, "not simplified: {}", m.tris.len());
        // Border vertices: every texel on all four sides.
        let on = |f: &dyn Fn(&[f32; 3]) -> bool| m.pos.iter().filter(|p| f(p)).count();
        let t = 1.0 / n as f32;
        assert_eq!(on(&|p| p[0] < 1e-6), n + 1);
        assert_eq!(on(&|p| (p[0] - 1.0).abs() < 1e-6), n + 1);
        assert_eq!(on(&|p| p[1] < 1e-6), n + 1);
        let _ = t;
        // Meshlets respect the block limits and cover every triangle once.
        assert!(m.meshlets.iter().all(|l| l.count <= 64 && l.verts <= 64));
        assert_eq!(m.meshlets.iter().map(|l| l.count as usize).sum::<usize>(), m.tris.len());
        // All faces point up.
        for t in &m.tris {
            let p = t.map(|v| m.pos[v as usize]);
            let cz = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[0][0]);
            assert!(cz > 0.0);
        }
    }
}
