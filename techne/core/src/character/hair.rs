//! Hair as the tutorial makes it: a scalp cap plus clumped cards.
//!
//! Each card is a tapered ribbon that follows a spine from a root on the scalp
//! to a tip, with gravity, curl and clumping. The generator is deterministic:
//! the same seed gives the same head of hair, so a look can be versioned.

use super::head::HeadSpec;
use crate::model::bmesh::{BMVert, BMesh};
use motor::math::{v3, V3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct HairSpec {
    /// Number of cards (each card is one ribbon, 5 segments).
    pub count: usize,
    /// 1–4 layers of cards, short in front and long in the back.
    pub layers: usize,
    /// Longest card, in head heights.
    pub length: f32,
    /// Width at the root, in head heights.
    pub width: f32,
    /// Sideways curl, 0..1.
    pub curl: f32,
    /// How much neighbouring cards converge at the tips, 0..1.
    pub clump: f32,
    /// Upward volume at the root, 0..1.
    pub volume: f32,
    /// Deterministic seed.
    pub seed: u32,
    /// Build the scalp cap.
    pub cap: bool,
    /// Segments along each card.
    pub segments: usize,
    /// A small thickness for the cards (0 = single-sided ribbons).
    pub thickness: f32,
}

impl Default for HairSpec {
    fn default() -> Self {
        HairSpec {
            count: 220,
            layers: 3,
            length: 0.78,
            width: 0.045,
            curl: 0.30,
            clump: 0.35,
            volume: 0.20,
            seed: 7,
            cap: true,
            segments: 5,
            thickness: 0.0,
        }
    }
}

impl HairSpec {
    /// Keep a JSON spec inside values the generator can honour. A huge `count`
    /// or a negative width would otherwise allocate and loop without bound.
    pub fn sanitized(mut self) -> HairSpec {
        self.count = self.count.clamp(4, 5000);
        self.layers = self.layers.clamp(1, 6);
        self.length = self.length.clamp(0.05, 2.0);
        self.width = self.width.clamp(0.001, 0.20);
        self.curl = self.curl.clamp(0.0, 1.0);
        self.clump = self.clump.clamp(0.0, 1.0);
        self.volume = self.volume.clamp(0.0, 1.0);
        self.segments = self.segments.clamp(2, 16);
        self.thickness = self.thickness.clamp(0.0, 0.05);
        self
    }
}

struct Rng(u32);

impl Rng {
    fn next(&mut self) -> f32 {
        // xorshift32, mapped to 0..1.
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32) / (u32::MAX as f32)
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
}

/// The hair shell: a bob that follows the skull, from the crown down to the
/// jaw, with an oval opening for the face. It is the volume the cards sit on;
/// the video builds the same shape from a circle with a Simple Deform (Bend).
fn cap_mesh(h: &HeadSpec, _m: usize) -> BMesh {
    let n = h.segments.max(12);
    let rings = 16;
    let z_low = 0.10 * h.height;
    let z_high = 1.005 * h.height;
    let mut verts = Vec::new();
    for r in 0..rings {
        let u = r as f32 / (rings - 1) as f32;
        let z = z_low + (z_high - z_low) * u;
        let t = (z / h.height).clamp(0.0, 1.0);
        let rx = h.width_at(t) * 1.075 + 0.006;
        let rf = h.front_at(t) * 1.075 + 0.006;
        let rb = h.back_at(t) * 1.075 + 0.006;
        for i in 0..n {
            let a = std::f32::consts::TAU * (i as f32) / (n as f32);
            let sin = a.sin();
            let cos = a.cos();
            let x = rx * sin;
            let y = if cos >= 0.0 { -rf * cos } else { rb * (-cos) };
            // A little volume at the sides, like a bob that is not painted on.
            verts.push(v3(x * 1.03, y, z + 0.012 * sin * sin));
        }
    }
    let mut faces = Vec::new();
    for r in 0..rings - 1 {
        for i in 0..n {
            let j = (i + 1) % n;
            let a = std::f32::consts::TAU * (i as f32 + 0.5) / (n as f32);
            let zc = (verts[r * n + i].z + verts[(r + 1) * n + i].z) * 0.5;
            let t = (zc / h.height).clamp(0.0, 1.0);
            // The face opening: an oval from the chin to the forehead.
            let opening = a.cos() > 0.40 && t > 0.16 && t < h.hairline;
            if opening {
                continue;
            }
            let a0 = (r * n + i) as u32;
            let b0 = (r * n + j) as u32;
            let c0 = ((r + 1) * n + j) as u32;
            let d0 = ((r + 1) * n + i) as u32;
            faces.push(vec![a0, b0, c0, d0]);
        }
    }
    // Crown cap.
    let top_start = (rings - 1) * n;
    faces.push((0..n).map(|i| (top_start + i) as u32).collect());
    let mut m = BMesh::from_parts(verts, faces, None);
    m.orient_outward();
    m
}

/// A root on the hair shell at angle `theta` and height fraction `t`.
fn root(h: &HeadSpec, theta: f32, t: f32) -> V3 {
    let t = t.clamp(0.0, 1.0);
    let rx = h.width_at(t) * 1.075 + 0.006;
    let rf = h.front_at(t) * 1.075 + 0.006;
    let rb = h.back_at(t) * 1.075 + 0.006;
    let sin = theta.sin();
    let cos = theta.cos();
    v3(
        rx * sin * 1.03,
        if cos >= 0.0 { -rf * cos } else { rb * (-cos) },
        t * h.height + 0.012 * sin * sin,
    )
}

/// Keep a card point outside the skull. The hair shell is only 1.075× the
/// head; a lock that falls straight down can cut through the cheek or the
/// jaw. If the point is inside the head ellipse at its height, push it out.
fn push_outside_head(h: &HeadSpec, p: V3) -> V3 {
    let t = p.z / h.height;
    if !(0.02..0.98).contains(&t) {
        return p;
    }
    let rx = h.width_at(t) + 0.010;
    let rf = h.front_at(t) + 0.010;
    let rb = h.back_at(t) + 0.010;
    let ex = p.x / rx.max(1e-4);
    let ey = if p.y <= 0.0 { p.y / rf.max(1e-4) } else { p.y / rb.max(1e-4) };
    let d = (ex * ex + ey * ey).sqrt();
    if d < 1.0 {
        let scale = 1.02 / d.max(0.05);
        v3(p.x * scale, p.y * scale, p.z)
    } else {
        p
    }
}

/// Hair cap + cards in one mesh. Cap faces use material 0; cards use material 1
/// when `thickness` is zero, so a hair material can be assigned to both slots.
pub fn hair(spec: &HairSpec, head: &HeadSpec) -> BMesh {
    let s = spec.clone().sanitized();
    let h = head.clone().sanitized();
    let mut m = if s.cap {
        cap_mesh(&h, h.segments)
    } else {
        BMesh::new()
    };
    if s.cap {
        for f in &mut m.faces {
            f.material = 0;
            f.smooth = true;
        }
    }

    let mut rng = Rng(s.seed.max(1));
    let layers = s.layers.clamp(1, 5);
    let per_layer = (s.count / layers).max(4);
    let segs = s.segments.clamp(2, 12);
    let total = per_layer * layers;

    // Clump centres: a coarse set of directions, so cards group like locks.
    let mut clumps: Vec<(f32, f32)> = Vec::new();
    for _ in 0..((total / 6).max(6)) {
        clumps.push((rng.range(0.0, std::f32::consts::TAU), rng.range(0.30, 1.00)));
    }

    for layer in 0..layers {
        let lf = layer as f32 / (layers.max(1) - 1).max(1) as f32;
        for k in 0..per_layer {
            let theta = rng.range(0.0, std::f32::consts::TAU);
            // Front layers sit at the hairline; crown layers higher up.
            let t = if layer == 0 {
                rng.range(0.56, 0.80)
            } else {
                rng.range(0.72, 0.985)
            };
            // Do not grow a card out of the face opening. Only the fringe,
            // rooted above the forehead (t >= 0.82), is allowed in front.
            let front = theta.cos();
            if front > 0.10 && t < 0.82 {
                continue;
            }
            let p0 = root(&h, theta, t);
            let radial = v3(p0.x, p0.y, 0.0);
            let nrm = if radial.len() > 1e-5 {
                radial.norm()
            } else {
                v3(0.0, 0.0, 1.0)
            };
            let side0 = {
                let s0 = nrm.cross(v3(0.0, 0.0, 1.0)).norm();
                if s0.len() < 0.1 {
                    v3(1.0, 0.0, 0.0)
                } else {
                    s0
                }
            };
            let mut dir = (v3(0.0, 0.0, -1.0) * 0.80 + nrm * (0.10 + s.volume * 0.25) + v3(0.0, 0.10, 0.0) * front.max(0.0)).norm();
            // Clump target: the nearest clump centre, a little lower.
            let (ct, cp) = *clumps
                .iter()
                .min_by(|a, b| {
                    let da = (a.0 - theta).abs() + (a.1 - t).abs();
                    let db = (b.0 - theta).abs() + (b.1 - t).abs();
                    da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(&(theta, t));
            let tip_target = root(&h, ct, (cp - 0.22).max(0.05)) + v3(0.0, 0.0, -s.length * 0.20);
            let len = s.length * (0.55 + 0.45 * t) * (0.85 + 0.15 * lf) * rng.range(0.85, 1.12)
                * if front > 0.3 { 0.45 } else { 1.0 };
            let mut p = push_outside_head(&h, p0 + nrm * 0.012);
            let step = len / segs as f32;
            let w0 = s.width * rng.range(0.80, 1.25);
            for j in 0..segs {
                let u = j as f32 / segs as f32;
                let curl = v3(
                    (u * 9.0 + theta * 3.0 + k as f32).sin() * s.curl * 0.55,
                    (u * 7.0 + t * 10.0).cos() * s.curl * 0.25,
                    0.0,
                );
                let to_target = (tip_target - p).norm() * s.clump * 0.18;
                dir = (dir * 0.55 + v3(0.0, 0.0, -1.0) * 0.32 + curl * 0.10 + to_target).norm();
                let p1 = p + dir * step;
                let side = side0.lerp(nrm.cross(v3(0.0, 0.0, 1.0)).norm(), 0.2).norm();
                let w = w0 * (1.0 - u).powf(0.85) + s.width * 0.04;
                let a = m.verts.len() as u32;
                let b = a + 1;
                m.verts.push(BMVert {
                    co: p + side * w,
                    sel: false,
                });
                m.verts.push(BMVert {
                    co: p - side * w,
                    sel: false,
                });
                p = push_outside_head(&h, p1);
                if j > 0 {
                    m.faces.push(crate::model::bmesh::BMFace {
                        verts: vec![a - 2, a - 1, b, a],
                        sel: false,
                        material: 1,
                        smooth: true,
                    });
                }
            }
        }
    }
    // Cards are single-sided ribbons by design; the viewport and the OBJ
    // reader draw both sides. `thickness` is kept for future shell cards.
    m.rebuild_edges();
    m.compact();
    m.orient_outward();
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_are_deterministic_and_inside_a_reasonable_box() {
        let h = HeadSpec::default();
        let s = HairSpec::default();
        let a = hair(&s, &h);
        let b = hair(&s, &h);
        assert_eq!(a.verts.len(), b.verts.len());
        assert_eq!(a.faces.len(), b.faces.len());
        for (va, vb) in a.verts.iter().zip(b.verts.iter()) {
            assert!((va.co.x - vb.co.x).abs() < 1e-6 && (va.co.y - vb.co.y).abs() < 1e-6);
        }
        assert!(a.verts.len() > s.count * 2, "cards {}", a.verts.len());
        let (lo, hi) = a.bounds();
        assert!(hi.z < h.height * 1.2 && lo.z > -h.height * 0.5);
        assert!(hi.z - lo.z > h.height * 0.7);
        // At least one card vertex differs from the other seed.
        let mut s2 = s.clone();
        s2.seed = 99;
        let b = hair(&s2, &h);
        assert!(a
            .verts
            .iter()
            .zip(b.verts.iter())
            .any(|(x, y)| (x.co.x - y.co.x).abs() > 1e-6));
    }

    #[test]
    fn a_seed_changes_the_hair() {
        let h = HeadSpec::default();
        let s = HairSpec::default();
        let a = hair(&s, &h);
        let mut s2 = s.clone();
        s2.seed = 99;
        let b = hair(&s2, &h);
        assert!(b.verts.len() > 100);
        let differs = a.verts.len() != b.verts.len()
            || a.verts
                .iter()
                .zip(b.verts.iter())
                .any(|(x, y)| (x.co.x - y.co.x).abs() > 1e-6);
        assert!(differs);
    }
}
