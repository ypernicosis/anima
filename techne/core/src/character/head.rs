//! Parametric low-poly head base.
//!
//! The tutorial this engine follows builds a face plane by plane over front
//! and side references: first the eye outline, then the nose, the mouth, the
//! cheeks and the skull, always with the mirror seam on the centre line and
//! horizontal loops at the feature lines. This module gives that workflow a
//! precise starting cage: a symmetric, all-quad head whose rings sit exactly on
//! the brow, eye, nose-base, mouth and chin lines, proportioned from a
//! [`crate::character::sheet::RefSheet`] or from the canonical head units.
//!
//! Coordinates are Blender's: +Z up, the face looks towards -Y, +X is the
//! character's left (screen right in front view). One unit is one head height
//! unless `height` says otherwise.

use crate::model::bmesh::BMesh;
use motor::math::{v3, V3};
use serde::{Deserialize, Serialize};

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Piecewise smooth interpolation through `(t, value)` control points.
fn curve(points: &[(f32, f32)], t: f32) -> f32 {
    if points.is_empty() {
        return 0.0;
    }
    if t <= points[0].0 {
        return points[0].1;
    }
    for w in points.windows(2) {
        let (t0, v0) = w[0];
        let (t1, v1) = w[1];
        if t <= t1 {
            let u = if (t1 - t0).abs() < 1e-6 {
                0.0
            } else {
                (t - t0) / (t1 - t0)
            };
            return lerp(v0, v1, smooth(u));
        }
    }
    points[points.len() - 1].1
}

/// The proportions of one head, in head heights.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct HeadSpec {
    /// Chin to crown.
    pub height: f32,
    /// Total width at the cheekbones, as a fraction of `height`.
    pub width: f32,
    /// Nose tip to back of the skull, as a fraction of `height`.
    pub depth: f32,
    /// Height of the eye line, from the chin (0) to the crown (1).
    pub eye_line: f32,
    /// Horizontal distance from the centre to an eye centre, in head heights.
    pub eye_distance: f32,
    /// Bottom of the nose.
    pub nose_base: f32,
    /// Centre of the mouth.
    pub mouth_line: f32,
    /// Brow ridge.
    pub brow_line: f32,
    /// Hairline at the front centre.
    pub hairline: f32,
    /// Width of the chin, fraction of `width`.
    pub chin_width: f32,
    /// Width of the jaw angle, fraction of `width`.
    pub jaw_width: f32,
    /// Width of the skull above the ears, fraction of `width`.
    pub skull_width: f32,
    /// How much the nose projects, in head heights.
    pub nose: f32,
    /// How much the lips project.
    pub lips: f32,
    /// Depth of the eye sockets.
    pub eye_socket: f32,
    /// Forward projection of the brow.
    pub brow: f32,
    /// Forward projection of the chin.
    pub chin: f32,
    /// Cheek fullness.
    pub cheeks: f32,
    /// Segments around the head (even; 24 is a good low-poly cage).
    pub segments: usize,
    /// Add a neck stub under the jaw.
    pub neck: bool,
    /// Radius of the neck, fraction of `width`.
    pub neck_radius: f32,
}

impl Default for HeadSpec {
    fn default() -> Self {
        HeadSpec {
            height: 1.0,
            width: 0.74,
            depth: 0.92,
            eye_line: 0.50,
            eye_distance: 0.175,
            nose_base: 0.335,
            mouth_line: 0.225,
            brow_line: 0.585,
            hairline: 0.785,
            chin_width: 0.38,
            jaw_width: 0.80,
            skull_width: 0.93,
            nose: 0.075,
            lips: 0.028,
            eye_socket: 0.025,
            brow: 0.018,
            chin: 0.020,
            cheeks: 0.020,
            segments: 24,
            neck: true,
            neck_radius: 0.20,
        }
    }
}

