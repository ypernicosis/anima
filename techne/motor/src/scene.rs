//! Scenes and the engine loop: two fluid sims (plain and stirred), one camera
//! per frame, composited panels with the character standing in the fog.

#![allow(clippy::too_many_arguments)]
#![allow(clippy::needless_range_loop)]

use super::fluid::Fluid;
use super::gltf::{Anim, Glb};
use super::math::{v3, M4, V3};
use super::render::Heights;
use super::render::*;
use rayon::prelude::*;

pub struct Scene {
    pub look: Look,
    pub orbit0: f32,
    pub orbit_speed: f32,
    pub dist: f32,
    pub height: f32,
    pub seconds: f32,
}

impl Scene {
    fn default_look() -> Look {
        Look::default()
    }

    pub fn camera(&self, t: f32, ground: f32) -> Camera {
        let a = self.orbit0 + t * self.orbit_speed;
        let target = v3(0.0, ground + 0.95, 0.0);
        Camera {
            eye: v3(
                a.sin() * self.dist,
                ground + self.height,
                a.cos() * self.dist,
            ),
            target,
            fovy: 42.0,
        }
    }
}

pub struct Engine {
    pub glb: Option<Glb>,
    pub anim: Option<Anim>,
    pub fluid: [Fluid; 2],
    pub time: f32,
    pub anim_t: f32,
    pub scene: usize,
    pub scenes: Vec<Scene>,
    pub acc: f32,
    pub char_height: f32,
    /// Where the character stands (feet), which way she faces, and how fast the
    /// clip plays — the playable preview drives these.
    pub char_pos: V3,
    pub char_yaw: f32,
    pub anim_rate: f32,
    /// When set, the camera comes from outside (the game) instead of the scene.
    pub cam_override: Option<Camera>,
    /// The fog grid, rebuilt at most ~40 times a second (it costs ~10 ms).
    pub vol: crate::volume::Volume,
    vol_time: f32,
    /// The terrain cached for the floor trace.
    pub hf: Heights,
}

impl Engine {
    pub fn new(glb: Option<Glb>) -> Engine {
        let (anim, char_height) = match &glb {
            Some(g) => (g.anim_by_name("idle").cloned(), 1.32),
            None => (None, 1.32),
        };
        let mut e = Engine {
            glb,
            anim,
            fluid: [Fluid::new(160, 160), Fluid::new(160, 160)],
            time: 0.0,
            anim_t: 0.0,
            scene: 0,
            scenes: default_scenes(),
            acc: 0.0,
            char_height,
            char_pos: v3(0.0, terrain_h(&Scene::default_look(), 0.0, 0.0), 0.0),
            char_yaw: 0.35,
            anim_rate: 1.0,
            cam_override: None,
            vol: crate::volume::Volume::new(),
            vol_time: -1.0,
            hf: Heights::new(&Look::default()),
        };
        e.seed();
        e
    }

    /// Fills the field with smoke so the first frames are not empty.
    fn seed(&mut self) {
        for (i, f) in self.fluid.iter_mut().enumerate() {
            f.clear();
            let mut rng = 12345u32;
            let mut rand = || {
                rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
                (rng >> 8) as f32 / 16777216.0
            };
            for _ in 0..45 {
                let x = rand();
                let y = rand();
                let r = 0.02 + rand() * 0.07;
                let a = 0.15 + rand() * 0.55;
                f.add_density(x, y, r, a);
            }
            if i == 1 {
                // the stirred sim starts already turning
                for k in 0..40 {
                    let ang = k as f32 * 0.157;
                    f.add_force(
                        0.5 + ang.cos() * 0.12,
                        0.5 + ang.sin() * 0.12,
                        -ang.sin() * 0.25,
                        ang.cos() * 0.25,
                        0.05,
                    );
                }
            }
        }
    }

    pub fn set_scene(&mut self, i: usize) {
        self.scene = i.min(self.scenes.len().saturating_sub(1));
        self.time = 0.0;
        let look = self.scenes[self.scene].look.clone();
        self.char_pos = v3(0.0, terrain_h(&look, 0.0, 0.0), 0.0);
        self.char_yaw = 0.35;
        self.hf = Heights::new(&look);
        self.seed();
    }

