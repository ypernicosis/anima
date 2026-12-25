use kelvin_engine::fab::canvas::Canvas;
use kelvin_engine::gerber::{GerberImage, Viewport};

use super::drawn_extent;

pub(super) fn render_gray(image: &GerberImage) -> Option<(u32, u32, Vec<u8>)> {
    let bounds = drawn_extent(image);
    if bounds.is_empty() {
        return None;
    }
    let span = (bounds.max_x - bounds.min_x).max(bounds.max_y - bounds.min_y);
    let pitch = (span / 998.0).max(1.0);
    Some(image.scene_no_thinner_than(1.5 * pitch).render(&Viewport::covering(&bounds, pitch)).to_gray(1))
}

pub(super) fn file_png(width: u32, height: u32, gray: &[u8]) -> Option<Vec<u8>> {
    let mut canvas = Canvas::new(width, height, [255, 255, 255]);
    canvas.paint(0, 0, width, gray, [0, 0, 0], 1.0);
    canvas.png().ok()
}

pub(super) fn stacked_pictures(bands: &[(String, u32, u32, Vec<u8>)]) -> Option<Vec<u8>> {
    if bands.is_empty() {
        return None;
    }
    let (heading, gap) = (36_i64, 12_i64);
    let width = bands.iter().map(|(_, w, _, _)| *w).max()?;
    let height = bands.iter().map(|(_, _, h, _)| i64::from(*h) + heading + gap).sum::<i64>() - gap;
    let mut canvas = Canvas::new(width, height.max(1) as u32, [255, 255, 255]);
    let mut top = 0_i64;
    for (name, w, h, gray) in bands {
        canvas.text(16.0, (top + heading / 2) as f64, 20.0, [0, 0, 0], name);
        canvas.paint(0, top + heading, *w, gray, [0, 0, 0], 1.0);
        top += heading + i64::from(*h) + gap;
    }
    canvas.png().ok()
}

pub(super) fn picture_folder(folder: &str) -> String {
    let mut base = folder.trim_end_matches(['/', '\\']);
    if let Some(parent) = base.strip_suffix("gerbers")
        && (parent.is_empty() || parent.ends_with(['/', '\\']))
    {
        base = parent.trim_end_matches(['/', '\\']);
    }
    match base.rsplit(['/', '\\']).next() {
        None | Some("" | "." | "..") => "fab-check".to_owned(),
        Some(_) => format!("{base}-check"),
    }
}
