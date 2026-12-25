//! Validação manual do corpus OpenPE (ignorada por padrão).
//!
//! Uso:
//!   OPENPE_EXAMPLES=/caminho/openpe/examples \
//!     cargo test -p techne_eda_library --test openpe -- --ignored --nocapture
//!
//! O caminho padrão é o corpus local de referências usado no desenvolvimento.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use kelvin_engine::sch::parse_symbol_lib;
use techne_eda_library::{
    png_dimensions, render_footprint_file, render_symbol_file, FootprintRenderOptions, LibPalette,
    SymbolRenderOptions, SymbolTheme,
};

fn collect(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, ext, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(ext))
        {
            out.push(path);
        }
    }
}

fn default_openpe_root() -> PathBuf {
    std::env::var_os("OPENPE_EXAMPLES")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(
                "/private/var/folders/ny/bfy2hmm94118mzc2jjsl8b780000gn/T/opencode/refs-techne/openpe/examples",
            )
        })
}

fn report_times(label: &str, times: &[Duration]) {
    if times.is_empty() {
        return;
    }
    let total: Duration = times.iter().sum();
    let min = times.iter().min().copied().unwrap_or_default();
    let max = times.iter().max().copied().unwrap_or_default();
    println!(
        "{label}: {} render(s), total {:.2}s, média {:.1} ms, mín {:.1} ms, máx {:.1} ms",
        times.len(),
        total.as_secs_f64(),
        total.as_secs_f64() * 1000.0 / times.len() as f64,
        min.as_secs_f64() * 1000.0,
        max.as_secs_f64() * 1000.0
    );
}

