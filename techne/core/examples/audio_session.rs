//! Import a folder of stems, print what the engine read, and optionally save
//! the session and render a reference mix.
//!
//! ```sh
//! cargo run -p techne_core --example audio_session -- "/path/to/beat" --save
//! cargo run -p techne_core --example audio_session -- "/path/to/beat" --render /tmp/mix.wav
//! ```

use std::path::{Path, PathBuf};
use techne_core::daw::{import_folder, meta, render, session};

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(folder) = args.next() else {
        eprintln!("uso: audio_session <pasta> [--save [arquivo]] [--render <mix.wav>]");
        std::process::exit(2);
    };
    let folder = PathBuf::from(folder);
    let mut save = false;
    let mut save_to: Option<PathBuf> = None;
    let mut render_to: Option<PathBuf> = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--save" => save = true,
            "--render" => render_to = args.next().map(PathBuf::from),
            other if save && !other.starts_with("--") => save_to = Some(PathBuf::from(other)),
            _ => {}
        }
    }
    let t0 = std::time::Instant::now();
    let imported = match import_folder(&folder) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("erro: {e}");
            std::process::exit(1);
        }
    };
    let s = &imported.session;
    println!("sessão: {}", s.name);
    println!("base: {}", imported.base.display());
    println!("{} · {} · {} marcadores · {:.3}s", imported.note, format!("{:.0} BPM", s.bpm), s.markers.len(), s.end_time());
    for (i, t) in s.tracks.iter().enumerate() {
        let c = &t.clips[0];
        let p = s.resolve(&imported.base, &c.source);
        let info = meta::probe(&p);
        println!(
            "  {:02} {:<14} {:<32} {}",
            i + 1,
            t.name,
            c.source,
            info.map(|m| format!("{} · {} · {} amostras", m.format_label(), m.frame_text(), m.frames)).unwrap_or_else(|| "sem metadados".into())
        );
    }
    println!("import em {:.0} ms", t0.elapsed().as_secs_f64() * 1000.0);

    if save {
        let path = save_to.unwrap_or_else(|| imported.folder.join(format!("{}.taudio", s.name)));
        let mut content = serde_json::to_value(s).unwrap_or_default();
        let base_rel = session::relative_from(path.parent().unwrap_or(Path::new(".")), &imported.base);
        content["base"] = serde_json::json!(base_rel);
        let pkg = techne_core::native::Package::new(techne_core::native::Kind::Audio, &s.name, content);
        match pkg.save(&path) {
            Ok(()) => println!("sessão salva em {}", path.display()),
            Err(e) => eprintln!("não salvei: {e}"),
        }
    }

    if let Some(out) = render_to {
        let opts = render::RenderOptions { start: 0.0, end: None, click: false, solo: None, normalize: true, limit: false };
        let t = std::time::Instant::now();
        let mut last = 0.0;
        let (mix, rep) = match render::render(&imported.base, s, &opts, &mut |p| {
            if p - last > 0.1 {
                last = p;
                eprint!("\rrenderizando {:.0}%", p * 100.0);
            }
        }) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("\nerro: {e}");
                std::process::exit(1);
            }
        };
        eprintln!("\rrenderizando 100%");
        match render::write_wav(&out, &mix, s.sample_rate, render::Depth::Pcm24) {
            Ok(()) => println!(
                "mix: {} · {:.3}s · pico {:.2} dBFS · RMS {:.2} dBFS · {} clipes · {} ms",
                out.display(),
                rep.frames as f64 / rep.sample_rate as f64,
                rep.peak_db(),
                rep.rms_db(),
                rep.clips_rendered,
                t.elapsed().as_secs_f64() * 1000.0
            ),
            Err(e) => eprintln!("não escrevi o mix: {e}"),
        }
        for e in rep.errors {
            eprintln!("  aviso: {e}");
        }
    }
}
