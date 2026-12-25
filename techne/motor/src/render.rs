//! The engine's renderer: a software rasterizer for the skinned character and a
//! volumetric raymarcher for the fog, composed over a heightfield floor.
//!
//! One image is built per call, no GPU: the studio can render a still in the UI
//! thread and a whole sequence from a worker.

#![allow(clippy::too_many_arguments)]

use super::gltf::{Anim, Glb, Prim};
use super::math::{v3, M4, V3};

pub struct Camera {
    pub eye: V3,
    pub target: V3,
    pub fovy: f32,
}

impl Camera {
    pub fn view(&self) -> M4 {
        M4::look_at(self.eye, self.target, v3(0.0, 1.0, 0.0))
    }
    pub fn ray(&self, x: f32, y: f32, w: f32, h: f32) -> V3 {
        let inv = self.view().inv_rigid();
        let aspect = w / h;
        let tan = (self.fovy.to_radians() * 0.5).tan();
        let ndx = (x / w * 2.0 - 1.0) * tan * aspect;
        let ndy = (1.0 - y / h * 2.0) * tan;
        (inv.dir(v3(ndx, ndy, -1.0))).norm()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terrain {
    Flat,
    Hills,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// A plume around the character.
    Column,
    /// Horizontal strata.
    Layers,
}

#[derive(Clone, Debug)]
pub struct Look {
    pub terrain: Terrain,
    pub mode: Mode,
    /// World size covered by the fluid grid.
    pub span: f32,
    pub fog_height: f32,
    pub haze: f32,
    pub wind: V3,
    pub sun: V3,
    pub sun_color: [f32; 3],
    pub sky: [f32; 3],
    pub ground: [f32; 3],
    pub exposure: f32,
    /// Multiplicador da densidade da névoa (o filme usa menos que o jogo).
    pub density: f32,
    /// Distância (m) em que a névoa começa na frente da câmera. O jogo precisa
    /// de um campo limpo em volta; o filme quer fumaça já no primeiro plano.
    /// Passo da marcha do volume (m). Menor = mais fino e mais caro.
    pub march: f32,
    pub near_clear: f32,
    /// Intensidade da luz de preenchimento espelhada (sem sombra).
    pub fill: f32,
    /// Quanto o termo ambiente e sombreado pelo terceiro bake (0..1).
    pub amb_shade: f32,
    /// Vies de peso dos puffs na direcao da esquerda da tela.
    pub bias: f32,
    /// Densidade da fog de distancia (OoT).
    pub fog_density: f32,
    /// Opacidade global dos planos de nevoa (1 = padrao).
    pub fog_planes: f32,
    /// Ganho de cor da nevoa (multiplica a cor do ceu).
    pub fog_gain: f32,
    pub label: String,
    pub sub: String,
    /// 0 = the plain field, 1 = the same field with a curl warp (the "+ stir" panel).
    pub stir: f32,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            terrain: Terrain::Hills,
            mode: Mode::Column,
            span: 30.0,
            fog_height: 6.5,
            haze: 0.10,
            wind: v3(0.22, 0.0, 0.05),
            sun: v3(0.55, 0.74, -0.38).norm(),
            sun_color: [1.0, 0.925, 0.815],
            sky: [0.068, 0.061, 0.050],
            ground: [0.195, 0.186, 0.169],
            exposure: 1.0,
            density: 1.0,
            near_clear: 6.0,
            fill: 0.0,
            amb_shade: 0.0,
            bias: 0.0,
            fog_density: 0.045,
            fog_planes: 1.0,
            fog_gain: 3.0,
            march: 0.55,
            label: String::new(),
            sub: String::new(),
            stir: 0.0,
        }
    }
}

/// Side of one tile of the low-poly ground — the reference's floor is a coarse
/// quad mesh, not a smooth heightfield.
pub const CELL: f32 = 3.2;

#[inline]
pub fn cell_hash(ix: i32, iz: i32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(374761393) ^ (iz as u32).wrapping_mul(668265263);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0x00ff_ffff) as f32 / 16777215.0
}

