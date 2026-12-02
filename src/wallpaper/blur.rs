//! A small, fast blur for the glass. The wallpaper is reduced to a few hundred
//! pixels and then box-blurred twice; stretched over a panel, that is all the
//! frost a `backdrop-filter` needs, and it costs almost nothing per frame.

use eframe::egui::{Color32, ColorImage};

/// `radius` is in low-resolution pixels; `target_w` keeps the aspect.
pub fn frost(src: &ColorImage, target_w: usize, radius: f32) -> ColorImage {
    let (sw, sh) = (src.size()[0].max(1), src.size()[1].max(1));
    let tw = target_w.min(sw).max(24).min(sw).max(1);
    let th = ((sh as f32 * tw as f32 / sw as f32).round() as usize).max(1);
    let mut small = vec![Color32::BLACK; tw * th];

    for ty in 0..th {
        let y0 = ty * sh / th;
        let y1 = ((ty + 1) * sh / th).max(y0 + 1).min(sh);
        for tx in 0..tw {
            let x0 = tx * sw / tw;
            let x1 = ((tx + 1) * sw / tw).max(x0 + 1).min(sw);
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            for y in y0..y1 {
                for x in x0..x1 {
                    let c = src.pixels()[y * sw + x];
                    r += c.r() as u32;
                    g += c.g() as u32;
                    b += c.b() as u32;
                    n += 1;
                }
            }
            let n = n.max(1);
            small[ty * tw + tx] = Color32::from_rgb((r / n) as u8, (g / n) as u8, (b / n) as u8);
        }
    }

    let r = radius.round().clamp(0.0, 14.0) as usize;
    if r > 0 {
        box_pass(&mut small, tw, th, r, true);
        box_pass(&mut small, tw, th, r, false);
    }
    ColorImage::new([tw, th], small)
}

fn box_pass(px: &mut [Color32], w: usize, h: usize, r: usize, horizontal: bool) {
    let (len, lines) = if horizontal { (w, h) } else { (h, w) };
    let mut line = vec![Color32::BLACK; len];
    for l in 0..lines {
        for i in 0..len {
            line[i] = if horizontal { px[l * w + i] } else { px[i * w + l] };
        }
        let mut out = vec![Color32::BLACK; len];
        let (mut sr, mut sg, mut sb, mut n) = (0u32, 0u32, 0u32, 0u32);
        // the window [max(0, i-r), min(len-1, i+r)] at i = 0
        for j in 0..=r.min(len - 1) {
            let c = line[j];
            sr += c.r() as u32;
            sg += c.g() as u32;
            sb += c.b() as u32;
            n += 1;
        }
        for i in 0..len {
            if i > 0 {
                let add = i + r;
                if add < len {
                    let c = line[add];
                    sr += c.r() as u32;
                    sg += c.g() as u32;
                    sb += c.b() as u32;
                    n += 1;
                }
                let drop = i as isize - r as isize - 1;
                if drop >= 0 && (drop as usize) < len {
                    let c = line[drop as usize];
                    sr -= c.r() as u32;
                    sg -= c.g() as u32;
                    sb -= c.b() as u32;
                    n -= 1;
                }
            }
            out[i] = Color32::from_rgb((sr / n) as u8, (sg / n) as u8, (sb / n) as u8);
        }
        for i in 0..len {
            if horizontal {
                px[l * w + i] = out[i];
            } else {
                px[i * w + l] = out[i];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_aspect_and_costs_nothing_for_one_pixel() {
        let src = ColorImage::filled([100, 50], Color32::from_rgb(10, 20, 30));
        let out = frost(&src, 40, 0.0);
        assert_eq!(out.size(), [40, 20]);
        assert!(out.pixels().iter().all(|c| *c == Color32::from_rgb(10, 20, 30)));
    }

    #[test]
    fn blends_a_sharp_edge() {
        let mut src = ColorImage::filled([20, 10], Color32::WHITE);
        for y in 0..10 {
            for x in 0..10 {
                src.pixels_mut()[y * 20 + x] = Color32::BLACK;
            }
        }
        let out = frost(&src, 20, 4.0);
        let left = out.pixels()[5 * 20 + 7];
        let right = out.pixels()[5 * 20 + 12];
        assert!(left.r() > 10 && right.r() < 245);
    }
}
