//! Renders the engine's demo film to PPM frames (ffmpeg assembles the mp4).
//!
//! ```sh
//! cargo run -p motor --release --example film -- modelo.glb /tmp/film
//! ```

use motor::{film::render_film, load_glb, Engine};
use std::path::PathBuf;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 3 {
        eprintln!("uso: film <modelo.glb> <pasta> [início] [fim] [largura] [altura]");
        return;
    }
    let model = PathBuf::from(&a[1]);
    let out = PathBuf::from(&a[2]);
    let start: usize = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
    let end: usize = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
    let w: usize = a.get(5).and_then(|s| s.parse().ok()).unwrap_or(1280);
    let h: usize = a.get(6).and_then(|s| s.parse().ok()).unwrap_or(720);
    let mut engine = Engine::new(load_glb(&model));
    let mut last = std::time::Instant::now();
    let total = render_film(&mut engine, &out, w, h, start, end, |f, total| {
        if last.elapsed().as_secs() >= 5 {
            last = std::time::Instant::now();
            println!("quadro {}/{}", f, total);
        }
    })
    .expect("render");
    println!("pronto: {total} quadros em {}", out.display());
}
