//! Baseline de desempenho do motor EDA legado (F0).
//! Rodar com:
//!   cargo test -p techne_core --release --test eda_bench -- --ignored --nocapture

use std::time::Instant;
use techne_core::eda::{DrcRules, Layer, Pcb, Track};

fn synthetic_tracks(n: usize) -> Pcb {
    let mut p = Pcb::new("bench", 1000.0, 1000.0);
    for i in 0..n {
        let row = i / 40;
        let col = i % 40;
        let x = 10.0 + col as f32 * 24.0;
        let y = 10.0 + row as f32 * 2.0;
        let layer = if i % 2 == 0 {
            Layer::Top
        } else {
            Layer::Bottom
        };
        p.tracks.push(Track {
            a: (x, y),
            b: (x + 10.0, y),
            width: 0.25,
            layer,
            net: (i % 16).to_string(),
        });
    }
    p
}

#[test]
#[ignore]
fn baseline_drc_e_ratsnest() {
    let rules = DrcRules::default();
    println!("track_count,drc_ms,ratsnest_ms,issues");
    for n in [100usize, 250, 500, 1000, 2000] {
        let p = synthetic_tracks(n);
        let t0 = Instant::now();
        let report = p.drc_report(&rules);
        let drc_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let t1 = Instant::now();
        let air = p.ratsnest().len();
        let rats_ms = t1.elapsed().as_secs_f64() * 1000.0;
        println!(
            "{n},{drc_ms:.2},{rats_ms:.2},{}{}",
            report.violations.len(),
            if air > 0 {
                format!(" (airwires {air})")
            } else {
                String::new()
            }
        );
    }
}
