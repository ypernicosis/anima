//! MapSynth command line.
//!
//! `mapsynth gen [--mats a,b] [--size 1024] [--seed 7] --out DIR`
//!     grow materials and write Poly Haven-named maps (`<scan>_diff_1k.png` ...).
//! `mapsynth ab --refs DIR --out DIR [--mats a,b] [--fit]`
//!     grow, (re)fit the tone curves to the scans with --fit, write side-by-side sheets and
//!     a markdown score table (`ab.md`).
//! `mapsynth fit --refs DIR --scan NAME --engine bark|rock|ground --size-m M [--name N] [--passes 3] --out DIR`
//!     fit a new preset to a scan: palette, template, shape search, tone. Writes
//!     `presets/<name>.preset` in the crate and an A/B sheet `ab_<name>.png` in DIR.
//! `mapsynth preset NAME [--size 1024] --out DIR` grow a shipped preset.
//! `mapsynth preset NAME --stack` also writes curvature, cavity, porosity (and stone ids/edge
//!     distance for masonry).
//! `mapsynth oracle NAME [--refs DIR] --out DIR` grazing-sun renders (10 and 20 degrees), a
//!     2x2 wrap tile and a table: height-normal agreement, baked light, seams, height levels.
//! `mapsynth relief3d NAME [--tol M] [--sun DEG] --out DIR` parallax quad vs real micro-mesh
//!     (the same tracer, a ball, a low sun), plus mesh and meshlet stats.
//! `mapsynth cards NAME --out DIR` response cards: dry, damp, puddles, worn, mossy, all.
//! `mapsynth holo-crystal [obsidian|basalt|teal_mineral|quartz] [--size 512] [--tile-m 0.12] [--seed 7] --out DIR`
//!     bake a crystal/gravel holographic tile (`_diff.png`, `_nor_gl.png`, `_rough.png`, `_disp.png`, `.mstat`, `_grist.json`).
//! `mapsynth holo-pcb [emerald|black|blue|crimson] [--size 512] [--tile-m 0.02] [--defect 0.15] --out DIR`
//!     bake a procedural PCB holographic tile (`_diff.png`, `_nor_gl.png`, `_rough.png`, `_disp.png`, `.mstat`).
//! `mapsynth holo-weave [bedouin|herringbone|twill|kilim] [--size 512] [--tile-m 0.08] --out DIR`
//!     bake a multi-ply twisted yarn weave holographic tile (`_diff.png`, `_nor_gl.png`, `_rough.png`, `_disp.png`, `.mstat`).
//! `mapsynth holo-terrain [wind_sand|fissured_basalt|cracked_playa|gravel_alluvium] [--size 512] [--tile-m 1.0] [--seed 17] --out DIR`
//!     bake an anisotropic terrain micro holographic tile (`_diff.png`, `_nor_gl.png`, `_rough.png`, `_disp.png`, `.mstat`).
//! `mapsynth holo-stats FILE.mstat`
//!     parse and validate an `.mstat 1` fingerprint and print a summary table (non-zero exit on error).
//! `mapsynth holo-fit --target FILE.mstat [--kind obsidian|basalt|teal_mineral|quartz|wind_sand|fissured_basalt|cracked_playa|gravel_alluvium|auto] [--size 48] [--tile-m 0.12] [--passes 3] --out DIR`
//!     fit crystal parameters to a target `.mstat 1` fingerprint and write `fit_report.txt`,
//!     `fitted_{diff,nor_gl,rough,disp}.png`, and `fitted.mstat`.
//! Short aliases: `crystal`, `pcb`, `weave`, `terrain`, `stats` map to their `holo-*` equivalents.
//! `mapsynth list` list shipped presets with their scores.
use mapsynth::*;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("gen");
    if cmd == "list" {
        for p in presets::all() {
            let s = p.score.unwrap_or([0.0; 4]);
            println!("{:28} {:6} lum {:5.2} slope {:5.2} tilt {:4.1}", p.name, p.engine_name(), s[0], s[1], s[2]);
        }
        return;
    }
    let holo_cmd = match cmd {
        "crystal" => Some("holo-crystal"),
        "pcb" => Some("holo-pcb"),
        "weave" => Some("holo-weave"),
        "terrain" => Some("holo-terrain"),
        "stats" => Some("holo-stats"),
        c if c.starts_with("holo-") => Some(c),
        _ => None,
    };
    if let Some(hcmd) = holo_cmd {
        if let Err(err) = run_holo_cmd(hcmd, &args[2..]) {
            eprintln!("error: {err}");
            std::process::exit(1);
        }
        return;
    }
    if !matches!(
        cmd,
        "gen" | "ab" | "preset" | "oracle" | "cards" | "relief3d" | "marks" | "fit"
    ) {
        eprintln!(
            "error: unknown command '{cmd}' (expected gen|ab|list|preset|oracle|cards|relief3d|marks|fit|crystal|pcb|weave|terrain|stats|holo-crystal|holo-pcb|holo-weave|holo-terrain|holo-stats|holo-fit)"
        );
        std::process::exit(1);
    }
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let has = |k: &str| args.iter().any(|a| a == k);
    let size: usize = get("--size").and_then(|s| s.parse().ok()).unwrap_or(1024);
    let seed: u64 = get("--seed").and_then(|s| s.parse().ok()).unwrap_or(7);
    let out = PathBuf::from(get("--out").unwrap_or_else(|| "mapsynth-out".into()));
    let mats: Vec<Entry> = match get("--mats") {
        Some(l) => l.split(',').map(|n| *MATERIALS.iter().find(|e| e.name == n).unwrap_or_else(|| panic!("unknown material {n}"))).collect(),
        None => MATERIALS.to_vec(),
    };
    if cmd == "preset" {
        let name = args.get(2).expect("preset NAME");
        // A shipped preset by name, or a .preset file.
        let p = if name.ends_with(".preset") {
            let txt = std::fs::read_to_string(name).expect("read preset file");
            preset::Preset::from_text(&txt).expect("parse preset file")
        } else {
            presets::get(name).unwrap_or_else(|| panic!("unknown preset {name}"))
        };
        std::fs::create_dir_all(&out).expect("out dir");
        let t = std::time::Instant::now();
        let m = p.grow(size);
        eprintln!("{}: {size}^2 grown in {:.2}s", p.name, t.elapsed().as_secs_f32());
        if let Some(refs) = get("--ab") {
            // Side by side with its scan (scan left).
            let target = fit::Target::load(&PathBuf::from(refs), &p.scan, p.align_grain);
            let m = p.grow(target.full.n);
            ab::sheet(&target.full, &ab::Layers::from_material(&m), &out.join(format!("ab_{}.png", p.name)), &p.name);
        }
        m.write(&out, &p.scan).expect("write maps");
        if has("--stack") {
            // Curvature, cavity and porosity for every engine (joints soak for masonry).
            let joint = if let preset::Engine::Masonry(mp) = &p.engine {
                let st = mapsynth::masonry::grow_stack(mp, size);
                Some(field::Field { n: size, d: st.id.iter().map(|i| if *i == 0 { 1.0 } else { 0.0 }).collect() }.blur(1, 1))
            } else {
                None
            };
            let e = stack::extra(&m, joint.as_ref());
            stack::write_extra(&e, &out, &p.scan).expect("write extra maps");
            // The full per-stone stack (masonry): stone ids (16-bit, 0 = joint, no
            // antialiasing) and signed edge distance (16-bit, 0.5 = on the edge, 1 cm span).
            if let preset::Engine::Masonry(mp) = &p.engine {
                let st = mapsynth::masonry::grow_stack(mp, size);
                let n = size as u32;
                let id = image::ImageBuffer::<image::Luma<u16>, Vec<u16>>::from_fn(n, n, |x, y| image::Luma([st.id[(y * n + x) as usize].min(65535) as u16]));
                id.save(out.join(format!("{}_id.png", p.scan))).expect("write id");
                let sdf = image::ImageBuffer::<image::Luma<u16>, Vec<u16>>::from_fn(n, n, |x, y| {
                    let d = st.sdf[(y * n + x) as usize];
                    image::Luma([((0.5 + d / 0.02).clamp(0.0, 1.0) * 65535.0) as u16])
                });
                sdf.save(out.join(format!("{}_sdf.png", p.scan))).expect("write sdf");
                eprintln!("{}: stack with {} stones", p.name, st.id.iter().max().copied().unwrap_or(0));
            } else {
                eprintln!("--stack: only masonry knows its stones so far");
            }
        }
        return;
    }
    if cmd == "oracle" {
        // Grazing-light, wrap and baked-light checks of a preset, and of its scan with --refs.
        let name = args.get(2).expect("oracle PRESET");
        let p = if name.ends_with(".preset") {
            preset::Preset::from_text(&std::fs::read_to_string(name).expect("read preset")).expect("parse preset file")
        } else {
            presets::get(name).unwrap_or_else(|| panic!("unknown preset {name}"))
        };
        std::fs::create_dir_all(&out).expect("out dir");
        let m = p.grow(size);
        let nor = m.normals();
        let cav = stack::cavity(&m);
        let mut rows = vec![("synth".to_string(), stack::oracle(&m.albedo, &nor, &m.height, &cav, stack::levels(&m.height)))];
        let mut shots: Vec<Vec<[f32; 3]>> = Vec::new();
        let elevs = [10.0f32, 20.0];
        let mut scan_shots: Vec<Vec<[f32; 3]>> = Vec::new();
        if let Some(refs) = get("--refs") {
            let t = fit::Target::load(&PathBuf::from(refs), &p.scan, p.align_grain);
            if let Some(d) = &t.disp {
                let n = t.full.n;
                let texel = m.size_m / n as f32;
                // Scale the scan's height so its slopes best match its own normal map.
                let (mut sgt, mut sgg) = (0.0f64, 0.0f64);
                for y in 0..n as i32 {
                    for x in 0..n as i32 {
                        let v = t.full.normal[(y as usize) * n + x as usize];
                        let gx = ((d.at(x + 1, y) - d.at(x - 1, y)) / (2.0 * texel)) as f64;
                        let gy = ((d.at(x, y - 1) - d.at(x, y + 1)) / (2.0 * texel)) as f64;
                        sgt += gx * (-v[0] / v[2].max(0.05)) as f64 + gy * (-v[1] / v[2].max(0.05)) as f64;
                        sgg += gx * gx + gy * gy;
                    }
                }
                let s = (sgt / sgg.max(1e-30)) as f32;
                let sm = material::Material { n, size_m: m.size_m, albedo: t.full.albedo.clone(), height: d.map(|v| v * s), rough: t.full.rough.clone() };
                let scav = stack::cavity(&sm);
                rows.push(("scan".into(), stack::oracle(&sm.albedo, &t.full.normal, &sm.height, &scav, stack::levels(d))));
                eprintln!("scan height scale fitted from its normals: {:.4} m per unit", s);
                for e in elevs {
                    scan_shots.push(stack::render_grazing(&sm.albedo, &t.full.normal, &sm.height, sm.size_m, &scav, e, 30.0));
                }
            }
        }
        for e in elevs {
            shots.push(stack::render_grazing(&m.albedo, &nor, &m.height, m.size_m, &cav, e, 30.0));
        }
        println!("| stack | height vs normal | cavity vs height | baked light | seam albedo x/y | seam height x/y | height levels |");
        println!("|---|---|---|---|---|---|---|");
        for (who, r) in &rows {
            println!("| {who} | {:.3} | {:.3} | {:.3} | {:.2}/{:.2} | {:.2}/{:.2} | {} |", r.height_normal, r.cavity_is_height, r.baked_light, r.seams[0], r.seams[1], r.seams[2], r.seams[3], r.height_levels);
        }
        for (k, e) in elevs.iter().enumerate() {
            stack::to_image(&shots[k], size, 1).save(out.join(format!("grazing{e}_{}.png", p.name))).expect("write");
            if let Some(sc) = scan_shots.get(k) {
                stack::to_image(sc, (sc.len() as f64).sqrt() as usize, 1).save(out.join(format!("grazing{e}_{}_scan.png", p.name))).expect("write");
            }
        }
        stack::to_image(&shots[1], size, 2).save(out.join(format!("wrap2x2_{}.png", p.name))).expect("write");
        return;
    }
    if cmd == "cards" {
        // Response cards on a preset: dry, damp, puddles, worn, mossy, all three.
        let name = args.get(2).expect("cards PRESET");
        let p = presets::get(name).unwrap_or_else(|| panic!("unknown preset {name}"));
        std::fs::create_dir_all(&out).expect("out dir");
        let m = p.grow(size);
        let joint = if let preset::Engine::Masonry(mp) = &p.engine {
            let st = mapsynth::masonry::grow_stack(mp, size);
            Some(field::Field { n: size, d: st.id.iter().map(|i| if *i == 0 { 1.0 } else { 0.0 }).collect() }.blur(1, 1))
        } else {
            None
        };
        let e = stack::extra(&m, joint.as_ref());
        let sun: f32 = get("--sun").and_then(|s| s.parse().ok()).unwrap_or(14.0);
        let looks = [
            ("dry", cards::Conditions::default()),
            ("damp", cards::Conditions { wet: 0.45, ..Default::default() }),
            ("puddles", cards::Conditions { wet: 0.95, ..Default::default() }),
            ("worn", cards::Conditions { wear: 0.9, ..Default::default() }),
            ("mossy", cards::Conditions { moss: 0.7, ..Default::default() }),
            ("old, wet", cards::Conditions { wet: 0.7, wear: 0.6, moss: 0.5 }),
        ];
        let crop = size / 2;
        let gap = 6;
        let (cols, rows) = (3usize, 2usize);
        let mut sheet = image::RgbImage::from_pixel((cols * crop + (cols - 1) * gap) as u32, (rows * crop + (rows - 1) * gap) as u32, image::Rgb([255, 255, 255]));
        for (k, (label, c)) in looks.iter().enumerate() {
            let t = std::time::Instant::now();
            let mm = cards::apply(&m, &e, joint.as_ref(), *c, 7);
            let cav = stack::cavity(&mm);
            let img = cards::render(&mm, &cav, sun, 200.0, 35.0);
            let (ox, oy) = ((k % cols) * (crop + gap), (k / cols) * (crop + gap));
            for y in 0..crop {
                for x in 0..crop {
                    let v = img[y * size + x];
                    sheet.put_pixel((ox + x) as u32, (oy + y) as u32, image::Rgb([0, 1, 2].map(|i| (material::to_srgb(v[i]) * 255.0 + 0.5) as u8)));
                }
            }
            eprintln!("{label}: {:.2}s", t.elapsed().as_secs_f32());
        }
        sheet.save(out.join(format!("cards_{}.png", p.name))).expect("write sheet");
        return;
    }
    if cmd == "relief3d" {
        // Parallax quad vs real micro-geometry, same tracer, low sun; writes the sheet, the
        // mesh (OBJ) and its meshlet stats.
        let name = args.get(2).expect("relief3d PRESET");
        let p = if name.ends_with(".preset") {
            preset::Preset::from_text(&std::fs::read_to_string(name).expect("read preset")).expect("parse preset file")
        } else {
            presets::get(name).unwrap_or_else(|| panic!("unknown preset {name}"))
        };
        std::fs::create_dir_all(&out).expect("out dir");
        let tol: f32 = get("--tol").and_then(|s| s.parse().ok()).unwrap_or(0.0002);
        let (m, st) = if let preset::Engine::Masonry(mp) = &p.engine {
            let st = mapsynth::masonry::grow_stack(mp, size);
            (p.grow(size), Some(st))
        } else {
            (p.grow(size), None)
        };
        let mut shot = relief_proof::Shot::default();
        if let Some(v) = get("--sun").and_then(|s| s.parse().ok()) {
            shot.sun_elev = v;
        }
        if let Some(v) = get("--eye").and_then(|s| s.parse().ok()) {
            shot.eye_h = v;
        }
        if let Some(v) = get("--width").and_then(|s| s.parse::<usize>().ok()) {
            shot.w = v;
            shot.h = v * 9 / 16;
        }
        let t = std::time::Instant::now();
        let (a, b, stats) = relief_proof::render(&m, st.as_ref().map(|s| s.id.as_slice()), st.as_ref().map(|s| s.sdf.as_slice()), shot, tol);
        relief_proof::sheet(&a, &b, shot.w, shot.h).save(out.join(format!("relief3d_{}_sun{}.png", p.name, shot.sun_elev))).expect("write sheet");
        let full = size * size * 2;
        println!(
            "{}: relief {:.1} mm, {} tris ({:.1}% of the full grid), {} verts, {} meshlets (>= {} KB in 128 B blocks; 16-bit height map {} KB), max error {:.3} mm, {:.1}s",
            p.name,
            stats.relief * 1000.0,
            stats.tris,
            100.0 * stats.tris as f64 / full as f64,
            stats.verts,
            stats.meshlets,
            stats.meshlets * 128 / 1024,
            size * size * 2 / 1024,
            stats.max_err * 1000.0,
            t.elapsed().as_secs_f32()
        );
        return;
    }
    if cmd == "marks" {
        // Mark statistics of a scan's height map against a synth's.
        let refs = PathBuf::from(get("--refs").expect("--refs DIR"));
        let scan = get("--scan").expect("--scan NAME");
        let align = has("--align");
        let t = fit::Target::load(&refs, &scan, align);
        let disp = t.disp.as_ref().expect("scan needs a disp map");
        let m = if let Some(pn) = get("--preset") {
            presets::get(&pn).unwrap_or_else(|| panic!("unknown preset {pn}")).grow(t.full.n)
        } else {
            grow(&get("--mat").expect("--preset NAME or --mat NAME"), t.full.n, seed).expect("known material")
        };
        let r: usize = get("--radius").and_then(|s| s.parse().ok()).unwrap_or(12);
        for (kind, lbl) in [(marks::Kind::Crack, "cracks"), (marks::Kind::Ridge, "ridges")] {
            let a = marks::stats(&marks::find(disp, kind, r, 6), t.full.n);
            let b = marks::stats(&marks::find(&m.height, kind, r, 6), t.full.n);
            println!("{lbl}\n  scan  {}\n  synth {}\n  distance {:.2}", marks::line(&a), marks::line(&b), marks::distance(&b, &a));
        }
        return;
    }
    if cmd == "fit" {
        let refs = PathBuf::from(get("--refs").expect("--refs DIR"));
        let scan = get("--scan").expect("--scan NAME");
        let name = get("--name").unwrap_or_else(|| scan.clone());
        let engine = get("--engine").expect("--engine bark|rock|ground");
        let size_m: f32 = get("--size-m").and_then(|s| s.parse().ok()).expect("--size-m M");
        let passes: usize = get("--passes").and_then(|s| s.parse().ok()).unwrap_or(3);
        let mut starts = preset::templates(&engine);
        if let Some(tn) = get("--template") {
            starts.retain(|p| p.name == tn);
            assert!(!starts.is_empty(), "unknown template {tn}");
        }
        // Start from a shipped preset instead (with --passes 0: keep its shape, refit only
        // what is measured: crack width, moss, palette, tone).
        if let Some(from) = get("--from") {
            starts = vec![presets::get(&from).unwrap_or_else(|| panic!("unknown preset {from}"))];
        }
        // --set name=value,name=value: fix knobs before fitting (e.g. knots=4).
        if let Some(sets) = get("--set") {
            for kv in sets.split(',') {
                let (k, v) = kv.split_once('=').expect("--set name=value");
                let v: f32 = v.parse().expect("number");
                for p in starts.iter_mut() {
                    let mut found = false;
                    for mut kn in p.knobs() {
                        if kn.name == k {
                            kn.v.set(v);
                            found = true;
                        }
                    }
                    assert!(found, "no knob {k}");
                }
            }
        }
        let target = fit::Target::load(&refs, &scan, starts[0].align_grain);
        let t = std::time::Instant::now();
        let mut log = |l: &str| eprintln!("{name}: {l}");
        let mut p = fit::fit(&name, &scan, starts, &target, size_m, passes, &mut log);
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("presets");
        std::fs::create_dir_all(&dir).expect("presets dir");
        std::fs::write(dir.join(format!("{name}.preset")), p.to_text()).expect("write preset");
        std::fs::create_dir_all(&out).expect("out dir");
        let m = p.grow(target.full.n);
        ab::sheet(&target.full, &ab::Layers::from_material(&m), &out.join(format!("ab_{name}.png")), &name);
        let md = ab::report(&format!("{name} vs {scan}"), &ab::stats(&ab::Layers::from_material(&m)), &ab::stats(&target.full));
        std::fs::write(out.join(format!("{name}.md")), md).expect("write md");
        eprintln!("{name}: fitted in {:.0}s", t.elapsed().as_secs_f32());
        return;
    }
    std::fs::create_dir_all(&out).expect("out dir");
    let mut md = String::from("# MapSynth A/B against Poly Haven scans\n\n");
    for e in mats {
        let t = std::time::Instant::now();
        let Some(mut m) = (if cmd == "ab" && has("--fit") { grow_raw(e.name, size, seed) } else { grow(e.name, size, seed) }) else {
            eprintln!("{}: not grown yet", e.name);
            continue;
        };
        let grow_s = t.elapsed().as_secs_f32();
        if cmd == "ab" {
            let refs = PathBuf::from(get("--refs").expect("--refs DIR"));
            let mut scan = ab::Layers::load(&refs, e.scan);
            if e.align_grain {
                let (theta, _) = ab::grain(&scan.lum());
                // Features run perpendicular to the mean gradient; turn them to run along y.
                scan = scan.rotated(theta);
                eprintln!("{}: scan grain turned by {:.1} deg", e.name, theta.to_degrees());
            }
            if has("--fit") {
                let c = calib::Calib::fit(&m.albedo, &m.rough, &scan.albedo, &scan.rough);
                let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fits");
                std::fs::create_dir_all(&dir).expect("fits dir");
                std::fs::write(dir.join(format!("{}.calib", e.name)), c.to_text()).expect("write calib");
                c.apply(&mut m);
            }
            let synth = ab::Layers::from_material(&m);
            ab::sheet(&scan, &synth, &out.join(format!("ab_{}.png", e.name)), e.name);
            let rs = ab::stats(&scan);
            let ss = ab::stats(&synth);
            md += &ab::report(&format!("{} vs {} (grown in {grow_s:.2} s)", e.name, e.scan), &ss, &rs);
            md += "\n";
        }
        m.write(&out, e.scan).expect("write maps");
        eprintln!("{}: {size}^2 grown in {grow_s:.2}s", e.name);
    }
    if cmd == "ab" {
        std::fs::write(out.join("ab.md"), &md).expect("write ab.md");
        println!("{md}");
    }
}

