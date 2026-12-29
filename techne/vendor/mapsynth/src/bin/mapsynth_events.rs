//! Events demo: a patch of park dirt that a car drives through and slides on, someone walks
//! across, gets splashed, rained on, then dries out over a day.
//!
//! `mapsynth_events [--preset park_dirt] [--size 1024] [--out DIR]`
//!
//! Writes a lit render (sun 35 deg, as `ab`) of each stage, a 1:1 close-up of the same corner,
//! an overlay of the re-baked rectangles, the final maps and `results.md` with timings.
use mapsynth::ab::Layers;
use mapsynth::events::{Event, Rect, Surface};
use mapsynth::material::to_srgb;
use std::path::PathBuf;
use std::time::Instant;

fn lit_image(l: &Layers) -> image::RgbImage {
    let c = l.lit();
    let n = l.n as u32;
    image::RgbImage::from_fn(n, n, |x, y| image::Rgb(c[(y * n + x) as usize].map(|v| (to_srgb(v) * 255.0 + 0.5) as u8)))
}

/// Halve and outline the re-baked rectangles in red.
fn overlay(img: &image::RgbImage, rects: &[Rect]) -> image::RgbImage {
    let mut o = image::imageops::resize(img, img.width() / 2, img.height() / 2, image::imageops::FilterType::Triangle);
    for p in o.pixels_mut() {
        p.0 = p.0.map(|v| (v as f32 * 0.6) as u8);
    }
    let (w, h) = (o.width() as usize, o.height() as usize);
    for r in rects {
        let (x0, y0, x1, y1) = (r.x / 2, r.y / 2, ((r.x + r.w) / 2).min(w) - 1, ((r.y + r.h) / 2).min(h) - 1);
        for x in x0..=x1 {
            for y in [y0, y1] {
                o.put_pixel(x as u32, y as u32, image::Rgb([255, 40, 30]));
            }
        }
        for y in y0..=y1 {
            for x in [x0, x1] {
                o.put_pixel(x as u32, y as u32, image::Rgb([255, 40, 30]));
            }
        }
    }
    o
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let preset = get("--preset").unwrap_or_else(|| "park_dirt".into());
    let n: usize = get("--size").and_then(|s| s.parse().ok()).unwrap_or(1024);
    let out = PathBuf::from(get("--out").unwrap_or_else(|| "/mnt/project-files/reports/matsynth/events/".into()));

    let t = Instant::now();
    let mut s = Surface::new(&preset, n).unwrap_or_else(|| panic!("unknown preset {preset}"));
    let grow_ms = t.elapsed().as_secs_f64() * 1e3;
    let size = s.size_m;
    let f = |v: f32| v * size / 3.0; // script written for a 3 m patch; scale to the preset

    // The script: (stage, label, events, hours to advance afterwards).
    let wheel = |off: f32, slip0: f32, slip1: f32| -> Vec<Event> {
        // The car crosses the whole tile on an S-swerve (the path is one tile long and periodic,
        // so its ends cross-fade over the wrap seam) and starts to slide halfway through.
        let line = |t: f32| [f(3.0 * t), f(0.9 + off + 0.3 * (std::f32::consts::TAU * t).sin())];
        let a: Vec<[f32; 2]> = (0..=10).map(|k| line(k as f32 / 20.0)).collect();
        let b: Vec<[f32; 2]> = (10..=20).map(|k| line(k as f32 / 20.0)).collect();
        vec![
            Event::TyreSlide { path: a, width: 0.2, load: 3500.0, slip: slip0 },
            Event::TyreSlide { path: b, width: 0.2, load: 3500.0, slip: slip1 },
        ]
    };
    let mut car = Vec::new();
    for off in [0.0, 0.75] {
        car.extend(wheel(off, 0.05, 0.75)); // front wheel
        car.extend(wheel(off, 0.05, 0.85)); // rear wheel in the same track
    }
    let mut walk = Vec::new();
    let (p0, p1) = ([f(0.5), f(2.85)], [f(2.6), f(0.2)]);
    let (dx, dy) = (p1[0] - p0[0], p1[1] - p0[1]);
    let len = (dx * dx + dy * dy).sqrt();
    let head = dy.atan2(dx);
    let steps = (len / 0.36) as usize;
    for k in 0..=steps {
        let t = k as f32 / steps as f32;
        let side = if k % 2 == 0 { 0.09 } else { -0.09 };
        let pos = [p0[0] + dx * t - head.sin() * side, p0[1] + dy * t + head.cos() * side];
        walk.push(Event::Footstep { pos, heading: head + 0.08 * side.signum(), size: 0.28, weight: 75.0 });
    }
    let splash = vec![Event::Splash { pos: [f(2.25), f(1.75)], radius: 0.35, water: 5.0, mud: 0.7 }];
    let rain = vec![Event::Rain { mm: 6.0 }];
    let stages: Vec<(&str, &str, Vec<Event>, f32)> = vec![
        ("0_fresh", "fresh ground", vec![], 0.0),
        ("1_car", "car drives through, rolling then sliding (4 tyre passes)", car, 0.0),
        ("2_walk", "someone walks across the ruts", walk, 0.0),
        ("3_splash", "muddy splash", splash, 0.0),
        ("4_rain", "6 mm shower: water pools in ruts and prints", rain, 0.0),
        ("5_3h", "3 hours later", vec![], 3.0),
        ("6_24h", "24 hours later", vec![], 21.0),
    ];

    let mut rows = Vec::new();
    let mut images = Vec::new();
    let crop = (n / 2, n / 4, n / 2); // close-up: x, y, side (1:1 texels)
    for (name, label, evs, hours) in stages {
        let mut apply_ms = 0.0;
        let mut bake_ms = 0.0;
        let mut all_rects = Vec::new();
        let mut kinds = Vec::new();
        for e in &evs {
            let t = Instant::now();
            s.apply(e);
            let a = t.elapsed().as_secs_f64() * 1e3;
            let t = Instant::now();
            let rects = s.bake();
            let b = t.elapsed().as_secs_f64() * 1e3;
            apply_ms += a;
            bake_ms += b;
            let k = match e {
                Event::TyreSlide { slip, .. } => format!("TyreSlide slip {slip}"),
                Event::Footstep { .. } => "Footstep".into(),
                Event::Splash { .. } => "Splash".into(),
                Event::Rain { .. } => "Rain".into(),
                Event::Dig { .. } => "Dig".into(),
            };
            let tex: usize = rects.iter().map(Rect::area).sum();
            kinds.push((k, a, b, rects.len(), tex));
            all_rects.extend(rects);
        }
        if hours > 0.0 {
            let t = Instant::now();
            s.advance(hours * 3600.0);
            let a = t.elapsed().as_secs_f64() * 1e3;
            let t = Instant::now();
            let rects = s.bake();
            let b = t.elapsed().as_secs_f64() * 1e3;
            apply_ms += a;
            bake_ms += b;
            let tex: usize = rects.iter().map(Rect::area).sum();
            kinds.push((format!("advance {hours} h"), a, b, rects.len(), tex));
            all_rects.extend(rects);
        }
        let img = lit_image(&s.layers());
        let close = image::imageops::crop_imm(&img, crop.0 as u32, crop.1 as u32, crop.2 as u32, crop.2 as u32).to_image();
        images.push((format!("{name}.jpg"), img.clone()));
        images.push((format!("{name}_closeup.jpg"), close));
        if !all_rects.is_empty() {
            images.push((format!("{name}_dirty.jpg"), overlay(&img, &all_rects)));
        }
        eprintln!("{name}: apply {apply_ms:.1} ms, bake {bake_ms:.1} ms, {} rects", all_rects.len());
        rows.push((name, label, evs.len(), apply_ms, bake_ms, kinds));
    }

    // Sheet: every stage at half size, two rows.
    let half = (n / 2) as u32;
    let lits: Vec<&image::RgbImage> = images.iter().filter(|(nm, _)| !nm.contains('_') || nm.split('_').count() == 2).map(|(_, i)| i).collect();
    let cols = lits.len().div_ceil(2) as u32;
    let mut sheet = image::RgbImage::new(cols * half, 2 * half);
    for (k, im) in lits.iter().enumerate() {
        let small = image::imageops::resize(*im, half, half, image::imageops::FilterType::Triangle);
        image::imageops::replace(&mut sheet, &small, (k as u32 % cols * half) as i64, (k as u32 / cols * half) as i64);
    }
    if let Some((_, last)) = images.iter().rev().find(|(nm, _)| nm.ends_with("_closeup.jpg")) {
        // Last slot: the final close-up.
        let small = image::imageops::resize(last, half, half, image::imageops::FilterType::Triangle);
        let k = lits.len() as u32;
        if k < 2 * cols {
            image::imageops::replace(&mut sheet, &small, (k % cols * half) as i64, (k / cols * half) as i64);
        }
    }
    images.push(("sheet.jpg".into(), sheet));

    // results.md
    let tile = n * n;
    let mut md = format!(
        "# MapSynth events: {preset} at {n}^2 ({size} m, {:.1} mm/texel)\n\nGrown in {grow_ms:.0} ms. Lit with the `ab` sun (35 deg). \
         The sheet shows stages 0-6 left to right, top to bottom, and the 24 h close-up last. Close-ups are 1:1 texels of the {}-texel square at ({}, {}).\n\n\
         | stage | what | events | apply ms | bake ms |\n|---|---|---|---|---|\n",
        1000.0 * size / n as f32,
        crop.2,
        crop.0,
        crop.1
    );
    for (name, label, ne, a, b, _) in &rows {
        md += &format!("| `{name}` | {label} | {ne} | {a:.1} | {b:.1} |\n");
    }
    md += "\n## Per event\n\n| stage | event | apply ms | bake ms | dirty rects | re-baked texels | share of tile |\n|---|---|---|---|---|---|---|\n";
    for (name, _, _, _, _, kinds) in &rows {
        for (k, a, b, nr, tex) in kinds {
            md += &format!("| `{name}` | {k} | {a:.2} | {b:.2} | {nr} | {tex} | {:.1}% |\n", 100.0 * *tex as f32 / tile as f32);
        }
    }
    let st = s.state();
    let deepest = st.dz.iter().cloned().fold(0.0f32, f32::min);
    let net: f64 = st.dz.iter().map(|&v| v as f64).sum::<f64>() * (size as f64 / n as f64).powi(2);
    let water: f64 = st.water.iter().map(|&v| v as f64).sum::<f64>() * (size as f64 / n as f64).powi(2);
    md += &format!(
        "\nEnd state: deepest soil displacement {:.1} mm, net soil volume change {:.2} cm^3 \
         (footprints compact dry soil, so it is not zero), standing water {:.2} l.\n\n\
         Threads: {} (`available_parallelism`).\n",
        deepest * 1000.0,
        net * 1e6,
        water * 1000.0,
        std::thread::available_parallelism().map(|c| c.get()).unwrap_or(1)
    );

    // Write everything at the end (the output may be a network mount).
    std::fs::create_dir_all(&out).expect("out dir");
    for (name, img) in &images {
        img.save(out.join(name)).expect("write image");
    }
    s.material().write(&out.join("maps"), &format!("{preset}_events")).expect("write maps");
    std::fs::write(out.join("results.md"), md).expect("write results.md");
    eprintln!("wrote {} images, maps and results.md to {}", images.len(), out.display());
}
