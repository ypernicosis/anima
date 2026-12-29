//! Fast interactive 3D viewport for the city editor (CPU rasterizer).
//!
//! This is **not** the cinematic renderer (`render.rs` + `atmos.rs` + `grade.rs`): it is the
//! editor's real-time preview. It rasterizes the flat/sun-lit preview colours of every mesh face
//! into a depth buffer, paints the analytic sky, estimates the volumetric haze from the depth
//! buffer and applies the fast film grade. That is enough for editing a city with orbit/pan/zoom
//! at interactive rates (the faithful frame is still produced by the Render tab / `render_still`).
//!
//! Entry transforms (location/rotation/scale) are applied at render time, so dragging a piece does
//! not rebuild the scene; only a change inside the scene list/params needs [`ViewportScene::build`].
//!
//! OWNER: artista ESTÚDIO (viewer do editor de cidade).

use crate::grade::filmic;
use crate::material::{self, ShadeAttrs, ShadeCtx};
use crate::math::*;
use crate::project::Project;
use crate::render::SkyModel;
use crate::scene::{self, EntrySpan};
use crate::texture::Maps;
use rayon::prelude::*;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// A free perspective camera (Z-up, metres), the same lens convention as the shot camera
/// (focal length in mm on a 36 mm sensor; width / height = `aspect`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewCamera {
    pub loc: V3,
    pub look: V3,
    pub lens: f32,
    /// picture width / height (used by the caller to choose the output height)
    pub aspect: f32,
}

impl ViewCamera {
    /// Camera basis `(right, up, forward)`; safe even when looking straight up/down.
    pub fn basis(&self) -> (V3, V3, V3) {
        let delta = sub(self.look, self.loc);
        let d = dot(delta, delta);
        let look = if d < 1e-8 {
            [self.loc[0], self.loc[1] + 1.0, self.loc[2]]
        } else {
            self.look
        };
        let fwd = norm(sub(look, self.loc));
        let mut right = cross(fwd, [0.0, 0.0, 1.0]);
        if dot(right, right) < 1e-8 {
            right = cross(fwd, [0.0, 1.0, 0.0]);
        }
        let right = norm(right);
        let up = norm(cross(right, fwd));
        (right, up, fwd)
    }

    /// World ray `(origin, unit direction)` through pixel `(px, py)` of a `w × h` picture.
    pub fn ray(&self, px: f32, py: f32, w: f32, h: f32) -> (V3, V3) {
        let (right, up, fwd) = self.basis();
        let focal = (w * self.lens.max(1.0) / 36.0).max(1.0);
        let x = (px - w * 0.5) / focal;
        let y = (h * 0.5 - py) / focal;
        let dir = norm(add(fwd, add(mul(right, x), mul(up, y))));
        (self.loc, dir)
    }

    /// Project a world point to pixel coordinates `[x, y, depth]` (`None` behind the camera).
    pub fn project(&self, p: V3, w: usize, h: usize) -> Option<[f32; 3]> {
        let (right, up, fwd) = self.basis();
        let focal = (w as f32 * self.lens.max(1.0) / 36.0).max(1.0);
        let d = sub(p, self.loc);
        let z = dot(d, fwd);
        if z <= 1e-4 {
            return None;
        }
        Some([
            w as f32 * 0.5 + dot(d, right) / z * focal,
            h as f32 * 0.5 - dot(d, up) / z * focal,
            z,
        ])
    }
}

/// A triangle in its entry's local space, with the preview colour of its material slot.
#[derive(Clone, Copy, Debug)]
struct VTri {
    p: [[f32; 3]; 3],
    col: [f32; 3],
    emit: [f32; 3],
    entry: u32,
}

/// Triângulo já transformado, recortado contra o plano próximo e projetado em
/// coordenadas de tela. A rasterização paralela por faixas lê estes dados sem
/// repetir matriz/clipping por faixa.
#[derive(Clone, Copy)]
struct ScreenTri {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    iz0: f32,
    iz1: f32,
    iz2: f32,
    inv_area: f32,
    n: [f32; 3],
    entry: u32,
    tri: u32,
    minx: i32,
    maxx: i32,
    miny: i32,
    maxy: i32,
}

/// Buffer de uma faixa horizontal de pixels durante a rasterização paralela.
struct BandBuf {
    start_y: usize,
    rows: usize,
    invz: Vec<f32>,
    ids: Vec<u32>,
    tri_idx: Vec<u32>,
    pix_n: Vec<[f32; 3]>,
}

/// Triângulo projetado no espaço da shadow map (profundidade normalizada),
/// usado para preencher o mapa de sombra em paralelo por faixas.
#[derive(Clone, Copy)]
struct ShadowTri {
    a: [f32; 3],
    b: [f32; 3],
    c: [f32; 3],
    inv_area: f32,
    minx: i32,
    maxx: i32,
    miny: i32,
    maxy: i32,
}

/// Flattened, render-ready preview scene. Built once per scene structure; entry transforms are
/// read again on every [`ViewportScene::render`] so moving/rotating pieces is free of rebuilds.
#[derive(Clone, Default)]
pub struct ViewportScene {
    tris: Vec<VTri>,
    /// local-space bounds of each scene entry (indexes into `Project::scene.objects`)
    pub entry_bounds: Vec<Option<(V3, V3)>>,
    pub errors: Vec<String>,
    pub objects: usize,
    pub tris_total: usize,
    /// Cached sun shadow map, keyed by the visible entry transforms and the sun parameters.
    /// Shared between clones (the triangle set is immutable), rebuilt lazily when stale.
    shadow_cache: Arc<Mutex<Option<ShadowCache>>>,
}

/// A rendered viewport frame: RGBA8 pixels, entry id buffer for picking (u32::MAX = sky) and the
/// world bounds of every entry after its current transform (for the selection box).
pub struct ViewFrame {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
    pub ids: Vec<u32>,
    pub bounds: Vec<Option<(V3, V3)>>,
    /// camera used for this frame (picking maps pixels with it)
    pub cam: ViewCamera,
    pub ms: f32,
}

impl ViewportScene {
    /// Build the preview triangles from the current project (through [`scene::build_grouped`]).
    /// `maps` is used to resolve materials; `Maps::default()` keeps startup instant.
    pub fn build(project: &Project, root: &Path, maps: &Maps) -> ViewportScene {
        let (sc, spans) = scene::build_grouped(project, root, &|_, _| {});
        let entry_mats: Vec<Option<Mat4>> = project
            .scene
            .objects
            .iter()
            .map(|e| {
                if e.visible() {
                    Some(trs(e.location, e.rotation, e.scale))
                } else {
                    None
                }
            })
            .collect();
        Self::from_scene_with_entries(
            &sc,
            &spans,
            project.scene.objects.len(),
            Some(&entry_mats),
            maps,
        )
    }

    /// Same as [`Self::build`] from an already built scene and its entry spans.
    pub fn from_scene(
        scene: &scene::Scene,
        spans: &[EntrySpan],
        entry_count: usize,
        maps: &Maps,
    ) -> ViewportScene {
        Self::from_scene_with_entries(scene, spans, entry_count, None, maps)
    }

