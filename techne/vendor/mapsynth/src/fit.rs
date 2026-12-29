//! The automatic fitter: turns a Poly Haven scan into a preset.
//!
//! 1. Palette: k-means of the scan's colours; each engine colour is moved by the ratio between
//!    the scan cluster and the synth cluster of the same brightness rank that it feeds.
//! 2. Template: every starting preset of the engine is grown once; the closest one wins.
//! 3. Shape: coordinate search over the engine's shape numbers at 256 px, each step judged by
//!    the A/B distance after a tone fit (brightness spectrum + slope spectrum + tilt + grain).
//! 4. Tone: brightness, white balance and roughness curves fitted at full size.
use crate::ab::{self, Layers, Stats};
use crate::calib::Calib;
use crate::preset::Preset;
use std::path::Path;

/// What a preset is fitted to.
#[derive(Debug)]
pub struct Target {
    /// Scan at full size (grain-aligned).
    pub full: Layers,
    /// Scan shrunk to the search size.
    pub small: Layers,
    /// Statistics of the shrunk scan.
    pub stats: Stats,
    /// Colour clusters of the scan (linear), darkest first, with weights.
    pub palette: Vec<([f32; 3], f32)>,
    /// Scan height (displacement map, arbitrary units) at full size, if shipped.
    pub disp: Option<crate::field::Field>,
}

/// Search size.
pub const SEARCH_N: usize = 256;

impl Target {
    /// Load a scan.
    pub fn load(dir: &Path, stem: &str, align_grain: bool) -> Target {
        let mut full = Layers::load(dir, stem);
        let mut disp = load_disp(dir, stem, full.n).map(|d| Layers { n: full.n, albedo: vec![[0.0; 3]; full.n * full.n], normal: vec![[0.0, 0.0, 1.0]; full.n * full.n], rough: d });
        if align_grain {
            let (theta, _) = ab::grain(&full.lum());
            full = full.rotated(theta);
            disp = disp.map(|d| d.rotated(theta));
        }
        let disp = disp.map(|d| d.rough);
        let small = full.shrink((full.n / SEARCH_N).max(1));
        let stats = ab::stats(&small);
        let palette = kmeans(&small.albedo, 5, 1);
        Target { full, small, stats, palette, disp }
    }
}

fn load_disp(dir: &Path, stem: &str, n: usize) -> Option<crate::field::Field> {
    let p = ["png", "jpg"].iter().map(|e| dir.join(format!("{stem}_disp_1k.{e}"))).find(|p| p.exists())?;
    let im = image::open(p).ok()?.to_luma16();
    if (im.width() as usize) < n || (im.height() as usize) < n {
        return None;
    }
    let d = (0..n * n).map(|i| im.get_pixel((i % n) as u32, (i / n) as u32)[0] as f32 / 65535.0).collect();
    Some(crate::field::Field { n, d })
}