#[test]
#[ignore = "validação manual do corpus OpenPE; rode com --ignored --nocapture"]
fn valida_corpus_openpe() {
    let root = default_openpe_root();
    let mut mods = Vec::new();
    let mut syms = Vec::new();
    collect(&root, "kicad_mod", &mut mods);
    collect(&root, "kicad_sym", &mut syms);
    mods.sort();
    syms.sort();
    assert!(
        !mods.is_empty() || !syms.is_empty(),
        "corpus OpenPE não encontrado em {} (defina OPENPE_EXAMPLES)",
        root.display()
    );
    println!(
        "OpenPE em {}: {} .kicad_mod, {} .kicad_sym",
        root.display(),
        mods.len(),
        syms.len()
    );

    let fp_opts = FootprintRenderOptions {
        width: 256,
        height: 256,
        palette: LibPalette::Kicad,
    };
    let mut fp_ok = 0usize;
    let mut fp_failures = Vec::new();
    let mut fp_times = Vec::new();
    let mut fp_examples = Vec::new();
    for path in &mods {
        let started = Instant::now();
        match render_footprint_file(path, &fp_opts) {
            Ok(out) => {
                let elapsed = started.elapsed();
                if png_dimensions(&out.png) != Some((256, 256))
                    || out.meta.png_bytes != out.png.len()
                {
                    fp_failures.push(format!("{}: PNG/metadados inconsistentes", path.display()));
                    continue;
                }
                fp_ok += 1;
                fp_times.push(elapsed);
                if fp_examples.len() < 3 {
                    fp_examples.push(format!(
                        "{} ({} pads, {} desenhos, {} primitivas, {:.1} ms)",
                        path.strip_prefix(&root).unwrap_or(path).display(),
                        out.meta.pads,
                        out.meta.drawings,
                        out.meta.primitives,
                        out.meta.elapsed_ms
                    ));
                }
            }
            Err(e) => fp_failures.push(format!("{}: {e}", path.display())),
        }
    }
    println!(
        "\nPegadas .kicad_mod: {}/{} renderizaram sem falha",
        fp_ok,
        mods.len()
    );
    report_times("Pegadas", &fp_times);
    for ex in &fp_examples {
        println!("  exemplo: {ex}");
    }
    for failure in fp_failures.iter().take(20) {
        println!("  FALHA: {failure}");
    }
    if fp_failures.len() > 20 {
        println!("  ... e mais {} falha(s)", fp_failures.len() - 20);
    }

    let sym_opts = SymbolRenderOptions {
        width: 256,
        height: 256,
        symbol: None,
        unit: 1,
        body_style: 1,
        theme: SymbolTheme::Kicad,
    };
    let mut sym_files_ok = 0usize;
    let mut sym_files_failed = Vec::new();
    let mut sym_render_ok = 0usize;
    let mut sym_render_total = 0usize;
    let mut sym_failures = Vec::new();
    let mut sym_times = Vec::new();
    let mut sym_examples = Vec::new();
    for path in &syms {
        let text = fs::read_to_string(path).unwrap_or_default();
        let lib = match parse_symbol_lib(&text) {
            Ok(lib) => lib,
            Err(e) => {
                sym_files_failed.push(format!("{}: parse: {e}", path.display()));
                continue;
            }
        };
        let names: Vec<String> = lib.symbols.iter().map(|s| s.name.clone()).collect();
        if names.is_empty() {
            sym_files_failed.push(format!("{}: sem símbolos", path.display()));
            continue;
        }
        let mut all_ok = true;
        for name in &names {
            sym_render_total += 1;
            let started = Instant::now();
            let opts = SymbolRenderOptions {
                symbol: Some(name.clone()),
                ..sym_opts.clone()
            };
            match render_symbol_file(path, &opts) {
                Ok(out) => {
                    let elapsed = started.elapsed();
                    if png_dimensions(&out.png) != Some((256, 256))
                        || out.meta.png_bytes != out.png.len()
                    {
                        all_ok = false;
                        sym_failures.push(format!(
                            "{} [{name}]: PNG/metadados inconsistentes",
                            path.display()
                        ));
                        continue;
                    }
                    sym_render_ok += 1;
                    sym_times.push(elapsed);
                    if sym_examples.len() < 3 {
                        sym_examples.push(format!(
                            "{} [{name}] ({} pinos, {} desenhos, {} primitivas, {:.1} ms)",
                            path.strip_prefix(&root).unwrap_or(path).display(),
                            out.meta.pins,
                            out.meta.drawings,
                            out.meta.primitives,
                            out.meta.elapsed_ms
                        ));
                    }
                }
                Err(e) => {
                    all_ok = false;
                    sym_failures.push(format!("{} [{name}]: {e}", path.display()));
                }
            }
        }
        if all_ok {
            sym_files_ok += 1;
        } else {
            sym_files_failed.push(format!(
                "{}: nem todos os símbolos renderizaram",
                path.display()
            ));
        }
    }
    println!(
        "\nBibliotecas .kicad_sym: {}/{} com todos os símbolos renderizados; símbolos: {}/{} renderizaram sem falha",
        sym_files_ok,
        syms.len(),
        sym_render_ok,
        sym_render_total
    );
    report_times("Símbolos", &sym_times);
    for ex in &sym_examples {
        println!("  exemplo: {ex}");
    }
    for failure in sym_failures.iter().take(30) {
        println!("  FALHA: {failure}");
    }
    if sym_failures.len() > 30 {
        println!("  ... e mais {} falha(s)", sym_failures.len() - 30);
    }
    for failure in &sym_files_failed {
        println!("  ARQUIVO: {failure}");
    }

    assert!(fp_ok > 0, "nenhuma pegada renderizou");
    assert!(sym_render_ok > 0, "nenhum símbolo renderizou");
    // Falhas conhecidas, se houver, devem ser minoria no corpus.
    assert!(
        fp_ok * 10 >= mods.len() * 9,
        "mais de 10% das pegadas falharam: {}/{}",
        fp_failures.len(),
        mods.len()
    );
    assert!(
        sym_render_ok * 10 >= sym_render_total * 9,
        "mais de 10% dos símbolos falharam: {}/{}",
        sym_failures.len(),
        sym_render_total
    );
}