impl HeadSpec {
    /// Clamp the proportions to values a head can actually have. A reference
    /// sheet measured by hand or by a face landmarker can be noisy; the engine
    /// refuses to build a cage from impossible numbers.
    pub fn sanitized(mut self) -> HeadSpec {
        self.height = self.height.clamp(0.2, 20.0);
        self.width = self.width.clamp(0.45, 1.05);
        self.depth = self.depth.clamp(0.55, 1.30);
        self.eye_line = self.eye_line.clamp(0.35, 0.65);
        self.eye_distance = self.eye_distance.clamp(0.10, 0.26);
        self.nose_base = self.nose_base.clamp(0.18, self.eye_line - 0.04);
        self.mouth_line = self.mouth_line.clamp(0.08, self.nose_base - 0.03);
        self.brow_line = self.brow_line.clamp(self.eye_line + 0.02, 0.78);
        self.hairline = self.hairline.clamp(self.brow_line + 0.05, 0.95);
        self.chin_width = self.chin_width.clamp(0.15, 0.75);
        self.jaw_width = self.jaw_width.clamp(0.35, 1.05);
        self.skull_width = self.skull_width.clamp(0.55, 1.10);
        self.nose = self.nose.clamp(0.0, 0.20);
        self.lips = self.lips.clamp(0.0, 0.08);
        self.eye_socket = self.eye_socket.clamp(0.0, 0.10);
        self.brow = self.brow.clamp(0.0, 0.06);
        self.chin = self.chin.clamp(0.0, 0.08);
        self.cheeks = self.cheeks.clamp(0.0, 0.08);
        self.segments = (self.segments.clamp(8, 64) / 2) * 2;
        self.neck_radius = self.neck_radius.clamp(0.12, 0.5);
        self
    }

    /// The ring heights, in chin-to-crown units. The feature lines are exact
    /// ring positions so the modeller has a loop to select at each of them.
    pub fn ring_lines(&self) -> Vec<f32> {
        let mut z = vec![
            0.018,
            0.045,
            0.075,
            0.110,
            0.150,
            0.185,
            self.mouth_line - 0.025,
            self.mouth_line,
            self.mouth_line + 0.022,
            0.270,
            0.300,
            self.nose_base,
            0.365,
            0.395,
            0.425,
            self.eye_line - 0.035,
            self.eye_line,
            self.eye_line + 0.030,
            self.brow_line,
            self.brow_line + 0.035,
            0.650,
            0.700,
            0.750,
            self.hairline.min(0.80),
            0.840,
            0.885,
            0.925,
            0.960,
            0.985,
        ];
        z.retain(|v| *v > 0.0 && *v < 1.0);
        z.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        z.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
        z
    }

    /// Half-width of the skull at `t` (0 chin, 1 crown). Public so the hair
    /// shell can follow the same silhouette.
    pub fn width_at(&self, t: f32) -> f32 {
        self.half_width(t)
    }
    pub fn front_at(&self, t: f32) -> f32 {
        self.front(t)
    }
    pub fn back_at(&self, t: f32) -> f32 {
        self.back(t)
    }

    fn half_width(&self, t: f32) -> f32 {
        // Chin narrow, jaw angle, cheekbone, temple, crown taper.
        let base = curve(
            &[
                (0.00, 0.16),
                (0.05, 0.26),
                (0.12, 0.40),
                (0.22, 0.48),
                (0.35, 0.50),
                (0.50, 0.49),
                (0.65, 0.47),
                (0.78, 0.43),
                (0.90, 0.33),
                (0.97, 0.18),
                (1.00, 0.03),
            ],
            t,
        );
        let mut w = self.width * 0.5 * base * 2.0;
        // The three width controls are multipliers over the canonical curve,
        // so the default proportions are unchanged but a measured sheet can
        // widen the chin, the jaw or the skull independently.
        if t < 0.12 {
            let u = 1.0 - t / 0.12;
            w *= 1.0 + (self.chin_width - 0.38) * 0.9 * u;
        }
        if t < 0.30 {
            let u = (1.0 - t / 0.30).clamp(0.0, 1.0);
            w *= 1.0 + (self.jaw_width - 0.80) * 0.45 * u;
        }
        if t > 0.55 {
            let u = ((t - 0.55) / 0.40).clamp(0.0, 1.0);
            w *= 1.0 + (self.skull_width - 0.93) * 0.55 * u;
        }
        w
    }