#[inline]
fn luma(c: &[f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// k-means in a perceptual-ish space (square root of linear), clusters sorted darkest first.
pub fn kmeans(cols: &[[f32; 3]], k: usize, _seed: u64) -> Vec<([f32; 3], f32)> {
    let pts: Vec<[f32; 3]> = cols.iter().step_by(3).map(|c| c.map(|v| v.max(0.0).sqrt())).collect();
    let mut sorted: Vec<&[f32; 3]> = pts.iter().collect();
    sorted.sort_by(|a, b| luma(a).total_cmp(&luma(b)));
    // Start at brightness quantiles so the result does not depend on luck.
    let mut c: Vec<[f32; 3]> = (0..k).map(|i| *sorted[((i as f32 + 0.5) / k as f32 * sorted.len() as f32) as usize]).collect();
    let mut w = vec![0.0f32; k];
    for _ in 0..12 {
        let mut sum = vec![[0.0f32; 3]; k];
        w = vec![0.0; k];
        for p in &pts {
            let j = (0..k)
                .min_by(|&a, &b| {
                    let da: f32 = (0..3).map(|i| (p[i] - c[a][i]).powi(2)).sum();
                    let db: f32 = (0..3).map(|i| (p[i] - c[b][i]).powi(2)).sum();
                    da.total_cmp(&db)
                })
                .unwrap_or(0);
            for i in 0..3 {
                sum[j][i] += p[i];
            }
            w[j] += 1.0;
        }
        for j in 0..k {
            if w[j] > 0.0 {
                c[j] = sum[j].map(|v| v / w[j]);
            }
        }
    }
    let tot: f32 = w.iter().sum();
    let mut out: Vec<([f32; 3], f32)> = c.iter().zip(&w).map(|(c, w)| (c.map(|v| v * v), w / tot.max(1.0))).collect();
    out.sort_by(|a, b| luma(&a.0).total_cmp(&luma(&b.0)));
    out
}

/// Move the preset's colours toward the scan's palette.
pub fn fit_palette(p: &mut Preset, t: &Target) {
    let m = p.grow_raw(128);
    let synth = kmeans(&m.albedo, t.palette.len(), 2);
    for c in p.colours() {
        let s = c.map(|v| v.max(0.0).sqrt());
        let j = (0..synth.len())
            .min_by(|&a, &b| {
                let d = |q: usize| -> f32 { (0..3).map(|i| (s[i] - synth[q].0[i].sqrt()).powi(2)).sum() };
                d(a).total_cmp(&d(b))
            })
            .unwrap_or(0);
        for i in 0..3 {
            c[i] = (c[i] * t.palette[j].0[i] / synth[j].0[i].max(1e-4)).clamp(0.002, 0.9);
        }
    }
}

/// Distance of a preset to the target at the search size; returns (cost, scores, calib).
pub fn judge(p: &Preset, t: &Target, n: usize, scan: &Layers, scan_stats: &Stats) -> (f32, [f32; 4], Calib) {
    let mut m = p.grow_raw(n);
    let c = Calib::fit(&m.albedo, &m.rough, &scan.albedo, &scan.rough);
    c.apply(&mut m);
    let s = ab::stats(&Layers::from_material(&m));
    let lum = ab::band_dist(&s.lum_bands, &scan_stats.lum_bands);
    let slope = ab::band_dist(&s.slope_bands, &scan_stats.slope_bands);
    let tilt = (s.mean_tilt - scan_stats.mean_tilt).abs();
    let grain = (s.grain - scan_stats.grain).abs();
    let _ = t;
    let cost = lum + slope + 0.12 * tilt + if p.align_grain { 4.0 * grain } else { 0.0 };
    (cost, [lum, slope, tilt, grain], c)
}

/// Fit a preset to a scan. `log` receives one line per improvement.
pub fn fit(name: &str, scan: &str, mut starts: Vec<Preset>, t: &Target, size_m: f32, passes: usize, log: &mut dyn FnMut(&str)) -> Preset {
    let small = &t.small;
    let ss = &t.stats;
    // Template choice.
    let mut best: Option<(f32, Preset)> = None;
    for p in starts.iter_mut() {
        let label = p.name.clone();
        p.name = name.into();
        p.scan = scan.into();
        if let crate::preset::Engine::Masonry(m) = &mut p.engine {
            // Templates are laid out on a 2 m tile; keep the stone size in metres.
            m.courses = (m.courses * size_m / m.size_m).max(1.0);
        }
        *p.size_m() = size_m;
        p.finish.patina_col = tint_colour(&t.palette);
        if let crate::preset::Engine::Rock(r) = &mut p.engine {
            // Joint directions are measured, not searched: the scan's dominant edge directions.
            let peaks = orientations(&t.small.lum(), 3);
            for (i, set) in r.sets.iter_mut().enumerate() {
                if let Some(&(a, _)) = peaks.get(i) {
                    set.angle = a;
                } else if let Some(&(a, _)) = peaks.first() {
                    set.angle = a + std::f32::consts::FRAC_PI_2;
                }
            }
            log(&format!("joint directions {:?}", peaks.iter().map(|p| (p.0.to_degrees().round(), (p.1 * 100.0).round() / 100.0)).collect::<Vec<_>>()));
        }
        fit_palette(p, t);
        tie_chips(p);
        // Lay each masonry template at the scan's stone size before comparing them.
        match_spacing(p, t, 3, &mut |_| {});
        let (cost, sc, _) = judge(p, t, SEARCH_N, small, ss);
        log(&format!("template {label} cost {cost:.2} (lum {:.2} slope {:.2} tilt {:.1} grain {:.2})", sc[0], sc[1], sc[2], sc[3]));
        if best.as_ref().map(|b| cost < b.0).unwrap_or(true) {
            best = Some((cost, p.clone()));
        }
    }
    let (_, mut cur) = best.expect("at least one template");
    // Crack width first, at full size: the search runs at 256 px, where a 3 px crack is
    // invisible, so the width knobs are matched here and then held still.
    match_spacing(&mut cur, t, 4, log);
    match_cracks(&mut cur, t, 4, log);
    match_moss(&mut cur, t, log);
    match_stones(&mut cur, t, log);
    let (mut cost, _, _) = judge(&cur, t, SEARCH_N, small, ss);
    // Coordinate search, multiplicative steps that shrink every pass.
    let mut step = 2.4f32;
    for pass in 0..passes {
        let nk = cur.knobs().len();
        for ki in 0..nk {
            let (kname, v0, lo, hi) = {
                let mut ks = cur.knobs();
                let k = &mut ks[ki];
                (k.name, k.v.get(), k.lo, k.hi)
            };
            if WIDTH_KNOBS.contains(&kname) {
                continue;
            }
            // Whole features (shards, ridges, knots) come from the template; the search tunes
            // them but never switches one on, which would mix two bark types into a mess.
            if v0.abs() < 1e-9 && OPT_IN.contains(&kname) {
                continue;
            }
            let tries = if v0.abs() < 1e-9 { vec![lo + (hi - lo) * 0.03] } else { vec![v0 * step, v0 / step] };
            for v in tries {
                let v = v.clamp(lo, hi);
                if (v - v0).abs() < 1e-9 {
                    continue;
                }
                let mut cand = cur.clone();
                let before = cand.sizes();
                cand.knobs()[ki].v.set(v);
                cand.fix_sizes(&before);
                let (c, _, _) = judge(&cand, t, SEARCH_N, small, ss);
                if c < cost - 1e-3 {
                    log(&format!("pass {pass} {kname} {v0:.5} -> {v:.5}: {cost:.3} -> {c:.3}"));
                    cost = c;
                    cur = cand;
                    break;
                }
            }
        }
        // Shapes moved coverage, so colours may have to follow.
        let mut again = cur.clone();
        fit_palette(&mut again, t);
        tie_chips(&mut again);
        let (c, _, _) = judge(&again, t, SEARCH_N, small, ss);
        if c < cost {
            cost = c;
            cur = again;
        }
        step = step.sqrt();
    }
    // Shapes of single marks (length, taper, lean, density) at 512, where they are visible.
    match_marks(&mut cur, t, passes.min(2), log);
    // Shapes moved, so check the crack width once more.
    match_cracks(&mut cur, t, 2, log);
    // Tone at full size, and the score a user will see.
    let full_stats = ab::stats(&t.full);
    let (_, score, calib) = judge(&cur, t, t.full.n, &t.full, &full_stats);
    cur.calib = Some(calib);
    cur.score = Some(score);
    log(&format!("final {} lum {:.2} slope {:.2} tilt {:.1} grain {:.2}", name, score[0], score[1], score[2], score[3]));
    cur
}

/// The scan cluster whose hue stands furthest from the average: moss, lichen or stain.
pub fn tint_colour(pal: &[([f32; 3], f32)]) -> [f32; 3] {
    let mut mean = [0.0f32; 3];
    for (c, w) in pal {
        let l = luma(c).max(1e-4);
        for i in 0..3 {
            mean[i] += c[i] / l * w;
        }
    }
    pal.iter()
        .map(|(c, w)| {
            let l = luma(c).max(1e-4);
            let d: f32 = (0..3).map(|i| (c[i] / l - mean[i]).powi(2)).sum();
            (d * w.sqrt(), *c)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| x.1)
        .unwrap_or([0.1, 0.12, 0.05])
}

/// Rock chips are spalls of the same rock, a little lighter where freshly broken.
fn tie_chips(p: &mut Preset) {
    // Lifted flake edges are weathered plate, a little lighter, never chalk-white.
    if let crate::preset::Engine::Bark(b) = &mut p.engine {
        for i in 0..3 {
            b.col_edge[i] = b.col_edge[i].min(b.col_face[i] * 1.25);
            // Sawn wood on a branch stub: paler and warmer than the bark face.
            b.col_wood[i] = (b.col_face[i] * [1.7, 1.55, 1.25][i]).min(0.6);
        }
    }
    if let crate::preset::Engine::Rock(r) = &mut p.engine {
        r.chip[0] = r.rock[1].map(|v| (v * 1.1).min(0.9));
        r.chip[1] = r.rock[2].map(|v| (v * 1.15).min(0.9));
    }
}

/// Dominant directions of edges in a field (radians, 0 = along x), strongest first, with their
/// strength relative to the mean of all directions. Peaks closer than 25 degrees merge.
pub fn orientations(f: &crate::field::Field, k: usize) -> Vec<(f32, f32)> {
    use std::f32::consts::PI;
    const B: usize = 36;
    let hp = f.zip(&f.blur(6, 2), |a, b| a - b).blur(1, 1);
    let mut h = [0.0f32; B];
    for y in 0..hp.n as i32 {
        for x in 0..hp.n as i32 {
            let gx = hp.at(x + 1, y) - hp.at(x - 1, y);
            let gy = hp.at(x, y + 1) - hp.at(x, y - 1);
            let w = gx * gx + gy * gy;
            // The edge line runs perpendicular to the gradient.
            let a = (gy.atan2(gx) + PI / 2.0).rem_euclid(PI);
            h[((a / PI * B as f32) as usize).min(B - 1)] += w;
        }
    }
    let sm: Vec<f32> = (0..B).map(|i| 0.25 * h[(i + B - 1) % B] + 0.5 * h[i] + 0.25 * h[(i + 1) % B]).collect();
    let mean = sm.iter().sum::<f32>() / B as f32;
    let mut idx: Vec<usize> = (0..B).filter(|&i| sm[i] >= sm[(i + B - 1) % B] && sm[i] >= sm[(i + 1) % B]).collect();
    idx.sort_by(|a, b| sm[*b].total_cmp(&sm[*a]));
    let mut out: Vec<(f32, f32)> = Vec::new();
    for i in idx {
        let a = (i as f32 + 0.5) / B as f32 * PI;
        let close = out.iter().any(|(b, _)| {
            let d = (a - b).rem_euclid(PI);
            d.min(PI - d) < 25f32.to_radians()
        });
        if !close && sm[i] > 1.05 * mean {
            out.push((a, sm[i] / mean.max(1e-12)));
        }
        if out.len() == k {
            break;
        }
    }
    out
}

/// Knobs that set crack width: matched at full size, held still during the search.
const WIDTH_KNOBS: &[&str] = &["moss", "knots", "knot_r", "courses", "aspect", "joint_w", "open_max", "j0_aperture", "j1_aperture", "j2_aperture", "j3_aperture", "stain_w", "round_r"];

/// Match the preset's crack width to the scan's, measured on height at full size.
pub fn match_cracks(p: &mut Preset, t: &Target, rounds: usize, log: &mut dyn FnMut(&str)) {
    let Some(disp) = &t.disp else { return };
    if matches!(p.engine, crate::preset::Engine::Ground(_)) {
        return;
    }
    let want = crack_width(disp);
    for round in 0..rounds {
        let have = crack_width(&p.grow_raw(t.full.n).height);
        log(&format!("crack width round {round}: scan {:.2} px ({:.1}% of area), synth {:.2} px ({:.1}%)", want.0, want.1 * 100.0, have.0, have.1 * 100.0));
        if have.0 <= 0.0 || want.0 <= 0.0 || (have.0 / want.0 - 1.0).abs() < 0.08 {
            break;
        }
        scale_cracks(p, (want.0 / have.0).clamp(0.5, 2.0));
    }
}

/// Mean width (texels) of the cracks of a height field, and the share of the surface they
/// cover. A crack texel lies deeper below its surroundings (10 px) than the typical relief;
/// its width is twice the mean distance from crack texels to the crack's edge.
pub fn crack_width(h: &crate::field::Field) -> (f32, f32) {
    let n = h.n;
    let around = h.blur(10, 2);
    let hp = h.zip(&around, |a, b| a - b);
    let sd = (hp.d.iter().map(|v| v * v).sum::<f32>() / hp.d.len() as f32).sqrt();
    let mask: Vec<bool> = hp.d.iter().map(|v| *v < -1.2 * sd).collect();
    let cnt = mask.iter().filter(|m| **m).count();
    if cnt == 0 {
        return (0.0, 0.0);
    }
    // Two-pass chamfer distance to the nearest non-crack texel (wrapping).
    let big = 1e6f32;
    let mut d: Vec<f32> = mask.iter().map(|m| if *m { big } else { 0.0 }).collect();
    let id = |x: i64, y: i64| (y.rem_euclid(n as i64) as usize) * n + x.rem_euclid(n as i64) as usize;
    for _ in 0..2 {
        for y in 0..n as i64 {
            for x in 0..n as i64 {
                let i = id(x, y);
                if d[i] > 0.0 {
                    let v = d[id(x - 1, y)].min(d[id(x, y - 1)]) + 1.0;
                    let w = d[id(x - 1, y - 1)].min(d[id(x + 1, y - 1)]) + 1.414;
                    d[i] = d[i].min(v).min(w);
                }
            }
        }
        for y in (0..n as i64).rev() {
            for x in (0..n as i64).rev() {
                let i = id(x, y);
                if d[i] > 0.0 {
                    let v = d[id(x + 1, y)].min(d[id(x, y + 1)]) + 1.0;
                    let w = d[id(x + 1, y + 1)].min(d[id(x - 1, y + 1)]) + 1.414;
                    d[i] = d[i].min(v).min(w);
                }
            }
        }
    }
    let mean: f32 = d.iter().zip(&mask).filter(|(_, m)| **m).map(|(v, _)| v.min(64.0)).sum::<f32>() / cnt as f32;
    (2.0 * mean, cnt as f32 / (n * n) as f32)
}

/// Widen or narrow every crack of a preset by a factor.
fn scale_cracks(p: &mut Preset, k: f32) {
    match &mut p.engine {
        crate::preset::Engine::Bark(b) => b.open_max = (b.open_max * k).clamp(4.0, 80.0),
        crate::preset::Engine::Rock(r) => {
            for s in r.sets.iter_mut() {
                s.aperture = (s.aperture * k).clamp(0.2, 6.0);
            }
            r.round_r = (r.round_r * k).clamp(2.0, 60.0);
            r.stain_w = (r.stain_w * k).clamp(0.5, 20.0);
        }
        crate::preset::Engine::Masonry(m) => m.joint_w = (m.joint_w * k).clamp(0.5, 20.0),
        crate::preset::Engine::Ground(_) => {}
    }
}

/// Mean spacing (texels) between crack crossings along x and along y of a height field.
pub fn joint_spacing(h: &crate::field::Field) -> (f32, f32) {
    // Joints are the wide valleys: smooth away the stone's own pits first.
    let n = h.n;
    let hs = h.blur(3, 2);
    let around = hs.blur(24, 2);
    let hp = hs.zip(&around, |a, b| a - b);
    let sd = (hp.d.iter().map(|v| v * v).sum::<f32>() / hp.d.len() as f32).sqrt();
    let m: Vec<bool> = hp.d.iter().map(|v| *v < -1.0 * sd).collect();
    let (mut cx, mut cy) = (0usize, 0usize);
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            if m[i] && !m[y * n + (x + n - 1) % n] {
                cx += 1;
            }
            if m[i] && !m[((y + n - 1) % n) * n + x] {
                cy += 1;
            }
        }
    }
    let tot = (n * n) as f32;
    (tot / cx.max(1) as f32, tot / cy.max(1) as f32)
}

/// Lay the stones at the scan's own size: courses from the spacing of joints across the
/// courses, stone length from the spacing along them.
pub fn match_spacing(p: &mut Preset, t: &Target, rounds: usize, log: &mut dyn FnMut(&str)) {
    let Some(disp) = &t.disp else { return };
    if !matches!(p.engine, crate::preset::Engine::Masonry(_)) {
        return;
    }
    let want = joint_spacing(disp);
    for round in 0..rounds {
        let have = joint_spacing(&p.grow_raw(t.full.n).height);
        log(&format!("joint spacing round {round}: scan {:.0} x {:.0} px, synth {:.0} x {:.0} px", want.0, want.1, have.0, have.1));
        let (kx, ky) = ((want.0 / have.0).clamp(0.5, 2.0), (want.1 / have.1).clamp(0.5, 2.0));
        if (kx - 1.0).abs() < 0.08 && (ky - 1.0).abs() < 0.08 {
            break;
        }
        if let crate::preset::Engine::Masonry(m) = &mut p.engine {
            m.courses = (m.courses / ky).clamp(1.0, 400.0);
            m.aspect = (m.aspect * kx / ky).clamp(0.4, 6.0);
        }
    }
}

/// Size the mark statistics are compared at (texels).
const MARKS_N: usize = 512;

/// Mark statistics of a height field at `MARKS_N`: (cracks, ridges).
fn mark_stats(h: &crate::field::Field) -> (crate::marks::MarkStats, crate::marks::MarkStats) {
    use crate::marks::{find, stats, Kind};
    let r = 6 * h.n / MARKS_N;
    (stats(&find(h, Kind::Crack, r, 4), h.n), stats(&find(h, Kind::Ridge, r, 4), h.n))
}

/// Knobs that shape single marks, per engine.
fn mark_knobs(p: &Preset) -> &'static [&'static str] {
    match p.engine {
        crate::preset::Engine::Bark(_) => &["crit_width", "mean_len", "wander", "lean", "tip", "shards", "shard_len", "shard_wid", "shard_lift", "ridge"],
        _ => &[],
    }
}