/// Height at a tile corner: the rolling hills plus a per-tile jitter, so the
/// quads tip at slightly different angles (that is what makes it read faceted).
#[inline]
pub fn cell_h(look: &Look, ix: i32, iz: i32) -> f32 {
    match look.terrain {
        Terrain::Flat => 0.0,
        Terrain::Hills => {
            let x = ix as f32 * CELL;
            let z = iz as f32 * CELL;
            let a = (x * 0.21).sin() * 1.6
                + (z * 0.17 + 1.3).cos() * 1.4
                + ((x * 0.07 + z * 0.11) * 1.6).sin() * 2.6
                + (x * 0.45).sin() * (z * 0.38).cos() * 0.35;
            // vale onde a nevoa assenta (o Ocarina poe nevoa no fundo dos vales)
            let dx = x - 9.0;
            let dz = z - 7.0;
            let valley = -3.4 * (-(dx * dx + dz * dz) / 110.0).exp();
            a * 0.60 + valley + (cell_hash(ix, iz) - 0.5) * 0.35
        }
    }
}

pub fn terrain_h(look: &Look, x: f32, z: f32) -> f32 {
    let fx = x / CELL;
    let fz = z / CELL;
    let i = fx.floor() as i32;
    let j = fz.floor() as i32;
    let tx = fx - i as f32;
    let tz = fz - j as f32;
    let h00 = cell_h(look, i, j);
    let h10 = cell_h(look, i + 1, j);
    let h01 = cell_h(look, i, j + 1);
    let h11 = cell_h(look, i + 1, j + 1);
    let a = h00 * (1.0 - tx) + h10 * tx;
    let b = h01 * (1.0 - tx) + h11 * tx;
    a * (1.0 - tz) + b * tz
}

/// Flat normal of the tile under (x, z) — the low-poly facet.
pub fn facet_normal(look: &Look, x: f32, z: f32) -> V3 {
    let i = (x / CELL).floor() as i32;
    let j = (z / CELL).floor() as i32;
    let h00 = cell_h(look, i, j);
    let h10 = cell_h(look, i + 1, j);
    let h01 = cell_h(look, i, j + 1);
    let h11 = cell_h(look, i + 1, j + 1);
    let dhx = (h10 + h11) * 0.5 - (h00 + h01) * 0.5;
    let dhz = (h01 + h11) * 0.5 - (h00 + h10) * 0.5;
    v3(-dhx / CELL, 1.0, -dhz / CELL).norm()
}

/// The terrain cached in a grid: the analytic height costs four sin/cos and the
/// floor trace calls it seven times per pixel, which is most of a 720p frame.
pub struct Heights {
    n: usize,
    min: f32,
    inv: f32,
    h: Vec<f32>,
}

impl Heights {
    pub fn new(look: &Look) -> Heights {
        let n = 192usize;
        let min = -15.0f32;
        let size = 30.0f32;
        let mut h = vec![0.0f32; n * n];
        for j in 0..n {
            for i in 0..n {
                let x = min + (i as f32 + 0.5) * size / n as f32;
                let z = min + (j as f32 + 0.5) * size / n as f32;
                h[j * n + i] = terrain_h(look, x, z);
            }
        }
        Heights {
            n,
            min,
            inv: n as f32 / size,
            h,
        }
    }

    #[inline(always)]
    pub fn at(&self, x: f32, z: f32) -> f32 {
        let fx = ((x - self.min) * self.inv - 0.5).clamp(0.0, (self.n - 1) as f32);
        let fz = ((z - self.min) * self.inv - 0.5).clamp(0.0, (self.n - 1) as f32);
        let i0 = fx as usize;
        let j0 = fz as usize;
        let i1 = (i0 + 1).min(self.n - 1);
        let j1 = (j0 + 1).min(self.n - 1);
        let tx = fx - i0 as f32;
        let tz = fz - j0 as f32;
        let h = &self.h;
        let a = h[j0 * self.n + i0] * (1.0 - tx) + h[j0 * self.n + i1] * tx;
        let b = h[j1 * self.n + i0] * (1.0 - tx) + h[j1 * self.n + i1] * tx;
        a * (1.0 - tz) + b * tz
    }
}

pub struct CharBuf {
    pub w: usize,
    pub h: usize,
    /// Distance from the eye to the fragment along the ray (f32::MAX = empty).
    pub t: Vec<f32>,
    pub col: Vec<[f32; 3]>,
}

impl CharBuf {
    fn new(w: usize, h: usize) -> CharBuf {
        CharBuf {
            w,
            h,
            t: vec![f32::MAX; w * h],
            col: vec![[0.0; 3]; w * h],
        }
    }
}