    /// Switches the clip; resets the clip clock so the loop starts at frame 0.
    pub fn set_anim(&mut self, name: &str) {
        if let Some(g) = &self.glb {
            if let Some(a) = g.anims.iter().find(|a| a.name == name).cloned() {
                let changed = self.anim.as_ref().map(|c| c.name != a.name).unwrap_or(true);
                self.anim = Some(a);
                if changed {
                    self.anim_t = 0.0;
                }
            }
        }
    }

    /// Time and animation only — the GPU path runs the fluid itself, and the
    /// CPU simulation here was pure waste (and made the preview look slow).
    pub fn tick_anim(&mut self, dt: f32) {
        self.time += dt;
        self.anim_t += dt * self.anim_rate;
        if let Some(a) = &self.anim {
            if a.duration > 0.01 {
                self.anim_t %= a.duration;
            }
        }
    }

    /// Ground speed a clip covers, in metres per second (no foot sliding).
    pub fn clip_speed(&self, name: &str) -> f32 {
        let h = self.char_height / 1.32;
        match name {
            "walk" => 1.39 * h,
            "run" => 3.47 * h,
            _ => 0.0,
        }
    }

    pub fn update(&mut self, dt: f32) {
        self.time += dt;
        self.anim_t += dt * self.anim_rate;
        if let Some(a) = &self.anim {
            if a.duration > 0.01 {
                self.anim_t %= a.duration;
            }
        }
        // fixed 60 Hz fluid substeps
        self.acc += dt.clamp(0.0, 0.1);
        let mut steps = 0;
        while self.acc >= 1.0 / 60.0 && steps < 4 {
            self.acc -= 1.0 / 60.0;
            steps += 1;
            let scene = &self.scenes[self.scene];
            let mode = scene.look.mode;
            let hs = 160.0;
            for i in 0..2 {
                // emitters keep the smoke alive
                let f = &mut self.fluid[i];
                let t = self.time;
                for k in 0..4 {
                    let ph = k as f32 * 1.7;
                    let x = 0.5 + 0.30 * (ph * 1.7 + t * 0.11 + i as f32 * 0.02).sin();
                    let y = 0.5 + 0.30 * (ph * 2.3 + t * 0.07).cos();
                    let amt = 0.9 + 0.35 * (t * 0.7 + ph).sin();
                    f.add_density(x, y, 0.034, amt * 0.034);
                    f.add_force(
                        x,
                        y,
                        (ph * 3.1 + t * 0.3).sin() * 0.16,
                        (ph * 2.7 + t * 0.25).cos() * 0.16,
                        0.06,
                    );
                }
                if i == 1 {
                    // "stir": a slow vortex around the character
                    let cx = 0.5 + 0.04 * (t * 0.5).sin();
                    let cy = 0.5 + 0.04 * (t * 0.4).cos();
                    let rr = 0.26;
                    let n = 9;
                    for k in 0..n {
                        let ang = k as f32 * std::f32::consts::TAU / n as f32 + t * 1.1;
                        let x = cx + ang.cos() * rr * 0.55;
                        let y = cy + ang.sin() * rr * 0.55;
                        let s = 0.55;
                        let f = &mut self.fluid[1];
                        f.add_force(x, y, -ang.sin() * s, ang.cos() * s, 0.055);
                    }
                }
                let _ = hs;
                self.fluid[i].step();
                // dissipation: the emitters are a source, not a filler
                for v in self.fluid[i].d.iter_mut() {
                    *v *= 0.996;
                }
                if let Mode::Layers = mode {
                    // slight horizontal shear so the strata slide
                    let dt2 = 1.0 / 60.0;
                    for j in 0..160 {
                        for i2 in 0..160 {
                            let k = j * 160 + i2;
                            let g = (j as f32 / 160.0 * std::f32::consts::TAU * 3.0).sin();
                            self.fluid[i].d[k] *= 1.0 + g * dt2 * 0.06;
                        }
                    }
                }
            }
        }
    }

    /// Terrain height at a world point (the preview walks on it).
    pub fn ground(&self, x: f32, z: f32) -> f32 {
        terrain_h(&self.scenes[self.scene].look, x, z)
    }

