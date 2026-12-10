//! Makes a `.storyboard` with a little drawing, for screenshots and for tests.
//!
//!     cargo run -p techne_core --example make_storyboard -- /tmp/estudio.storyboard
//!
//! It is the same document the app writes: `board.json` plus tiles, in a zip.

use std::path::Path;
use techne_core::board::compose::{self, Pictures};
use techne_core::board::doc::{BoardDoc, PAPER};
use techne_core::board::tile::{DabMode, TILE};

/// A dab in canvas coordinates (the tiles are 512 px).
fn dab(doc: &mut BoardDoc, frame: usize, x: f32, y: f32, r: f32, color: [u8; 3], alpha: f32) {
    let layer = doc.active_layer(frame);
    let (tx, ty) = ((x / TILE as f32) as i32, (y / TILE as f32) as i32);
    let (lx, ly) = (x - (tx * TILE as i32) as f32, y - (ty * TILE as i32) as f32);
    doc.tile_mut(&layer, tx, ty).dab(lx, ly, r, 0.85, color, alpha, DabMode::Over);
}

fn stroke(doc: &mut BoardDoc, frame: usize, a: (f32, f32), b: (f32, f32), r: f32, color: [u8; 3]) {
    let n = (((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt() / (r * 0.35)).max(1.0) as usize;
    for i in 0..=n {
        let t = i as f32 / n as f32;
        dab(doc, frame, a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, r, color, 1.0);
    }
}

fn main() {
    let out = std::env::args().nth(1).expect("usage: make_storyboard <file.storyboard>");
    let out = Path::new(&out);
    let mut doc = BoardDoc::new("animatic", 1920, 1080, PAPER, 12);

    // frame 0: a horizon, a sun and two hills
    stroke(&mut doc, 0, (0.0, 760.0), (1920.0, 760.0), 5.0, [0x2b, 0x2a, 0x26]);
    for i in 0..90 {
        let a = std::f32::consts::TAU * i as f32 / 90.0;
        dab(&mut doc, 0, 1400.0 + a.cos() * 120.0, 300.0 + a.sin() * 120.0, 26.0, [0xd9, 0x8a, 0x3a], 0.9);
    }
    stroke(&mut doc, 0, (0.0, 800.0), (620.0, 640.0), 6.0, [0x4a, 0x5a, 0x3c]);
    stroke(&mut doc, 0, (620.0, 640.0), (1120.0, 800.0), 6.0, [0x4a, 0x5a, 0x3c]);
    stroke(&mut doc, 0, (1120.0, 800.0), (1920.0, 700.0), 6.0, [0x3c, 0x4a, 0x33]);

    doc.add_frame(1);
    // frame 1: the same horizon, the sun a little further
    stroke(&mut doc, 1, (0.0, 780.0), (1920.0, 780.0), 5.0, [0x2b, 0x2a, 0x26]);
    for i in 0..90 {
        let a = std::f32::consts::TAU * i as f32 / 90.0;
        dab(&mut doc, 1, 1180.0 + a.cos() * 96.0, 380.0 + a.sin() * 96.0, 24.0, [0xd9, 0x8a, 0x3a], 0.9);
    }
    stroke(&mut doc, 1, (0.0, 900.0), (700.0, 720.0), 6.0, [0x4a, 0x5a, 0x3c]);

    let mut pics = Pictures::default();
    doc.save(out, |d, i| compose::thumbnail_png(d, &mut pics, i)).expect("save");
    println!("wrote {} ({} frames)", out.display(), doc.frame_count());
}