/// Fit the shapes of single cracks and ridges: the spectrum can't tell a short lens-shaped
/// fissure from a long straight furrow of the same width, so this stage adds the distance
/// between the scan's and the synth's mark statistics (marks.rs) to the spectrum cost and
/// searches the knobs that shape marks.
pub fn match_marks(p: &mut Preset, t: &Target, passes: usize, log: &mut dyn FnMut(&str)) {
    let Some(disp) = &t.disp else { return };
    let names = mark_knobs(p);
    if names.is_empty() || passes == 0 {
        return;
    }
    let mut d = disp.clone();
    while d.n > MARKS_N {
        d = d.half();
    }
    let want = mark_stats(&d);
    let cost_of = |q: &Preset| -> (f32, f32, f32) {
        let (spec, _, _) = judge(q, t, SEARCH_N, &t.small, &t.stats);
        let (c, r) = mark_stats(&q.grow_raw(d.n).height);
        let dc = crate::marks::distance(&c, &want.0);
        let dr = crate::marks::distance(&r, &want.1);
        (spec + 4.0 * (dc + 0.5 * dr), dc, dr)
    };
    let (mut cost, dc, dr) = cost_of(p);
    log(&format!("marks: scan cracks {}", crate::marks::line(&want.0)));
    log(&format!("marks: start cost {cost:.3} (crack shape {dc:.2}, ridge shape {dr:.2})"));
    let mut step = 1.6f32;
    for pass in 0..passes {
        let nk = p.knobs().len();
        for ki in 0..nk {
            let (kname, v0, lo, hi) = {
                let mut ks = p.knobs();
                let k = &mut ks[ki];
                (k.name, k.v.get(), k.lo, k.hi)
            };
            if !names.contains(&kname) {
                continue;
            }
            for v in [v0 * step, v0 / step] {
                let v = v.clamp(lo, hi);
                if (v - v0).abs() < 1e-9 {
                    continue;
                }
                let mut cand = p.clone();
                let before = cand.sizes();
                cand.knobs()[ki].v.set(v);
                cand.fix_sizes(&before);
                let (c, dc, dr) = cost_of(&cand);
                if c < cost - 1e-3 {
                    log(&format!("marks pass {pass} {kname} {v0:.4} -> {v:.4}: {cost:.3} -> {c:.3} (crack {dc:.2}, ridge {dr:.2})"));
                    cost = c;
                    *p = cand;
                    break;
                }
            }
        }
        step = step.sqrt();
    }
    let (c, _) = mark_stats(&p.grow_raw(d.n).height);
    log(&format!("marks: synth cracks {}", crate::marks::line(&c)));
}