    /// Injects a velocity into the fog — the character's wake.
    pub fn stir_at(&mut self, world: V3, fx: f32, fz: f32) {
        let span = self.scenes[self.scene].look.span.max(1.0);
        let gx = world.x / span + 0.5;
        let gz = world.z / span + 0.5;
        if gx < 0.0 || gx > 1.0 || gz < 0.0 || gz > 1.0 {
            return;
        }
        self.fluid[0].add_force(gx, gz, fx * 0.9, fz * 0.9, 0.05);
        self.fluid[1].add_force(gx, gz, fx * 0.9, fz * 0.9, 0.05);
    }

    /// Renders one panel. `which` = 0 (stable) or 1 (stirred).
    /// Orthographic depth of the character seen from the sun.
    pub fn build_shadow(&self) -> Option<(Vec<f32>, M4)> {
        let g = self.glb.as_ref()?;
        let look = &self.scenes[self.scene].look;
        let xform = model_matrix(g, self.char_pos, self.char_yaw, self.char_height);
        let eye = v3(0.0, 0.6, 0.0) + look.sun * 40.0;
        let view = M4::look_at(eye, v3(0.0, 0.6, 0.0), v3(0.0, 1.0, 0.0));
        let proj = M4::ortho(-6.0, 6.0, -6.0, 6.0, 1.0, 90.0);
        let vp = proj.mul(&view);
        let depth = shadow_map(
            g,
            self.anim.as_ref(),
            self.anim_t,
            &xform,
            look,
            v3(0.0, 0.6, 0.0),
            6.0,
            256,
        );
        Some((depth, vp))
    }

    /// Rebuilds the fog grid if it is older than 1/40 s.
    pub fn refresh_volume(&mut self, shadow: Option<&ShadowQuery>) {
        if self.vol_time >= 0.0 && self.time - self.vol_time < 1.0 / 15.0 {
            return;
        }
        self.vol_time = self.time;
        let look = self.scenes[self.scene].look.clone();
        self.vol.build(&look, &self.fluid[0], self.time, shadow);
    }

    /// Floor + sky, at half resolution, computed once per frame and shared by
    /// both panels (the two sides see the same world; only the fog differs).
    pub fn build_surfaces(
        &self,
        w2: usize,
        h2: usize,
        look: &Look,
        shadow: Option<&ShadowQuery>,
    ) -> (Vec<[f32; 3]>, Vec<f32>) {
        let cam = match &self.cam_override {
            Some(c) => Camera {
                eye: c.eye,
                target: c.target,
                fovy: c.fovy,
            },
            None => self.scenes[self.scene].camera(self.time, self.char_pos.y),
        };
        let far = 48.0f32;
        let mut color = vec![[0.0f32; 3]; w2 * h2];
        let mut depth = vec![far; w2 * h2];
        color
            .par_chunks_mut(w2)
            .zip(depth.par_chunks_mut(w2))
            .enumerate()
            .for_each(|(y, (row, drow))| {
                for x in 0..w2 {
                    let d = cam.ray(x as f32 + 0.5, y as f32 + 0.5, w2 as f32, h2 as f32);
                    let (t_floor, p_floor) = trace_floor(cam.eye, d, look, &self.hf);
                    if t_floor < far {
                        let f = floor_color(
                            cam.eye, d, t_floor, p_floor, look, shadow, self.time, &self.hf,
                        );
                        row[x] = [f.x, f.y, f.z];
                        drow[x] = t_floor;
                    } else {
                        let sk = sky_color(look, d, 1.0);
                        row[x] = [sk.x, sk.y, sk.z];
                        drow[x] = far;
                    }
                }
            });
        (color, depth)
    }

