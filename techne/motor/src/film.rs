//! The demo film: an opening card, then the paired scenes. Shared by the
//! `film` example and the dev studio's export button.

use crate::scene::Engine;
use crate::{card, Compose, Frame};
use std::path::{Path, PathBuf};

pub const FPS: f32 = 30.0;
pub const INTRO: f32 = 2.6;

pub fn timeline(engine: &Engine) -> (usize, Vec<f32>) {
    let intro = (INTRO * FPS) as usize;
    // scenes with 0 seconds are not part of the film (kept for the viewport)
    let lens: Vec<f32> = engine.scenes.iter().map(|s| s.seconds.max(0.0)).collect();
    (intro + (lens.iter().sum::<f32>() * FPS) as usize, lens)
}

/// Renders frames `[start, end)` of the film into `out` as PPMs.
pub fn render_film(
    engine: &mut Engine,
    out: &Path,
    w: usize,
    h: usize,
    start: usize,
    end: usize,
    mut progress: impl FnMut(usize, usize),
) -> std::io::Result<usize> {
    std::fs::create_dir_all(out)?;
    let (total, lens) = timeline(engine);
    let end = end.min(total);
    let mut scene_idx = 0usize;
    let mut scene_t = 0.0f32;
    for f in 0..end {
        let path: PathBuf = out.join(format!("{:05}.png", f));
        if f < (INTRO * FPS) as usize {
            if f >= start {
                card(
                    w,
                    h,
                    "Lady of Steel",
                    "stable fluids · engine própria",
                    "techne · estúdio dev",
                )
                .write_png(&path)?;
            }
            continue;
        }
        let local = (f - (INTRO * FPS) as usize) as f32 / FPS;
        let mut acc = 0.0f32;
        let mut idx = 0usize;
        for (i, s) in lens.iter().enumerate() {
            if local < acc + *s {
                idx = i;
                break;
            }
            acc += *s;
            idx = i;
        }
        let t_local = local - acc;
        if idx != scene_idx {
            engine.set_scene(idx);
            scene_idx = idx;
            scene_t = 0.0;
        }
        while scene_t + 1.0 / 120.0 < t_local {
            engine.update(1.0 / 60.0);
            scene_t += 1.0 / 60.0;
        }
        if f >= start {
            let frame: Frame = engine.frame(
                w,
                h,
                &Compose {
                    split: true,
                    labels: true,
                    exposure: 1.0,
                },
            );
            frame.write_png(&path)?;
        }
        progress(f, end);
    }
    Ok(total)
}