/// Share of a picture that is green (algae, moss) and their colour. Greenness is the green
/// share of a texel's colour above the picture's own median, so the olive cast of brown bark
/// does not count; the colour is the mean of the brighter half of the green texels, which is
/// how moss reads to the eye.
pub fn green_cover(albedo: &[[f32; 3]]) -> (f32, [f32; 3]) {
    let gs: Vec<f32> = albedo.iter().map(|c| c[1] / (c[0] + c[1] + c[2] + 1e-6)).collect();
    let mut sorted = gs.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let med = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
    let mut green: Vec<[f32; 3]> = albedo.iter().zip(&gs).filter(|(_, g)| **g > med + 0.05).map(|(c, _)| *c).collect();
    let f = green.len() as f32 / albedo.len().max(1) as f32;
    if green.is_empty() {
        return (0.0, [0.0; 3]);
    }
    green.sort_by(|a, b| a[1].total_cmp(&b[1]));
    let top = &green[green.len() / 2..];
    let mut m = [0.0f32; 3];
    for c in top {
        for i in 0..3 {
            m[i] += c[i] / top.len() as f32;
        }
    }
    (f, m)
}

/// Bark only: measure how much of the scan is green and what green, then set the moss colour
/// and bisect `moss` until the synth's green cover matches (after the tone fit).
pub fn match_moss(p: &mut Preset, t: &Target, log: &mut dyn FnMut(&str)) {
    let crate::preset::Engine::Bark(_) = &p.engine else { return };
    let (want, col) = green_cover(&t.small.albedo);
    let cover = |q: &Preset| -> f32 {
        let mut m = q.grow_raw(SEARCH_N);
        let c = Calib::fit(&m.albedo, &m.rough, &t.small.albedo, &t.small.rough);
        c.apply(&mut m);
        green_cover(&m.albedo).0
    };
    if want < 0.01 {
        if let crate::preset::Engine::Bark(b) = &mut p.engine {
            b.moss = 0.0;
        }
        log(&format!("moss: scan {:.1}% green, none grown", want * 100.0));
        return;
    }
    if let crate::preset::Engine::Bark(b) = &mut p.engine {
        b.col_moss = col;
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    let mut have = 0.0;
    for _ in 0..7 {
        let mid = 0.5 * (lo + hi);
        if let crate::preset::Engine::Bark(b) = &mut p.engine {
            b.moss = mid;
        }
        have = cover(p);
        if have < want { lo = mid } else { hi = mid }
    }
    log(&format!("moss: scan {:.1}% green {:?}, synth {:.1}%", want * 100.0, col.map(|v| (v * 1000.0).round() / 1000.0), have * 100.0));
}

/// Knobs that switch a whole feature on; zero stays zero in the search.
const OPT_IN: &[&str] = &["shards", "shard_lift", "ridge", "knots", "knot_h", "moss"];

/// Stones of a pavement or wall from its height: a texel is stone where it stands above its
/// surroundings (radius about half a stone). Returns the mask and the stones as lists of
/// texel indices (connected, wrapping), dropping specks smaller than `min_area`.
pub fn segment_stones(h: &crate::field::Field, radius: usize, min_area: usize) -> (Vec<bool>, Vec<Vec<usize>>) {
    let n = h.n;
    let hs = h.blur(1, 1);
    let around = hs.blur(radius.max(2), 2);
    let hp = hs.zip(&around, |a, b| a - b);
    let sd = (hp.d.iter().map(|v| v * v).sum::<f32>() / hp.d.len() as f32).sqrt();
    let mask: Vec<bool> = hp.d.iter().map(|v| *v > -0.5 * sd).collect();
    let mut seen = vec![false; n * n];
    let mut stones = Vec::new();
    for s in 0..n * n {
        if !mask[s] || seen[s] {
            continue;
        }
        let mut comp = vec![s];
        seen[s] = true;
        let mut k = 0;
        while k < comp.len() {
            let i = comp[k];
            k += 1;
            let (x, y) = ((i % n) as i64, (i / n) as i64);
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let j = ((y + dy).rem_euclid(n as i64) as usize) * n + (x + dx).rem_euclid(n as i64) as usize;
                if mask[j] && !seen[j] {
                    seen[j] = true;
                    comp.push(j);
                }
            }
        }
        if comp.len() >= min_area {
            stones.push(comp);
        }
    }
    (mask, stones)
}