    pub fn render_panel(
        &self,
        which: usize,
        w: usize,
        h: usize,
        vol: &crate::volume::Volume,
        surf: &[[f32; 3]],
        sdep: &[f32],
        sw: usize,
        sh: usize,
        charbuf: &CharBuf,
    ) -> Vec<[f32; 3]> {
        let scene = &self.scenes[self.scene];
        let mut look_buf = scene.look.clone();
        look_buf.stir = if which == 1 { 1.0 } else { 0.0 };
        let look = &look_buf;
        let cam = match &self.cam_override {
            Some(c) => Camera {
                eye: c.eye,
                target: c.target,
                fovy: c.fovy,
            },
            None => scene.camera(self.time, self.char_pos.y),
        };
        let _time = self.time;
        let far = 48.0f32;

        let fw = w.div_ceil(3);
        let fh = h.div_ceil(3);
        let mut fog = vec![[0.0f32; 3]; fw * fh];
        let mut tr = vec![1.0f32; fw * fh];
        fog.par_chunks_mut(fw)
            .zip(tr.par_chunks_mut(fw))
            .enumerate()
            .for_each(|(fy, (frow, trow))| {
                let mut rng = (fy as u32).wrapping_mul(9781).wrapping_add(6271);
                for fx in 0..fw {
                    rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
                    let jitter = ((rng >> 9) as f32 / 8388608.0) * 0.9;
                    let sx = (fx * 3 + 1).min(w - 1);
                    let sy = (fy * 3 + 1).min(h - 1);
                    let cx = (sx * sw / w).min(sw - 1);
                    let cy = (sy * sh / h).min(sh - 1);
                    let d = cam.ray(sx as f32 + 0.5, sy as f32 + 0.5, w as f32, h as f32);
                    let tc = charbuf.t[sy * w + sx];
                    let t_end = sdep[cy * sw + cx].min(tc).min(far);
                    let mut trans = 1.0f32;
                    let mut lum = v3(0.0, 0.0, 0.0);
                    let phase = hg(d.dot(look.sun), 0.42);
                    let stride = 0.95f32;
                    let mut t = 0.35 + jitter * stride;
                    while t < t_end && trans > 0.015 {
                        let p = cam.eye + d * (t + stride * 0.5);
                        if vol.sample_d(p) > 0.02 {
                            let sub = 3;
                            let ds = stride / sub as f32;
                            for k in 0..sub {
                                let tt = t + (k as f32 + 0.5) * ds;
                                if tt > t_end {
                                    break;
                                }
                                let pp = cam.eye + d * tt;
                                let near = ((tt - 0.45) / 1.7).clamp(0.0, 1.0);
                                let (dsample, vsample) = vol.sample_both(pp);
                                let dens = dsample * near * near;
                                if dens <= 0.002 {
                                    continue;
                                }
                                let vis = vsample * near;
                                let sun = vis * phase;
                                let amb = 0.12
                                    + 0.10
                                        * (1.0 - (pp.y / look.fog_height.max(0.1)).clamp(0.0, 1.0));
                                let lit = [
                                    look.sun_color[0] * sun * 2.1 + amb * 0.55,
                                    look.sun_color[1] * sun * 2.05 + amb * 0.62,
                                    look.sun_color[2] * sun * 1.95 + amb * 0.88,
                                ];
                                let a = trans * dens * ds;
                                lum += v3(lit[0], lit[1], lit[2]) * a;
                                trans *= (-dens * ds * 1.45).exp();
                                if trans < 0.015 {
                                    break;
                                }
                            }
                        }
                        t += stride;
                    }
                    frow[fx] = [lum.x, lum.y, lum.z];
                    trow[fx] = trans;
                }
            });

        // composite: upsampled floor, character at full resolution on top
        let mut out = vec![[0.0f32; 3]; w * h];
        out.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            let fy = (y as f32 + 0.5) / 3.0 - 0.5;
            let fy0 = fy.floor().max(0.0) as usize;
            let fy1 = (fy0 + 1).min(fh - 1);
            let ty = (fy - fy0 as f32).clamp(0.0, 1.0);
            let sy = ((y as f32 + 0.5) * sh as f32 / h as f32) as usize;
            let sy = sy.min(sh - 1);
            for x in 0..w {
                let fx = (x as f32 + 0.5) / 3.0 - 0.5;
                let fx0 = fx.floor().max(0.0) as usize;
                let fx1 = (fx0 + 1).min(fw - 1);
                let tx = (fx - fx0 as f32).clamp(0.0, 1.0);
                let g = |arr: &[[f32; 3]], i: usize, j: usize| arr[j * fw + i];
                let mut lum = [0.0f32; 3];
                for k in 0..3 {
                    lum[k] = (g(&fog, fx0, fy0)[k] * (1.0 - tx) + g(&fog, fx1, fy0)[k] * tx)
                        * (1.0 - ty)
                        + (g(&fog, fx0, fy1)[k] * (1.0 - tx) + g(&fog, fx1, fy1)[k] * tx) * ty;
                }
                let t00 = tr[fy0 * fw + fx0] * (1.0 - tx) + tr[fy0 * fw + fx1] * tx;
                let t10 = tr[fy1 * fw + fx0] * (1.0 - tx) + tr[fy1 * fw + fx1] * tx;
                let trans = t00 * (1.0 - ty) + t10 * ty;

                // the floor comes from the half-res buffer, bilinear
                let sx = ((x as f32 + 0.5) * sw as f32 / w as f32) as usize;
                let sx = sx.min(sw - 1);
                let s = surf[sy * sw + sx];
                let mut c = v3(
                    s[0] * trans + lum[0],
                    s[1] * trans + lum[1],
                    s[2] * trans + lum[2],
                );

                // the character stays sharp: full-res depth against the floor
                let k = y * w + x;
                let tc = charbuf.t[k];
                if tc < sdep[sy * sw + sx].min(far) {
                    let cc = charbuf.col[k];
                    let foggy = v3(
                        cc[0] * trans + lum[0],
                        cc[1] * trans + lum[1],
                        cc[2] * trans + lum[2],
                    );
                    c = foggy;
                }
                let nx = x as f32 / w as f32 - 0.5;
                let ny = y as f32 / h as f32 - 0.5;
                let vig = 1.0 - (nx * nx + ny * ny) * 0.55;
                let c = c * vig;
                row[x] = [c.x, c.y, c.z];
            }
        });
        out
    }

    pub fn render_pair(&mut self, w: usize, h: usize) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
        let shadow = self.build_shadow();
        let sq = shadow.as_ref().map(|(d, vp)| ShadowQuery {
            depth: d,
            res: 256,
            vp: *vp,
        });
        self.refresh_volume(sq.as_ref());
        let look = self.scenes[self.scene].look.clone();
        let cam = match &self.cam_override {
            Some(c) => Camera {
                eye: c.eye,
                target: c.target,
                fovy: c.fovy,
            },
            None => self.scenes[self.scene].camera(self.time, self.char_pos.y),
        };
        let xform = match &self.glb {
            Some(g) => model_matrix(g, self.char_pos, self.char_yaw, self.char_height),
            None => M4::identity(),
        };
        let ch = match &self.glb {
            Some(g) => rasterize(
                g,
                self.anim.as_ref(),
                self.anim_t,
                &xform,
                &cam,
                w,
                h,
                &look,
            ),
            None => CharBuf {
                w,
                h,
                t: vec![f32::MAX; w * h],
                col: vec![[0.0; 3]; w * h],
            },
        };
        let sw = w.div_ceil(2);
        let sh = h.div_ceil(2);
        let (surf, sdep) = self.build_surfaces(sw, sh, &look, sq.as_ref());
        let vol = std::mem::take(&mut self.vol);
        let a = self.render_panel(0, w, h, &vol, &surf, &sdep, sw, sh, &ch);
        let b = self.render_panel(1, w, h, &vol, &surf, &sdep, sw, sh, &ch);
        self.vol = vol;
        (a, b)
    }
}