fn next_flag_val<'a>(rest: &'a [String], i: &mut usize, flag: &str) -> Result<&'a str, String> {
    let val = rest
        .get(*i + 1)
        .ok_or_else(|| format!("missing value for {flag}"))?;
    if val.starts_with("--") {
        return Err(format!("missing value for {flag} (got flag '{val}')"));
    }
    *i += 1;
    Ok(val.as_str())
}

fn set_once<T>(slot: &mut Option<T>, val: T, what: &str) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!("duplicate argument for {what}"));
    }
    *slot = Some(val);
    Ok(())
}

fn parse_size_val(raw: &str, min: usize) -> Result<usize, String> {
    let v: usize = raw
        .parse()
        .map_err(|_| format!("invalid --size '{raw}': expected positive integer"))?;
    if v < min || v > 8192 {
        return Err(format!("invalid --size {v}: expected {min}..=8192"));
    }
    Ok(v)
}

fn parse_tile_m_val(raw: &str) -> Result<f32, String> {
    let v: f32 = raw
        .parse()
        .map_err(|_| format!("invalid --tile-m '{raw}': expected positive metres"))?;
    if !v.is_finite() || v <= 0.0 {
        return Err(format!("invalid --tile-m '{raw}': must be finite and > 0"));
    }
    Ok(v)
}