    /// Shared implementation: when `entry_mats` (the build-time entry transforms from the
    /// project) is available, each object matrix is converted to entry-local space
    /// (`inverse(entry) * object.matrix`) so `Collection`/`InstanceSet` placements render at
    /// their real positions while moving the entry at render time still works. Without it,
    /// objects that share one matrix (the `Vec<Part>` contract) keep the old behavior, and
    /// varying object matrices are treated as entry-local placements.
    fn from_scene_with_entries(
        scene: &scene::Scene,
        spans: &[EntrySpan],
        entry_count: usize,
        entry_mats: Option<&[Option<Mat4>]>,
        maps: &Maps,
    ) -> ViewportScene {
        let mut out = ViewportScene {
            tris: Vec::with_capacity(scene.ntris().min(2_000_000)),
            entry_bounds: vec![None; entry_count],
            errors: scene.errors.clone(),
            objects: scene.objects.len(),
            tris_total: scene.ntris(),
            shadow_cache: Arc::new(Mutex::new(None)),
        };
        for span in spans {
            if span.start >= span.end
                || span.start >= scene.objects.len()
                || span.entry >= entry_count
            {
                continue;
            }
            let end = span.end.min(scene.objects.len());
            let objs = &scene.objects[span.start..end];
            let project_base = entry_mats.and_then(|m| m.get(span.entry).copied().flatten());
            let uniform = objs
                .first()
                .map(|o| o.matrix)
                .filter(|&m| objs.iter().all(|o| o.matrix.0 == m.0));
            let base = project_base.or(uniform);
            let inv_base = base.map(inv_affine);
            let mut lo = [f32::INFINITY; 3];
            let mut hi = [f32::NEG_INFINITY; 3];
            for o in objs {
                let mesh = &o.mesh;
                let local = match (base, inv_base) {
                    (Some(_), Some(inv)) => inv.mul(o.matrix),
                    (None, _) => o.matrix,
                    (Some(_), None) => Mat4::IDENTITY,
                };
                // One representative preview colour per material slot of this object.
                let mut cols: Vec<([f32; 3], [f32; 3])> = Vec::with_capacity(mesh.slots.len());
                for slot in &mesh.slots {
                    cols.push(preview_material(slot, o.obj_rnd, maps));
                }
                let fallback = preview_material(
                    &format!("__const:{}", o.obj_rnd.clamp(0.05, 0.95)),
                    0.5,
                    maps,
                );
                for face in &mesh.faces {
                    let (col, emit) = cols.get(face.mat as usize).copied().unwrap_or(fallback);
                    let vs = &face.v;
                    if vs.len() < 3 {
                        continue;
                    }
                    let p0 = local.point(mesh.verts[vs[0] as usize]);
                    for k in 1..vs.len() - 1 {
                        let p1 = local.point(mesh.verts[vs[k] as usize]);
                        let p2 = local.point(mesh.verts[vs[k + 1] as usize]);
                        for p in [p0, p1, p2] {
                            for c in 0..3 {
                                if p[c] < lo[c] {
                                    lo[c] = p[c];
                                }
                                if p[c] > hi[c] {
                                    hi[c] = p[c];
                                }
                            }
                        }
                        // skip degenerate triangles (zero area)
                        let n = cross(sub(p1, p0), sub(p2, p0));
                        if dot(n, n) < 1e-12 {
                            continue;
                        }
                        out.tris.push(VTri {
                            p: [p0, p1, p2],
                            col,
                            emit,
                            entry: span.entry as u32,
                        });
                    }
                }
            }
            if lo[0].is_finite() && hi[0].is_finite() {
                out.entry_bounds[span.entry] = Some((lo, hi));
            }
        }
        out
    }

    /// Local bounds of one entry (if it produced geometry).
    pub fn local_bounds(&self, entry: usize) -> Option<(V3, V3)> {
        self.entry_bounds.get(entry).copied().flatten()
    }

