//! Small math kernel of the engine: 3-vectors, 4x4 row-major matrices with the column-vector
//! convention (`p' = M p`, translation in m[3], m[7], m[11] — the same convention as
//! `techne_core::model`), deterministic random numbers and the tileable noise shared by the
//! procedural textures and the city kit. 1 unit = 1 metre, +Z is up (the cinematic-city kit is Z-up).

pub type V3 = [f32; 3];
pub type V2 = [f32; 2];
pub type Col = [f32; 3];

#[inline]
pub fn v3(x: f32, y: f32, z: f32) -> V3 {
    [x, y, z]
}
#[inline]
pub fn v3s(a: f32) -> V3 {
    [a, a, a]
}
#[inline]
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
#[inline]
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
pub fn mul(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
#[inline]
pub fn mulv(a: V3, b: V3) -> V3 {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}
#[inline]
pub fn neg(a: V3) -> V3 {
    [-a[0], -a[1], -a[2]]
}
#[inline]
pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
#[inline]
pub fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}
#[inline]
pub fn norm(a: V3) -> V3 {
    let l = len(a);
    if l > 1e-12 {
        mul(a, 1.0 / l)
    } else {
        [0.0, 0.0, 0.0]
    }
}
#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
#[inline]
pub fn lerp3(a: V3, b: V3, t: f32) -> V3 {
    [
        lerp(a[0], b[0], t),
        lerp(a[1], b[1], t),
        lerp(a[2], b[2], t),
    ]
}
#[inline]
pub fn mixc(a: Col, b: Col, t: f32) -> Col {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}
#[inline]
pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
#[inline]
pub fn sat(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}
#[inline]
pub fn frac(x: f32) -> f32 {
    x - x.floor()
}
#[inline]
pub fn mixf(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// `np.interp(x, xs, ys)` for a short key list.
pub fn interp(x: f32, xs: &[f32], ys: &[f32]) -> f32 {
    if xs.is_empty() {
        return 0.0;
    }
    if x <= xs[0] {
        return ys[0];
    }
    let n = xs.len();
    if x >= xs[n - 1] {
        return ys[n - 1];
    }
    for i in 0..n - 1 {
        if x <= xs[i + 1] {
            let t = (x - xs[i]) / (xs[i + 1] - xs[i]).max(1e-12);
            return ys[i] + (ys[i + 1] - ys[i]) * t;
        }
    }
    ys[n - 1]
}

// ================================================================== 4x4 matrices
/// Row-major 4x4 matrix, column-vector convention (`p' = M p`): translation in 3, 7, 11.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4(pub [f32; 16]);

impl Default for Mat4 {
    fn default() -> Self {
        Mat4::IDENTITY
    }
}

impl Mat4 {
    pub const IDENTITY: Mat4 = Mat4([
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ]);
    pub fn t(x: f32, y: f32, z: f32) -> Mat4 {
        let mut m = Mat4::IDENTITY.0;
        m[3] = x;
        m[7] = y;
        m[11] = z;
        Mat4(m)
    }
    pub fn tv(p: V3) -> Mat4 {
        Mat4::t(p[0], p[1], p[2])
    }
    pub fn s(x: f32, y: f32, z: f32) -> Mat4 {
        Mat4([x, 0., 0., 0., 0., y, 0., 0., 0., 0., z, 0., 0., 0., 0., 1.])
    }
    /// Rotation by `deg` degrees about axis 0=x, 1=y, 2=z.
    pub fn r(deg: f32, axis: u8) -> Mat4 {
        let a = deg.to_radians();
        let (c, s) = (a.cos(), a.sin());
        let mut m = Mat4::IDENTITY.0;
        let (i, j) = match axis {
            0 => (1, 2),
            1 => (2, 0),
            _ => (0, 1),
        };
        m[i * 4 + i] = c;
        m[i * 4 + j] = -s;
        m[j * 4 + i] = s;
        m[j * 4 + j] = c;
        Mat4(m)
    }
    pub fn mul(self, o: Mat4) -> Mat4 {
        let mut r = [0.0f32; 16];
        for i in 0..4 {
            for j in 0..4 {
                let mut s = 0.0;
                for k in 0..4 {
                    s += self.0[i * 4 + k] * o.0[k * 4 + j];
                }
                r[i * 4 + j] = s;
            }
        }
        Mat4(r)
    }
    pub fn point(self, p: V3) -> V3 {
        let m = &self.0;
        [
            m[0] * p[0] + m[1] * p[1] + m[2] * p[2] + m[3],
            m[4] * p[0] + m[5] * p[1] + m[6] * p[2] + m[7],
            m[8] * p[0] + m[9] * p[1] + m[10] * p[2] + m[11],
        ]
    }
    pub fn dir(self, d: V3) -> V3 {
        let m = &self.0;
        [
            m[0] * d[0] + m[1] * d[1] + m[2] * d[2],
            m[4] * d[0] + m[5] * d[1] + m[6] * d[2],
            m[8] * d[0] + m[9] * d[1] + m[10] * d[2],
        ]
    }
    pub fn to_rows(self) -> [[f32; 4]; 4] {
        let m = self.0;
        [
            [m[0], m[1], m[2], m[3]],
            [m[4], m[5], m[6], m[7]],
            [m[8], m[9], m[10], m[11]],
            [m[12], m[13], m[14], m[15]],
        ]
    }
    pub fn from_rows2(r: [[f32; 3]; 2], t: [f32; 2]) -> Mat4 {
        Mat4([
            r[0][0], r[0][1], t[0], 0.0, r[1][0], r[1][1], t[1], 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0,
            0.0, 1.0,
        ])
    }
    /// Deterministic "random rotation" matrix built from an RNG stream (instancing helpers).
    pub fn from_rng(r: &mut Rng) -> Mat4 {
        let yaw = r.range(0.0, 360.0);
        let pitch = r.range(-14.0, 14.0);
        let roll = r.range(-14.0, 14.0);
        let s = r.range(0.75, 1.25);
        Mat4::r(yaw, 2)
            .mul(Mat4::r(pitch, 0))
            .mul(Mat4::r(roll, 1))
            .mul(Mat4::s(s, s, s))
    }
}

/// Column 0, 1, 2 of `m` — the image of the X, Y and Z axes.
pub fn m_col(m: Mat4, c: usize) -> V3 {
    [m.0[c], m.0[4 + c], m.0[8 + c]]
}

/// Frame whose +Z runs `p0 -> p1` (origin `p0`), +Y closest to `up`; returns (matrix, length).
/// Port of `lib/core.py: frame`.
pub fn frame(p0: V3, p1: V3, up: V3) -> (Mat4, f32) {
    let mut z = sub(p1, p0);
    let l = len(z);
    z = mul(z, 1.0 / l.max(1e-9));
    let mut u = up;
    let ul = len(u).max(1e-9);
    if (dot(z, u) / ul).abs() > 0.999 {
        u = if z[1].abs() < 0.9 {
            [0.0, 1.0, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
    }
    let mut x = cross(u, z);
    let xl = len(x).max(1e-9);
    x = mul(x, 1.0 / xl);
    let y = cross(z, x);
    let mut m = [0.0f32; 16];
    for i in 0..3 {
        m[i * 4 + 0] = x[i];
        m[i * 4 + 1] = y[i];
        m[i * 4 + 2] = z[i];
    }
    m[3] = p0[0];
    m[7] = p0[1];
    m[11] = p0[2];
    m[15] = 1.0;
    (Mat4(m), l)
}

/// Apply a 4x4 to every vertex row (`V @ R^T + t`); `None` returns a copy. Port of
/// `_x(V, m)` in `lib/core.py`.
pub fn xform(verts: &[V3], m: Option<Mat4>) -> Vec<V3> {
    match m {
        Some(mm) => verts.iter().map(|&p| mm.point(p)).collect(),
        None => verts.to_vec(),
    }
}

/// In-place [`xform`].
pub fn xform_in_place(verts: &mut [V3], m: Option<Mat4>) {
    if let Some(mm) = m {
        for p in verts {
            *p = mm.point(*p);
        }
    }
}

/// Row-major rotation matrix (Rz * Ry * Rx, degrees) — the same order `techne_core::model::Transform` uses.
pub fn rot_xyz(deg: V3) -> [[f32; 3]; 3] {
    let (sx, cx) = deg[0].to_radians().sin_cos();
    let (sy, cy) = deg[1].to_radians().sin_cos();
    let (sz, cz) = deg[2].to_radians().sin_cos();
    [
        [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
        [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
        [-sy, cy * sx, cy * cx],
    ]
}

/// Mat4 from location, rotation (degrees, XYZ order like the modelagem) and scale.
pub fn trs(loc: V3, rot: V3, scale: V3) -> Mat4 {
    let r = rot_xyz(rot);
    let mut m = [0.0f32; 16];
    for row in 0..3 {
        for c in 0..3 {
            m[row * 4 + c] = r[row][c] * scale[c];
        }
    }
    m[3] = loc[0];
    m[7] = loc[1];
    m[11] = loc[2];
    m[15] = 1.0;
    Mat4(m)
}

// ================================================================== random numbers
/// CRC-32 (IEEE), the same polynomial Python's `zlib.crc32` uses, so string seeds match the kit.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in bytes {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
    }
    !c
}

/// `rng(seed)` from `lib/core.py`: deterministic stream seeded by the CRC-32 of `seed`
/// (`ToString` accepts strings, numbers, etc., like `str(seed)` in Python).
pub fn rng<S: ToString>(seed: S) -> Rng {
    Rng::from_str(&seed.to_string())
}

/// SplitMix64 generator: tiny, fast, deterministic, the same stream on every machine.
#[derive(Clone, Debug)]
pub struct Rng(pub u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03)
    }
    /// Seed from anything printable (`rng(seed)` in `lib/core.py` hashes `str(seed)` with crc32).
    pub fn from_str(seed: &str) -> Rng {
        let h = (crc32(seed.as_bytes()) as u64) << 16 | (seed.len() as u64);
        Rng::new(h.max(1))
    }
    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// uniform in [0, 1)
    #[inline]
    pub fn f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }
    /// `rng.random()` in numpy: [0, 1)
    #[inline]
    pub fn random(&mut self) -> f32 {
        self.f32()
    }
    #[inline]
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f32()
    }
    /// `rng.uniform(a, b)`: uniform in `[a, b)`.
    #[inline]
    pub fn uniform(&mut self, a: f32, b: f32) -> f32 {
        self.range(a, b)
    }
    /// `rng.integers(lo, hi)`: uniform integer in `[lo, hi)`.
    #[inline]
    pub fn integers(&mut self, lo: usize, hi: usize) -> usize {
        if hi <= lo {
            return lo;
        }
        lo + self.usize(hi - lo)
    }
    /// Vector form of [`Rng::integers`] (`rng.integers(lo, hi, n)`).
    pub fn integers_n(&mut self, lo: usize, hi: usize, n: usize) -> Vec<usize> {
        (0..n).map(|_| self.integers(lo, hi)).collect()
    }
    /// `rng.choice(n)`: uniform index in `0..n`.
    #[inline]
    pub fn choice(&mut self, n: usize) -> usize {
        self.usize(n)
    }
    /// normal(0, sd) via the sum of uniforms (Irwin–Hall, good enough for jitter).
    #[inline]
    pub fn normal(&mut self, sd: f32) -> f32 {
        let s: f32 = (0..6).map(|_| self.f32()).sum::<f32>() - 3.0;
        s * sd * 0.7071
    }
    #[inline]
    pub fn normal3(&mut self, sd: f32) -> V3 {
        [self.normal(sd), self.normal(sd), self.normal(sd)]
    }
    pub fn usize(&mut self, n: usize) -> usize {
        (self.next_u64() % (n as u64).max(1)) as usize
    }
}

