//! The holographic stack: the extra maps a renderer needs to make a flat texture read as
//! 3D, all derived from the one height field so they agree with each other, plus the checks
//! ("oracles") that catch a texture that would fall apart at a grazing angle, at a tile
//! seam, or under a light that does not match the one baked into it.
//!
//! A hand-painted or AI-made stack (albedo, height, normal, cavity, ids drawn one by one) can
//! disagree with itself: the normal map shows a slope the height map does not have, the
//! cavity is just the height again. Here every map is computed from the grown surface, so
//! they cannot disagree; the oracles measure how far a scan (or any other stack) is from that.
use crate::field::{par_rows, Field};
use crate::material::{to_srgb, Material};

/// Maps beyond PBR's four, grown from the same surface.
#[derive(Debug, Clone)]
pub struct Extra {
    /// Signed curvature, 0.5 = flat, above = convex (crowns, ridges), below = concave.
    pub curvature: Field,
    /// Cavity / ambient occlusion: 1 = open sky, 0 = fully shut in. Horizon-based, so it is
    /// not just the height again.
    pub cavity: Field,
    /// Porosity / dampness: where water stays and the surface darkens and goes matte.
    pub porosity: Field,
}

/// Texel radii scaled with resolution, so a map means the same at 512 as at 4k.
fn scale(n: usize) -> f32 {
    n as f32 / 1024.0
}

/// Multi-scale signed curvature: each band is height minus its blur (positive on bumps),
/// divided by the band's spread, averaged and squashed.
pub fn curvature(h: &Field) -> Field {
    let s = scale(h.n);
    let mut acc = Field::new(h.n, 0.0);
    for r in [1.0f32, 3.0, 9.0] {
        let r = ((r * s).round() as usize).max(1);
        let c = h.cavity(r);
        let m = c.mean();
        let sd = (c.d.iter().map(|v| (v - m) * (v - m)).sum::<f32>() / c.d.len() as f32).sqrt().max(1e-12);
        for (a, v) in acc.d.iter_mut().zip(&c.d) {
            *a += (v - m) / sd / 3.0;
        }
    }
    acc.map(|v| 0.5 + 0.5 * (0.9 * v).tanh())
}

/// Horizon-based occlusion over 16 directions and radii out to ~3% of the tile, in metres
/// (so slopes are real slopes), cosine-weighted.
pub fn cavity(m: &Material) -> Field {
    let n = m.n;
    let texel = m.size_m / n as f32;
    let s = scale(n);
    let h = &m.height;
    let radii: Vec<f32> = [1.5f32, 3.0, 6.0, 12.0, 24.0, 32.0].iter().map(|r| (r * s).max(1.0)).collect();
    Field::from_fn(n, |x, y| {
        let h0 = h.at(x as i32, y as i32);
        let mut vis = 0.0;
        for k in 0..16 {
            let a = (k as f32 + 0.5) * std::f32::consts::TAU / 16.0;
            let (c, sn) = (a.cos(), a.sin());
            let mut best: f32 = 0.0;
            for &r in &radii {
                let hh = h.sample(x as f32 + c * r, y as f32 + sn * r);
                best = best.max((hh - h0) / (r * texel));
            }
            // Horizon elevation angle; visible sky fraction of that azimuth slice
            // (cosine-weighted) = 1 - sin^2(elev).
            let e = best.atan();
            vis += 1.0 - e.sin() * e.sin();
        }
        (vis / 16.0).clamp(0.0, 1.0)
    })
}

/// Grow the extra maps. `joint` (optional, 1 = joint/mortar) raises porosity where water
/// soaks in between stones.
pub fn extra(m: &Material, joint: Option<&Field>) -> Extra {
    let curvature = curvature(&m.height);
    let cavity = cavity(m);
    let mut porosity = Field::from_fn(m.n, |x, y| {
        let i = y * m.n + x;
        let shut = 1.0 - cavity.d[i];
        let concave = (0.5 - curvature.d[i]).max(0.0) * 2.0;
        (0.25 + 1.6 * shut + 0.35 * concave + 0.3 * (m.rough.d[i] - 0.5)).clamp(0.0, 1.0)
    });
    if let Some(j) = joint {
        for (p, j) in porosity.d.iter_mut().zip(&j.d) {
            *p = p.max(0.85 * j);
        }
    }
    Extra { curvature, cavity, porosity }
}