    /// Render the preview with the given camera. `frame` drives the grade grain and is unused by
    /// the flat preview lighting; the sun/sky/look come from `project`.
    pub fn render(
        &self,
        project: &Project,
        cam: &ViewCamera,
        w: usize,
        h: usize,
        frame: f32,
    ) -> ViewFrame {
        let t0 = Instant::now();
        let w = w.clamp(64, 2048);
        let h = h.clamp(16, 2048);
        let (right, up, fwd) = cam.basis();
        let focal = (w as f32 * cam.lens.max(1.0) / 36.0).max(1.0);
        let center = [w as f32 * 0.5, h as f32 * 0.5];

        // ── sky background (SkyModel built once per frame) + lighting constants ──
        let shot = &project.shot;
        let look = &project.look;
        let sun_w = project.sun_dir();
        let el = shot.sun.elevation;
        let sun_on = el > -0.25;
        let sc = shot.sun.color;
        let sm = sc[0].max(sc[1]).max(sc[2]).max(1e-3);
        let sun_tint = [sc[0] / sm, sc[1] / sm, sc[2] / sm];
        let sun_k = if sun_on {
            shot.sun.strength * 0.055
        } else {
            0.0
        };
        let sky_s = shot.sky.strength;
        let amb = [
            0.11 + 0.35 * sky_s,
            0.12 + 0.37 * sky_s,
            0.15 + 0.42 * sky_s,
        ];
        // warm ground bounce coherent with sun elevation and sky strength (hemisphere ambient)
        let sun_day = smoothstep(-6.0, 3.0, el);
        let bounce_warm = [
            0.5 + 0.5 * sun_tint[0],
            0.5 + 0.5 * sun_tint[1],
            0.5 + 0.5 * sun_tint[2],
        ];
        let bounce_k = 0.13 * (0.35 + 0.65 * sun_day) * (0.5 + 0.5 * (sky_s * 3.0).clamp(0.0, 1.0));
        let sky_model = SkyModel::new(shot);

        // ── camera-space matrix per entry (entry transform applied at render time) ──
        let cam_mat = Mat4([
            right[0],
            right[1],
            right[2],
            -dot(right, cam.loc),
            up[0],
            up[1],
            up[2],
            -dot(up, cam.loc),
            fwd[0],
            fwd[1],
            fwd[2],
            -dot(fwd, cam.loc),
            0.0,
            0.0,
            0.0,
            1.0,
        ]);
        let entries = &project.scene.objects;
        let mut cam_mats: Vec<Option<Mat4>> = Vec::with_capacity(entries.len());
        let mut world_mats: Vec<Option<Mat4>> = Vec::with_capacity(entries.len());
        let mut world_bounds: Vec<Option<(V3, V3)>> = Vec::with_capacity(entries.len());
        for (ei, e) in entries.iter().enumerate() {
            if e.visible() {
                let m = trs(e.location, e.rotation, e.scale);
                cam_mats.push(Some(cam_mat.mul(m)));
                world_mats.push(Some(m));
                let lb = self.entry_bounds.get(ei).copied().flatten();
                world_bounds.push(lb.map(|(lo, hi)| transform_bounds(lo, hi, m)));
            } else {
                cam_mats.push(None);
                world_mats.push(None);
                world_bounds.push(None);
            }
        }

        // ── cached orthographic sun shadow map ──
        let shadow_key = shadow_cache_key(project, sun_w, el, sun_k);
        let shadow_ok = el > 0.0 && sun_w[2] > 0.005 && sun_k > 0.0 && !self.tris.is_empty();
        let mut cache = self.shadow_cache.lock().unwrap_or_else(|e| e.into_inner());
        let stale = !matches!(cache.as_ref(), Some(c) if c.ready && c.key == shadow_key);
        if stale {
            let mut map = if shadow_ok {
                build_shadow_map(&world_bounds, sun_w, shadow_resolution(self.tris.len()))
            } else {
                None
            };
            if let Some(sh) = map.as_mut() {
                let proj = sh.proj_mat();
                let shadow_mats: Vec<Option<Mat4>> =
                    world_mats.iter().map(|m| m.map(|m| proj.mul(m))).collect();
                fill_shadow_map(sh, &self.tris, &shadow_mats);
            }
            *cache = Some(ShadowCache {
                key: shadow_key,
                ready: true,
                map,
            });
        }
        let shadow = cache.as_ref().and_then(|c| {
            if c.ready && c.key == shadow_key {
                c.map.as_ref()
            } else {
                None
            }
        });
        let shadows_on = el > 0.0 && sun_w[2] > 0.005 && sun_k > 0.0;

        // ── parallel screen-space clipping/projection, then band rasterization ──
        const NEAR: f32 = 0.25;
        let chunk_outs: Vec<Vec<ScreenTri>> = self
            .tris
            .par_chunks(4096)
            .enumerate()
            .map(|(ci, chunk)| {
                let base = ci * 4096;
                let mut out = Vec::with_capacity(chunk.len());
                let mut poly = [[0.0f32; 3]; 4];
                for (off, tri) in chunk.iter().enumerate() {
                    let ti = base + off;
                    let ei = tri.entry as usize;
                    let Some(Some(m)) = cam_mats.get(ei) else {
                        continue;
                    };
                    let a = m.point(tri.p[0]);
                    let b = m.point(tri.p[1]);
                    let c = m.point(tri.p[2]);
                    if a[2] <= NEAR && b[2] <= NEAR && c[2] <= NEAR {
                        continue;
                    }
                    // face normal in camera space, flipped toward the camera
                    let mut n = cross(sub(b, a), sub(c, a));
                    let nl = dot(n, n);
                    if nl < 1e-14 {
                        continue;
                    }
                    n = mul(n, 1.0 / nl.sqrt());
                    if dot(n, a) > 0.0 {
                        n = neg(n);
                    }
                    // near-plane clip (Sutherland–Hodgman into at most 4 vertices)
                    let src = [a, b, c];
                    let mut np = 0usize;
                    for i in 0..3 {
                        let p = src[i];
                        let q = src[(i + 1) % 3];
                        let pin = p[2] > NEAR;
                        let qin = q[2] > NEAR;
                        if pin && np < 4 {
                            poly[np] = p;
                            np += 1;
                        }
                        if pin != qin {
                            let t = (NEAR - p[2]) / (q[2] - p[2]);
                            if np < 4 {
                                poly[np] =
                                    [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, NEAR];
                                np += 1;
                            }
                        }
                    }
                    if np < 3 {
                        continue;
                    }
                    for k in 1..=(np - 2) {
                        let q0 = poly[0];
                        let q1 = poly[k];
                        let q2 = poly[k + 1];
                        let x0 = center[0] + q0[0] / q0[2] * focal;
                        let y0 = center[1] - q0[1] / q0[2] * focal;
                        let x1 = center[0] + q1[0] / q1[2] * focal;
                        let y1 = center[1] - q1[1] / q1[2] * focal;
                        let x2 = center[0] + q2[0] / q2[2] * focal;
                        let y2 = center[1] - q2[1] / q2[2] * focal;
                        let area = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
                        if area.abs() < 1e-8 {
                            continue;
                        }
                        let minx = x0.min(x1).min(x2).floor().max(0.0) as i32;
                        let maxx = x0.max(x1).max(x2).ceil().min((w - 1) as f32) as i32;
                        let miny = y0.min(y1).min(y2).floor().max(0.0) as i32;
                        let maxy = y0.max(y1).max(y2).ceil().min((h - 1) as f32) as i32;
                        if minx > maxx || miny > maxy {
                            continue;
                        }
                        out.push(ScreenTri {
                            x0,
                            y0,
                            x1,
                            y1,
                            x2,
                            y2,
                            iz0: 1.0 / q0[2],
                            iz1: 1.0 / q1[2],
                            iz2: 1.0 / q2[2],
                            inv_area: 1.0 / area,
                            n,
                            entry: tri.entry,
                            tri: ti as u32,
                            minx,
                            maxx,
                            miny,
                            maxy,
                        });
                    }
                }
                out
            })
            .collect();
        let screen_tris: Vec<ScreenTri> = chunk_outs.into_iter().flatten().collect();

        let threads = rayon::current_num_threads().max(1);
        let target_bands = (threads * 2).max(1);
        let band_h = ((h + target_bands - 1) / target_bands).max(16);
        let band_count = h.div_ceil(band_h);
        let mut bands: Vec<BandBuf> = (0..band_count)
            .map(|bi| {
                let start_y = bi * band_h;
                let rows = (h - start_y).min(band_h);
                let n = rows * w;
                BandBuf {
                    start_y,
                    rows,
                    invz: vec![0.0; n],
                    ids: vec![u32::MAX; n],
                    tri_idx: vec![0; n],
                    pix_n: vec![[0.0; 3]; n],
                }
            })
            .collect();

        bands.par_iter_mut().for_each(|band| {
            let y_lo = band.start_y as i32;
            let y_hi = (band.start_y + band.rows - 1) as i32;
            for st in &screen_tris {
                if st.maxy < y_lo || st.miny > y_hi {
                    continue;
                }
                let miny = st.miny.max(y_lo);
                let maxy = st.maxy.min(y_hi);
                let inv_area = st.inv_area;
                let iz0 = st.iz0;
                let iz1 = st.iz1;
                let iz2 = st.iz2;
                let (x0, y0, x1, y1, x2, y2) = (st.x0, st.y0, st.x1, st.y1, st.x2, st.y2);
                let dw0 = (y1 - y2) * inv_area;
                let dw1 = (y2 - y0) * inv_area;
                for py in miny..=maxy {
                    let fy = py as f32 + 0.5;
                    let fx0 = st.minx as f32 + 0.5;
                    let b0 = x1 * (y2 - fy) - x2 * (y1 - fy);
                    let b1 = x2 * (y0 - fy) - x0 * (y2 - fy);
                    let mut w0 = (b0 + fx0 * (y1 - y2)) * inv_area;
                    let mut w1 = (b1 + fx0 * (y2 - y0)) * inv_area;
                    let row = (py - y_lo) as usize * w;
                    for px in st.minx..=st.maxx {
                        let w2 = 1.0 - w0 - w1;
                        if w0 >= -1e-5 && w1 >= -1e-5 && w2 >= -1e-5 {
                            // perspective-correct interpolation of 1/z
                            let iz = w0 * iz0 + w1 * iz1 + w2 * iz2;
                            let idx = row + px as usize;
                            if iz > band.invz[idx] {
                                band.invz[idx] = iz;
                                band.ids[idx] = st.entry;
                                band.tri_idx[idx] = st.tri;
                                band.pix_n[idx] = st.n;
                            }
                        }
                        w0 += dw0;
                        w1 += dw1;
                    }
                }
            }
        });

        // ── deferred per-pixel lighting (hemisphere ambient, soft two-tone sun, PCF shadows)
        //    followed by the approximate haze from the depth buffer; céu só onde não há hit ──
        let haze = &look.haze;
        let haze_scale = 1.25;
        let near = haze.near.max(0.0);
        let far = haze.far.max(near + 1.0);
        let inv_dens = 1.0 / (far - near);
        let inv_hs = 1.0 / haze.hs.max(1.0);
        let bands_ref = &bands;
        let mut rgb = vec![[0.0f32; 3]; w * h];
        rgb.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            let py = y as f32 + 0.5;
            let ay = (center[1] - py) / focal;
            let band = &bands_ref[y / band_h];
            let row_off = (y - band.start_y) * w;
            for x in 0..w {
                let ax = (x as f32 + 0.5 - center[0]) / focal;
                let off = row_off + x;
                let iz = band.invz[off];
                if iz <= 0.0 || band.ids[off] == u32::MAX {
                    let dir = norm(add(fwd, add(mul(right, ax), mul(up, ay))));
                    row[x] = sanitize3(sky_model.radiance(dir));
                    continue;
                }
                let z = 1.0 / iz;
                // unnormalised camera ray (forward component is 1)
                let ux = fwd[0] + right[0] * ax + up[0] * ay;
                let uy = fwd[1] + right[1] * ax + up[1] * ay;
                let uz = fwd[2] + right[2] * ax + up[2] * ay;
                let ul = (ux * ux + uy * uy + uz * uz).sqrt().max(1e-6);
                let inv_ul = 1.0 / ul;
                let dir = [ux * inv_ul, uy * inv_ul, uz * inv_ul];
                let t = z * ul;
                let wp = [
                    cam.loc[0] + ux * z,
                    cam.loc[1] + uy * z,
                    cam.loc[2] + uz * z,
                ];
                let tri = &self.tris[band.tri_idx[off] as usize];
                let nc = band.pix_n[off];
                let mut wn = [
                    right[0] * nc[0] + up[0] * nc[1] + fwd[0] * nc[2],
                    right[1] * nc[0] + up[1] * nc[1] + fwd[1] * nc[2],
                    right[2] * nc[0] + up[2] * nc[1] + fwd[2] * nc[2],
                ];
                let wl = dot(wn, wn);
                if wl > 1e-12 {
                    wn = mul(wn, 1.0 / wl.sqrt());
                }
                let ndl = dot(wn, sun_w).max(0.0);
                let hemi = 0.5 + 0.5 * wn[2].clamp(-1.0, 1.0);
                let mut light = [0.0f32; 3];
                for c in 0..3 {
                    let sky_part = amb[c] * (0.55 + 0.45 * hemi);
                    let ground = bounce_warm[c] * bounce_k * (1.0 - hemi) * 0.85;
                    light[c] = sky_part + ground;
                }
                if sun_k > 0.0 && ndl > 0.0 {
                    let two_tone = 0.5 * ndl + 0.5 * smoothstep(0.02, 0.42, ndl);
                    let mut vis = 1.0f32;
                    if shadows_on {
                        if let Some(sh) = shadow {
                            vis = shadow_visibility(sh, wp, wn, ndl, t);
                        }
                    }
                    let direct = sun_k * two_tone * vis;
                    for c in 0..3 {
                        light[c] += direct * sun_tint[c];
                    }
                }
                let mut px = [0.0f32; 3];
                for c in 0..3 {
                    let v = tri.col[c] * light[c] + tri.emit[c];
                    px[c] = if v.is_finite() { v.max(0.0) } else { 0.0 };
                }
                let hfall = (-((wp[2] - haze.h0).max(0.0)) * inv_hs)
                    .exp()
                    .clamp(0.03, 1.0);
                let gate_t = ((t - near) * inv_dens).clamp(0.0, 1.0);
                let gate = gate_t * gate_t * (3.0 - 2.0 * gate_t);
                let tau = haze.dens * t * hfall.min(1.0) * haze_scale * (0.12 + 0.88 * gate);
                if tau > 1e-5 {
                    let f = 1.0 - (-tau).exp();
                    let toward = dot(dir, sun_w).max(0.0);
                    let sun_side = (0.15 + 0.85 * toward).clamp(0.0, 1.0);
                    for c in 0..3 {
                        let fog_light = haze.sky[c] * (1.0 - sun_side) + haze.sun[c] * sun_side;
                        // keep the haze modest in the preview; the final render has the full froxels
                        let fog = fog_light * 0.20;
                        px[c] = px[c] * (1.0 - f) + fog * f;
                    }
                }
                row[x] = px;
            }
        });
        let mut ids = vec![u32::MAX; w * h];
        ids.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            let band = &bands_ref[y / band_h];
            let base = (y - band.start_y) * w;
            row.copy_from_slice(&band.ids[base..base + w]);
        });
        drop(cache);
        apply_grade_fast(&mut rgb, w, h, &look.grade, frame);

        let mut rgba = vec![0u8; w * h * 4];
        rgba.par_chunks_mut(w * 4)
            .zip(rgb.par_chunks(w))
            .for_each(|(orow, rrow)| {
                for (x, p) in rrow.iter().enumerate() {
                    let o = x * 4;
                    orow[o] = f2u8(p[0]);
                    orow[o + 1] = f2u8(p[1]);
                    orow[o + 2] = f2u8(p[2]);
                    orow[o + 3] = 255;
                }
            });
        ViewFrame {
            w,
            h,
            rgba,
            ids,
            bounds: world_bounds,
            cam: *cam,
            ms: t0.elapsed().as_secs_f32() * 1000.0,
        }
    }
}