    fn front(&self, t: f32) -> f32 {
        let base = curve(
            &[
                (0.00, 0.18),
                (0.05, 0.32),
                (0.12, 0.40),
                (0.22, 0.44),
                (0.33, 0.45),
                (0.44, 0.46),
                (0.55, 0.46),
                (0.65, 0.43),
                (0.75, 0.37),
                (0.86, 0.28),
                (0.94, 0.16),
                (1.00, 0.02),
            ],
            t,
        );
        self.depth * 0.5 * base * 2.16
    }

    fn back(&self, t: f32) -> f32 {
        let base = curve(
            &[
                (0.00, 0.08),
                (0.08, 0.16),
                (0.20, 0.24),
                (0.35, 0.31),
                (0.50, 0.36),
                (0.65, 0.38),
                (0.80, 0.35),
                (0.92, 0.24),
                (1.00, 0.02),
            ],
            t,
        );
        self.depth * 0.5 * base * 2.22
    }
}

fn superellipse(v: f32, e: f32) -> f32 {
    let s = v.signum();
    s * v.abs().powf(e)
}

/// Gaussian bump centred at `c` with radius `r`.
fn bump(x: f32, c: f32, r: f32) -> f32 {
    let d = (x - c) / r.max(1e-6);
    (-d * d).exp()
}