#[inline]
#[allow(dead_code)]
fn solid_angle_dummy() -> f32 {
    1.0
}

fn sky_color(look: &Look, d: V3, _a: f32) -> V3 {
    let up = (d.y * 0.5 + 0.5).clamp(0.0, 1.0);
    let base = v3(
        look.sky[0] * (0.7 + up * 1.4),
        look.sky[1] * (0.7 + up * 1.4),
        look.sky[2] * (0.8 + up * 1.6),
    );
    let sun_amt = d.dot(look.sun).max(0.0).powf(6.0);
    base + v3(look.sun_color[0], look.sun_color[1], look.sun_color[2]) * (sun_amt * 0.22)
}

/// Henyey-Greenstein phase, normalised so 1 is isotropic.
#[inline]
fn hg(cos_t: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = (1.0 + g2 - 2.0 * g * cos_t).max(1e-4).powf(1.5);
    (1.0 - g2) / denom
}

fn trace_floor(eye: V3, d: V3, look: &Look, _hf: &Heights) -> (f32, V3) {
    if d.y > -2e-3 {
        return (900.0, eye + d * 900.0);
    }
    let mut t = (0.0 - eye.y) / d.y;
    for _ in 0..7 {
        let p = eye + d * t.max(0.01);
        let th = terrain_h(look, p.x, p.z);
        let tn = (th - eye.y) / d.y;
        if (tn - t).abs() < 0.02 {
            t = tn;
            break;
        }
        t = tn;
    }
    let t = t.clamp(0.05, 900.0);
    (t, eye + d * t)
}