/// Adaptive shadow-map resolution: crisp 1024² for small scenes, 768² for full city blocks.
fn shadow_resolution(tri_count: usize) -> usize {
    if tri_count > 250_000 {
        768
    } else {
        1024
    }
}

/// Orthographic sun shadow map covering the world bounds of the visible scene.
#[derive(Clone, Debug)]
struct ShadowMap {
    res: usize,
    right: V3,
    up: V3,
    sun: V3,
    u_min: f32,
    v_min: f32,
    tex_scale: f32,
    d_min: f32,
    inv_drange: f32,
    drange: f32,
    /// Maximum normalised depth toward the sun per texel (-1 = empty).
    depth: Vec<f32>,
}

impl ShadowMap {
    /// Matrix world -> `[texel_x, texel_y, normalised_depth]`.
    fn proj_mat(&self) -> Mat4 {
        let ts = self.tex_scale;
        let ds = self.inv_drange;
        Mat4([
            self.right[0] * ts,
            self.right[1] * ts,
            self.right[2] * ts,
            -self.u_min * ts,
            self.up[0] * ts,
            self.up[1] * ts,
            self.up[2] * ts,
            -self.v_min * ts,
            self.sun[0] * ds,
            self.sun[1] * ds,
            self.sun[2] * ds,
            -self.d_min * ds,
            0.0,
            0.0,
            0.0,
            1.0,
        ])
    }
}

#[derive(Clone, Debug)]
struct ShadowCache {
    key: u64,
    ready: bool,
    map: Option<ShadowMap>,
}

/// Stable hash of every input that can move the shadow map: visible entry transforms and the sun.
fn shadow_cache_key(project: &Project, sun_w: V3, el: f32, sun_k: f32) -> u64 {
    fn mix(h: &mut u64, v: u64) {
        *h ^= v;
        *h = h.wrapping_mul(1099511628211);
    }
    let mut h = 1469598103934665603u64;
    let entries = &project.scene.objects;
    mix(&mut h, entries.len() as u64);
    for c in sun_w {
        mix(&mut h, c.to_bits() as u64);
    }
    mix(&mut h, el.to_bits() as u64);
    mix(&mut h, project.shot.sun.shadow_direction.to_bits() as u64);
    mix(&mut h, project.shot.sun.strength.to_bits() as u64);
    mix(&mut h, sun_k.to_bits() as u64);
    for c in project.shot.sun.color {
        mix(&mut h, c.to_bits() as u64);
    }
    for e in entries {
        mix(&mut h, e.visible() as u64);
        for c in e.location {
            mix(&mut h, c.to_bits() as u64);
        }
        for c in e.rotation {
            mix(&mut h, c.to_bits() as u64);
        }
        for c in e.scale {
            mix(&mut h, c.to_bits() as u64);
        }
    }
    h
}