/// Model transform: the GLB's feet go to the origin, scaled to `height`.
pub fn model_matrix(glb: &Glb, pos: V3, rot_y: f32, height: f32) -> M4 {
    // scale so the model's own height becomes `height`, put the feet at `pos`
    // and turn around Y — the GLB's floor is at glb.floor in model units.
    let s = height / glb.height.max(1e-3);
    let (sn, cs) = rot_y.sin_cos();
    let mut t = M4::trs(pos, [0.0, 0.0, 0.0, 1.0], v3(1.0, 1.0, 1.0));
    t.m[7] = pos.y - glb.floor * s;
    let rot = M4::trs(v3(0.0, 0.0, 0.0), [0.0, sn, 0.0, cs], v3(1.0, 1.0, 1.0));
    let scale = M4::trs(v3(0.0, 0.0, 0.0), [0.0, 0.0, 0.0, 1.0], v3(s, s, s));
    t.mul(&rot).mul(&scale)
}

fn shade_character(
    p: &Prim,
    world: V3,
    n: V3,
    uv: [f32; 2],
    look: &Look,
    eye: V3,
) -> Option<[f32; 3]> {
    let mut base = p.color;
    if let Some(t) = &p.tex {
        let s = t.sample(uv[0], uv[1]);
        if p.alpha_cut > 0.0 && s[3] < p.alpha_cut {
            return None;
        }
        base = [base[0] * s[0], base[1] * s[1], base[2] * s[2]];
    }
    let ndl = n.dot(look.sun).max(0.0);
    let fill = n.dot(v3(0.3, 0.5, -0.8).norm()).max(0.0) * 0.28;
    let amb = 0.34 + 0.22 * (n.y * 0.5 + 0.5);
    let v = (eye - world).norm();
    let rim = (1.0 - n.dot(v).abs()).powf(3.0) * 0.5;
    let warm = [
        look.sun_color[0] * ndl * 1.35,
        look.sun_color[1] * ndl * 1.35,
        look.sun_color[2] * ndl * 1.35,
    ];
    Some([
        base[0] * (amb + warm[0] + fill) + rim * 1.15,
        base[1] * (amb + warm[1] + fill) + rim * 1.05,
        base[2] * (amb + warm[2] + fill) + rim * 0.95,
    ])
}