fn floor_color(
    _eye: V3,
    _d: V3,
    t: f32,
    p: V3,
    look: &Look,
    shadow: Option<&ShadowQuery>,
    time: f32,
    _hf: &Heights,
) -> V3 {
    // flat facet normal: the low-poly quad she is standing on
    let n = facet_normal(look, p.x, p.z);
    // marble checkerboard
    let cx = ((p.x * 0.5 + 1000.0).floor() as i64) & 1;
    let cz = ((p.z * 0.5 + 1000.0).floor() as i64) & 1;
    let checker = if (cx ^ cz) == 0 { 1.0 } else { 0.72 };
    let wear = (1.0 - 0.18 * ((p.x * 3.1).sin() * (p.z * 2.7).cos()).abs()) * checker;
    let mut base = v3(
        look.ground[0] * wear,
        look.ground[1] * wear,
        look.ground[2] * wear,
    );
    // grid lines
    let gx = (p.x * 0.5 + 1000.0).fract().abs();
    let gz = (p.z * 0.5 + 1000.0).fract().abs();
    if gx < 0.02 || gz < 0.02 {
        base *= 0.72;
    }
    let ndl = n.dot(look.sun).max(0.0);
    let vis = shadow
        .map(|s| s.visible(p + v3(0.0, 0.02, 0.0)))
        .unwrap_or(1.0);
    let ao = blob_shadow(v3(0.0, 0.0, 0.0), 0.9, p);
    let sky = (n.y * 0.5 + 0.5) * 0.16;
    let lit = [
        base.x * (0.10 + 1.05 * ndl * vis + sky * 0.5) + look.sun_color[0] * ndl * vis * 0.045,
        base.y * (0.10 + 0.97 * ndl * vis + sky * 0.5) + look.sun_color[1] * ndl * vis * 0.042,
        base.z * (0.10 + 0.88 * ndl * vis + sky * 0.5) + look.sun_color[2] * ndl * vis * 0.038,
    ];
    // the blob keeps the character anchored in the fog
    let a = 1.0 - 0.55 * ao;
    // aerial perspective
    let far = (1.0 - (-t * 0.012).exp()).clamp(0.0, 1.0);
    let fogc = v3(look.sky[0] * 1.6, look.sky[1] * 1.6, look.sky[2] * 1.6);
    let _ = time;
    v3(
        (lit[0] * a) * (1.0 - far) + fogc.x * far,
        (lit[1] * a) * (1.0 - far) + fogc.y * far,
        (lit[2] * a) * (1.0 - far) + fogc.z * far,
    )
}

pub fn default_scenes() -> Vec<Scene> {
    vec![
        Scene {
            look: Look {
                terrain: Terrain::Hills,
                mode: Mode::Column,
                fog_height: 2.3,
                label: "Vale · Coluna".into(),
                sub: "stable fluids".into(),
                exposure: 1.0,
                ..Default::default()
            },
            orbit0: -0.9,
            orbit_speed: 0.075,
            dist: 7.0,
            height: 2.25,
            seconds: 12.0,
        },
        Scene {
            look: Look {
                terrain: Terrain::Hills,
                mode: Mode::Layers,
                fog_height: 2.6,
                label: "Vale · Camadas".into(),
                sub: "stable fluids".into(),
                ..Default::default()
            },
            orbit0: 0.9,
            orbit_speed: -0.045,
            dist: 7.4,
            height: 2.4,
            seconds: 0.0,
        },
        Scene {
            look: Look {
                terrain: Terrain::Flat,
                mode: Mode::Column,
                fog_height: 2.4,
                label: "Planície · Coluna".into(),
                sub: "stable fluids".into(),
                ..Default::default()
            },
            orbit0: 2.2,
            orbit_speed: 0.06,
            dist: 6.8,
            height: 2.2,
            seconds: 0.0,
        },
    ]
}