fn parse_seed_u32_val(raw: &str) -> Result<u32, String> {
    raw.parse::<u32>()
        .map_err(|_| format!("invalid --seed '{raw}': expected u32 in 0..={}", u32::MAX))
}

fn parse_defect_val(raw: &str) -> Result<f32, String> {
    let d: f32 = raw
        .parse()
        .map_err(|_| format!("invalid --defect '{raw}': expected float in 0..=1"))?;
    if !d.is_finite() || !(0.0..=1.0).contains(&d) {
        return Err(format!("invalid --defect '{raw}': must be finite and in 0..=1"));
    }
    Ok(d)
}

fn parse_passes_val(raw: &str) -> Result<usize, String> {
    raw.parse::<usize>()
        .map_err(|_| format!("invalid --passes '{raw}': expected non-negative integer"))
}

fn parse_crystal_kind(raw: &str) -> Result<crystal::CrystalKind, String> {
    match raw {
        "obsidian" => Ok(crystal::CrystalKind::Obsidian),
        "basalt" => Ok(crystal::CrystalKind::Basalt),
        "teal_mineral" => Ok(crystal::CrystalKind::TealMineral),
        "quartz" => Ok(crystal::CrystalKind::Quartz),
        other => Err(format!(
            "unknown crystal preset '{other}' (expected obsidian|basalt|teal_mineral|quartz)"
        )),
    }
}