fn build_shadow_map(world_bounds: &[Option<(V3, V3)>], sun_w: V3, res: usize) -> Option<ShadowMap> {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    let mut any = false;
    for b in world_bounds.iter().flatten() {
        any = true;
        for c in 0..3 {
            lo[c] = lo[c].min(b.0[c]);
            hi[c] = hi[c].max(b.1[c]);
        }
    }
    if !any || !(0..3).all(|c| lo[c].is_finite() && hi[c].is_finite()) {
        return None;
    }
    for c in 0..3 {
        let pad = ((hi[c] - lo[c]).abs() * 0.01).max(0.25);
        lo[c] -= pad;
        hi[c] += pad;
    }
    let hint = if sun_w[2].abs() < 0.95 {
        [0.0, 0.0, 1.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let right = norm(cross(hint, sun_w));
    if dot(right, right) < 1e-8 {
        return None;
    }
    let up = norm(cross(sun_w, right));
    if dot(up, up) < 1e-8 {
        return None;
    }
    let mut u_min = f32::INFINITY;
    let mut u_max = f32::NEG_INFINITY;
    let mut v_min = f32::INFINITY;
    let mut v_max = f32::NEG_INFINITY;
    let mut d_min = f32::INFINITY;
    let mut d_max = f32::NEG_INFINITY;
    for i in 0..8 {
        let p = [
            if i & 1 == 0 { lo[0] } else { hi[0] },
            if i & 2 == 0 { lo[1] } else { hi[1] },
            if i & 4 == 0 { lo[2] } else { hi[2] },
        ];
        let u = dot(p, right);
        let v = dot(p, up);
        let d = dot(p, sun_w);
        u_min = u_min.min(u);
        u_max = u_max.max(u);
        v_min = v_min.min(v);
        v_max = v_max.max(v);
        d_min = d_min.min(d);
        d_max = d_max.max(d);
    }
    if !(u_min.is_finite()
        && u_max.is_finite()
        && v_min.is_finite()
        && v_max.is_finite()
        && d_min.is_finite()
        && d_max.is_finite())
    {
        return None;
    }
    let span = (u_max - u_min).max(v_max - v_min);
    if !(span > 1e-4) || !span.is_finite() {
        return None;
    }
    // Small margin so PCF taps near the silhouette still find casters.
    let pad = span * 0.02 + 0.5;
    let u_min = u_min - pad;
    let v_min = v_min - pad;
    let u_max = u_max + pad;
    let v_max = v_max + pad;
    let span = (u_max - u_min).max(v_max - v_min).max(1e-3);
    let tex_scale = res as f32 / span;
    let drange = (d_max - d_min).max(0.5);
    Some(ShadowMap {
        res,
        right,
        up,
        sun: sun_w,
        u_min,
        v_min,
        tex_scale,
        d_min,
        inv_drange: 1.0 / drange,
        drange,
        depth: vec![-1.0; res * res],
    })
}

/// Preenche a shadow map inteira em paralelo: projeta os triângulos visíveis
/// uma vez (em chunks paralelos, preservando a ordem) e rasteriza faixas de
/// linhas independentes com o mesmo teste de profundidade (máximo).
fn fill_shadow_map(sh: &mut ShadowMap, tris: &[VTri], shadow_mats: &[Option<Mat4>]) {
    if sh.res == 0 || sh.depth.len() < sh.res * sh.res || tris.is_empty() {
        return;
    }
    let res = sh.res;
    let maxf = (res - 1) as f32;
    let chunks: Vec<Vec<ShadowTri>> = tris
        .par_chunks(4096)
        .map(|chunk| {
            let mut out = Vec::new();
            for tri in chunk {
                let Some(Some(sm)) = shadow_mats.get(tri.entry as usize) else {
                    continue;
                };
                let a = sm.point(tri.p[0]);
                let b = sm.point(tri.p[1]);
                let c = sm.point(tri.p[2]);
                let finite = |p: V3| p[0].is_finite() && p[1].is_finite() && p[2].is_finite();
                if !(finite(a) && finite(b) && finite(c)) {
                    continue;
                }
                let minx = a[0].min(b[0]).min(c[0]).floor().max(0.0) as i32;
                let maxx = a[0].max(b[0]).max(c[0]).ceil().min(maxf) as i32;
                let miny = a[1].min(b[1]).min(c[1]).floor().max(0.0) as i32;
                let maxy = a[1].max(b[1]).max(c[1]).ceil().min(maxf) as i32;
                if minx > maxx || miny > maxy {
                    continue;
                }
                let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
                if !(area.abs() > 1e-9) {
                    continue;
                }
                out.push(ShadowTri {
                    a,
                    b,
                    c,
                    inv_area: 1.0 / area,
                    minx,
                    maxx,
                    miny,
                    maxy,
                });
            }
            out
        })
        .collect();
    let proj_tris: Vec<ShadowTri> = chunks.into_iter().flatten().collect();
    if proj_tris.is_empty() {
        return;
    }
    let threads = rayon::current_num_threads().max(1);
    let band_h = (res / (threads * 2).max(1)).max(16);
    sh.depth
        .par_chunks_mut(res * band_h)
        .enumerate()
        .for_each(|(bi, band_depth)| {
            let start_y = bi * band_h;
            let rows = band_depth.len() / res;
            if rows == 0 {
                return;
            }
            let y_lo = start_y as i32;
            let y_hi = (start_y + rows - 1) as i32;
            let start_y = y_lo;
            for st in &proj_tris {
                if st.maxy < y_lo || st.miny > y_hi {
                    continue;
                }
                let miny = st.miny.max(y_lo);
                let maxy = st.maxy.min(y_hi);
                let (a, b, c) = (st.a, st.b, st.c);
                let inv_area = st.inv_area;
                let dw0 = (b[1] - c[1]) * inv_area;
                let dw1 = (c[1] - a[1]) * inv_area;
                for py in miny..=maxy {
                    let fy = py as f32 + 0.5;
                    let fx0 = st.minx as f32 + 0.5;
                    let b0 = b[0] * (c[1] - fy) - c[0] * (b[1] - fy);
                    let b1 = c[0] * (a[1] - fy) - a[0] * (c[1] - fy);
                    let mut w0 = (b0 + fx0 * (b[1] - c[1])) * inv_area;
                    let mut w1 = (b1 + fx0 * (c[1] - a[1])) * inv_area;
                    let row = (py - start_y) as usize * res;
                    for px in st.minx..=st.maxx {
                        let w2 = 1.0 - w0 - w1;
                        if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                            let d = w0 * a[2] + w1 * b[2] + w2 * c[2];
                            let idx = row + px as usize;
                            if d > band_depth[idx] {
                                band_depth[idx] = d;
                            }
                        }
                        w0 += dw0;
                        w1 += dw1;
                    }
                }
            }
        });
}

/// Soft 3x3 PCF shadow visibility (1 = fully lit, ~0.12 = deep shadow) with normal bias and a
/// mild distance attenuation from the caster gap / camera distance.
fn shadow_visibility(sh: &ShadowMap, wp: V3, wn: V3, ndl: f32, cam_dist: f32) -> f32 {
    if ndl <= 0.0 {
        return 1.0;
    }
    let texel_world = 1.0 / sh.tex_scale.max(1e-6);
    // normal offset (scaled up at grazing angles) avoids acne without flattening contact shadows
    let nbias = texel_world * (1.0 + 1.25 * (1.0 - ndl).clamp(0.0, 1.0));
    let sp = add(wp, mul(wn, nbias));
    let sx = (dot(sp, sh.right) - sh.u_min) * sh.tex_scale;
    let sy = (dot(sp, sh.up) - sh.v_min) * sh.tex_scale;
    let res = sh.res;
    let resf = res as f32;
    if !(sx >= -1.0 && sy >= -1.0 && sx <= resf + 1.0 && sy <= resf + 1.0) {
        return 1.0;
    }
    let sd = (dot(sp, sh.sun) - sh.d_min) * sh.inv_drange;
    let bias = 0.0012 + 0.0006 * (1.0 - ndl);
    let ix = (sx - 0.5).round() as i32;
    let iy = (sy - 0.5).round() as i32;
    let mut occ = 0.0f32;
    let mut wsum = 0.0f32;
    for dy in -1..=1 {
        let ty = iy + dy;
        for dx in -1..=1 {
            let tx = ix + dx;
            wsum += 1.0;
            if tx < 0 || ty < 0 || tx >= res as i32 || ty >= res as i32 {
                continue;
            }
            let mapd = sh.depth[ty as usize * res + tx as usize];
            if mapd > sd + bias {
                let gap_world = (mapd - sd) * sh.drange;
                occ += 1.0 - 0.35 * smoothstep(12.0, 60.0, gap_world);
            }
        }
    }
    if occ <= 0.0 {
        return 1.0;
    }
    let far_att = 1.0 - 0.15 * smoothstep(250.0, 900.0, cam_dist);
    (1.0 - 0.88 * (occ / wsum) * far_att).clamp(0.0, 1.0)
}

fn preview_material(name: &str, obj_rnd: f32, maps: &Maps) -> ([f32; 3], [f32; 3]) {
    let ctx = ShadeCtx {
        uv: [0.5, 0.5],
        pos: [0.0, 0.0, 0.0],
        normal: [0.0, 0.0, 1.0],
        rnd: 0.5,
        obj_rnd,
        flat: false,
        maps,
    };
    let sh = material::shade_with(name, &ctx, &ShadeAttrs::default());
    let mut col = sanitize3(sh.col);
    // show glass/transmission as a tinted reflective surface instead of opaque black
    if sh.transmission > 0.25 {
        let t = (sh.transmission.clamp(0.0, 1.0) * 0.6).min(0.85);
        let tc = sanitize3(sh.trans_col);
        for c in 0..3 {
            col[c] = (col[c] * (1.0 - t) + tc[c] * t * 0.75 + 0.06 * t).clamp(0.0, 2.0);
        }
    }
    let mut emit = [0.0; 3];
    for c in 0..3 {
        let v = sh.emit[c] * sh.emit_s;
        emit[c] = if v.is_finite() {
            v.clamp(0.0, 4.0)
        } else {
            0.0
        };
    }
    (col, emit)
}

fn sanitize3(c: [f32; 3]) -> [f32; 3] {
    [
        if c[0].is_finite() {
            c[0].clamp(0.0, 50.0)
        } else {
            0.0
        },
        if c[1].is_finite() {
            c[1].clamp(0.0, 50.0)
        } else {
            0.0
        },
        if c[2].is_finite() {
            c[2].clamp(0.0, 50.0)
        } else {
            0.0
        },
    ]
}

/// Inverse of an affine matrix (rotation/scale/translation; row-major like [`Mat4`]). Singular
/// matrices fall back to identity.
fn inv_affine(m: Mat4) -> Mat4 {
    let a = m.0;
    let (m00, m01, m02) = (a[0], a[1], a[2]);
    let (m10, m11, m12) = (a[4], a[5], a[6]);
    let (m20, m21, m22) = (a[8], a[9], a[10]);
    let det = m00 * (m11 * m22 - m12 * m21) - m01 * (m10 * m22 - m12 * m20)
        + m02 * (m10 * m21 - m11 * m20);
    if det.abs() < 1e-12 || !det.is_finite() {
        return Mat4::IDENTITY;
    }
    let inv_det = 1.0 / det;
    let i00 = (m11 * m22 - m12 * m21) * inv_det;
    let i01 = (m02 * m21 - m01 * m22) * inv_det;
    let i02 = (m01 * m12 - m02 * m11) * inv_det;
    let i10 = (m12 * m20 - m10 * m22) * inv_det;
    let i11 = (m00 * m22 - m02 * m20) * inv_det;
    let i12 = (m02 * m10 - m00 * m12) * inv_det;
    let i20 = (m10 * m21 - m11 * m20) * inv_det;
    let i21 = (m01 * m20 - m00 * m21) * inv_det;
    let i22 = (m00 * m11 - m01 * m10) * inv_det;
    let (tx0, ty0, tz0) = (a[3], a[7], a[11]);
    let tx = -(i00 * tx0 + i01 * ty0 + i02 * tz0);
    let ty = -(i10 * tx0 + i11 * ty0 + i12 * tz0);
    let tz = -(i20 * tx0 + i21 * ty0 + i22 * tz0);
    Mat4([
        i00, i01, i02, tx, i10, i11, i12, ty, i20, i21, i22, tz, 0.0, 0.0, 0.0, 1.0,
    ])
}

fn transform_bounds(lo: V3, hi: V3, m: Mat4) -> (V3, V3) {
    let mut a = [f32::INFINITY; 3];
    let mut b = [f32::NEG_INFINITY; 3];
    for i in 0..8 {
        let p = [
            if i & 1 == 0 { lo[0] } else { hi[0] },
            if i & 2 == 0 { lo[1] } else { hi[1] },
            if i & 4 == 0 { lo[2] } else { hi[2] },
        ];
        let q = m.point(p);
        for c in 0..3 {
            a[c] = a[c].min(q[c]);
            b[c] = b[c].max(q[c]);
        }
    }
    (a, b)
}

/// Fast adaptation of the film grade for the interactive preview: same vignette/burn, exposure,
/// lift, saturation, contrast, split tone, filmic curve and sRGB transfer as `grade.rs`, without
/// the multi-pass glow and grain (the final render applies the full grade).
fn apply_grade_fast(
    rgb: &mut [[f32; 3]],
    w: usize,
    h: usize,
    g: &crate::project::Grade,
    _frame: f32,
) {
    let pivot = g.pivot.max(1e-6);
    let exposure = g.exposure;
    let contrast = g.contrast;
    let sat = g.sat;
    let lift = [g.lift, g.lift * 0.94, g.lift * 0.95];
    let shadow = g.shadow;
    let high = g.high;
    let black = g.black;
    let vig = g.vig;
    let burn = g.burn;
    let ss = |a: f32, b: f32, x: f32| -> f32 {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    rgb.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let v = (y as f32 / h as f32 - 0.5) * 2.0;
        for (x, p) in row.iter_mut().enumerate() {
            let u = (x as f32 / w as f32 - 0.5) * 2.0;
            let r2 = ((u - 0.02) / 1.0).powi(2) * 0.92 + (v / 1.0).powi(2) * 0.42;
            let mut vv = 1.0 / (1.0 + vig * r2).powf(2.6);
            if burn != 0.0 {
                vv *= 1.0 - 0.34 * burn * ss(0.45, 1.15, -u + 0.10 * v) * ss(0.9, -0.6, v);
                vv *= 1.0 - 0.30 * burn * ss(0.35, 1.05, u) * ss(0.35, -0.75, v);
            }
            let mut c3 = [0.0f32; 3];
            for c in 0..3 {
                c3[c] = p[c] * vv * exposure + lift[c];
            }
            let lum = 0.2126 * c3[0] + 0.7152 * c3[1] + 0.0722 * c3[2];
            for v in &mut c3 {
                *v = (lum + (*v - lum) * sat).max(0.0);
            }
            for v in &mut c3 {
                *v = pivot * (v.max(1e-6) / pivot).powf(contrast);
            }
            let t = (lum / (lum + 0.25)).clamp(0.0, 1.0);
            for c in 0..3 {
                let xv = c3[c] * (shadow[c] * (1.0 - t) + high[c] * t);
                let f = filmic((xv - black).max(0.0));
                let s = if f <= 0.0031308 {
                    12.92 * f
                } else {
                    1.055 * f.max(1e-7).powf(1.0 / 2.4) - 0.055
                };
                p[c] = s.clamp(0.0, 1.0);
            }
        }
    });
}