/// Rasterize the skinned character into (distance, color) per pixel.
pub fn rasterize(
    glb: &Glb,
    anim: Option<&Anim>,
    t: f32,
    xform: &M4,
    cam: &Camera,
    w: usize,
    h: usize,
    look: &Look,
) -> CharBuf {
    let mut buf = CharBuf::new(w, h);
    let skin = glb.skin(anim, t);
    let view = cam.view();
    let proj = M4::perspective(cam.fovy, w as f32 / h as f32, 0.05, 400.0);
    let vp = proj.mul(&view);

    let mut pts: Vec<V3> = Vec::new();
    let mut nrm: Vec<V3> = Vec::new();
    let mut scr: Vec<[f32; 4]> = Vec::new();

    for p in &glb.prims {
        let n = p.pos.len();
        pts.clear();
        nrm.clear();
        scr.clear();
        pts.reserve(n);
        nrm.reserve(n);
        scr.reserve(n);
        for i in 0..n {
            let j = p.joints[i];
            let w4 = p.weights[i];
            let mut acc = v3(0.0, 0.0, 0.0);
            let mut accn = v3(0.0, 0.0, 0.0);
            let mut used = false;
            for k in 0..4 {
                if w4[k] <= 0.0 {
                    continue;
                }
                let m = skin
                    .get(j[k] as usize)
                    .copied()
                    .unwrap_or_else(M4::identity);
                acc += m.point(p.pos[i]) * w4[k];
                accn += m.dir(p.nrm[i]) * w4[k];
                used = true;
            }
            if !used {
                let m = skin.first().copied().unwrap_or_else(M4::identity);
                acc = m.point(p.pos[i]);
                accn = m.dir(p.nrm[i]);
            }
            let pw = xform.point(acc);
            let pn = xform.dir(accn).norm();
            pts.push(pw);
            nrm.push(pn);
            let clip = vp.point4(pw);
            let iw = if clip[3].abs() < 1e-6 {
                1e6
            } else {
                1.0 / clip[3]
            };
            let sx = (clip[0] * iw * 0.5 + 0.5) * w as f32;
            let sy = (1.0 - (clip[1] * iw * 0.5 + 0.5)) * h as f32;
            scr.push([sx, sy, clip[3], iw]);
        }
        let idx = &p.idx;
        for tri in idx.as_chunks::<3>().0 {
            let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            let (pa, pb, pc) = (scr[a], scr[b], scr[c]);
            if pa[2] <= 0.02 || pb[2] <= 0.02 || pc[2] <= 0.02 {
                continue;
            }
            let minx = pa[0].min(pb[0]).min(pc[0]).floor().max(0.0) as isize;
            let maxx = pa[0].max(pb[0]).max(pc[0]).ceil().min(w as f32 - 1.0) as isize;
            let miny = pa[1].min(pb[1]).min(pc[1]).floor().max(0.0) as isize;
            let maxy = pa[1].max(pb[1]).max(pc[1]).ceil().min(h as f32 - 1.0) as isize;
            if minx > maxx || miny > maxy {
                continue;
            }
            let area = (pb[0] - pa[0]) * (pc[1] - pa[1]) - (pc[0] - pa[0]) * (pb[1] - pa[1]);
            if area.abs() < 1e-9 {
                continue;
            }
            let inv_area = 1.0 / area;
            for y in miny..=maxy {
                for x in minx..=maxx {
                    let px = x as f32 + 0.5;
                    let py = y as f32 + 0.5;
                    let w0 = ((pb[0] - px) * (pc[1] - py) - (pc[0] - px) * (pb[1] - py)) * inv_area;
                    let w1 = ((pc[0] - px) * (pa[1] - py) - (pa[0] - px) * (pc[1] - py)) * inv_area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                        continue;
                    }
                    let z = w0 * pa[2] + w1 * pb[2] + w2 * pc[2];
                    let k = (y as usize) * w + x as usize;
                    if z >= buf.t[k] {
                        continue;
                    }
                    // perspective-correct barycentrics
                    let ia = w0 * pa[3];
                    let ib = w1 * pb[3];
                    let ic = w2 * pc[3];
                    let sum = ia + ib + ic;
                    if sum.abs() < 1e-9 {
                        continue;
                    }
                    let (ba, bb, bc) = (ia / sum, ib / sum, ic / sum);
                    let uv = [
                        p.uv[a][0] * ba + p.uv[b][0] * bb + p.uv[c][0] * bc,
                        p.uv[a][1] * ba + p.uv[b][1] * bb + p.uv[c][1] * bc,
                    ];
                    let world = pts[a] * ba + pts[b] * bb + pts[c] * bc;
                    let nn = (nrm[a] * ba + nrm[b] * bb + nrm[c] * bc).norm();
                    if let Some(col) = shade_character(p, world, nn, uv, look, cam.eye) {
                        buf.t[k] = z;
                        buf.col[k] = col;
                    }
                }
            }
        }
    }
    // distance along the ray, not view depth
    for (i, tt) in buf.t.iter_mut().enumerate() {
        if *tt < f32::MAX {
            let x = (i % w) as f32;
            let y = (i / w) as f32;
            let d = cam.ray(x + 0.5, y + 0.5, w as f32, h as f32);
            let fwd = (cam.target - cam.eye).norm();
            *tt /= d.dot(fwd).max(1e-3);
        }
    }
    buf
}

/// Orthographic depth of the character seen from the sun (1 = shadowed).
pub fn shadow_map(
    glb: &Glb,
    anim: Option<&Anim>,
    t: f32,
    xform: &M4,
    look: &Look,
    center: V3,
    half: f32,
    res: usize,
) -> Vec<f32> {
    let eye = center + look.sun * 40.0;
    let view = M4::look_at(eye, center, v3(0.0, 1.0, 0.0));
    let proj = M4::ortho(-half, half, -half, half, 1.0, 90.0);
    let vp = proj.mul(&view);
    let mut depth = vec![1.0f32; res * res];
    let skin = glb.skin(anim, t);
    for p in &glb.prims {
        let n = p.pos.len();
        let mut scr: Vec<[f32; 3]> = Vec::with_capacity(n);
        for i in 0..n {
            let j = p.joints[i];
            let w4 = p.weights[i];
            let mut acc = v3(0.0, 0.0, 0.0);
            let mut used = false;
            for k in 0..4 {
                if w4[k] <= 0.0 {
                    continue;
                }
                let m = skin
                    .get(j[k] as usize)
                    .copied()
                    .unwrap_or_else(M4::identity);
                acc += m.point(p.pos[i]) * w4[k];
                used = true;
            }
            if !used {
                let m = skin.first().copied().unwrap_or_else(M4::identity);
                acc = m.point(p.pos[i]);
            }
            let pw = xform.point(acc);
            let clip = vp.point4(pw);
            scr.push([
                (clip[0] * 0.5 + 0.5) * res as f32,
                (1.0 - (clip[1] * 0.5 + 0.5)) * res as f32,
                clip[2],
            ]);
        }
        for tri in p.idx.as_chunks::<3>().0 {
            let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            let (pa, pb, pc) = (scr[a], scr[b], scr[c]);
            let minx = pa[0].min(pb[0]).min(pc[0]).floor().max(0.0) as isize;
            let maxx = pa[0].max(pb[0]).max(pc[0]).ceil().min(res as f32 - 1.0) as isize;
            let miny = pa[1].min(pb[1]).min(pc[1]).floor().max(0.0) as isize;
            let maxy = pa[1].max(pb[1]).max(pc[1]).ceil().min(res as f32 - 1.0) as isize;
            if minx > maxx || miny > maxy {
                continue;
            }
            let area = (pb[0] - pa[0]) * (pc[1] - pa[1]) - (pc[0] - pa[0]) * (pb[1] - pa[1]);
            if area.abs() < 1e-9 {
                continue;
            }
            for y in miny..=maxy {
                for x in minx..=maxx {
                    let px = x as f32 + 0.5;
                    let py = y as f32 + 0.5;
                    let inv = 1.0 / area;
                    let w0 = ((pb[0] - px) * (pc[1] - py) - (pc[0] - px) * (pb[1] - py)) * inv;
                    let w1 = ((pc[0] - px) * (pa[1] - py) - (pa[0] - px) * (pc[1] - py)) * inv;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let z = w0 * pa[2] + w1 * pb[2] + w2 * pc[2];
                    let k = y as usize * res + x as usize;
                    if z < depth[k] {
                        depth[k] = z;
                    }
                }
            }
        }
    }
    depth
}