/// Build the head cage. All faces are quads except the four n-gons that close
/// the two head poles and the two neck ends; the surface is symmetric about X=0 and closed, so a Mirror modifier is not
/// needed (but a subsurf is safe).
pub fn head(spec: &HeadSpec) -> BMesh {
    let s = spec.clone().sanitized();
    let n = s.segments;
    let rings = s.ring_lines();
    let mut verts: Vec<V3> = Vec::new();
    let mut faces: Vec<Vec<u32>> = Vec::new();

    let z0 = 0.0; // chin
    let h = s.height;

    // A point on ring `t` at segment `i`.
    let surface = |t: f32, i: usize| -> V3 {
        let a = std::f32::consts::TAU * (i as f32) / (n as f32);
        let sin = a.sin();
        let cos = a.cos();
        let w = s.half_width(t);
        let f = s.front(t);
        let b = s.back(t);
        // Superellipse cross-section: flatter face, squarer jaw.
        let e = 0.82;
        let x = w * superellipse(sin, e);
        let y = if cos >= 0.0 {
            -f * superellipse(cos, 0.90)
        } else {
            b * superellipse(-cos, 0.95)
        };
        let z = z0 + t * h;
        // Feature displacements, applied in place. `depth` is negative towards
        // the camera (the face looks to -Y).
        let front_side = if y < 0.0 {
            (-y / f.max(1e-4)).clamp(0.0, 1.0)
        } else {
            0.0
        };

        // Eye sockets: push in around the eye centres, and add a brow shelf.
        let ex = s.eye_distance * s.height;
        let ez = z0 + s.eye_line * h;
        let eye = bump(x, ex, 0.070 * h) + bump(x, -ex, 0.070 * h);
        let eye_z = bump(z - ez, 0.0, 0.045 * h);
        let socket = s.eye_socket * eye * eye_z * front_side;
        let browz = z0 + s.brow_line * h;
        let brow = s.brow * bump(z - browz, 0.0, 0.030 * h) * bump(x, 0.0, 0.30 * h) * front_side;

        // Nose: a ridge from the brow to the tip, widest at the nostrils.
        let nose_z = z0 + (s.nose_base + 0.055) * h;
        let nose_top = z0 + s.eye_line * h;
        let in_nose_z = (z > nose_z - 0.02 * h) && (z < nose_top);
        let nose_bump = if in_nose_z {
            let u = ((z - nose_z) / (nose_top - nose_z)).clamp(0.0, 1.0);
            let profile = if u < 0.28 {
                smooth(u / 0.28)
            } else {
                1.0 - 0.55 * smooth((u - 0.28) / 0.72)
            };
            s.nose * profile * bump(x, 0.0, 0.055 * h) * front_side
        } else {
            0.0
        };
        // Nostril wings: widen and pull the base of the nose sideways.
        let wing = if (z - (z0 + s.nose_base * h)).abs() < 0.025 * h {
            s.nose
                * 0.35
                * (bump(x, 0.045 * h, 0.03 * h) + bump(x, -0.045 * h, 0.03 * h))
                * front_side
        } else {
            0.0
        };

        // Lips: upper and lower roll, with a crease at the mouth line.
        let mz = z0 + s.mouth_line * h;
        let lip = if (z - mz).abs() < 0.055 * h {
            let u = (z - mz).abs() / (0.055 * h);
            let roll = (1.0 - u).powf(1.6);
            let crease = if u < 0.12 { -0.35 } else { 1.0 };
            s.lips * roll * crease * bump(x, 0.0, 0.075 * h) * front_side
        } else {
            0.0
        };

        // Chin and jaw.
        let chin = if z < z0 + 0.09 * h {
            s.chin * (1.0 - smooth((z - z0) / (0.09 * h))) * bump(x, 0.0, 0.08 * h) * front_side
        } else {
            0.0
        };

        // Cheekbones: push outward and slightly forward.
        let cz = z0 + 0.36 * h;
        let cheek = s.cheeks
            * bump(z - cz, 0.0, 0.10 * h)
            * (bump(x, 0.23 * h, 0.09 * h) + bump(x, -0.23 * h, 0.09 * h));
        let jaw_taper = if z < z0 + 0.18 * h {
            let u = 1.0 - smooth((z - z0) / (0.18 * h));
            1.0 - 0.16 * u
        } else {
            1.0
        };

        // Temple: a gentle indent behind the brow, on both sides — a single
        // bump would break the mirror at the temple.
        let temple = if z > z0 + 0.55 * h {
            -0.012
                * bump(z - (z0 + 0.62 * h), 0.0, 0.07 * h)
                * (bump(x, 0.31 * h, 0.08 * h) + bump(x, -0.31 * h, 0.08 * h))
        } else {
            0.0
        };

        // The cheek also moves the surface outward; the temple inward. Both
        // must vanish on the centre seam, or the mirror would split it.
        let seam = (x.abs() / (0.05 * h)).min(1.0);
        let dx = (cheek * 0.6 + temple) * x.signum() * seam;
        let dz = 0.0;
        // The socket goes *into* the face (+Y); the features come *out* (-Y).
        let dy = socket - (nose_bump + wing + lip + chin + brow);
        // The cheek also moves the surface outward; the temple inward.
        let x2 = x * jaw_taper + dx;
        let y2 = y + dy;
        let z2 = z + dz;
        v3(x2, y2, z2)
    };

    for t in &rings {
        for i in 0..n {
            verts.push(surface(*t, i));
        }
    }

    let ring_count = rings.len();
    let idx = |r: usize, i: usize| -> u32 { (r * n + i) as u32 };
    for r in 0..ring_count - 1 {
        for i in 0..n {
            let j = (i + 1) % n;
            // Winding: outward normals (front faces -Y). The ring runs
            // counter-clockwise seen from +Z, so the quad is (r,i) (r,j)
            // (r+1,j) (r+1,i).
            faces.push(vec![idx(r, i), idx(r, j), idx(r + 1, j), idx(r + 1, i)]);
        }
    }

    // Chin pole (bottom) and crown pole (top): a small inner ring closed by an
    // n-gon, so the cage stays almost entirely quads (only four n-gons).
    let bottom_center = v3(0.0, -(s.front(rings[0]) * 0.55), z0 + rings[0] * h * 0.45);
    cap_ring(&mut verts, &mut faces, 0, n, bottom_center, 0.22);
    let tl = rings[ring_count - 1];
    let top_center = v3(0.0, 0.0, z0 + h * (tl + (1.0 - tl) * 0.35));
    cap_ring(
        &mut verts,
        &mut faces,
        (ring_count - 1) * n,
        n,
        top_center,
        0.22,
    );

    // Neck stub: a cylinder from the jaw opening down. It is a separate
    // surface island, so the head itself stays watertight.
    if s.neck {
        let start = verts.len() as u32;
        let nr = 4;
        let nz = [z0 + 0.045 * h, z0 - 0.02 * h, z0 - 0.09 * h, z0 - 0.16 * h];
        let rad = s.width * s.neck_radius;
        for (k, z) in nz.iter().enumerate() {
            let shrink = 1.0 - 0.03 * k as f32;
            for i in 0..n {
                let a = std::f32::consts::TAU * (i as f32) / (n as f32);
                let x = rad * shrink * a.sin();
                let y = rad * 0.86 * shrink * a.cos() + 0.03 * h;
                verts.push(v3(x, y, *z));
            }
        }
        for r in 0..nr - 1 {
            for i in 0..n {
                let j = (i + 1) % n;
                let a = start + (r * n + i) as u32;
                let b = start + (r * n + j) as u32;
                let c = start + ((r + 1) * n + j) as u32;
                let d = start + ((r + 1) * n + i) as u32;
                faces.push(vec![a, b, c, d]);
            }
        }
        // Close the top of the neck stub (it is inside the head, so it only
        // exists to keep the island watertight).
        let top_center = v3(0.0, 0.03 * h, nz[0] + 0.02 * h);
        cap_ring(&mut verts, &mut faces, start as usize, n, top_center, 0.25);
        // Close the neck bottom the same way.
        let last_start = start as usize + (nr - 1) * n;
        let last = z0 - 0.16 * h;
        let bottom_center = v3(0.0, 0.03 * h, last - 0.02 * h);
        cap_ring(&mut verts, &mut faces, last_start, n, bottom_center, 0.25);
    }

    // Mirror the +X half to guarantee exact symmetry: build the +X half only?
    // The surface is already analytically symmetric, but floating point can
    // leave 1e-8 differences. Snap mirrored pairs.
    let mut m = BMesh::from_parts(verts, faces, None);
    snap_symmetry(&mut m);
    m.orient_outward();
    m
}