// ================================================================== hashes + noise
#[inline]
fn u2f(u: u32) -> f32 {
    ((u >> 8) as f32) / ((1u32 << 24) as f32)
}

/// White noise in [0, 1) from three lattice coordinates (Blender White Noise node stand-in).
#[inline]
pub fn hash3(x: f32, y: f32, z: f32) -> f32 {
    let mut h = (x.floor() as i32 as u32).wrapping_mul(0x9E37_79B9)
        ^ (y.floor() as i32 as u32).wrapping_mul(0x85EB_CA6B)
        ^ (z.floor() as i32 as u32).wrapping_mul(0xC2B2_AE35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    u2f(h)
}
#[inline]
pub fn hash2(x: f32, y: f32) -> f32 {
    hash3(x, y, 11.0)
}
#[inline]
pub fn hash1x(x: f32) -> f32 {
    hash3(x, 3.0, 5.0)
}

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Tileable 2-D value noise in [0, 1]; `period` lattice cells repeat along both axes.
pub fn pnoise2(x: f32, y: f32, period: u32) -> f32 {
    let p = period.max(1) as i32;
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - xi as f32, y - yi as f32);
    let h =
        |i: i32, j: i32| -> f32 { hash2((i.rem_euclid(p)) as f32, (j.rem_euclid(p)) as f32 + 0.5) };
    let (u, v) = (fade(fx), fade(fy));
    let a = h(xi, yi) + (h(xi + 1, yi) - h(xi, yi)) * u;
    let b = h(xi, yi + 1) + (h(xi + 1, yi + 1) - h(xi, yi + 1)) * u;
    a + (b - a) * v
}