/// Masonry only: segment the scan into its stones and take each stone's own colour, cluster
/// those into stone kinds with their shares (the swatches), take the joint colour from the
/// texels between stones, and widen or narrow the joints until the synth's joint share
/// matches the scan's, measured the same way on both heights.
pub fn match_stones(p: &mut Preset, t: &Target, log: &mut dyn FnMut(&str)) {
    let Some(disp) = &t.disp else { return };
    let crate::preset::Engine::Masonry(m) = &p.engine else { return };
    if m.plaster > 0.3 {
        return;
    }
    let n = disp.n;
    let stone_px = n as f32 / m.courses.max(1.0);
    let radius = (0.5 * stone_px) as usize;
    let min_area = (0.08 * stone_px * stone_px) as usize;
    let (mask, stones) = segment_stones(disp, radius, min_area);
    if stones.len() < 8 {
        log(&format!("stones: only {} found, skipped", stones.len()));
        return;
    }
    let al = &t.full.albedo;
    let mut cols = Vec::new();
    for st in &stones {
        let mut c = [0.0f32; 3];
        for &i in st {
            for k in 0..3 {
                c[k] += al[i][k] / st.len() as f32;
            }
        }
        cols.extend([c, c, c]);
    }
    let sw = kmeans(&cols, 6, 1);
    let mut joint = [0.0f32; 3];
    let mut jc = 0.0f32;
    for (i, on) in mask.iter().enumerate() {
        if !on {
            for k in 0..3 {
                joint[k] += al[i][k];
            }
            jc += 1.0;
        }
    }
    let joint = joint.map(|v| v / jc.max(1.0));
    let want = jc / (n * n) as f32;
    if let crate::preset::Engine::Masonry(m) = &mut p.engine {
        m.swatches = sw.iter().filter(|s| s.1 > 0.01).cloned().collect();
        m.mortar = joint;
    }
    // The synth knows its joints exactly (edge distance <= 0); segmenting its height would
    // count the low sides of domed stones as joint.
    let share = |q: &Preset| -> f32 {
        let crate::preset::Engine::Masonry(m) = &q.engine else { return 0.0 };
        let st = crate::masonry::grow_stack(m, n);
        st.sdf.iter().filter(|d| **d <= 0.0).count() as f32 / (n * n) as f32
    };
    let mut have = share(p);
    for round in 0..8 {
        if (have / want.max(1e-4) - 1.0).abs() < 0.08 {
            break;
        }
        if let crate::preset::Engine::Masonry(m) = &mut p.engine {
            // Joint share grows about linearly with joint width.
            let f = (want / have.max(1e-4)).clamp(0.5, 2.0);
            m.joint_w = (m.joint_w * f).clamp(0.5, 20.0);
            m.round_r = (m.round_r * f.sqrt()).clamp(1.0, 60.0);
        }
        have = share(p);
        log(&format!("stones: round {round} joint share scan {:.1}% synth {:.1}%", want * 100.0, have * 100.0));
    }
    log(&format!(
        "stones: {} found, {} kinds {:?}, joint colour {:?}, joint share scan {:.1}% synth {:.1}%",
        stones.len(),
        sw.len(),
        sw.iter().map(|s| (s.0.map(|v| (v * 1000.0).round() / 1000.0), (s.1 * 100.0).round())).collect::<Vec<_>>(),
        joint.map(|v| (v * 1000.0).round() / 1000.0),
        want * 100.0,
        have * 100.0
    ));
}