pub struct ShadowQuery<'a> {
    pub depth: &'a [f32],
    pub res: usize,
    pub vp: M4,
}

impl ShadowQuery<'_> {
    pub fn visible(&self, p: V3) -> f32 {
        let c = self.vp.point4(p);
        let x = (c[0] * 0.5 + 0.5) * self.res as f32;
        let y = (1.0 - (c[1] * 0.5 + 0.5)) * self.res as f32;
        if x < 0.0 || y < 0.0 || x >= self.res as f32 || y >= self.res as f32 {
            return 1.0;
        }
        let i = x as usize;
        let j = y as usize;
        let mut lit = 0.0;
        let mut n = 0.0;
        for dy in 0..2 {
            for dx in 0..2 {
                let ii = (i + dx).min(self.res - 1);
                let jj = (j + dy).min(self.res - 1);
                let d = self.depth[jj * self.res + ii];
                lit += if c[2] - 0.02 > d { 0.0 } else { 1.0 };
                n += 1.0;
            }
        }
        lit / n
    }
}

#[inline]
fn hash3(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374761393)
        ^ (y as u32).wrapping_mul(668265263)
        ^ (z as u32).wrapping_mul(2246822519);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0x00ff_ffff) as f32 / 16777215.0
}

/// Trilinear value noise, 0..1.
pub fn noise3(p: V3) -> f32 {
    let xi = p.x.floor();
    let yi = p.y.floor();
    let zi = p.z.floor();
    let f = v3(p.x - xi, p.y - yi, p.z - zi);
    let s = v3(
        f.x * f.x * (3.0 - 2.0 * f.x),
        f.y * f.y * (3.0 - 2.0 * f.y),
        f.z * f.z * (3.0 - 2.0 * f.z),
    );
    let (xi, yi, zi) = (xi as i32, yi as i32, zi as i32);
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let c = |dx: i32, dy: i32, dz: i32| hash3(xi + dx, yi + dy, zi + dz);
    let x00 = lerp(c(0, 0, 0), c(1, 0, 0), s.x);
    let x10 = lerp(c(0, 1, 0), c(1, 1, 0), s.x);
    let x01 = lerp(c(0, 0, 1), c(1, 0, 1), s.x);
    let x11 = lerp(c(0, 1, 1), c(1, 1, 1), s.x);
    lerp(lerp(x00, x10, s.y), lerp(x01, x11, s.y), s.z)
}

pub fn fbm3(p: V3) -> f32 {
    let mut a = 0.5;
    let mut f = 1.0;
    let mut sum = 0.0;
    let mut norm = 0.0;
    for _ in 0..4 {
        sum += noise3(p * f) * a;
        norm += a;
        a *= 0.5;
        f *= 2.13;
    }
    sum / norm
}

/// Soft shadow of the character onto the floor, as a cheap analytic blob.
pub fn blob_shadow(center: V3, r: f32, p: V3) -> f32 {
    let d = v3(p.x - center.x, 0.0, p.z - center.z) * (1.0 / r);
    let l = d.len();
    (1.0 - (l * l).min(1.0)).powf(2.0)
}
