//! Validate an AU insert in an actual session render: build a one-track
//! session with a WAV clip, render dry and with the plugin chain, and prove
//! the plugin changed the mix.
//!
//! ```sh
//! cargo run -p techne_core --example session_plugin_probe
//! ```

use techne_core::daw::{plugin, render, session};

fn main() {
    let scan = plugin::scan_all();
    let Some(effect) = scan.plugins.iter().find(|p| p.is_effect() && (p.name.contains("AUDelay") || p.name.contains("AUReverb2") || p.name.contains("AULowpass"))).cloned() else {
        println!("nenhum efeito AU encontrado");
        return;
    };
    println!("efeito: {} · {} · {}", effect.name, effect.format, effect.category);
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("sine.wav");
    let rate = 48000usize;
    let n = rate * 2;
    let mut audio = vec![0.0f32; n * 2];
    for i in 0..n {
        let x = (i as f32 / rate as f32 * 220.0 * std::f32::consts::TAU).sin() * 0.2;
        audio[i * 2] = x;
        audio[i * 2 + 1] = x;
    }
    render::write_wav(&src, &audio, rate as u32, render::Depth::Float32).unwrap();
    let mut dry = session::Session::new("teste", 130.0);
    dry.sample_rate = rate as u32;
    let mut track = session::Track { name: "tom".into(), ..Default::default() };
    track.clips.push(session::Clip::new("sine", "sine.wav", 0.0, 2.0));
    dry.tracks.push(track);
    dry.normalize();
    let opts = render::RenderOptions { start: 0.0, end: Some(2.0), click: false, solo: None, normalize: false, limit: false };
    let (dry_mix, dry_rep) = render::render(d.path(), &dry, &opts, &mut |_| {}).unwrap();
    let mut wet = dry.clone();
    wet.tracks[0].plugins.push(effect.clone());
    let (wet_mix, wet_rep) = render::render(d.path(), &wet, &opts, &mut |_| {}).unwrap();
    let diff = dry_mix.iter().zip(&wet_mix).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    let changed = dry_mix.iter().zip(&wet_mix).filter(|(a, b)| (*a - *b).abs() > 1e-6).count();
    println!("dry: pico {:.5} rms {:.5} · wet: pico {:.5} rms {:.5}", dry_rep.peak, dry_rep.rms, wet_rep.peak, wet_rep.rms);
    println!("amostras diferentes: {} · maior delta: {:.6} · plugins: {} · erros: {:?}", changed, diff, wet_rep.plugins_processed, wet_rep.plugin_errors);
    let out = std::env::temp_dir().join("techne-session-wet.wav");
    let _ = render::write_wav(&out, &wet_mix, rate as u32, render::Depth::Pcm24);
    println!("wet wav: {}", out.display());
    if changed > 0 && wet_rep.plugins_processed == 1 && wet_rep.plugin_errors.is_empty() {
        println!("OK: o insert AU alterou o mix da sessão.");
    } else {
        println!("FALHOU: o insert não alterou o mix como esperado.");
    }
}
