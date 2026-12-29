//! MapSynth object bake demo: grow a material over a whole object, bake sky visibility, bent
//! normals, bounce and weathering into its atlas, and judge the cheap shader against a path
//! tracer.
//!
//! `mapsynth_object [--out DIR] [--size 1024] [--ground 1024] [--rays 64] [--spp 128]
//!                  [--w 640] [--h 480] [--scenes boulder,trunk] [--obj FILE.obj]`
//!
//! For each scene it renders, from one fixed camera, under one sun and sky:
//! (a) the plain tiled material with no occlusion (no shadows, no AO);
//! (b) the MapSynth bake: visibility + bent-normal + bounce shading, grown weathering;
//! (c) a reference multi-bounce path tracer with the plain material;
//! plus (b) with the plain material (to judge the lighting alone), (c) with the weathered
//! material, and (a)/(b) with an exact sun shadow (what a shadow map adds). It reports
//! per-pixel luminance RMSE against the path tracer, and timings, in `results.md`.
use mapsynth::bvh::Ray;
use mapsynth::light::{self, BakedTexel, Sky};
use mapsynth::material::to_srgb;
use mapsynth::mesh::{self, v3, Mesh, V3};
use mapsynth::object::{self, sample_map, sample_sun, Baked, Scene, SunPath, Surface, SurfPt, TermParams, Terms, Weathering};
use mapsynth::rng::Rng;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

struct Cam {
    eye: V3,
    fwd: V3,
    right: V3,
    up: V3,
    tan: f32,
}

impl Cam {
    fn new(eye: V3, at: V3, fov_deg: f32) -> Cam {
        let fwd = (at - eye).norm();
        let right = fwd.cross(v3(0.0, 1.0, 0.0)).norm();
        let up = right.cross(fwd);
        Cam { eye, fwd, right, up, tan: (fov_deg.to_radians() * 0.5).tan() }
    }
    fn ray(&self, x: f32, y: f32, w: usize, h: usize) -> Ray {
        let a = w as f32 / h as f32;
        let sx = (2.0 * x / w as f32 - 1.0) * self.tan * a;
        let sy = (1.0 - 2.0 * y / h as f32) * self.tan;
        Ray { o: self.eye, d: (self.fwd + self.right * sx + self.up * sy).norm() }
    }
}

/// An image of linear radiance.
type Img = Vec<V3>;

fn par_pixels(w: usize, h: usize, f: impl Fn(usize, usize) -> V3 + Sync) -> Img {
    let mut img = vec![V3::default(); w * h];
    mapsynth::field::par_rows(&mut img, w, |y, row| {
        for (x, p) in row.iter_mut().enumerate() {
            *p = f(x, y);
        }
    });
    img
}

fn save(img: &Img, w: usize, h: usize, k: f32, path: &Path) {
    image::RgbImage::from_fn(w as u32, h as u32, |x, y| {
        let c = img[y as usize * w + x as usize] * k;
        image::Rgb(c.arr().map(|v| (to_srgb(v) * 255.0 + 0.5) as u8))
    })
    .save(path)
    .expect("save image");
}

fn strip(imgs: &[&Img], w: usize, h: usize, k: f32, path: &Path) {
    let gap = 6;
    let tw = imgs.len() * w + (imgs.len() - 1) * gap;
    image::RgbImage::from_fn(tw as u32, h as u32, |x, y| {
        let (x, y) = (x as usize, y as usize);
        let (i, xx) = (x / (w + gap), x % (w + gap));
        if xx >= w {
            return image::Rgb([255, 255, 255]);
        }
        let c = imgs[i][y * w + xx] * k;
        image::Rgb(c.arr().map(|v| (to_srgb(v) * 255.0 + 0.5) as u8))
    })
    .save(path)
    .expect("save strip");
}