fn write_holo_outputs(
    out: &std::path::Path,
    stem: &str,
    mat: &material::Material,
    stats: &holo::MicroStats,
    grist_json: Option<String>,
) -> Result<(), String> {
    std::fs::create_dir_all(out)
        .map_err(|e| format!("failed to create output dir '{}': {e}", out.display()))?;
    let n = mat.n as u32;
    let img_err = |name: &str, e: image::ImageError| format!("failed to write {name}: {e}");

    let diff = image::RgbImage::from_fn(n, n, |x, y| {
        let c = mat.albedo[(y * n + x) as usize];
        image::Rgb([0, 1, 2].map(|i| (material::to_srgb(c[i]) * 255.0 + 0.5) as u8))
    });
    let diff_path = out.join(format!("{stem}_diff.png"));
    diff.save(&diff_path)
        .map_err(|e| img_err(&diff_path.display().to_string(), e))?;

    let nor = mat.normals();
    let nimg = image::RgbImage::from_fn(n, n, |x, y| {
        let v = nor[(y * n + x) as usize];
        image::Rgb([0, 1, 2].map(|i| ((v[i] * 0.5 + 0.5) * 255.0 + 0.5) as u8))
    });
    let nor_path = out.join(format!("{stem}_nor_gl.png"));
    nimg.save(&nor_path)
        .map_err(|e| img_err(&nor_path.display().to_string(), e))?;

    let rough = image::GrayImage::from_fn(n, n, |x, y| {
        image::Luma([(mat.rough.d[(y * n + x) as usize].clamp(0.0, 1.0) * 255.0 + 0.5) as u8])
    });
    let rough_path = out.join(format!("{stem}_rough.png"));
    rough
        .save(&rough_path)
        .map_err(|e| img_err(&rough_path.display().to_string(), e))?;

    let hn = mat.height.normalized();
    let disp = image::ImageBuffer::<image::Luma<u16>, Vec<u16>>::from_fn(n, n, |x, y| {
        image::Luma([(hn.d[(y * n + x) as usize].clamp(0.0, 1.0) * 65535.0) as u16])
    });
    let disp_path = out.join(format!("{stem}_disp.png"));
    disp.save(&disp_path)
        .map_err(|e| img_err(&disp_path.display().to_string(), e))?;

    let mstat_path = out.join(format!("{stem}.mstat"));
    std::fs::write(&mstat_path, micro_stats::to_mstat(stats))
        .map_err(|e| format!("failed to write '{}': {e}", mstat_path.display()))?;

    if let Some(json) = grist_json {
        let grist_path = out.join(format!("{stem}_grist.json"));
        std::fs::write(&grist_path, json)
            .map_err(|e| format!("failed to write '{}': {e}", grist_path.display()))?;
    }
    Ok(())
}

