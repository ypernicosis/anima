//! Type for the engine's labels: the ateliet voice — small caps, wide tracking,
//! a hairline rule. Rendered with `ab_glyph` straight into the frame buffer.

#![allow(clippy::too_many_arguments)]

use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};

pub struct Face<'a> {
    font: FontRef<'a>,
}

impl<'a> Face<'a> {
    pub fn new(bytes: &'a [u8]) -> Option<Face<'a>> {
        FontRef::try_from_slice(bytes)
            .ok()
            .map(|font| Face { font })
    }

    /// Draws `text` with the baseline at `y`; returns the advance width.
    pub fn draw(
        &self,
        buf: &mut [u8],
        w: usize,
        h: usize,
        text: &str,
        x: f32,
        y: f32,
        size: f32,
        tracking: f32,
        color: [f32; 3],
        alpha: f32,
    ) -> f32 {
        let scaled = self.font.as_scaled(PxScale::from(size));
        let mut cursor = x;
        for ch in text.chars() {
            let glyph = scaled.scaled_glyph(ch);
            let adv = scaled.h_advance(glyph.id);
            if let Some(outline) = self.font.outline_glyph(glyph) {
                let bb = outline.px_bounds();
                outline.draw(|gx, gy, cov| {
                    // the glyph outline is relative to the pen on the baseline
                    let px = (cursor + bb.min.x) as i32 + gx as i32;
                    let py = (y + bb.min.y) as i32 + gy as i32;
                    if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
                        return;
                    }
                    let a = (cov * alpha).clamp(0.0, 1.0);
                    let i = (py as usize * w + px as usize) * 4;
                    for c in 0..3 {
                        let dst = buf[i + c] as f32 / 255.0;
                        buf[i + c] =
                            (((dst * (1.0 - a)) + color[c] * a).clamp(0.0, 1.0) * 255.0) as u8;
                    }
                    buf[i + 3] = buf[i + 3].max((a * 255.0) as u8);
                });
            }
            cursor += adv + tracking;
        }
        cursor - x
    }
}

pub fn hairline(
    buf: &mut [u8],
    w: usize,
    h: usize,
    x0: f32,
    y0: f32,
    x1: f32,
    color: [f32; 3],
    alpha: f32,
) {
    let y = y0.round() as i32;
    if y < 0 || y >= h as i32 {
        return;
    }
    let x0 = x0.round().max(0.0) as i32;
    let x1 = x1.round().min(w as f32) as i32;
    for x in x0..x1 {
        let i = (y as usize * w + x as usize) * 4;
        for c in 0..3 {
            let dst = buf[i + c] as f32 / 255.0;
            buf[i + c] = ((dst * (1.0 - alpha) + color[c] * alpha).clamp(0.0, 1.0) * 255.0) as u8;
        }
        buf[i + 3] = 255;
    }
    let _ = point(0.0, 0.0);
}
