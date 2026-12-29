//! Triangle meshes for object baking: a tiny vector type, an indexed mesh with UVs, an OBJ
//! loader, 3D noise, and the procedural demo shapes (a weathered boulder on a ground plane and
//! a tree trunk with root flare).
//!
//! Every mesh here carries a *non-overlapping* UV atlas in [0,1)^2, because the bake writes one
//! texel per point of surface: two triangles sharing texels would share sky visibility, moss and
//! dirt that belong to different places.
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub};

/// A 3-vector of f32 (positions, directions, colours).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct V3 {
    /// x.
    pub x: f32,
    /// y (up).
    pub y: f32,
    /// z (north is -z).
    pub z: f32,
}

/// Shorthand constructor.
#[inline]
pub const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}

impl V3 {
    /// All components `s`.
    #[inline]
    pub const fn splat(s: f32) -> V3 {
        v3(s, s, s)
    }
    /// Dot product.
    #[inline]
    pub fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    /// Cross product.
    #[inline]
    pub fn cross(self, o: V3) -> V3 {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    /// Length.
    #[inline]
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    /// Unit vector (zero stays zero).
    #[inline]
    pub fn norm(self) -> V3 {
        let l = self.len();
        if l > 0.0 { self * (1.0 / l) } else { self }
    }
    /// Component-wise product.
    #[inline]
    pub fn hmul(self, o: V3) -> V3 {
        v3(self.x * o.x, self.y * o.y, self.z * o.z)
    }
    /// Component-wise min.
    #[inline]
    pub fn min(self, o: V3) -> V3 {
        v3(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }
    /// Component-wise max.
    #[inline]
    pub fn max(self, o: V3) -> V3 {
        v3(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }
    /// Component by index 0..3.
    #[inline]
    pub fn get(self, i: usize) -> f32 {
        match i {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }
    /// Rec. 709 luminance of a linear colour.
    #[inline]
    pub fn lum(self) -> f32 {
        0.2126 * self.x + 0.7152 * self.y + 0.0722 * self.z
    }
    /// As an array.
    #[inline]
    pub fn arr(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
    /// From an array.
    #[inline]
    pub fn from_arr(a: [f32; 3]) -> V3 {
        v3(a[0], a[1], a[2])
    }
    /// Linear blend toward `o`.
    #[inline]
    pub fn lerp(self, o: V3, t: f32) -> V3 {
        self + (o - self) * t
    }
    /// An orthonormal basis (t, b) completing unit `self` (Frisvad / Duff et al. branchless form).
    pub fn basis(self) -> (V3, V3) {
        let s = if self.z >= 0.0 { 1.0 } else { -1.0 };
        let a = -1.0 / (s + self.z);
        let b = self.x * self.y * a;
        (v3(1.0 + s * self.x * self.x * a, s * b, -s * self.x), v3(b, s + self.y * self.y * a, -self.y))
    }
}

impl Add for V3 {
    type Output = V3;
    #[inline]
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl AddAssign for V3 {
    #[inline]
    fn add_assign(&mut self, o: V3) {
        *self = *self + o;
    }
}
impl Sub for V3 {
    type Output = V3;
    #[inline]
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f32> for V3 {
    type Output = V3;
    #[inline]
    fn mul(self, s: f32) -> V3 {
        v3(self.x * s, self.y * s, self.z * s)
    }
}
impl Div<f32> for V3 {
    type Output = V3;
    #[inline]
    fn div(self, s: f32) -> V3 {
        self * (1.0 / s)
    }
}
impl Neg for V3 {
    type Output = V3;
    #[inline]
    fn neg(self) -> V3 {
        v3(-self.x, -self.y, -self.z)
    }
}

/// An indexed triangle mesh. Vertices on UV seams are duplicated (same position, different
/// UV); `weld` recovers the shared-surface topology the curvature and runoff sims need.
#[derive(Debug, Clone, Default)]
pub struct Mesh {
    /// Positions (metres, object space, +y up).
    pub pos: Vec<V3>,
    /// Smooth vertex normals (unit).
    pub nrm: Vec<V3>,
    /// Atlas UVs in [0,1), v down the image.
    pub uv: Vec<[f32; 2]>,
    /// Triangles, counter-clockwise seen from outside.
    pub tris: Vec<[u32; 3]>,
}

impl Mesh {
    /// Triangle count.
    pub fn tri_count(&self) -> usize {
        self.tris.len()
    }

    /// Unnormalised face normal (length = 2 x area).
    pub fn face_n(&self, t: usize) -> V3 {
        let [a, b, c] = self.tris[t].map(|i| self.pos[i as usize]);
        (b - a).cross(c - a)
    }

    /// For each vertex, the id of the first vertex at the same position (positions quantised
    /// to 10 µm), so seam duplicates share one id.
    pub fn weld(&self) -> Vec<u32> {
        let mut map = std::collections::HashMap::new();
        self.pos
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let k = ((p.x * 1e5).round() as i64, (p.y * 1e5).round() as i64, (p.z * 1e5).round() as i64);
                *map.entry(k).or_insert(i as u32)
            })
            .collect()
    }

    /// Area-weighted smooth normals, shared across UV seams.
    pub fn compute_normals(&mut self) {
        let w = self.weld();
        let mut acc = vec![V3::default(); self.pos.len()];
        for t in 0..self.tris.len() {
            let f = self.face_n(t);
            for &i in &self.tris[t] {
                acc[w[i as usize] as usize] += f;
            }
        }
        self.nrm = (0..self.pos.len()).map(|i| acc[w[i] as usize].norm()).collect();
    }

    /// Append another mesh (indices shifted).
    pub fn append(&mut self, o: &Mesh) {
        let base = self.pos.len() as u32;
        self.pos.extend_from_slice(&o.pos);
        self.nrm.extend_from_slice(&o.nrm);
        self.uv.extend_from_slice(&o.uv);
        self.tris.extend(o.tris.iter().map(|t| t.map(|i| i + base)));
    }

    /// Axis-aligned bounds.
    pub fn bounds(&self) -> (V3, V3) {
        self.pos.iter().fold((V3::splat(f32::MAX), V3::splat(f32::MIN)), |(lo, hi), &p| (lo.min(p), hi.max(p)))
    }

    /// Total surface area (m^2).
    pub fn area(&self) -> f32 {
        (0..self.tris.len()).map(|t| 0.5 * self.face_n(t).len()).sum()
    }

    /// Parse a Wavefront OBJ (`v`, `vt`, `vn`, `f` with polygons fan-triangulated). Every
    /// distinct (v, vt) pair becomes one vertex. Missing normals are computed; missing UVs are
    /// left at zero (the caller must supply an atlas, e.g. `cube_atlas`).
    pub fn from_obj(text: &str) -> Option<Mesh> {
        let mut vs = Vec::new();
        let mut vts = Vec::new();
        let mut vns = Vec::new();
        let mut m = Mesh::default();
        let mut have_n = true;
        let mut map = std::collections::HashMap::new();
        for line in text.lines() {
            let mut it = line.split_whitespace();
            let f = |it: &mut std::str::SplitWhitespace| -> Option<f32> { it.next()?.parse().ok() };
            match it.next() {
                Some("v") => vs.push(v3(f(&mut it)?, f(&mut it)?, f(&mut it)?)),
                Some("vt") => vts.push([f(&mut it)?, f(&mut it).unwrap_or(0.0)]),
                Some("vn") => vns.push(v3(f(&mut it)?, f(&mut it)?, f(&mut it)?)),
                Some("f") => {
                    let mut poly = Vec::new();
                    for c in it {
                        let mut p = c.split('/');
                        let idx = |s: Option<&str>, n: usize| -> Option<usize> {
                            let i: i64 = s.filter(|s| !s.is_empty())?.parse().ok()?;
                            Some(if i < 0 { (n as i64 + i) as usize } else { i as usize - 1 })
                        };
                        let vi = idx(p.next(), vs.len())?;
                        let ti = idx(p.next(), vts.len());
                        let ni = idx(p.next(), vns.len());
                        have_n &= ni.is_some();
                        let id = *map.entry((vi, ti, ni)).or_insert_with(|| {
                            m.pos.push(vs[vi]);
                            let t: [f32; 2] = ti.and_then(|t| vts.get(t).copied()).unwrap_or([0.0, 0.0]);
                            // OBJ v goes up; the atlas v goes down the image.
                            m.uv.push([t[0], 1.0 - t[1]]);
                            m.nrm.push(ni.and_then(|n| vns.get(n).copied()).unwrap_or_default().norm());
                            (m.pos.len() - 1) as u32
                        });
                        poly.push(id);
                    }
                    for k in 1..poly.len().saturating_sub(1) {
                        m.tris.push([poly[0], poly[k], poly[k + 1]]);
                    }
                }
                _ => {}
            }
        }
        if m.tris.is_empty() {
            return None;
        }
        if !have_n {
            m.compute_normals();
        }
        Some(m)
    }

    /// Write as OBJ (positions, UVs, normals).
    pub fn to_obj(&self) -> String {
        use std::fmt::Write;
        let mut s = String::new();
        for p in &self.pos {
            let _ = writeln!(s, "v {} {} {}", p.x, p.y, p.z);
        }
        for t in &self.uv {
            let _ = writeln!(s, "vt {} {}", t[0], 1.0 - t[1]);
        }
        for n in &self.nrm {
            let _ = writeln!(s, "vn {} {} {}", n.x, n.y, n.z);
        }
        for t in &self.tris {
            let [a, b, c] = t.map(|i| i + 1);
            let _ = writeln!(s, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}");
        }
        s
    }
}

// ---------------------------------------------------------------------------------------------
// 3D noise (object-space patterns need no UVs, so they never show seams).

#[inline]
fn hash3(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    crate::rng::hash2(x ^ z.wrapping_mul(0x27d4_eb2d_u32 as i32), y.wrapping_add(z.wrapping_mul(0x1656_67b1)), seed)
}

/// 3D gradient noise in [-1, 1] (unit lattice).
pub fn noise3(p: V3, seed: u32) -> f32 {
    let (x0, y0, z0) = (p.x.floor(), p.y.floor(), p.z.floor());
    let (fx, fy, fz) = (p.x - x0, p.y - y0, p.z - z0);
    let (ix, iy, iz) = (x0 as i32, y0 as i32, z0 as i32);
    let fade = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let g = |dx: i32, dy: i32, dz: i32| {
        let h = hash3(ix + dx, iy + dy, iz + dz, seed);
        // 12 cube-edge gradients (Perlin 2002).
        let (a, b) = (fx - dx as f32, fy - dy as f32);
        let c = fz - dz as f32;
        match h % 12 {
            0 => a + b,
            1 => -a + b,
            2 => a - b,
            3 => -a - b,
            4 => a + c,
            5 => -a + c,
            6 => a - c,
            7 => -a - c,
            8 => b + c,
            9 => -b + c,
            10 => b - c,
            _ => -b - c,
        }
    };
    let (u, v, w) = (fade(fx), fade(fy), fade(fz));
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x00 = l(g(0, 0, 0), g(1, 0, 0), u);
    let x10 = l(g(0, 1, 0), g(1, 1, 0), u);
    let x01 = l(g(0, 0, 1), g(1, 0, 1), u);
    let x11 = l(g(0, 1, 1), g(1, 1, 1), u);
    (l(l(x00, x10, v), l(x01, x11, v), w) * 0.95).clamp(-1.0, 1.0)
}

/// 3D fBm: `freq` cycles per metre at octave 0, amplitude falls 2^-hurst per octave.
pub fn fbm3(p: V3, freq: f32, octaves: u32, hurst: f32, seed: u32) -> f32 {
    let (mut s, mut a, mut norm, mut f) = (0.0, 1.0, 0.0, freq);
    for o in 0..octaves {
        s += a * noise3(p * f + V3::splat(o as f32 * 17.13), seed.wrapping_add(o * 7919));
        norm += a;
        a *= 2f32.powf(-hurst);
        f *= 2.0;
    }
    s / norm
}

// ---------------------------------------------------------------------------------------------
// UV atlases.

/// Six-chart cube atlas for a star-shaped mesh around `centre`: each triangle goes to the cube
/// face its centroid direction points at, and its vertices are projected onto that face
/// (gnomonic, then `atan`-warped, which evens texel size to within ~1.4x across a face). Faces
/// are laid out 3 x 2 with a gutter. Vertices are duplicated per chart.
pub fn cube_atlas(m: &Mesh, centre: V3) -> Mesh {
    const GUT: f32 = 0.012;
    let cell = |face: usize| ((face % 3) as f32 / 3.0, (face / 3) as f32 / 2.0);
    let proj = |d: V3, face: usize| -> [f32; 2] {
        // face: 0 +x, 1 -x, 2 +y, 3 -y, 4 +z, 5 -z ; (a, b) in [-1, 1] on the face.
        let (major, a, b) = match face {
            0 => (d.x, -d.z, -d.y),
            1 => (-d.x, d.z, -d.y),
            2 => (d.y, d.x, d.z),
            3 => (-d.y, d.x, -d.z),
            4 => (d.z, d.x, -d.y),
            _ => (-d.z, -d.x, -d.y),
        };
        let m = major.max(1e-3);
        // Warp tan -> angle so equal angles get equal texels.
        let w = |t: f32| (t / m).atan() / std::f32::consts::FRAC_PI_4;
        let (a, b) = (w(a), w(b));
        let (cx, cy) = cell(face);
        // Charts may reach ~1.15 beyond the face edge (straddling triangles); leave room.
        let s = 0.5 / 1.18;
        let span_x = 1.0 / 3.0 - 2.0 * GUT;
        let span_y = 0.5 - 2.0 * GUT;
        [cx + GUT + (0.5 + a * s) * span_x, cy + GUT + (0.5 + b * s) * span_y]
    };
    let mut out = Mesh::default();
    let mut map = std::collections::HashMap::new();
    for t in &m.tris {
        let c = (m.pos[t[0] as usize] + m.pos[t[1] as usize] + m.pos[t[2] as usize]) / 3.0 - centre;
        let ac = v3(c.x.abs(), c.y.abs(), c.z.abs());
        let face = if ac.x >= ac.y && ac.x >= ac.z {
            if c.x > 0.0 { 0 } else { 1 }
        } else if ac.y >= ac.z {
            if c.y > 0.0 { 2 } else { 3 }
        } else if c.z > 0.0 {
            4
        } else {
            5
        };
        let nt = t.map(|i| {
            *map.entry((i, face)).or_insert_with(|| {
                out.pos.push(m.pos[i as usize]);
                out.nrm.push(m.nrm[i as usize]);
                out.uv.push(proj((m.pos[i as usize] - centre).norm(), face));
                (out.pos.len() - 1) as u32
            })
        });
        out.tris.push(nt);
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Procedural shapes.

/// Unit icosphere with `level` subdivisions (20 * 4^level triangles), welded.
pub fn icosphere(level: u32) -> Mesh {
    let t = (1.0 + 5f32.sqrt()) / 2.0;
    let mut pos: Vec<V3> = [
        (-1.0, t, 0.0), (1.0, t, 0.0), (-1.0, -t, 0.0), (1.0, -t, 0.0),
        (0.0, -1.0, t), (0.0, 1.0, t), (0.0, -1.0, -t), (0.0, 1.0, -t),
        (t, 0.0, -1.0), (t, 0.0, 1.0), (-t, 0.0, -1.0), (-t, 0.0, 1.0),
    ]
    .iter()
    .map(|&(x, y, z)| v3(x, y, z).norm())
    .collect();
    let mut tris: Vec<[u32; 3]> = vec![
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
        [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
        [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    for _ in 0..level {
        let mut mid = std::collections::HashMap::new();
        let mut get = |a: u32, b: u32, pos: &mut Vec<V3>| -> u32 {
            *mid.entry((a.min(b), a.max(b))).or_insert_with(|| {
                pos.push(((pos[a as usize] + pos[b as usize]) * 0.5).norm());
                (pos.len() - 1) as u32
            })
        };
        let mut nt = Vec::with_capacity(tris.len() * 4);
        for &[a, b, c] in &tris {
            let ab = get(a, b, &mut pos);
            let bc = get(b, c, &mut pos);
            let ca = get(c, a, &mut pos);
            nt.extend_from_slice(&[[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        tris = nt;
    }
    let n = pos.clone();
    Mesh { uv: vec![[0.0; 2]; pos.len()], nrm: n, pos, tris }
}

/// Smooth minimum (polynomial, blend width `k`): joins two surfaces with a fillet.
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

/// A weathered boulder: an icosphere pushed out to a radial shape made of an ellipsoid, a few
/// fracture planes (rock splits along joints, so boulders keep flat faces) filleted by
/// weathering (smooth-min: corners erode fastest because they are attacked from two sides),
/// and self-affine fBm for the knobbly surface. Sunk 12% of its height into the ground like a
/// boulder that settled. `level` 5 gives 20,480 triangles. Returns the mesh with a cube atlas.
pub fn boulder(seed: u64, level: u32, radius: f32) -> Mesh {
    let mut m = icosphere(level);
    let s = seed as u32;
    let mut rng = crate::rng::Rng::new(seed ^ 0xB0);
    let ell = v3(1.0, 0.68, 0.86);
    let planes: Vec<(V3, f32)> = (0..7)
        .map(|_| {
            let mut d = v3(rng.normal(), rng.normal() * 0.6, rng.normal()).norm();
            if d.y < -0.4 {
                d.y = -d.y;
            }
            (d, rng.range(0.70, 0.86))
        })
        .collect();
    for p in m.pos.iter_mut() {
        let d = *p;
        // Ellipsoid radius along d.
        let e = 1.0 / ((d.x / ell.x).powi(2) + (d.y / ell.y).powi(2) + (d.z / ell.z).powi(2)).sqrt();
        let mut r = e * (1.0 + 0.16 * fbm3(d, 1.2, 2, 0.5, s));
        for &(n, o) in &planes {
            let c = d.dot(n);
            if c > 0.05 {
                r = smin(r, o / c, 0.10);
            }
        }
        r *= 1.0 + 0.035 * fbm3(d, 4.0, 3, 0.6, s ^ 7) + 0.010 * fbm3(d, 22.0, 3, 0.8, s ^ 9);
        *p = d * (r * radius);
    }
    let (lo, hi) = m.bounds();
    let sink = lo.y + 0.12 * (hi.y - lo.y);
    for p in m.pos.iter_mut() {
        p.y -= sink;
    }
    m.compute_normals();
    let (lo, hi) = m.bounds();
    let mut c = (lo + hi) * 0.5;
    c.y = 0.5 * (lo.y + hi.y);
    cube_atlas(&m, c)
}

/// A flat ground quad `size` metres across centred at the origin (y = 0), split `cells` times
/// each way so large triangles do not spoil ray precision; planar UVs.
pub fn ground(size: f32, cells: usize) -> Mesh {
    let mut m = Mesh::default();
    for j in 0..=cells {
        for i in 0..=cells {
            let (u, v) = (i as f32 / cells as f32, j as f32 / cells as f32);
            m.pos.push(v3((u - 0.5) * size, 0.0, (v - 0.5) * size));
            m.nrm.push(v3(0.0, 1.0, 0.0));
            m.uv.push([u * 0.998 + 0.001, v * 0.998 + 0.001]);
        }
    }
    let w = cells as u32 + 1;
    for j in 0..cells as u32 {
        for i in 0..cells as u32 {
            let a = j * w + i;
            // +y faces up: (x right, z toward viewer) -> wind a, a+w, a+1.
            m.tris.push([a, a + w, a + 1]);
            m.tris.push([a + 1, a + w, a + w + 1]);
        }
    }
    m
}

/// A tree-trunk segment `height` metres tall with mean radius `r0`, root flare (the trunk
/// widens toward the ground because the tree lays down extra wood where bending stress
/// peaks) and buttress roots (lobes running out along the ground), plus a capped top.
/// UVs: side unwrapped cylindrically into v in [0, 0.84], cap disk in the top strip.
/// `around` x `up` quads on the side.
pub fn trunk(seed: u64, height: f32, r0: f32, around: usize, up: usize) -> Mesh {
    let s = seed as u32;
    let mut rng = crate::rng::Rng::new(seed ^ 0x7A);
    let lobes: Vec<(f32, f32, f32)> = (0..5)
        .map(|k| (k as f32 / 5.0 * std::f32::consts::TAU + rng.range(-0.4, 0.4), rng.range(0.6, 1.2), rng.range(0.25, 0.5)))
        .collect();
    let y0 = -0.08;
    let radius = |th: f32, y: f32| -> f32 {
        let h = (y - y0).max(0.0);
        let mut r = r0 * (1.0 + 0.55 * (-h / 0.35).exp());
        for &(a, amp, len) in &lobes {
            let d = ((th - a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI).abs();
            r += r0 * amp * (-(d / 0.32).powi(2)).exp() * (-h / len).exp();
        }
        let d = v3(th.cos(), y * 0.7, th.sin());
        r * (1.0 + 0.04 * fbm3(d, 2.0, 3, 0.6, s))
    };
    let mut m = Mesh::default();
    let vmax = 0.84;
    for j in 0..=up {
        // Rows packed tighter near the ground where the flare curves fastest.
        let t = j as f32 / up as f32;
        let y = y0 + height * (0.55 * t + 0.45 * t * t);
        for i in 0..=around {
            let th = i as f32 / around as f32 * std::f32::consts::TAU;
            let r = radius(th, y);
            m.pos.push(v3(r * th.cos(), y, -r * th.sin()));
            m.nrm.push(V3::default());
            m.uv.push([0.002 + 0.996 * i as f32 / around as f32, 0.002 + (vmax - 0.004) * (1.0 - t)]);
        }
    }
    let w = around as u32 + 1;
    for j in 0..up as u32 {
        for i in 0..around as u32 {
            let a = j * w + i;
            // theta increases counter-clockwise seen from above (x, -z), outward winding:
            m.tris.push([a, a + 1, a + w]);
            m.tris.push([a + 1, a + w + 1, a + w]);
        }
    }
    // Cap: fan around the top ring.
    let top = up as u32 * w;
    let ytop = m.pos[top as usize].y;
    let centre = m.pos.len() as u32;
    let (cu, cv, cr) = (0.5, 0.92, 0.07);
    m.pos.push(v3(0.0, ytop, 0.0));
    m.nrm.push(V3::default());
    m.uv.push([cu, cv]);
    for i in 0..=around as u32 {
        let p = m.pos[(top + i) as usize];
        let th = i as f32 / around as f32 * std::f32::consts::TAU;
        m.pos.push(p);
        m.nrm.push(V3::default());
        m.uv.push([cu + cr * th.cos() * 0.5 / 0.5, cv - cr * th.sin()]);
    }
    for i in 0..around as u32 {
        m.tris.push([centre, centre + 1 + i, centre + 2 + i]);
    }
    m.compute_normals();
    // The cap must not share smooth normals with the side: give it a flat normal.
    for i in centre as usize..m.pos.len() {
        m.nrm[i] = v3(0.0, 1.0, 0.0);
    }
    m
}