/// RMSE of luminance over masked pixels: (linear, relative to the reference mean; display,
/// sRGB-encoded after exposure, 0..1; both again on 4x4 block means = lighting scale).
fn rmse(a: &Img, r: &Img, mask: &[bool], w: usize, h: usize, k: f32) -> [f32; 3] {
    let disp = |c: V3| to_srgb(c.lum() * k);
    let (mut s_lin, mut s_disp, mut mean, mut cnt) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for i in 0..a.len() {
        if mask[i] {
            let (la, lr) = (a[i].lum() as f64, r[i].lum() as f64);
            s_lin += (la - lr).powi(2);
            s_disp += (disp(a[i]) as f64 - disp(r[i]) as f64).powi(2);
            mean += lr;
            cnt += 1.0;
        }
    }
    let mean = mean / cnt;
    // Block means: texture detail and path-tracer noise average out, lighting remains.
    let (mut sb, mut nb) = (0.0f64, 0.0f64);
    for by in 0..h / 4 {
        for bx in 0..w / 4 {
            let (mut ma, mut mr, mut c) = (0.0f64, 0.0f64, 0.0f64);
            for y in by * 4..by * 4 + 4 {
                for x in bx * 4..bx * 4 + 4 {
                    let i = y * w + x;
                    if mask[i] {
                        ma += a[i].lum() as f64;
                        mr += r[i].lum() as f64;
                        c += 1.0;
                    }
                }
            }
            if c == 16.0 {
                sb += ((ma - mr) / c).powi(2);
                nb += 1.0;
            }
        }
    }
    [((s_lin / cnt).sqrt() / mean) as f32, (s_disp / cnt).sqrt() as f32, ((sb / nb).sqrt() / mean) as f32]
}

struct SceneDef {
    name: &'static str,
    object: Mesh,
    surf: &'static str,
    weathering: Weathering,
    cam: Cam,
    /// Sun declination and hour angle (degrees).
    sun: (f32, f32),
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let num = |k: &str, d: usize| get(k).and_then(|s| s.parse().ok()).unwrap_or(d);
    let out = PathBuf::from(get("--out").unwrap_or_else(|| "mapsynth-object".into()));
    let size = num("--size", 1024);
    let gsize = num("--ground", 1024);
    let rays = num("--rays", 64) as u32;
    let spp = num("--spp", 128);
    let (w, h) = (num("--w", 640), num("--h", 480));
    let scenes = get("--scenes").unwrap_or_else(|| "boulder,trunk".into());
    std::fs::create_dir_all(&out).expect("out dir");
    let threads = std::thread::available_parallelism().map(|c| c.get()).unwrap_or(1);
    let mut md = String::new();
    let _ = writeln!(md, "# MapSynth object bake: results\n");
    let _ = writeln!(md, "Atlas {size}^2 (ground {gsize}^2), {rays} sky rays/texel, renders {w}x{h}, path tracer {spp} spp (max 6 bounces), {threads} threads.\n");
    let mut table = String::from("| scene | render | RMSE lum (rel., per px) | RMSE lum (display 0..1) | RMSE lum (rel., 4x4 blocks) | time |\n|---|---|---|---|---|---|\n");
    let mut timing = String::new();
    let mut sweep_table = String::new();

    let sky_for = |sun: V3| Sky::new(sun, v3(3.6, 3.4, 3.0), v3(0.11, 0.17, 0.32), v3(0.30, 0.33, 0.37));
    let mut defs = Vec::new();
    for s in scenes.split(',') {
        match s {
            "boulder" => {
                let object = match get("--obj") {
                    Some(p) => {
                        let text = std::fs::read_to_string(&p).expect("read obj");
                        let mut m = Mesh::from_obj(&text).expect("parse obj");
                        if m.uv.iter().all(|u| *u == [0.0, 1.0]) {
                            let (lo, hi) = m.bounds();
                            m = mesh::cube_atlas(&m, (lo + hi) * 0.5);
                        }
                        m
                    }
                    None => mesh::boulder(11, 5, 0.8),
                };
                defs.push(SceneDef {
                    name: "boulder",
                    object,
                    surf: "rock_wall_08",
                    weathering: Weathering::rock(11),
                    cam: Cam::new(v3(3.3, 1.45, -1.9), v3(-0.05, 0.32, 0.0), 38.0),
                    sun: (11.7, -45.0),
                });
            }
            "trunk" => defs.push(SceneDef {
                name: "trunk",
                object: mesh::trunk(5, 2.6, 0.26, 256, 96),
                surf: "pine_bark",
                weathering: Weathering::bark(5),
                cam: Cam::new(v3(2.3, 1.15, -1.5), v3(0.0, 0.75, 0.0), 44.0),
                sun: (11.7, -45.0),
            }),
            other => panic!("unknown scene {other}"),
        }
    }

