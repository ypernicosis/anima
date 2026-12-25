//! Minimal linear algebra: Vec3, Mat4 (row-major, column-vector convention).

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}

impl std::ops::Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl std::ops::Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl std::ops::Mul<f32> for V3 {
    type Output = V3;
    fn mul(self, s: f32) -> V3 {
        v3(self.x * s, self.y * s, self.z * s)
    }
}
impl std::ops::Mul<V3> for V3 {
    type Output = V3;
    fn mul(self, o: V3) -> V3 {
        v3(self.x * o.x, self.y * o.y, self.z * o.z)
    }
}
impl std::ops::AddAssign for V3 {
    fn add_assign(&mut self, o: V3) {
        self.x += o.x;
        self.y += o.y;
        self.z += o.z;
    }
}
impl std::ops::MulAssign<f32> for V3 {
    fn mul_assign(&mut self, s: f32) {
        self.x *= s;
        self.y *= s;
        self.z *= s;
    }
}
impl std::ops::Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        v3(-self.x, -self.y, -self.z)
    }
}

impl V3 {
    pub fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: V3) -> V3 {
        v3(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn norm(self) -> V3 {
        let l = self.len();
        if l > 1e-20 {
            self * (1.0 / l)
        } else {
            self
        }
    }
    pub fn lerp(self, o: V3, t: f32) -> V3 {
        self + (o - self) * t
    }
    pub fn maxc(self, m: f32) -> V3 {
        v3(self.x.max(m), self.y.max(m), self.z.max(m))
    }
    pub fn to_arr(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
}

/// Row-major 4x4. `Mul` composes like matrix*matrix with column vectors.
#[derive(Clone, Copy, Debug)]
pub struct M4 {
    pub m: [f32; 16],
}

impl Default for M4 {
    fn default() -> Self {
        M4::identity()
    }
}

impl M4 {
    pub fn identity() -> M4 {
        let mut m = [0.0f32; 16];
        m[0] = 1.0;
        m[5] = 1.0;
        m[10] = 1.0;
        m[15] = 1.0;
        M4 { m }
    }
    pub fn from_cols(c: [[f32; 4]; 4]) -> M4 {
        // c[col][row]
        let mut m = [0.0f32; 16];
        for col in 0..4 {
            for row in 0..4 {
                m[row * 4 + col] = c[col][row];
            }
        }
        M4 { m }
    }
    pub fn col(&self, i: usize) -> [f32; 4] {
        [self.m[i], self.m[4 + i], self.m[8 + i], self.m[12 + i]]
    }
    pub fn at(&self, r: usize, c: usize) -> f32 {
        self.m[r * 4 + c]
    }

    pub fn mul(&self, o: &M4) -> M4 {
        let mut r = [0.0f32; 16];
        for i in 0..4 {
            for j in 0..4 {
                let mut s = 0.0;
                for k in 0..4 {
                    s += self.m[i * 4 + k] * o.m[k * 4 + j];
                }
                r[i * 4 + j] = s;
            }
        }
        M4 { m: r }
    }
    pub fn point(&self, p: V3) -> V3 {
        v3(
            self.m[0] * p.x + self.m[1] * p.y + self.m[2] * p.z + self.m[3],
            self.m[4] * p.x + self.m[5] * p.y + self.m[6] * p.z + self.m[7],
            self.m[8] * p.x + self.m[9] * p.y + self.m[10] * p.z + self.m[11],
        )
    }
    pub fn dir(&self, p: V3) -> V3 {
        v3(
            self.m[0] * p.x + self.m[1] * p.y + self.m[2] * p.z,
            self.m[4] * p.x + self.m[5] * p.y + self.m[6] * p.z,
            self.m[8] * p.x + self.m[9] * p.y + self.m[10] * p.z,
        )
    }
    pub fn point4(&self, p: V3) -> [f32; 4] {
        [
            self.m[0] * p.x + self.m[1] * p.y + self.m[2] * p.z + self.m[3],
            self.m[4] * p.x + self.m[5] * p.y + self.m[6] * p.z + self.m[7],
            self.m[8] * p.x + self.m[9] * p.y + self.m[10] * p.z + self.m[11],
            self.m[12] * p.x + self.m[13] * p.y + self.m[14] * p.z + self.m[15],
        ]
    }
    pub fn inverse(&self) -> M4 {
        let m = &self.m;
        let mut inv = [0.0f32; 16];
        inv[0] = m[5] * m[10] * m[15] - m[5] * m[11] * m[14] - m[9] * m[6] * m[15]
            + m[9] * m[7] * m[14]
            + m[13] * m[6] * m[11]
            - m[13] * m[7] * m[10];
        inv[4] = -m[4] * m[10] * m[15] + m[4] * m[11] * m[14] + m[8] * m[6] * m[15]
            - m[8] * m[7] * m[14]
            - m[12] * m[6] * m[11]
            + m[12] * m[7] * m[10];
        inv[8] = m[4] * m[9] * m[15] - m[4] * m[11] * m[13] - m[8] * m[5] * m[15]
            + m[8] * m[7] * m[13]
            + m[12] * m[5] * m[11]
            - m[12] * m[7] * m[9];
        inv[12] = -m[4] * m[9] * m[14] + m[4] * m[10] * m[13] + m[8] * m[5] * m[14]
            - m[8] * m[6] * m[13]
            - m[12] * m[5] * m[10]
            + m[12] * m[6] * m[9];
        inv[1] = -m[1] * m[10] * m[15] + m[1] * m[11] * m[14] + m[9] * m[2] * m[15]
            - m[9] * m[3] * m[14]
            - m[13] * m[2] * m[11]
            + m[13] * m[3] * m[10];
        inv[5] = m[0] * m[10] * m[15] - m[0] * m[11] * m[14] - m[8] * m[2] * m[15]
            + m[8] * m[3] * m[14]
            + m[12] * m[2] * m[11]
            - m[12] * m[3] * m[10];
        inv[9] = -m[0] * m[9] * m[15] + m[0] * m[11] * m[13] + m[8] * m[1] * m[15]
            - m[8] * m[3] * m[13]
            - m[12] * m[1] * m[11]
            + m[12] * m[3] * m[9];
        inv[13] = m[0] * m[9] * m[14] - m[0] * m[10] * m[13] - m[8] * m[1] * m[14]
            + m[8] * m[2] * m[13]
            + m[12] * m[1] * m[10]
            - m[12] * m[2] * m[9];
        inv[2] = m[1] * m[6] * m[15] - m[1] * m[7] * m[14] - m[5] * m[2] * m[15]
            + m[5] * m[3] * m[14]
            + m[13] * m[2] * m[7]
            - m[13] * m[3] * m[6];
        inv[6] = -m[0] * m[6] * m[15] + m[0] * m[7] * m[14] + m[4] * m[2] * m[15]
            - m[4] * m[3] * m[14]
            - m[12] * m[2] * m[7]
            + m[12] * m[3] * m[6];
        inv[10] = m[0] * m[5] * m[15] - m[0] * m[7] * m[13] - m[4] * m[1] * m[15]
            + m[4] * m[3] * m[13]
            + m[12] * m[1] * m[7]
            - m[12] * m[3] * m[5];
        inv[14] = -m[0] * m[5] * m[14] + m[0] * m[6] * m[13] + m[4] * m[1] * m[14]
            - m[4] * m[2] * m[13]
            - m[12] * m[1] * m[6]
            + m[12] * m[2] * m[5];
        inv[3] = -m[1] * m[6] * m[11] + m[1] * m[7] * m[10] + m[5] * m[2] * m[11]
            - m[5] * m[3] * m[10]
            - m[9] * m[2] * m[7]
            + m[9] * m[3] * m[6];
        inv[7] = m[0] * m[6] * m[11] - m[0] * m[7] * m[10] - m[4] * m[2] * m[11]
            + m[4] * m[3] * m[10]
            + m[8] * m[2] * m[7]
            - m[8] * m[3] * m[6];
        inv[11] = -m[0] * m[5] * m[11] + m[0] * m[7] * m[9] + m[4] * m[1] * m[11]
            - m[4] * m[3] * m[9]
            - m[8] * m[1] * m[7]
            + m[8] * m[3] * m[5];
        inv[15] = m[0] * m[5] * m[10] - m[0] * m[6] * m[9] - m[4] * m[1] * m[10]
            + m[4] * m[2] * m[9]
            + m[8] * m[1] * m[6]
            - m[8] * m[2] * m[5];
        let det = m[0] * inv[0] + m[1] * inv[4] + m[2] * inv[8] + m[3] * inv[12];
        let idet = if det.abs() > 1e-20 { 1.0 / det } else { 0.0 };
        for v in inv.iter_mut() {
            *v *= idet;
        }
        M4 { m: inv }
    }

    pub fn trs(t: V3, q: [f32; 4], s: V3) -> M4 {
        let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
        let (x2, y2, z2) = (x + x, y + y, z + z);
        let (xx, xy, xz) = (x * x2, x * y2, x * z2);
        let (yy, yz, zz) = (y * y2, y * z2, z * z2);
        let (wx, wy, wz) = (w * x2, w * y2, w * z2);
        M4 {
            m: [
                (1.0 - (yy + zz)) * s.x,
                (xy - wz) * s.y,
                (xz + wy) * s.z,
                t.x,
                (xy + wz) * s.x,
                (1.0 - (xx + zz)) * s.y,
                (yz - wx) * s.z,
                t.y,
                (xz - wy) * s.x,
                (yz + wx) * s.y,
                (1.0 - (xx + yy)) * s.z,
                t.z,
                0.0,
                0.0,
                0.0,
                1.0,
            ],
        }
    }

    pub fn look_at(eye: V3, target: V3, up: V3) -> M4 {
        let f = (target - eye).norm();
        let s = f.cross(up).norm();
        let u = s.cross(f);
        M4 {
            m: [
                s.x,
                s.y,
                s.z,
                -s.dot(eye),
                u.x,
                u.y,
                u.z,
                -u.dot(eye),
                -f.x,
                -f.y,
                -f.z,
                f.dot(eye),
                0.0,
                0.0,
                0.0,
                1.0,
            ],
        }
    }

    /// Inverse of a rigid (orthonormal) view matrix, for ray generation.
    pub fn inv_rigid(&self) -> M4 {
        let m = &self.m;
        let r = M4 {
            m: [
                m[0], m[4], m[8], 0.0, m[1], m[5], m[9], 0.0, m[2], m[6], m[10], 0.0, 0.0, 0.0,
                0.0, 1.0,
            ],
        };
        let mut t = r;
        t.m[3] = -(r.m[0] * m[3] + r.m[1] * m[7] + r.m[2] * m[11]);
        t.m[7] = -(r.m[4] * m[3] + r.m[5] * m[7] + r.m[6] * m[11]);
        t.m[11] = -(r.m[8] * m[3] + r.m[9] * m[7] + r.m[10] * m[11]);
        t
    }

    pub fn perspective(fovy_deg: f32, aspect: f32, near: f32, far: f32) -> M4 {
        let f = 1.0 / (fovy_deg.to_radians() * 0.5).tan();
        M4 {
            m: [
                f / aspect,
                0.0,
                0.0,
                0.0,
                0.0,
                f,
                0.0,
                0.0,
                0.0,
                0.0,
                (far + near) / (near - far),
                2.0 * far * near / (near - far),
                0.0,
                0.0,
                -1.0,
                0.0,
            ],
        }
    }

    pub fn ortho(l: f32, r: f32, b: f32, t: f32, n: f32, f: f32) -> M4 {
        M4 {
            m: [
                2.0 / (r - l),
                0.0,
                0.0,
                -(r + l) / (r - l),
                0.0,
                2.0 / (t - b),
                0.0,
                -(t + b) / (t - b),
                0.0,
                0.0,
                -2.0 / (f - n),
                -(f + n) / (f - n),
                0.0,
                0.0,
                0.0,
                1.0,
            ],
        }
    }
}

pub fn quat_slerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let mut d = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    let mut bb = b;
    if d < 0.0 {
        d = -d;
        bb = [-b[0], -b[1], -b[2], -b[3]];
    }
    if d > 0.9995 {
        let r = [
            a[0] + (bb[0] - a[0]) * t,
            a[1] + (bb[1] - a[1]) * t,
            a[2] + (bb[2] - a[2]) * t,
            a[3] + (bb[3] - a[3]) * t,
        ];
        let l = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2] + r[3] * r[3]).sqrt();
        return [r[0] / l, r[1] / l, r[2] / l, r[3] / l];
    }
    let theta = d.clamp(-1.0, 1.0).acos();
    let s = (1.0 - t) * theta;
    let st = t * theta;
    let (ca, cb) = (s.cos(), st.cos());
    let r = [
        a[0] * ca + bb[0] * cb,
        a[1] * ca + bb[1] * cb,
        a[2] * ca + bb[2] * cb,
        a[3] * ca + bb[3] * cb,
    ];
    let l = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2] + r[3] * r[3])
        .sqrt()
        .max(1e-9);
    [r[0] / l, r[1] / l, r[2] / l, r[3] / l]
}