fn f2u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Ground-plane hit (world point) under a pixel on the plane `z = plane_z`; `None` when the ray
/// is parallel/behind. Used by the editor to drag a selected piece across the city floor.
pub fn ground_hit(cam: &ViewCamera, px: f32, py: f32, w: f32, h: f32, plane_z: f32) -> Option<V3> {
    let (o, d) = cam.ray(px, py, w, h);
    if d[2].abs() < 1e-6 {
        return None;
    }
    let t = (plane_z - o[2]) / d[2];
    if t <= 0.0 {
        return None;
    }
    Some(add(o, mul(d, t)))
}

/// Footprint of a world-space AABB as an axis-aligned box outline projected on screen, for the
/// editor's selection overlay. Returns the 8 projected corners (only those in front of the camera).
pub fn project_bounds(
    cam: &ViewCamera,
    lo: V3,
    hi: V3,
    w: usize,
    h: usize,
) -> [Option<[f32; 2]>; 8] {
    let mut out = [None; 8];
    for (i, slot) in out.iter_mut().enumerate() {
        let p = [
            if i & 1 == 0 { lo[0] } else { hi[0] },
            if i & 2 == 0 { lo[1] } else { hi[1] },
            if i & 4 == 0 { lo[2] } else { hi[2] },
        ];
        *slot = cam.project(p, w, h).map(|v| [v[0], v[1]]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{Builder, Mesh};
    use crate::project::SceneEntry;
    use crate::scene::Object;
    use std::sync::Arc;

    fn test_camera() -> ViewCamera {
        ViewCamera {
            loc: [10.0, -10.0, 6.0],
            look: [0.0, 0.0, 1.0],
            lens: 32.0,
            aspect: 16.0 / 9.0,
        }
    }

    #[test]
    fn camera_projeta_e_desprojeta_o_centro() {
        let cam = test_camera();
        let (o, d) = cam.ray(400.0, 225.0, 800.0, 450.0);
        assert!((o[0] - 10.0).abs() < 1e-5 && (o[2] - 6.0).abs() < 1e-5);
        let expected = norm(sub(cam.look, cam.loc));
        for c in 0..3 {
            assert!((d[c] - expected[c]).abs() < 1e-4, "{d:?} vs {expected:?}");
        }
        let p = cam.project(cam.look, 800, 450).unwrap();
        assert!(
            (p[0] - 400.0).abs() < 1e-2 && (p[1] - 225.0).abs() < 1e-2,
            "{p:?}"
        );
        // point behind the camera has no projection
        let behind = sub(cam.loc, mul(expected, 5.0));
        assert!(cam.project(behind, 800, 450).is_none());
        // looking straight down does not produce NaN basis
        let top = ViewCamera {
            loc: [0.0, 0.0, 100.0],
            look: [0.0, 0.0, 0.0],
            lens: 24.0,
            aspect: 1.0,
        };
        let (r, u, f) = top.basis();
        assert!(r
            .iter()
            .chain(u.iter())
            .chain(f.iter())
            .all(|v| v.is_finite()));
    }

    #[test]
    fn ground_hit_encontra_o_plano_z() {
        let cam = test_camera();
        let hit = ground_hit(&cam, 400.0, 225.0, 800.0, 450.0, 0.0).unwrap();
        assert!(hit[2].abs() < 1e-4, "{hit:?}");
        // center ray from (10,-10,6) to (0,0,1) hits z=0 beyond the target, on the same line
        let k = 6.0 / 5.0;
        assert!((hit[0] - (10.0 - 10.0 * k)).abs() < 0.05, "{hit:?}");
        assert!((hit[1] - (-10.0 + 10.0 * k)).abs() < 0.05, "{hit:?}");
    }

    #[test]
    fn viewport_rasteriza_caixa_e_devolve_id_para_picking() {
        // simple scene: one box entry centred at the origin (2 m cube sitting on z=0)
        let mut b = Builder::new("caixa");
        b.boxx([0.0, 0.0, 0.0], [2.0, 2.0, 2.0], "brick_red");
        let mesh: Mesh = b.build();
        let mut proj = Project::default();
        // an entry is needed for its transform (identity here)
        proj.scene.objects = vec![SceneEntry {
            name: "caixa".into(),
            generator: Some("x".into()),
            model: None,
            seed: 0,
            location: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
            visible: true,
            params: serde_json::Value::Null,
        }];
        let sc = scene::Scene {
            objects: vec![Object {
                name: "caixa".into(),
                mesh: Arc::new(mesh),
                matrix: Mat4::IDENTITY,
                obj_rnd: 0.4,
            }],
            errors: vec![],
        };
        let spans = vec![EntrySpan {
            entry: 0,
            start: 0,
            end: 1,
        }];
        let vs = ViewportScene::from_scene(&sc, &spans, 1, &Maps::default());
        assert_eq!(vs.entry_bounds[0].map(|b| b.0), Some([0.0, 0.0, 0.0]));
        assert!(vs.tris.len() >= 12);
        let cam = ViewCamera {
            loc: [5.0, -5.0, 4.0],
            look: [1.0, 1.0, 1.0],
            lens: 40.0,
            aspect: 1.0,
        };
        let frame = vs.render(&proj, &cam, 160, 160, 1.0);
        assert_eq!(frame.w, 160);
        assert_eq!(frame.ids.len(), 160 * 160);
        // the box covers the image centre; the top-left corner sees sky
        let center = 80 * 160 + 80;
        assert_eq!(frame.ids[center], 0, "centro deveria acertar a caixa");
        assert_eq!(frame.ids[0], u32::MAX, "canto deveria ser céu");
        assert_ne!(&frame.rgba[center * 4..center * 4 + 3], &frame.rgba[0..3]);
        assert_eq!(frame.rgba[center * 4 + 3], 255);
        // moving the entry is applied at render time (no rebuild)
        proj.scene.objects[0].location = [30.0, 0.0, 0.0];
        let moved = vs.render(&proj, &cam, 160, 160, 1.0);
        assert_eq!(moved.ids[center], u32::MAX, "a caixa saiu do enquadramento");
        // hidden entry disappears too
        proj.scene.objects[0].location = [0.0; 3];
        proj.scene.objects[0].visible = false;
        let hidden = vs.render(&proj, &cam, 160, 160, 1.0);
        assert_eq!(hidden.ids[center], u32::MAX);
        assert!(hidden.bounds[0].is_none());
    }

    #[test]
    fn viewport_build_usa_registry_e_mapeia_entradas() {
        // a tiny real generator through the registry: street with only ground/furnish off ->
        // easier: a small "cidade" 1x1 with few floors (still exercises scene::build_grouped)
        let mut proj = Project::default();
        proj.scene.objects = vec![SceneEntry {
            name: "quarteirao".into(),
            generator: Some("quarteirao".into()),
            model: None,
            seed: 7,
            location: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
            visible: true,
            params: serde_json::Value::Null,
        }];
        let vs = ViewportScene::build(&proj, Path::new("."), &Maps::default());
        assert!(vs.errors.is_empty(), "{:?}", vs.errors);
        assert!(vs.tris_total > 1000);
        assert!(vs.entry_bounds[0].is_some());
        let cam = ViewCamera {
            loc: [0.0, -23.0, 192.0],
            look: [-14.0, 206.0, 0.0],
            lens: 32.0,
            aspect: 2.388,
        };
        let frame = vs.render(&proj, &cam, 240, 100, 120.0);
        assert!(frame.ids.contains(&0), "a cena deveria aparecer");
    }

    fn pixel_lum(fr: &ViewFrame, x: usize, y: usize) -> f32 {
        let i = (y * fr.w + x) * 4;
        0.2126 * fr.rgba[i] as f32 + 0.7152 * fr.rgba[i + 1] as f32 + 0.0722 * fr.rgba[i + 2] as f32
    }

    fn entry(name: &str) -> SceneEntry {
        SceneEntry {
            name: name.into(),
            generator: Some("x".into()),
            model: None,
            seed: 0,
            location: [0.0; 3],
            rotation: [0.0; 3],
            scale: [1.0; 3],
            visible: true,
            params: serde_json::Value::Null,
        }
    }

    #[test]
    fn viewport_sombra_do_sol_escurece_o_chao_e_preserva_ids() {
        // chão (entrada 0) + caixa (entrada 1); sol a 45° vindo de -X -> sombra para +X
        let mut gb = Builder::new("chao");
        gb.boxx([-40.0, -40.0, -0.5], [40.0, 40.0, 0.0], "asphalt");
        let ground: Mesh = gb.build();
        let mut bb = Builder::new("caixa");
        bb.boxx([-1.0, -1.0, 0.0], [1.0, 1.0, 8.0], "brick_red");
        let boxmesh: Mesh = bb.build();
        let mut proj = Project::default();
        proj.shot.sun.elevation = 45.0;
        proj.shot.sun.shadow_direction = 0.0;
        proj.shot.sun.strength = 6.9;
        proj.look.haze.dens = 0.0;
        proj.scene.objects = vec![entry("chao"), entry("caixa")];
        let sc = scene::Scene {
            objects: vec![
                Object {
                    name: "chao".into(),
                    mesh: Arc::new(ground),
                    matrix: Mat4::IDENTITY,
                    obj_rnd: 0.4,
                },
                Object {
                    name: "caixa".into(),
                    mesh: Arc::new(boxmesh),
                    matrix: Mat4::IDENTITY,
                    obj_rnd: 0.6,
                },
            ],
            errors: vec![],
        };
        let spans = vec![
            EntrySpan {
                entry: 0,
                start: 0,
                end: 1,
            },
            EntrySpan {
                entry: 1,
                start: 1,
                end: 2,
            },
        ];
        let vs = ViewportScene::from_scene(&sc, &spans, 2, &Maps::default());
        let cam = ViewCamera {
            loc: [0.0, 0.0, 60.0],
            look: [0.0, 0.0, 0.0],
            lens: 32.0,
            aspect: 1.0,
        };
        let (w, h) = (240usize, 240usize);
        // pontos no chão: (4,0) na sombra da caixa, (-4,0) simétrico e iluminado
        let sp = cam.project([4.0, 0.0, 0.0], w, h).unwrap();
        let lp = cam.project([-4.0, 0.0, 0.0], w, h).unwrap();
        let (sx, sy) = (sp[0].floor() as usize, sp[1].floor() as usize);
        let (lx, ly) = (lp[0].floor() as usize, lp[1].floor() as usize);
        let frame = vs.render(&proj, &cam, w, h, 1.0);
        assert_eq!(
            frame.ids[sy * w + sx],
            0,
            "ponto de sombra deveria ser o chão"
        );
        assert_eq!(
            frame.ids[ly * w + lx],
            0,
            "ponto iluminado deveria ser o chão"
        );
        assert!(frame.ids.contains(&1), "a caixa deveria aparecer no quadro");
        let shadow = pixel_lum(&frame, sx, sy);
        let lit = pixel_lum(&frame, lx, ly);
        assert!(
            shadow < lit * 0.82,
            "sombra ({shadow:.1}) deveria ser bem mais escura que o sol ({lit:.1})"
        );
        // determinístico: renderizar de novo com o cache quente dá o mesmo quadro
        let again = vs.render(&proj, &cam, w, h, 1.0);
        assert_eq!(frame.rgba, again.rgba);
        assert_eq!(frame.ids, again.ids);

        // mover a caixa invalida o cache de sombra: (4,0) deixa de ficar na sombra
        proj.scene.objects[1].location = [40.0, 40.0, 0.0];
        let moved = vs.render(&proj, &cam, w, h, 1.0);
        let moved_lum = pixel_lum(&moved, sx, sy);
        assert!(
            moved_lum > shadow + 4.0,
            "mover a caixa deveria liberar a sombra ({shadow:.1} -> {moved_lum:.1})"
        );
        // voltar a caixa restaura exatamente o quadro original (cache invalidado nos dois sentidos)
        proj.scene.objects[1].location = [0.0; 3];
        let back = vs.render(&proj, &cam, w, h, 1.0);
        assert_eq!(frame.rgba, back.rgba);
        assert_eq!(frame.ids, back.ids);

        // mudar a direção do sol invalida o cache: a sombra vai para o lado -X
        proj.shot.sun.shadow_direction = 180.0;
        let flipped = vs.render(&proj, &cam, w, h, 1.0);
        let flipped_shadow_side = pixel_lum(&flipped, sx, sy);
        let flipped_lit_side = pixel_lum(&flipped, lx, ly);
        assert!(
            flipped_shadow_side > shadow + 4.0,
            "virar o sol deveria iluminar (4,0): {flipped_shadow_side:.1} vs {shadow:.1}"
        );
        assert!(
            flipped_lit_side < lit * 0.82,
            "virar o sol deveria sombrear (-4,0): {flipped_lit_side:.1} vs {lit:.1}"
        );
        assert_eq!(
            frame.ids, flipped.ids,
            "sombras não podem alterar os ids de picking"
        );

        // sol abaixo do horizonte: sem sombra, chão igual nos dois pontos e ids iguais
        proj.shot.sun.shadow_direction = 0.0;
        proj.shot.sun.elevation = -20.0;
        let below = vs.render(&proj, &cam, w, h, 1.0);
        let b_s = pixel_lum(&below, sx, sy);
        let b_l = pixel_lum(&below, lx, ly);
        assert!(
            (b_s - b_l).abs() <= 2.0,
            "sem sol não há sombra: ({b_s:.1} vs {b_l:.1})"
        );
        assert_eq!(frame.ids, below.ids, "sombras não podem alterar ids");
        // voltar o sol acima do horizonte reativa a sombra (cache invalidado pela elevação)
        proj.shot.sun.elevation = 45.0;
        let restored = vs.render(&proj, &cam, w, h, 1.0);
        assert_eq!(frame.rgba, restored.rgba);
        assert_eq!(frame.ids, restored.ids);
    }

    #[test]
    fn viewport_cena_vazia_so_ceu_nao_quebra() {
        let proj = Project::default();
        let cam = test_camera();
        let vs = ViewportScene::default();
        let frame = vs.render(&proj, &cam, 80, 48, 3.0);
        assert_eq!(frame.w, 80);
        assert_eq!(frame.h, 48);
        assert_eq!(frame.rgba.len(), 80 * 48 * 4);
        assert!(frame.ids.iter().all(|&id| id == u32::MAX));
        assert!(frame.bounds.is_empty());
        assert!(frame.rgba.chunks_exact(4).all(|p| p[3] == 255));
        // cena construída sem entradas visíveis também rende só céu
        let vs2 = ViewportScene::build(&proj, Path::new("."), &Maps::default());
        let f2 = vs2.render(&proj, &cam, 80, 48, 3.0);
        assert_eq!(f2.rgba, frame.rgba);
        assert_eq!(f2.ids, frame.ids);
    }

    #[test]
    fn viewport_instancias_de_collection_respeitam_matriz_por_objeto() {
        // dois objetos na mesma entrada (contrato Collection): um em x=0, outro em x=10,
        // com a transformação da entrada em x=100 — as matrizes dos objetos já incluem a entrada
        let mut b = Builder::new("caixa");
        b.boxx([0.0, 0.0, 0.0], [2.0, 2.0, 2.0], "brick_red");
        let mesh = Arc::new(b.build());
        let m_entry = trs([100.0, 0.0, 0.0], [0.0; 3], [1.0; 3]);
        let mut proj = Project::default();
        let mut e = entry("duas");
        e.location = [100.0, 0.0, 0.0];
        proj.scene.objects = vec![e];
        let sc = scene::Scene {
            objects: vec![
                Object {
                    name: "a".into(),
                    mesh: mesh.clone(),
                    matrix: m_entry,
                    obj_rnd: 0.3,
                },
                Object {
                    name: "b".into(),
                    mesh,
                    matrix: m_entry.mul(Mat4::t(10.0, 0.0, 0.0)),
                    obj_rnd: 0.4,
                },
            ],
            errors: vec![],
        };
        let spans = vec![EntrySpan {
            entry: 0,
            start: 0,
            end: 2,
        }];
        let emats = vec![Some(m_entry)];
        let vs =
            ViewportScene::from_scene_with_entries(&sc, &spans, 1, Some(&emats), &Maps::default());
        let (lo, hi) = vs.entry_bounds[0].unwrap();
        assert!(
            (lo[0] - 0.0).abs() < 1e-4 && (hi[0] - 12.0).abs() < 1e-4,
            "{lo:?} {hi:?}"
        );
        assert!((lo[1] - 0.0).abs() < 1e-4 && (hi[1] - 2.0).abs() < 1e-4);
        let cam = ViewCamera {
            loc: [106.0, 1.0, 40.0],
            look: [106.0, 1.0, 0.0],
            lens: 32.0,
            aspect: 1.0,
        };
        let frame = vs.render(&proj, &cam, 160, 120, 1.0);
        assert!(frame.ids.contains(&0));
        let (wlo, whi) = frame.bounds[0].unwrap();
        assert!(
            (wlo[0] - 100.0).abs() < 1e-4 && (whi[0] - 112.0).abs() < 1e-4,
            "{wlo:?} {whi:?}"
        );
        // mover a entrada continua aplicando no render (sem rebuild)
        proj.scene.objects[0].location = [200.0, 0.0, 0.0];
        let moved = vs.render(&proj, &cam, 160, 120, 1.0);
        let (mlo, mhi) = moved.bounds[0].unwrap();
        assert!(
            (mlo[0] - 200.0).abs() < 1e-4 && (mhi[0] - 212.0).abs() < 1e-4,
            "{mlo:?} {mhi:?}"
        );
    }
}
