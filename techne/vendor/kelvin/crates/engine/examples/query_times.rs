use std::time::Instant;

fn main() {
    let path = std::env::args().nth(1).expect("a project");
    let engine = kelvin_engine::core::Engine::open(std::path::Path::new(&path)).expect("opens");
    for _ in 0..3 {
        for name in ["summary", "layers", "nets", "components"] {
            let started = Instant::now();
            let value = engine.query(name, &serde_json::json!({})).expect("answers");
            println!("{name}: {:.2} ms ({} bytes)", started.elapsed().as_secs_f64() * 1000.0, value.to_string().len());
        }
    }
}
