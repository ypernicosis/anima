//! The baked result of a material sim: the same layers a photo scan ships.
use crate::field::{par_rows, Field};
use std::path::Path;

/// One baked PBR material, tileable, `n x n` texels covering `size_m` metres.
#[derive(Debug, Clone)]
pub struct Material {
    /// Side in texels.
    pub n: usize,
    /// Tile size in metres (sets normal strength).
    pub size_m: f32,
    /// Linear-light base colour.
    pub albedo: Vec<[f32; 3]>,
    /// Height in metres.
    pub height: Field,
    /// Perceptual roughness 0..1.
    pub rough: Field,
}

/// sRGB encode one linear channel.
pub fn to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// sRGB decode one channel.
pub fn from_srgb(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

impl Material {
    /// Tangent-space normals (OpenGL convention: +Y up) from height in metres.
    pub fn normals(&self) -> Vec<[f32; 3]> {
        let n = self.n;
        let texel = self.size_m / n as f32;
        let h = &self.height;
        let mut out = vec![[0.0f32; 3]; n * n];
        par_rows(&mut out, n, |y, row| {
            for (x, o) in row.iter_mut().enumerate() {
                let (xi, yi) = (x as i32, y as i32);
                // Image rows go down, GL normal +Y goes up the texture.
                let dx = (h.at(xi + 1, yi) - h.at(xi - 1, yi)) / (2.0 * texel);
                let dy = (h.at(xi, yi - 1) - h.at(xi, yi + 1)) / (2.0 * texel);
                let l = (dx * dx + dy * dy + 1.0).sqrt();
                *o = [-dx / l, -dy / l, 1.0 / l];
            }
        });
        out
    }

    /// Ambient occlusion estimate from height (horizon-ish, 8 directions, 3 radii).
    pub fn ao(&self) -> Field {
        let n = self.n;
        let texel = self.size_m / n as f32;
        let h = &self.height;
        Field::from_fn(n, |x, y| {
            let h0 = h.at(x as i32, y as i32);
            let mut occ = 0.0;
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::TAU / 8.0;
                let (c, s) = (a.cos(), a.sin());
                let mut best: f32 = 0.0;
                for r in [2.0f32, 6.0, 16.0] {
                    let hh = h.sample(x as f32 + c * r, y as f32 + s * r);
                    best = best.max((hh - h0) / (r * texel));
                }
                occ += best.atan() / std::f32::consts::FRAC_PI_2;
            }
            (1.0 - occ / 8.0).clamp(0.0, 1.0)
        })
    }

    /// Write `<stem>_diff`, `_nor_gl`, `_rough`, `_disp` PNGs (Poly Haven naming).
    pub fn write(&self, dir: &Path, stem: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let n = self.n as u32;
        let diff = image::RgbImage::from_fn(n, n, |x, y| {
            let c = self.albedo[(y * n + x) as usize];
            image::Rgb([0, 1, 2].map(|i| (to_srgb(c[i]) * 255.0 + 0.5) as u8))
        });
        let nor = self.normals();
        let nimg = image::RgbImage::from_fn(n, n, |x, y| {
            let v = nor[(y * n + x) as usize];
            image::Rgb([0, 1, 2].map(|i| ((v[i] * 0.5 + 0.5) * 255.0 + 0.5) as u8))
        });
        let rough = image::GrayImage::from_fn(n, n, |x, y| image::Luma([(self.rough.d[(y * n + x) as usize].clamp(0.0, 1.0) * 255.0 + 0.5) as u8]));
        let hn = self.height.normalized();
        let disp = image::ImageBuffer::<image::Luma<u16>, Vec<u16>>::from_fn(n, n, |x, y| image::Luma([(hn.d[(y * n + x) as usize] * 65535.0) as u16]));
        let k = if n >= 1000 { format!("{}k", n / 1024) } else { format!("{n}") };
        let err = |e: image::ImageError| std::io::Error::other(e.to_string());
        diff.save(dir.join(format!("{stem}_diff_{k}.png"))).map_err(err)?;
        nimg.save(dir.join(format!("{stem}_nor_gl_{k}.png"))).map_err(err)?;
        rough.save(dir.join(format!("{stem}_rough_{k}.png"))).map_err(err)?;
        disp.save(dir.join(format!("{stem}_disp_{k}.png"))).map_err(err)?;
        Ok(())
    }
}