fn run_holo_cmd(cmd: &str, rest: &[String]) -> Result<(), String> {
    match cmd {
        "holo-crystal" => {
            let mut kind_name: Option<&str> = None;
            let mut size: Option<usize> = None;
            let mut tile_m: Option<f32> = None;
            let mut seed: Option<u32> = None;
            let mut out: Option<PathBuf> = None;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--size" => set_once(&mut size, parse_size_val(next_flag_val(rest, &mut i, "--size")?, 1)?, "--size")?,
                    "--tile-m" => set_once(&mut tile_m, parse_tile_m_val(next_flag_val(rest, &mut i, "--tile-m")?)?, "--tile-m")?,
                    "--seed" => set_once(&mut seed, parse_seed_u32_val(next_flag_val(rest, &mut i, "--seed")?)?, "--seed")?,
                    "--out" => set_once(&mut out, PathBuf::from(next_flag_val(rest, &mut i, "--out")?), "--out")?,
                    other if other.starts_with('-') => {
                        return Err(format!("unknown flag '{other}' for holo-crystal"));
                    }
                    pos => set_once(&mut kind_name, pos, "crystal preset")?,
                }
                i += 1;
            }
            let kind = parse_crystal_kind(kind_name.unwrap_or("obsidian"))?;
            let size = size.unwrap_or(512);
            let tile_m = tile_m.unwrap_or(0.12);
            let seed = seed.unwrap_or(7);
            let out = out.unwrap_or_else(|| PathBuf::from("mapsynth-out"));
            let params = crystal::CrystalParams {
                seed,
                ..crystal::CrystalParams::preset(kind)
            };
            let t = std::time::Instant::now();
            let mat = crystal::bake_tile(kind, size, tile_m, &params);
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            let stem = kind.name();
            let stats = micro_stats::analyze_material(&mat, tile_m, stem);
            let grist_json = crystal::grist_descriptor(kind).to_json();
            write_holo_outputs(&out, stem, &mat, &stats, Some(grist_json))?;
            eprintln!(
                "holo-crystal {stem}: {size}x{size} ({tile_m:.4} m, seed {seed}) baked in {ms:.2} ms -> {}",
                out.display()
            );
            Ok(())
        }
        "holo-pcb" => {
            let mut variant: Option<&str> = None;
            let mut size: Option<usize> = None;
            let mut tile_m: Option<f32> = None;
            let mut seed: Option<u32> = None;
            let mut defect: Option<f32> = None;
            let mut out: Option<PathBuf> = None;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--size" => set_once(&mut size, parse_size_val(next_flag_val(rest, &mut i, "--size")?, 1)?, "--size")?,
                    "--tile-m" => set_once(&mut tile_m, parse_tile_m_val(next_flag_val(rest, &mut i, "--tile-m")?)?, "--tile-m")?,
                    "--seed" => set_once(&mut seed, parse_seed_u32_val(next_flag_val(rest, &mut i, "--seed")?)?, "--seed")?,
                    "--defect" => set_once(&mut defect, parse_defect_val(next_flag_val(rest, &mut i, "--defect")?)?, "--defect")?,
                    "--out" => set_once(&mut out, PathBuf::from(next_flag_val(rest, &mut i, "--out")?), "--out")?,
                    other if other.starts_with('-') => {
                        return Err(format!("unknown flag '{other}' for holo-pcb"));
                    }
                    pos => set_once(&mut variant, pos, "pcb preset")?,
                }
                i += 1;
            }
            let variant = variant.unwrap_or("emerald");
            let seed = seed.unwrap_or(42);
            let mut params = match variant {
                "emerald" => pcb::PcbParams::emerald_enig(seed),
                "black" => pcb::PcbParams::matte_black_enig(seed),
                "blue" => pcb::PcbParams::royal_blue_hasl(seed),
                "crimson" => pcb::PcbParams::crimson_copper(seed),
                other => {
                    return Err(format!(
                        "unknown pcb preset '{other}' (expected emerald|black|blue|crimson)"
                    ));
                }
            };
            if let Some(d) = defect {
                params.defect_rate = d;
            }
            let size = size.unwrap_or(512);
            let tile_m = tile_m.unwrap_or(0.02);
            let out = out.unwrap_or_else(|| PathBuf::from("mapsynth-out"));
            let t = std::time::Instant::now();
            let mat = pcb::bake(&params, tile_m, size);
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            let stats = micro_stats::analyze_material(&mat, tile_m, variant);
            write_holo_outputs(&out, variant, &mat, &stats, None)?;
            eprintln!(
                "holo-pcb {variant}: {size}x{size} ({tile_m:.4} m, defect {:.2}, seed {seed}) baked in {ms:.2} ms -> {}",
                params.defect_rate,
                out.display()
            );
            Ok(())
        }
        "holo-weave" => {
            let mut pat_name: Option<&str> = None;
            let mut size: Option<usize> = None;
            let mut tile_m: Option<f32> = None;
            let mut seed: Option<u32> = None;
            let mut out: Option<PathBuf> = None;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--size" => set_once(&mut size, parse_size_val(next_flag_val(rest, &mut i, "--size")?, 1)?, "--size")?,
                    "--tile-m" => set_once(&mut tile_m, parse_tile_m_val(next_flag_val(rest, &mut i, "--tile-m")?)?, "--tile-m")?,
                    "--seed" => set_once(&mut seed, parse_seed_u32_val(next_flag_val(rest, &mut i, "--seed")?)?, "--seed")?,
                    "--out" => set_once(&mut out, PathBuf::from(next_flag_val(rest, &mut i, "--out")?), "--out")?,
                    other if other.starts_with('-') => {
                        return Err(format!("unknown flag '{other}' for holo-weave"));
                    }
                    pos => set_once(&mut pat_name, pos, "weave preset")?,
                }
                i += 1;
            }
            let pat_name = pat_name.unwrap_or("bedouin");
            let pattern = match pat_name {
                "bedouin" => weave_micro::WeavePattern::BedouinDiamond,
                "herringbone" => weave_micro::WeavePattern::HerringboneWool,
                "twill" => weave_micro::WeavePattern::TwillDenim,
                "kilim" => weave_micro::WeavePattern::KilimStripe,
                other => {
                    return Err(format!(
                        "unknown weave preset '{other}' (expected bedouin|herringbone|twill|kilim)"
                    ));
                }
            };
            let size = size.unwrap_or(512);
            let tile_m = tile_m.unwrap_or(0.08);
            let seed = seed.unwrap_or(7);
            let out = out.unwrap_or_else(|| PathBuf::from("mapsynth-out"));
            let params = weave_micro::WeaveParams {
                seed,
                ..weave_micro::WeaveParams::default()
            };
            let t = std::time::Instant::now();
            let mat = weave_micro::bake(pattern, size, tile_m, &params);
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            let stats = micro_stats::analyze_material(&mat, tile_m, pat_name);
            write_holo_outputs(&out, pat_name, &mat, &stats, None)?;
            eprintln!(
                "holo-weave {pat_name}: {size}x{size} ({tile_m:.4} m, seed {seed}) baked in {ms:.2} ms -> {}",
                out.display()
            );
            Ok(())
        }
        "holo-terrain" => {
            let mut kind_name: Option<&str> = None;
            let mut size: Option<usize> = None;
            let mut tile_m: Option<f32> = None;
            let mut seed: Option<u32> = None;
            let mut out: Option<PathBuf> = None;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--size" => set_once(&mut size, parse_size_val(next_flag_val(rest, &mut i, "--size")?, 1)?, "--size")?,
                    "--tile-m" => set_once(&mut tile_m, parse_tile_m_val(next_flag_val(rest, &mut i, "--tile-m")?)?, "--tile-m")?,
                    "--seed" => set_once(&mut seed, parse_seed_u32_val(next_flag_val(rest, &mut i, "--seed")?)?, "--seed")?,
                    "--out" => set_once(&mut out, PathBuf::from(next_flag_val(rest, &mut i, "--out")?), "--out")?,
                    other if other.starts_with('-') => {
                        return Err(format!("unknown flag '{other}' for holo-terrain"));
                    }
                    pos => set_once(&mut kind_name, pos, "terrain preset")?,
                }
                i += 1;
            }
            let kind = match kind_name.unwrap_or("wind_sand") {
                "wind_sand" | "sand" => terrain_micro::TerrainMicroKind::WindSand,
                "fissured_basalt" | "basalt" => terrain_micro::TerrainMicroKind::FissuredBasalt,
                "cracked_playa" | "playa" => terrain_micro::TerrainMicroKind::CrackedPlaya,
                "gravel_alluvium" | "gravel" => terrain_micro::TerrainMicroKind::GravelAlluvium,
                other => return Err(format!("unknown terrain preset '{other}' (expected wind_sand|fissured_basalt|cracked_playa|gravel_alluvium)")),
            };
            let size = size.unwrap_or(512);
            let tile_m = tile_m.unwrap_or(1.0);
            let mut params = terrain_micro::TerrainMicroParams::preset(kind);
            if let Some(s) = seed {
                params.seed = s;
            }
            let out = out.unwrap_or_else(|| PathBuf::from("mapsynth-out"));
            let t = std::time::Instant::now();
            let mat = terrain_micro::bake(kind, size, tile_m, &params);
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            let stem = kind.name();
            let stats = micro_stats::analyze_material(&mat, tile_m, stem);
            write_holo_outputs(&out, stem, &mat, &stats, None)?;
            eprintln!(
                "holo-terrain {stem}: {size}x{size} ({tile_m:.4} m, seed {}) baked in {ms:.2} ms -> {}",
                params.seed,
                out.display()
            );
            Ok(())
        }
        "holo-fit" => {
            let mut target_path: Option<PathBuf> = None;
            let mut kind_arg: Option<&str> = None;
            let mut size: Option<usize> = None;
            let mut tile_m: Option<f32> = None;
            let mut passes: Option<usize> = None;
            let mut out: Option<PathBuf> = None;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--target" => set_once(&mut target_path, PathBuf::from(next_flag_val(rest, &mut i, "--target")?), "--target")?,
                    "--kind" => set_once(&mut kind_arg, next_flag_val(rest, &mut i, "--kind")?, "--kind")?,
                    "--size" => set_once(&mut size, parse_size_val(next_flag_val(rest, &mut i, "--size")?, 2)?, "--size")?,
                    "--tile-m" => set_once(&mut tile_m, parse_tile_m_val(next_flag_val(rest, &mut i, "--tile-m")?)?, "--tile-m")?,
                    "--passes" => set_once(&mut passes, parse_passes_val(next_flag_val(rest, &mut i, "--passes")?)?, "--passes")?,
                    "--out" => set_once(&mut out, PathBuf::from(next_flag_val(rest, &mut i, "--out")?), "--out")?,
                    other if other.starts_with('-') => {
                        return Err(format!("unknown flag '{other}' for holo-fit"));
                    }
                    pos => {
                        return Err(format!(
                            "unexpected positional argument '{pos}' for holo-fit (use --target FILE.mstat)"
                        ));
                    }
                }
                i += 1;
            }
            let target_path = target_path.ok_or_else(|| {
                "usage: mapsynth holo-fit --target FILE.mstat [--kind obsidian|basalt|teal_mineral|quartz|auto] [--size 48] [--tile-m 0.12] [--passes 3] --out DIR".to_string()
            })?;
            let kind_str = kind_arg.unwrap_or("auto");
            let size = size.unwrap_or(48);
            let tile_m = tile_m.unwrap_or(0.12);
            let passes = passes.unwrap_or(3);
            let out = out.unwrap_or_else(|| PathBuf::from("mapsynth-out"));

            let text = std::fs::read_to_string(&target_path)
                .map_err(|e| format!("failed to read '{}': {e}", target_path.display()))?;
            let target = micro_stats::from_mstat(&text)
                .map_err(|e| format!("invalid mstat '{}': {e}", target_path.display()))?;

            let t = std::time::Instant::now();
            if let Some(tk) = match kind_str {
                "wind_sand" => Some(terrain_micro::TerrainMicroKind::WindSand),
                "fissured_basalt" => Some(terrain_micro::TerrainMicroKind::FissuredBasalt),
                "cracked_playa" => Some(terrain_micro::TerrainMicroKind::CrackedPlaya),
                "gravel_alluvium" => Some(terrain_micro::TerrainMicroKind::GravelAlluvium),
                _ => None,
            } {
                let start = terrain_micro::TerrainMicroParams::preset(tk);
                let res = holo_fit::fit_terrain(&target, tk, start, size, tile_m, passes)?;
                let fit_ms = t.elapsed().as_secs_f64() * 1000.0;
                let mat = terrain_micro::bake(tk, size, tile_m, &res.params);
                write_holo_outputs(&out, "fitted", &mat, &res.achieved, None)?;
                let params_summary = format!(
                    "kind={} scale_m={:.6} relief_m={:.6} crack_density={:.4} wet={:.4} wear={:.4} seed={}",
                    tk.name(),
                    res.params.scale_m,
                    res.params.relief_m,
                    res.params.crack_density,
                    res.params.wet,
                    res.params.wear,
                    res.params.seed,
                );
                let summary_line = holo_fit::format_fit_report(
                    "holo-fit",
                    res.initial_dist,
                    res.final_dist,
                    res.evals,
                    &params_summary,
                );
                let report = format!(
                    "{summary_line}\ntarget={}\nrequested_kind={kind_str}\nmatched_kind={}\nsize={size}\ntile_m={tile_m:.6}\npasses={passes}\nelapsed_ms={fit_ms:.2}\n",
                    target_path.display(),
                    tk.name(),
                );
                let report_path = out.join("fit_report.txt");
                std::fs::write(&report_path, &report)
                    .map_err(|e| format!("failed to write '{}': {e}", report_path.display()))?;
                println!("{summary_line}");
                eprintln!(
                    "holo-fit -> {} (fit_report.txt, fitted_{{diff,nor_gl,rough,disp}}.png, fitted.mstat) in {fit_ms:.2} ms",
                    out.display()
                );
                return Ok(());
            }
            let (win_kind, res) = if kind_str == "auto" {
                holo_fit::fit_crystal_kind(&target, size, tile_m, passes)?
            } else {
                let kind = parse_crystal_kind(kind_str)?;
                let start = crystal::CrystalParams::preset(kind);
                let res = holo_fit::fit_crystal(&target, kind, start, size, tile_m, passes)?;
                (kind, res)
            };
            let fit_ms = t.elapsed().as_secs_f64() * 1000.0;

            let mat = crystal::bake_tile(win_kind, size, tile_m, &res.params);
            write_holo_outputs(&out, "fitted", &mat, &res.achieved, None)?;

            let params_summary = format!(
                "kind={} grain_scale_m={:.6} relief_m={:.6} crack_density={:.4} wet={:.4} wear={:.4} seed={}",
                win_kind.name(),
                res.params.grain_scale_m,
                res.params.relief_m,
                res.params.crack_density,
                res.params.wet,
                res.params.wear,
                res.params.seed,
            );
            let summary_line = holo_fit::format_fit_report(
                "holo-fit",
                res.initial_dist,
                res.final_dist,
                res.evals,
                &params_summary,
            );
            let report = format!(
                "{summary_line}\ntarget={}\nrequested_kind={kind_str}\nmatched_kind={}\nsize={size}\ntile_m={tile_m:.6}\npasses={passes}\nelapsed_ms={fit_ms:.2}\n",
                target_path.display(),
                win_kind.name(),
            );
            let report_path = out.join("fit_report.txt");
            std::fs::write(&report_path, &report)
                .map_err(|e| format!("failed to write '{}': {e}", report_path.display()))?;
            println!("{summary_line}");
            eprintln!(
                "holo-fit -> {} (fit_report.txt, fitted_{{diff,nor_gl,rough,disp}}.png, fitted.mstat) in {fit_ms:.2} ms",
                out.display()
            );
            Ok(())
        }
        "holo-stats" => {
            let mut path: Option<&str> = None;
            for arg in rest {
                if arg.starts_with('-') {
                    return Err(format!("unknown flag '{arg}' for holo-stats"));
                }
                set_once(&mut path, arg.as_str(), "mstat path")?;
            }
            let path = path
                .ok_or_else(|| "usage: mapsynth holo-stats FILE.mstat".to_string())?;
            let text = std::fs::read_to_string(path)
                .map_err(|e| format!("failed to read '{path}': {e}"))?;
            let s = micro_stats::from_mstat(&text)
                .map_err(|e| format!("invalid mstat '{path}': {e}"))?;
            let az_sum: f32 = s.azimuth_hist.iter().sum();
            let tilt_sum: f32 = s.tilt_hist.iter().sum();
            println!("=== .mstat v1: {} ({} B) ===", if s.name.is_empty() { "-" } else { &s.name }, text.len());
            println!("size_m          : {:.6} m", s.size_m);
            println!("slope mean/std  : {:.5} / {:.5}", s.slope_mean, s.slope_std);
            println!("slope skew/kurt : {:.5} / {:.4}", s.slope_skew, s.slope_kurtosis);
            println!("rough mean/std  : {:.4} / {:.4}", s.rough_mean, s.rough_std);
            println!("hist sums az/ti : {:.4} / {:.4}", az_sum, tilt_sum);
            println!(
                "octave slope var: [{:.3e}, {:.3e}, {:.3e}, {:.3e}]",
                s.octave_slope_var[0],
                s.octave_slope_var[1],
                s.octave_slope_var[2],
                s.octave_slope_var[3]
            );
            println!(
                "relief quantiles: [{:.3}, {:.3}, {:.3}, {:.3}, {:.3}, {:.3}, {:.3}, {:.3}]",
                s.relief_quantiles[0],
                s.relief_quantiles[1],
                s.relief_quantiles[2],
                s.relief_quantiles[3],
                s.relief_quantiles[4],
                s.relief_quantiles[5],
                s.relief_quantiles[6],
                s.relief_quantiles[7]
            );
            println!();
            println!("| threshold | area (V) | perimeter (S) | euler (chi) |");
            println!("|-----------|----------|---------------|-------------|");
            for m in &s.minkowski {
                println!(
                    "| {:9.2} | {:8.4} | {:13.3} | {:11.3} |",
                    m.threshold, m.area, m.perimeter, m.euler
                );
            }
            Ok(())
        }
        other => Err(format!("unknown holo command '{other}' (expected holo-crystal|holo-pcb|holo-weave|holo-terrain|holo-stats|holo-fit)")),
    }
}
