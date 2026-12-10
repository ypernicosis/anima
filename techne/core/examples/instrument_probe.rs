//! Verify an instrument track: an AU instrument receives MIDI notes through
//! the session renderer (the same path the app uses for a VST3i / FL Studio AU).
//!
//! ```sh
//! cargo run -p techne_core --example instrument_probe
//! ```

use techne_core::daw::{plugin, render, session};

fn main() {
    let scan = plugin::scan_all();
    let target = std::env::args().any(|a| a == "--fl")
        .then(|| scan.plugins.iter().find(|p| p.is_fl_studio()).cloned())
        .flatten()
        .or_else(|| scan.plugins.iter().find(|p| p.category == "instrument" && (p.name.contains("DLSMusicDevice") || p.name.contains("AUMIDISynth"))).cloned());
    let Some(inst) = target else {
        println!("nenhum instrumento AU de teste encontrado");
        return;
    };
    println!("instrumento: {} · {} · {}", inst.name, inst.format, inst.category);
    let mut sess = session::Session::new("instrumento", 120.0);
    sess.sample_rate = 48000;
    let notes = vec![
        session::MidiNote { start: 0.1, duration: 0.4, key: 60, velocity: 100 },
        session::MidiNote { start: 0.6, duration: 0.4, key: 64, velocity: 100 },
        session::MidiNote { start: 1.1, duration: 0.5, key: 67, velocity: 110 },
    ];
    let track = session::Track { name: "instrumento".into(), instrument: Some(inst), midi: notes, ..Default::default() };
    sess.tracks.push(track);
    sess.normalize();
    let opts = render::RenderOptions { start: 0.0, end: Some(2.0), click: false, solo: None, normalize: false, limit: false };
    let (mix, rep) = match render::render(std::path::Path::new("."), &sess, &opts, &mut |_| {}) {
        Ok(x) => x,
        Err(e) => {
            println!("erro: {e}");
            return;
        }
    };
    let rms = rep.rms;
    let peak = rep.peak;
    println!("plugins processados: {}", rep.plugins_processed);
    println!("erros: {:?}", rep.plugin_errors);
    println!("mix: {} frames · pico {:.5} · RMS {:.5}", mix.len() / 2, peak, rms);
    let out = std::env::temp_dir().join("techne-instrument-probe.wav");
    let _ = render::write_wav(&out, &mix, 48000, render::Depth::Pcm24);
    println!("wav: {}", out.display());
    if peak < 1e-5 {
        println!("ATENÇÃO: o instrumento não produziu áudio (notas não roteadas ou projeto vazio).");
    } else {
        println!("OK: as notas MIDI chegaram ao instrumento e geraram áudio.");
    }
}
