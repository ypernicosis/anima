//! One still from the engine, for looking at the fog without rendering a film.
//!
//! ```sh
//! cargo run -p motor --release --example still -- modelo.glb /tmp/x.png 0 4.0
//! ```

use motor::{load_glb, Compose, Engine};
use std::path::PathBuf;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 5 {
        eprintln!(
            "uso: still <modelo.glb> <saida.png> <cena> <segundos> [largura] [altura] [split]"
        );
        return;
    }
    let model = PathBuf::from(&a[1]);
    let out = PathBuf::from(&a[2]);
    let scene: usize = a[3].parse().unwrap_or(0);
    let secs: f32 = a[4].parse().unwrap_or(4.0);
    let w: usize = a.get(5).and_then(|s| s.parse().ok()).unwrap_or(960);
    let h: usize = a.get(6).and_then(|s| s.parse().ok()).unwrap_or(540);
    let split = a.get(7).map(|s| s != "0").unwrap_or(true);

    let mut engine = Engine::new(load_glb(&model));
    engine.char_height = 1.32;
    engine.set_scene(scene);
    let steps = (secs * 60.0) as usize;
    for _ in 0..steps {
        engine.update(1.0 / 60.0);
    }
    let mx = engine.fluid[0].d.iter().cloned().fold(0.0f32, f32::max);
    let mean = engine.fluid[0].d.iter().sum::<f32>() / engine.fluid[0].d.len() as f32;
    eprintln!("campo: max {:.3} média {:.3}", mx, mean);
    let t1 = std::time::Instant::now();
    let mut probe = motor::volume::Volume::new();
    probe.build(
        &engine.scenes[engine.scene].look,
        &engine.fluid[0],
        engine.time,
        None,
    );
    eprintln!("volume: {:.1} ms", t1.elapsed().as_secs_f64() * 1000.0);
    let t0 = std::time::Instant::now();
    let frame = engine.frame(
        w,
        h,
        &Compose {
            split,
            labels: true,
            exposure: 1.0,
        },
    );
    eprintln!("quadro em {:.1} ms", t0.elapsed().as_secs_f64() * 1000.0);
    // PPM then the `image` crate is not needed: write PNG via ppm + ffmpeg is overkill,
    // so write a PPM next to the requested name.
    let ppm = out.with_extension("ppm");
    frame.write_ppm(&ppm).ok();
    println!("{} ({}x{})", ppm.display(), w, h);
}