/// Write `<stem>_curv`, `_cavity`, `_poro` (16-bit) beside the PBR maps.
pub fn write_extra(e: &Extra, dir: &std::path::Path, stem: &str) -> std::io::Result<()> {
    let n = e.cavity.n as u32;
    let k = if n >= 1000 { format!("{}k", n / 1024) } else { format!("{n}") };
    for (f, name) in [(&e.curvature, "curv"), (&e.cavity, "cavity"), (&e.porosity, "poro")] {
        let img = image::ImageBuffer::<image::Luma<u16>, Vec<u16>>::from_fn(n, n, |x, y| image::Luma([(f.d[(y * n + x) as usize].clamp(0.0, 1.0) * 65535.0) as u16]));
        img.save(dir.join(format!("{stem}_{name}_{k}.png"))).map_err(|e| std::io::Error::other(e.to_string()))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Oracles.

/// Light a stack with a low sun: Lambert on the map's normals, shadows marched through the
/// height, plus sky light scaled by the cavity map. Returns linear RGB.
pub fn render_grazing(albedo: &[[f32; 3]], normal: &[[f32; 3]], height: &Field, size_m: f32, cav: &Field, elev_deg: f32, azim_deg: f32) -> Vec<[f32; 3]> {
    let n = height.n;
    let texel = size_m / n as f32;
    let (e, a) = (elev_deg.to_radians(), azim_deg.to_radians());
    // Light direction in texture space (+x right, +y down the image, +z up).
    let l = [e.cos() * a.cos(), e.cos() * a.sin(), e.sin()];
    let rise = e.tan() * texel; // metres the ray climbs per texel
    let mut out = vec![[0.0f32; 3]; n * n];
    par_rows(&mut out, n, |y, row| {
        for (x, o) in row.iter_mut().enumerate() {
            let i = y * n + x;
            let nn = normal[i];
            // Normal maps are GL (+Y up the texture), our y runs down.
            let ndl = (nn[0] * l[0] - nn[1] * l[1] + nn[2] * l[2]).max(0.0);
            let h0 = height.d[i];
            let mut lit = 1.0f32;
            let mut t = 1.0f32;
            while t < n as f32 * 0.25 {
                let hh = height.sample(x as f32 + a.cos() * t, y as f32 + a.sin() * t);
                let ray = h0 + rise * t;
                if hh > ray {
                    lit = 0.0;
                    break;
                }
                // Soft edge: nearly grazing occluders dim rather than cut.
                lit = lit.min(1.0 - ((hh - ray) / (rise * 2.0) + 1.0).clamp(0.0, 1.0) * 0.5);
                t += if t < 8.0 { 1.0 } else { t * 0.15 };
            }
            let sky = 0.18 * cav.d[i];
            let k = 1.6 * ndl * lit + sky;
            *o = [albedo[i][0] * k, albedo[i][1] * k, albedo[i][2] * k];
        }
    });
    out
}

/// Seam ratio along x and y: mean step across the tile edge over the mean step inside.
/// About 1 for a tile that wraps; well above 1 shows a seam.
pub fn seam_ratio(f: &Field) -> (f32, f32) {
    let n = f.n;
    let mut ex = 0.0;
    let mut ix = 0.0;
    let mut ey = 0.0;
    let mut iy = 0.0;
    for y in 0..n {
        for x in 0..n {
            let v = f.d[y * n + x];
            let dx = (f.d[y * n + (x + 1) % n] - v).abs();
            let dy = (f.d[((y + 1) % n) * n + x] - v).abs();
            if x == n - 1 { ex += dx } else { ix += dx }
            if y == n - 1 { ey += dy } else { iy += dy }
        }
    }
    let nf = n as f32;
    ((ex / nf) / (ix / (nf * (nf - 1.0))).max(1e-12), (ey / nf) / (iy / (nf * (nf - 1.0))).max(1e-12))
}

fn corr(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len() as f32;
    let (ma, mb) = (a.iter().sum::<f32>() / n, b.iter().sum::<f32>() / n);
    let (mut sab, mut saa, mut sbb) = (0.0f64, 0.0f64, 0.0f64);
    for (x, y) in a.iter().zip(b) {
        let (u, v) = ((x - ma) as f64, (y - mb) as f64);
        sab += u * v;
        saa += u * u;
        sbb += v * v;
    }
    (sab / (saa * sbb).sqrt().max(1e-30)) as f32
}

/// What the oracles measured on one stack.
#[derive(Debug, Clone, Copy)]
pub struct Report {
    /// Correlation of the height's slopes with the normal map's slopes (1 = one surface).
    pub height_normal: f32,
    /// Correlation of the cavity map with plain height (high = "AO" is just height).
    pub cavity_is_height: f32,
    /// Strongest correlation of albedo brightness with a lighting direction (normal x, y) or
    /// with cavity: light baked into the colour.
    pub baked_light: f32,
    /// Seam ratios (albedo x, y; height x, y).
    pub seams: [f32; 4],
    /// Distinct height levels in the shipped displacement map.
    pub height_levels: usize,
}

/// Measure a stack. `height` in any units (only slopes' direction and correlation count).
pub fn oracle(albedo: &[[f32; 3]], normal: &[[f32; 3]], height: &Field, cav: &Field, levels: usize) -> Report {
    let n = height.n;
    let mut gx = vec![0.0f32; n * n];
    let mut gy = vec![0.0f32; n * n];
    let mut nx = vec![0.0f32; n * n];
    let mut ny = vec![0.0f32; n * n];
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            let (xi, yi) = (x as i32, y as i32);
            gx[i] = height.at(xi + 1, yi) - height.at(xi - 1, yi);
            gy[i] = height.at(xi, yi - 1) - height.at(xi, yi + 1);
            let v = normal[i];
            nx[i] = -v[0] / v[2].max(0.05);
            ny[i] = -v[1] / v[2].max(0.05);
        }
    }
    let hn = 0.5 * (corr(&gx, &nx) + corr(&gy, &ny));
    let lum: Vec<f32> = albedo.iter().map(|c| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).collect();
    let nxs: Vec<f32> = normal.iter().map(|v| v[0]).collect();
    let nys: Vec<f32> = normal.iter().map(|v| v[1]).collect();
    let baked = corr(&lum, &nxs).abs().max(corr(&lum, &nys).abs()).max(corr(&lum, &cav.d).abs());
    let ha = Field { n, d: lum };
    let (sax, say) = seam_ratio(&ha);
    let (shx, shy) = seam_ratio(height);
    Report { height_normal: hn, cavity_is_height: corr(&cav.d, &height.d), baked_light: baked, seams: [sax, say, shx, shy], height_levels: levels }
}

