use std::path::{Path, PathBuf};

use kelvin_engine::pcb::layer::{Lset, EDGE_CUTS};
use kelvin_engine::pcb::parse_board;
use techne_eda_raster::{render_board_cpu, CpuRenderOptions};

const OPENPE_EXAMPLES: &str =
    "/private/var/folders/ny/bfy2hmm94118mzc2jjsl8b780000gn/T/opencode/refs-techne/openpe/examples";

fn find_boards(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            find_boards(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("kicad_pcb") {
            out.push(path);
        }
    }
}

#[test]
fn renderiza_placas_openpe_quando_disponiveis() {
    let root = Path::new(OPENPE_EXAMPLES);
    if !root.is_dir() {
        eprintln!(
            "exemplos OpenPE ausentes em {}; teste pulado",
            root.display()
        );
        return;
    }
    let mut boards = Vec::new();
    find_boards(root, &mut boards);
    boards.sort();
    assert!(!boards.is_empty(), "nenhuma placa OpenPE encontrada");

    let opts = CpuRenderOptions {
        width: 480,
        height: 360,
        ..CpuRenderOptions::default()
    };
    let mut rendered = 0usize;
    for path in boards {
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("ler {}: {e}", path.display()));
        let board =
            parse_board(&text).unwrap_or_else(|e| panic!("parsear {}: {e}", path.display()));
        let mask = board.enabled_layers.or(Lset::of(&[EDGE_CUTS]));
        let out = render_board_cpu(&board, mask, &opts)
            .unwrap_or_else(|e| panic!("renderizar {}: {e}", path.display()));
        assert_eq!(out.width, 480);
        assert_eq!(out.height, 360);
        assert!(out.png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(out.png.len() > 1_000);
        assert!(out.primitives > 0);
        assert!(out.output_px_per_mm > 0.0);
        let w = out.bounds_max_mm[0] - out.bounds_min_mm[0];
        let h = out.bounds_max_mm[1] - out.bounds_min_mm[1];
        assert!(w > 1.0 && h > 1.0, "{}: bounds {w}x{h}mm", path.display());
        eprintln!(
            "{}: {} primitivas, {} bytes PNG, {:.2}x{:.2} mm",
            path.file_name().and_then(|n| n.to_str()).unwrap_or("?"),
            out.primitives,
            out.png.len(),
            w,
            h
        );
        rendered += 1;
    }
    assert!(rendered > 0);
}
