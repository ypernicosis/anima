//! Verify the plugin host: scan AU/VST3, find the FL Studio AU, and push a
//! sine through a real system effect via the same chain the renderer uses.
//!
//! ```sh
//! cargo run -p techne_core --example plugin_probe
//! cargo run -p techne_core --example plugin_probe -- --scan-only
//! ```

use techne_core::daw::plugin;

fn main() {
    let scan_only = std::env::args().any(|a| a == "--scan-only");
    let report = plugin::scan_all();
    println!("AU: {} · VST3: {} · total: {}", report.au, report.vst3, report.plugins.len());
    if report.fl_installed {
        println!("FL Studio: {} plugins Fruity nativos detectados (não são VST/AU)", report.fl_native.len());
    } else {
        println!("FL Studio: não encontrado");
    }
    for p in &report.plugins {
        if p.is_fl_studio() {
            println!("  FL Studio plugin: {} · {} · {} · {}", p.name, p.vendor, p.format, p.category);
        }
    }
    for e in &report.errors {
        println!("  aviso: {e}");
    }
    if scan_only {
        return;
    }
    let Some(effect) = report.plugins.iter().find(|p| {
        p.is_effect()
            && (p.name.to_lowercase().contains("dynamicsprocessor")
                || p.name.to_lowercase().contains("lowpass")
                || p.name.to_lowercase().contains("reverb")
                || p.name.to_lowercase().contains("delay"))
    }) else {
        println!("nenhum efeito AU/VST3 disponível para o teste de processamento");
        return;
    };
    println!("\nprocessando com {} ({}, {})", effect.name, effect.format, effect.category);
    let rate = 48000usize;
    let n = rate;
    let mut audio = vec![0.0f32; n * 2];
    for i in 0..n {
        let x = (i as f32 / rate as f32 * 440.0 * std::f32::consts::TAU).sin() * 0.2;
        audio[i * 2] = x;
        audio[i * 2 + 1] = x;
    }
    let rms = |s: &[f32]| (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
    let before = rms(&audio);
    let report = plugin::process_chain(&mut audio, rate as u32, 130.0, (4, 4), std::slice::from_ref(effect));
    let after = rms(&audio);
    println!("plugins processados: {:?}", report.processed);
    println!("erros: {:?}", report.errors);
    println!("RMS antes {before:.5} · depois {after:.5} · pico depois {:.5}", audio.iter().fold(0.0f32, |m, v| m.max(v.abs())));
    match plugin::parameters(effect) {
        Ok(params) => {
            println!("parâmetros: {}", params.len());
            for p in params.iter().take(5) {
                println!("  {} = {:.3} {}", p.name, p.value, p.unit);
            }
        }
        Err(e) => println!("parâmetros: {e}"),
    }
}