    let t0 = Instant::now();
    let ground_mat = mapsynth::presets::get("forrest_ground_01").expect("ground preset").grow(1024);
    let ground_surf = Surface::new(&ground_mat);
    let t_ground_mat = t0.elapsed().as_secs_f32();

    for d in defs {
        let name = d.name;
        println!("== {name}: {} triangles", d.object.tri_count());
        let t = Instant::now();
        let mat = mapsynth::presets::get(d.surf).expect("preset").grow(1024);
        let surf = Surface::new(&mat);
        let t_mat = t.elapsed().as_secs_f32();
        let t = Instant::now();
        let scene = Scene::new(vec![d.object, mesh::ground(12.0, 16)]);
        let t_bvh = t.elapsed().as_secs_f32();
        let surfs = [&surf, &ground_surf];
        // Geometry terms.
        let t = Instant::now();
        let tp = TermParams { n: size, rays, ..Default::default() };
        let terms_o = object::terms(&scene, 0, &tp);
        let t_terms_o = t.elapsed().as_secs_f32();
        let t = Instant::now();
        let terms_g = object::terms(&scene, 1, &TermParams { n: gsize, rays, thick_rays: 1, ..Default::default() });
        let t_terms_g = t.elapsed().as_secs_f32();
        let terms = [&terms_o, &terms_g];
        // Materials: plain and weathered; the ground is never weathered here.
        let mut plain = [object::weather(&terms_o, &surf, None), object::weather(&terms_g, &ground_surf, None)];
        let t = Instant::now();
        let mut grown = [object::weather(&terms_o, &surf, Some(&d.weathering)), plain[1].clone()];
        let t_weather = t.elapsed().as_secs_f32();
        // Bounce maps, for each material set.
        let t = Instant::now();
        let bounce_rays = (rays / 2).max(8);
        for set in [&mut plain, &mut grown] {
            let snap: Vec<(Vec<V3>, usize)> = set.iter().map(|b| (b.albedo.clone(), b.n)).collect();
            let look = |sp: &SurfPt| -> (V3, f32, f32) {
                let (al, n) = (&snap[sp.obj].0, snap[sp.obj].1);
                let tr: &Terms = terms[sp.obj];
                (sample_map(al, n, sp.uv), sample_map(&tr.vis, n, sp.uv), sample_map(&tr.sun_vis, n, sp.uv))
            };
            for (o, b) in set.iter_mut().enumerate() {
                object::bake_bounce(&scene, o, terms[o], b, bounce_rays, &look);
            }
        }
        let t_bounce = t.elapsed().as_secs_f32();
        let t_bake_total = t_terms_o + t_terms_g + t_weather + t_bounce;
        println!("   terms {t_terms_o:.1}s (+ground {t_terms_g:.1}s), weather {t_weather:.2}s, bounce {t_bounce:.1}s");
        let dir = out.join(name);
        std::fs::create_dir_all(&dir).expect("dir");
        grown[0].write(&dir, name).expect("write maps");
        plain[1].write(&dir, &format!("{name}_ground")).expect("write ground maps");
        object::png::colour(&plain[0].albedo, plain[0].n, &dir.join(format!("{name}_plain_albedo.png"))).expect("write");
        let _ = std::fs::write(dir.join(format!("{name}.obj")), scene.objects[0].to_obj());

        // G-buffer: one primary ray through each pixel centre, shared by every method so they
        // differ only in shading.
        let path = SunPath::new(tp.lat_deg);
        let (dec, ha) = (d.sun.0.to_radians(), d.sun.1.to_radians());
        let sky = sky_for(path.dir(dec, ha));
        let gb: Vec<Option<SurfPt>> = {
            let mut g = vec![None; w * h];
            mapsynth::field::par_rows(&mut g, w, |y, row| {
                for (x, p) in row.iter_mut().enumerate() {
                    *p = scene.trace(&d.cam.ray(x as f32 + 0.5, y as f32 + 0.5, w, h), 1e4);
                }
            });
            g
        };
        let mask: Vec<bool> = gb.iter().map(|g| g.is_some()).collect();
        let obj_mask: Vec<bool> = gb.iter().map(|g| g.is_some_and(|s| s.obj == 0)).collect();
        let bg = |x: usize, y: usize| sky.radiance(d.cam.ray(x as f32 + 0.5, y as f32 + 0.5, w, h).d);
        let shadow_to = |sp: &SurfPt, sun: V3| -> f32 {
            let o = sp.pos + sp.gn * 2e-3;
            if scene.bvh.occluded(&Ray { o, d: sun }, 1e4) { 0.0 } else { 1.0 }
        };
        let shadow = |sp: &SurfPt| shadow_to(sp, sky.sun);
        // Surface detail: the weathered object reads its own atlas; the plain object and the
        // ground read the tiled material (a lightmap-style split: unique low-frequency light
        // in the atlas, detail from the tiling texture).
        let surface = |set: &[Baked; 2], atlas: bool, sp: &SurfPt| -> (V3, V3) {
            if atlas && sp.obj == 0 {
                let b = &set[0];
                (sample_map(&b.albedo, b.n, sp.uv), sample_map(&b.normal, b.n, sp.uv).norm())
            } else {
                let s = surfs[sp.obj].sample(sp.pos, sp.n);
                (s.albedo, s.n)
            }
        };
        let texel = |set: &[Baked; 2], atlas: bool, sp: &SurfPt| -> BakedTexel {
            let b = &set[sp.obj];
            let n = b.n;
            let (albedo, nn) = surface(set, atlas, sp);
            BakedTexel {
                albedo,
                n: nn,
                vis: sample_map(&b.vis, n, sp.uv),
                bent: sample_map(&b.bent, n, sp.uv).norm(),
                occ_albedo: sample_map(&b.occ_albedo, n, sp.uv),
                occ_n: sample_map(&b.occ_n, n, sp.uv),
                occ_vis: sample_map(&b.occ_vis, n, sp.uv),
                occ_sun: sample_map(&b.occ_sun, n, sp.uv),
            }
        };
        let timed = |f: &dyn Fn() -> Img| -> (Img, f32) {
            let t = Instant::now();
            let i = f();
            (i, t.elapsed().as_secs_f32())
        };
        let (img_a, t_a) = timed(&|| {
            par_pixels(w, h, |x, y| match &gb[y * w + x] {
                Some(sp) => {
                    let s = surfs[sp.obj].sample(sp.pos, sp.n);
                    light::shade_plain(&sky, s.albedo, s.n, 1.0)
                }
                None => bg(x, y),
            })
        });
        let (img_a_sm, t_a_sm) = timed(&|| {
            par_pixels(w, h, |x, y| match &gb[y * w + x] {
                Some(sp) => {
                    let s = surfs[sp.obj].sample(sp.pos, sp.n);
                    light::shade_plain(&sky, s.albedo, s.n, shadow(sp))
                }
                None => bg(x, y),
            })
        });
        // Sun term: 0 = cone from the visibility map (any sun), 1 = baked sun-time map,
        // 2 = exact shadow ray (what a shadow map gives).
        let baked_render_at = |set: &[Baked; 2], sun_mode: u8, bounce: bool, dec: f32, ha: f32| {
            let atlas = std::ptr::eq(set, &grown);
            let sky = sky_for(path.dir(dec, ha));
            par_pixels(w, h, |x, y| match &gb[y * w + x] {
                Some(sp) => {
                    let b = &set[sp.obj];
                    let sun = match sun_mode {
                        0 => None,
                        1 => Some(sample_sun(&b.sun_times, b.n, sp.uv, dec, ha)),
                        _ => Some(shadow_to(sp, sky.sun)),
                    };
                    light::shade_baked(&sky, &texel(set, atlas, sp), sun, bounce)
                }
                None => sky.radiance(d.cam.ray(x as f32 + 0.5, y as f32 + 0.5, w, h).d),
            })
        };
        let baked_render = |set: &[Baked; 2], sun_mode: u8, bounce: bool| baked_render_at(set, sun_mode, bounce, dec, ha);
        let (img_b, t_b) = timed(&|| baked_render(&grown, 1, true));
        let (img_b_lit, _) = timed(&|| baked_render(&plain, 1, true));
        let (img_b_lit_nb, _) = timed(&|| baked_render(&plain, 1, false));
        let (img_b_lit_cone, _) = timed(&|| baked_render(&plain, 0, true));
        let (img_b_lit_sm, _) = timed(&|| baked_render(&plain, 2, true));
        let (img_b_cone, _) = timed(&|| baked_render(&grown, 0, true));
        // Reference path tracer, two independent halves (their difference measures its noise).
        let pt = |set: Option<()>| -> (Img, Img) {
            let mat = |sp: &SurfPt| -> (V3, V3) { surface(&grown, set.is_some(), sp) };
            let mut halves = (vec![V3::default(); w * h], vec![V3::default(); w * h]);
            for (hi, img) in [&mut halves.0, &mut halves.1].into_iter().enumerate() {
                mapsynth::field::par_rows(img, w, |y, row| {
                    for (x, p) in row.iter_mut().enumerate() {
                        let mut rng = Rng::new(((y * w + x) as u64) << 1 | hi as u64);
                        let r = d.cam.ray(x as f32 + 0.5, y as f32 + 0.5, w, h);
                        let mut acc = V3::default();
                        let n = spp / 2;
                        for _ in 0..n {
                            acc += light::path_trace(&scene, &sky, r, &mut rng, 6, &mat);
                        }
                        *p = acc / n as f32;
                    }
                });
            }
            halves
        };
        let t = Instant::now();
        let (c1, c2) = pt(None);
        let t_c = t.elapsed().as_secs_f32();
        let img_c: Img = c1.iter().zip(&c2).map(|(a, b)| (*a + *b) * 0.5).collect();
        let t = Instant::now();
        let (cw1, cw2) = pt(Some(()));
        let t_cw = t.elapsed().as_secs_f32();
        let img_cw: Img = cw1.iter().zip(&cw2).map(|(a, b)| (*a + *b) * 0.5).collect();
        // Exposure from the reference: mean geometry luminance to 0.30 linear on screen.
        let mean_l = img_c.iter().zip(&mask).filter(|(_, m)| **m).map(|(c, _)| c.lum()).sum::<f32>() / mask.iter().filter(|m| **m).count().max(1) as f32;
        let k = 0.30 / mean_l.max(1e-6);

        save(&img_a, w, h, k, &dir.join(format!("{name}_a_plain.png")));
        save(&img_b, w, h, k, &dir.join(format!("{name}_b_baked.png")));
        save(&img_c, w, h, k, &dir.join(format!("{name}_c_pathtraced.png")));
        save(&img_b_lit, w, h, k, &dir.join(format!("{name}_b_baked_plainmat.png")));
        save(&img_cw, w, h, k, &dir.join(format!("{name}_c_pathtraced_weathered.png")));
        save(&img_a_sm, w, h, k, &dir.join(format!("{name}_a_plain_shadowmap.png")));
        save(&img_b_cone, w, h, k, &dir.join(format!("{name}_b_baked_cone_sun.png")));
        strip(&[&img_a, &img_b, &img_c], w, h, k, &dir.join(format!("{name}_abc.png")));
        strip(&[&img_a, &img_b_lit, &img_c], w, h, k, &dir.join(format!("{name}_lighting_only_abc.png")));

        // Noise floor of the reference: the two halves differ by sqrt(2) x the noise of one
        // half, and the full average has 1/sqrt(2) of one half's noise: rmse(c1, c2) / 2.
        let floor = rmse(&c1, &c2, &mask, w, h, k).map(|v| v / 2.0);
        let mut row = |label: &str, img: &Img, r: &Img, m: &[bool], t: String| {
            let e = rmse(img, r, m, w, h, k);
            println!("   {label:48} rel {:.3} disp {:.4} block {:.3}", e[0], e[1], e[2]);
            let _ = writeln!(table, "| {name} | {label} | {:.3} | {:.4} | {:.3} | {t} |", e[0], e[1], e[2]);
        };
        row("(a) plain, no occlusion  vs (c)", &img_a, &img_c, &mask, format!("{:.0} ms", t_a * 1e3));
        row("(b) baked, plain material vs (c)", &img_b_lit, &img_c, &mask, format!("{:.0} ms", t_b * 1e3));
        row("(b) baked, no bounce map, plain material vs (c)", &img_b_lit_nb, &img_c, &mask, "".into());
        row("(b) baked, cone sun (any sun dir), plain material vs (c)", &img_b_lit_cone, &img_c, &mask, "".into());
        row("(b) baked, grown weathering vs (c) weathered", &img_b, &img_cw, &mask, format!("{:.0} ms", t_b * 1e3));
        row("(a) plain + exact sun shadow vs (c)", &img_a_sm, &img_c, &mask, format!("{:.0} ms", t_a_sm * 1e3));
        row("(b) baked sky + exact sun shadow, plain material vs (c)", &img_b_lit_sm, &img_c, &mask, "".into());
        row("object pixels only: (a) vs (c)", &img_a, &img_c, &obj_mask, "".into());
        row("object pixels only: (b) plain material vs (c)", &img_b_lit, &img_c, &obj_mask, "".into());
        row("(c) noise floor (spp)", &img_c, &img_c, &mask, format!("{:.1} s", t_c));
        // Replace the last row's zeros with the measured noise floor.
        let last = table.trim_end().rfind('\n').map_or(0, |i| i + 1);
        table.truncate(last);
        let _ = writeln!(table, "| {name} | (c) path tracer noise floor ({spp} spp) | {:.3} | {:.4} | {:.3} | {t_c:.1} s |", floor[0], floor[1], floor[2]);
        println!("   noise floor rel {:.3} disp {:.4} block {:.3}; PT {t_c:.1}s (+weathered {t_cw:.1}s)", floor[0], floor[1], floor[2]);

        // The sun moves: the sun-time map against exact shadow rays (same baked sky and
        // bounce) over a day, on a baked season row and halfway between two rows.
        let mut day = Vec::new();
        for (label, dec_deg) in [("on a season row (dec 11.7)", 11.7f32), ("between rows (dec 5.85)", 5.85)] {
            let mut errs = Vec::new();
            for hdeg in [-75.0f32, -45.0, -15.0, 15.0, 45.0, 75.0] {
                let (dd, hh) = (dec_deg.to_radians(), hdeg.to_radians());
                let tm = baked_render_at(&grown, 1, true, dd, hh);
                let ex = baked_render_at(&grown, 2, true, dd, hh);
                errs.push(rmse(&tm, &ex, &mask, w, h, k)[0]);
                if dec_deg == 11.7 {
                    day.push(tm);
                }
            }
            let mean = errs.iter().sum::<f32>() / errs.len() as f32;
            let max = errs.iter().cloned().fold(0.0, f32::max);
            println!("   sun sweep {label}: sun-time map vs exact shadow rel RMSE mean {mean:.3} max {max:.3}");
            let _ = writeln!(sweep_table, "| {name} | {label} | {mean:.3} | {max:.3} |");
        }
        let refs: Vec<&Img> = day.iter().collect();
        strip(&refs, w, h, k, &dir.join(format!("{name}_day_sweep.png")));

        let _ = writeln!(
            timing,
            "| {name} | {} | {:.2} | {:.2} | {t_terms_o:.1} | {t_terms_g:.1} | {t_weather:.2} | {t_bounce:.1} | {t_bake_total:.1} | {:.0} | {t_c:.1} |",
            scene.objects[0].tri_count(),
            terms_o.raster.fill(),
            t_mat + t_bvh,
            t_b * 1e3,
        );
    }
    let _ = writeln!(md, "## Accuracy against the path tracer\n\nLuminance RMSE over every pixel that shows the object or the ground (sky excluded). *rel.* is linear RMSE divided by the reference's mean luminance; *display* is RMSE of sRGB-encoded luminance after the shared exposure; *4x4 blocks* compares 4x4 block means (texture detail and path-tracer noise average out, lighting remains).\n\n{table}");
    let _ = writeln!(md, "## Moving sun: sun-time map vs exact shadow rays\n\nSame baked sky and bounce, sun moved over a day (hour angle -75..75 degrees, 6 positions); relative luminance RMSE between the sun-time map and an exact shadow ray per pixel.\n\n| scene | declination | mean | max |\n|---|---|---|---|\n{sweep_table}");
    let _ = writeln!(md, "## Timings (seconds unless noted)\n\nGround material grown once: {t_ground_mat:.2} s.\n\n| scene | triangles | atlas fill | grow material + BVH | object terms | ground terms | weathering | bounce maps | bake total | (b) render ms | (c) path trace |\n|---|---|---|---|---|---|---|---|---|---|---|\n{timing}");
    std::fs::write(out.join("results_raw.md"), md).expect("write md");
    println!("wrote {}", out.display());
}