/// Close an open ring with an inner ring and one n-gon, keeping the cage
/// almost all quads. The inner ring is a scaled copy of the outer one towards
/// `center`, lifted slightly outward along Z.
fn cap_ring(
    verts: &mut Vec<V3>,
    faces: &mut Vec<Vec<u32>>,
    start: usize,
    n: usize,
    center: V3,
    scale: f32,
) {
    let base = verts.len() as u32;
    for i in 0..n {
        let p = verts[start + i];
        verts.push(center + (p - center) * scale);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        faces.push(vec![
            (start + i) as u32,
            (start + j) as u32,
            base + j as u32,
            base + i as u32,
        ]);
    }
    faces.push((0..n).map(|i| base + i as u32).collect());
}

/// Snap vertices with x>0 to the mirror of their x<0 partner, and x≈0 to 0.
fn snap_symmetry(m: &mut BMesh) {
    // Bucket by rounded (y,z) to pair left and right.
    use std::collections::HashMap;
    let mut map: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, v) in m.verts.iter().enumerate() {
        let key = ((v.co.y * 1e4).round() as i64, (v.co.z * 1e4).round() as i64);
        map.entry(key).or_default().push(i);
    }
    for i in 0..m.verts.len() {
        let v = m.verts[i].co;
        if v.x.abs() < 1e-6 {
            m.verts[i].co.x = 0.0;
            continue;
        }
        if v.x < 0.0 {
            continue;
        }
        let key = ((v.y * 1e4).round() as i64, (v.z * 1e4).round() as i64);
        if let Some(cands) = map.get(&key) {
            if let Some(&j) = cands.iter().find(|&&j| {
                (m.verts[j].co.x + v.x).abs() < 2e-4 && (m.verts[j].co.y - v.y).abs() < 2e-4
            }) {
                let mirrored = m.verts[j].co;
                m.verts[i].co.y = mirrored.y;
                m.verts[i].co.z = mirrored.z;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_head_is_a_closed_symmetric_quad_cage() {
        let m = head(&HeadSpec {
            neck: false,
            ..Default::default()
        });
        assert!(m.verts.len() > 300, "verts {}", m.verts.len());
        assert!(m.faces.len() > 300, "faces {}", m.faces.len());
        let quads = m.faces.iter().filter(|f| f.verts.len() == 4).count();
        assert!(
            quads as f32 / m.faces.len() as f32 > 0.90,
            "quads {quads}/{}",
            m.faces.len()
        );
        // Symmetry: every +X vertex has a -X twin at the same (y,z).
        let mut worst = 0.0f32;
        for v in &m.verts {
            if v.co.x <= 1e-5 {
                continue;
            }
            let best = m
                .verts
                .iter()
                .filter(|w| w.co.x < -1e-5)
                .map(|w| {
                    ((w.co.x + v.co.x).powi(2)
                        + (w.co.y - v.co.y).powi(2)
                        + (w.co.z - v.co.z).powi(2))
                    .sqrt()
                })
                .fold(f32::MAX, f32::min);
            worst = worst.max(best);
        }
        assert!(worst < 1e-4, "symmetry error {worst}");
        let (lo, hi) = m.bounds();
        assert!(
            (hi.z - lo.z - 1.0).abs() < 0.05,
            "height {}..{}",
            lo.z,
            hi.z
        );
    }

    #[test]
    fn proportions_move_the_features() {
        let mut s = HeadSpec::default();
        s.eye_line = 0.58;
        s.nose_base = 0.40;
        s.mouth_line = 0.28;
        let lines = s.clone().sanitized().ring_lines();
        assert!(lines.iter().any(|z| (z - 0.58).abs() < 1e-5));
        assert!(lines.iter().any(|z| (z - 0.40).abs() < 1e-5));
        assert!(lines.iter().any(|z| (z - 0.28).abs() < 1e-5));
    }

    #[test]
    fn width_controls_move_the_chin_and_jaw() {
        let a = head(&HeadSpec { neck: false, ..Default::default() });
        let b = head(&HeadSpec { neck: false, chin_width: 0.62, jaw_width: 0.98, ..Default::default() });
        let max_x = |m: &BMesh, lo: f32, hi: f32| {
            m.verts.iter().filter(|v| v.co.z >= lo && v.co.z <= hi).map(|v| v.co.x.abs()).fold(0.0, f32::max)
        };
        assert!(max_x(&b, 0.02, 0.10) > max_x(&a, 0.02, 0.10) + 0.005);
        assert!(max_x(&b, 0.12, 0.25) > max_x(&a, 0.12, 0.25) + 0.005);
    }

    #[test]
    fn the_eye_socket_goes_inward() {
        let a = head(&HeadSpec { neck: false, eye_socket: 0.0, ..Default::default() });
        let b = head(&HeadSpec { neck: false, eye_socket: 0.10, ..Default::default() });
        let near = |m: &BMesh| {
            m.verts.iter().filter(|v| v.co.y < 0.0).min_by(|u, v| {
                let du = (u.co.x - 0.175).powi(2) + (u.co.z - 0.50).powi(2);
                let dv = (v.co.x - 0.175).powi(2) + (v.co.z - 0.50).powi(2);
                du.partial_cmp(&dv).unwrap_or(std::cmp::Ordering::Equal)
            }).unwrap().co.y
        };
        // +Y is inward: a deeper socket must have a larger Y than the flat face.
        assert!(near(&b) > near(&a) + 0.005, "{} vs {}", near(&b), near(&a));
    }

    #[test]
    fn impossible_proportions_are_clamped() {
        let mut s = HeadSpec::default();
        s.mouth_line = 0.9;
        s.nose_base = 0.1;
        s.eye_line = 0.1;
        let s = s.sanitized();
        assert!(s.mouth_line < s.nose_base);
        assert!(s.nose_base < s.eye_line);
    }
}