/// Non-periodic 2-D value-noise fbm in [0, 1] (mean 0.5); `oct` octaves.
pub fn fbm2(x: f32, y: f32, oct: u32) -> f32 {
    let mut s = 0.0;
    let mut a = 0.5;
    let mut f = 1.0;
    let mut norm_s = 0.0;
    for o in 0..oct {
        let oo = o as f32 * 31.7;
        s += a * pnoise2(x * f + oo, y * f - oo * 0.6, 64);
        norm_s += a;
        a *= 0.5;
        f *= 2.0;
    }
    s / norm_s
}

/// 3-D value noise in [0, 1] (non-periodic).
pub fn noise3(x: f32, y: f32, z: f32) -> f32 {
    let (xi, yi, zi) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
    let (fx, fy, fz) = (x - xi as f32, y - yi as f32, z - zi as f32);
    let h =
        |i: i32, j: i32, k: i32| -> f32 { hash3(i as f32 + 0.5, j as f32 + 0.5, k as f32 + 0.5) };
    let (u, v, w) = (fade(fx), fade(fy), fade(fz));
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x00 = l(h(xi, yi, zi), h(xi + 1, yi, zi), u);
    let x10 = l(h(xi, yi + 1, zi), h(xi + 1, yi + 1, zi), u);
    let x01 = l(h(xi, yi, zi + 1), h(xi + 1, yi, zi + 1), u);
    let x11 = l(h(xi, yi + 1, zi + 1), h(xi + 1, yi + 1, zi + 1), u);
    l(l(x00, x10, v), l(x01, x11, v), w)
}