/// Count distinct values of a field quantised to 16 bits.
pub fn levels(f: &Field) -> usize {
    let (lo, hi) = f.range();
    let mut seen = vec![false; 65536];
    for v in &f.d {
        seen[(((v - lo) / (hi - lo).max(1e-12)) * 65535.0) as usize] = true;
    }
    seen.iter().filter(|s| **s).count()
}

/// Encode linear RGB to an sRGB image (with a 2x2 option for wrap checks).
pub fn to_image(c: &[[f32; 3]], n: usize, tiles: usize) -> image::RgbImage {
    let m = (n * tiles) as u32;
    image::RgbImage::from_fn(m, m, |x, y| {
        let v = c[(y as usize % n) * n + x as usize % n];
        image::Rgb([0, 1, 2].map(|i| (to_srgb(v[i]) * 255.0 + 0.5) as u8))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bumps(n: usize) -> Material {
        let height = Field::from_fn(n, |x, y| {
            let (u, v) = (x as f32 / n as f32 * std::f32::consts::TAU * 4.0, y as f32 / n as f32 * std::f32::consts::TAU * 4.0);
            0.06 * (u.sin() * v.sin()).max(0.0)
        });
        Material { n, size_m: 1.0, albedo: vec![[0.5; 3]; n * n], height, rough: Field::new(n, 0.6) }
    }

    #[test]
    fn grown_stack_agrees_with_itself() {
        let m = bumps(128);
        let e = extra(&m, None);
        let r = oracle(&m.albedo, &m.normals(), &m.height, &e.cavity, levels(&m.height));
        assert!(r.height_normal > 0.99, "{r:?}");
        assert!(r.seams.iter().all(|s| *s < 2.0), "{r:?}");
        // Cavity is darkest between the bumps, not just the inverse height.
        assert!(e.cavity.d.iter().cloned().fold(1.0, f32::min) < 0.95);
    }

    #[test]
    fn seam_is_caught() {
        let f = Field::from_fn(64, |x, _| x as f32 / 64.0);
        let (sx, sy) = seam_ratio(&f);
        assert!(sx > 10.0 && sy < 1.5, "{sx} {sy}");
    }
}
