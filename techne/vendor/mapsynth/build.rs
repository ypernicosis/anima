//! Compiles every preset in `presets/` into the crate (a few hundred bytes each).
use std::fmt::Write;

fn main() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("presets");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .map(|r| r.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "preset")).collect())
        .unwrap_or_default();
    names.sort();
    let mut src = String::from("/// Every shipped preset: (name, text).\npub const PRESETS: &[(&str, &str)] = &[\n");
    for p in &names {
        println!("cargo:rerun-if-changed={}", p.display());
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
        let _ = writeln!(src, "    ({stem:?}, include_str!({:?})),", p.display().to_string());
    }
    src += "];\n";
    let out = std::path::Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("presets.rs");
    std::fs::write(out, src).expect("write presets.rs");
}