/// 3-D fbm in [0, 1].
pub fn fbm3(x: f32, y: f32, z: f32, oct: u32) -> f32 {
    let mut s = 0.0;
    let mut a = 0.5;
    let mut f = 1.0;
    let mut n = 0.0;
    for o in 0..oct {
        let oo = o as f32 * 17.3;
        s += a * noise3(x * f + oo, y * f - oo * 0.5, z * f + oo * 0.25);
        n += a;
        a *= 0.5;
        f *= 2.03;
    }
    s / n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }
    fn close3(a: V3, b: V3) -> bool {
        (0..3).all(|i| close(a[i], b[i]))
    }

    #[test]
    fn transforms_t_s_r_equivalentes_ao_kit() {
        // T(x, y, z): translação na última coluna (row-major: 3, 7, 11)
        let t = Mat4::t(1.5, -2.0, 3.25);
        assert_eq!(
            t.0,
            [1.0, 0.0, 0.0, 1.5, 0.0, 1.0, 0.0, -2.0, 0.0, 0.0, 1.0, 3.25, 0.0, 0.0, 0.0, 1.0]
        );
        assert!(close3(t.point([0.5, 0.5, 0.5]), [2.0, -1.5, 3.75]));

        // S(x, y, z): diagonal; S(x) do kit é S(x, x, x)
        let s = Mat4::s(2.0, 3.0, 4.0);
        assert_eq!(
            s.0,
            [2.0, 0.0, 0.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 0.0, 1.0]
        );
        assert!(close3(s.point([1.0, -2.0, 0.5]), [2.0, -6.0, 2.0]));
        let su = Mat4::s(1.5, 1.5, 1.5);
        assert!(close3(su.point([1.0, -2.0, 0.5]), [1.5, -3.0, 0.75]));

        // R(deg, axis): mesma convenção de eixos do kit (x=0, y=1, z=2)
        let rz = Mat4::r(90.0, 2);
        let expect_z = [
            0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        for i in 0..16 {
            assert!(close(rz.0[i], expect_z[i]), "rz[{i}] = {}", rz.0[i]);
        }
        assert!(close3(rz.point([1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]));

        let rx = Mat4::r(90.0, 0);
        assert!(close3(rx.point([0.0, 1.0, 0.0]), [0.0, 0.0, 1.0]));
        let ry = Mat4::r(90.0, 1);
        assert!(close3(ry.point([1.0, 0.0, 0.0]), [0.0, 0.0, -1.0]));
        let r180 = Mat4::r(180.0, 2);
        assert!(close3(r180.point([1.0, 2.0, 3.0]), [-1.0, -2.0, 3.0]));

        // T @ R: primeiro gira, depois translada (igual às multiplicações do numpy)
        let tr = t.mul(rz);
        assert!(close3(tr.point([1.0, 0.0, 0.0]), [1.5, -1.0, 3.25]));
    }

    #[test]
    fn frame_alinha_z_e_y_como_o_kit() {
        // p0=(1,2,3) -> p1=(4,6,3), z=(3,4,0)/5, up=+Z -> x=(-4,3,0)/5, y=(0,0,1)
        let (m, l) = frame([1.0, 2.0, 3.0], [4.0, 6.0, 3.0], [0.0, 0.0, 1.0]);
        assert!(close(l, 5.0));
        let expect = [
            -0.8, 0.0, 0.6, 1.0, 0.6, 0.0, 0.8, 2.0, 0.0, 1.0, 0.0, 3.0, 0.0, 0.0, 0.0, 1.0,
        ];
        for i in 0..16 {
            assert!(close(m.0[i], expect[i]), "frame[{i}] = {}", m.0[i]);
        }
        assert!(close3(m.point([0.0, 0.0, 0.0]), [1.0, 2.0, 3.0]));
        assert!(close3(m.point([0.0, 0.0, 5.0]), [4.0, 6.0, 3.0]));
        assert!(close3(m_col(m, 0), [-0.8, 0.6, 0.0]));
        assert!(close3(m_col(m, 1), [0.0, 0.0, 1.0]));
        assert!(close3(m_col(m, 2), [0.6, 0.8, 0.0]));

        // up paralelo a z: fallback (z[1] < .9) u=+Y -> x=+X, y=+Y, z=+Z
        let (mv, lv) = frame([0.0, 0.0, 0.0], [0.0, 0.0, 2.0], [0.0, 0.0, 1.0]);
        assert!(close(lv, 2.0));
        assert_eq!(mv, Mat4::IDENTITY);
        // z=+Y: like Python fallback u=+X -> x=(0,0,1), y=(1,0,0), z=(0,1,0)
        let (my, ly) = frame([0.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 1.0, 0.0]);
        assert!(close(ly, 2.0));
        assert!(close3(my.point([1.0, 0.0, 0.0]), [0.0, 0.0, 1.0]));
        assert!(close3(my.point([0.0, 1.0, 0.0]), [1.0, 0.0, 0.0]));
        assert!(close3(my.point([0.0, 0.0, 1.0]), [0.0, 1.0, 0.0]));

        // comprimento zero: retorna L=0 e matriz finita com origem p0
        let (mz, lz) = frame([2.0, 3.0, 4.0], [2.0, 3.0, 4.0], [0.0, 0.0, 1.0]);
        assert_eq!(lz, 0.0);
        assert!(mz.0.iter().all(|v| v.is_finite()));
        assert!(close3(mz.point([0.0, 0.0, 0.0]), [2.0, 3.0, 4.0]));
    }

    #[test]
    fn xform_equivale_a_ponto_e_none_copia() {
        let m = Mat4::t(1.0, 2.0, 3.0)
            .mul(Mat4::r(90.0, 2))
            .mul(Mat4::s(2.0, 1.0, 1.0));
        let verts = vec![
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [-1.0, 0.5, 2.0],
            [3.0, -2.0, 0.25],
        ];
        let out = xform(&verts, Some(m));
        assert_eq!(out.len(), verts.len());
        for (i, &p) in verts.iter().enumerate() {
            assert!(close3(out[i], m.point(p)));
        }
        assert_eq!(xform(&verts, None), verts);
        let mut inplace = verts.clone();
        xform_in_place(&mut inplace, Some(m));
        assert_eq!(inplace, out);
        xform_in_place(&mut inplace, None);
        assert_eq!(inplace, out);
    }

    #[test]
    fn rng_usa_crc32_do_kit_e_metodos_sao_deterministicos() {
        // mesmos valores do zlib.crc32 do Python
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b"abc"), 0x3524_41C2);

        let mut a = rng("seed");
        let mut b = Rng::from_str("seed");
        for _ in 0..8 {
            assert_eq!(a.random(), b.random());
        }
        let mut r = rng("metodos");
        for _ in 0..64 {
            let v = r.random();
            assert!((0.0..1.0).contains(&v));
            let u = r.uniform(-2.0, 3.0);
            assert!(u >= -2.0 && u <= 3.0);
            let i = r.integers(2, 5);
            assert!((2..5).contains(&i));
            assert!(r.choice(7) < 7);
        }
        let v1 = rng("vetor").integers_n(1, 4, 6);
        let v2 = rng("vetor").integers_n(1, 4, 6);
        assert_eq!(v1, v2);
        assert_eq!(v1.len(), 6);
        assert!(v1.iter().all(|&i| (1..4).contains(&i)));
        // high <= low devolve low (sem pânico)
        let mut edge = rng("edge");
        assert_eq!(edge.integers(3, 3), 3);
        assert_eq!(edge.integers(4, 2), 4);
    }
}
