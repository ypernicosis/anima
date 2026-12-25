use std::collections::HashSet;
use std::path::PathBuf;

use kelvin_engine::pcb::board::Board;
use kelvin_engine::pcb::layer::{Lset, EDGE_CUTS};
use kelvin_engine::pcb::parse_board;
use techne_eda_raster::{render_board_cpu, CpuPalette, CpuRenderOptions, CpuRenderOutput};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lm2596-to220-5-buck.kicad_pcb")
}

fn load_fixture() -> Board {
    let text = std::fs::read_to_string(fixture()).expect("ler fixture");
    parse_board(&text).expect("parsear fixture")
}

fn all_mask(board: &Board) -> Lset {
    board.enabled_layers.or(Lset::of(&[EDGE_CUTS]))
}

fn png_dims(png: &[u8]) -> Option<(u32, u32)> {
    if png.len() < 24 || &png[..8] != b"\x89PNG\r\n\x1a\n" || &png[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(png[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(png[20..24].try_into().ok()?);
    Some((w, h))
}

struct Decoded {
    width: u32,
    height: u32,
    color_type: png::ColorType,
    rgba: Vec<u8>,
}

fn decode_png(bytes: &[u8]) -> Decoded {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().expect("cabeçalho PNG");
    let buffer_size = reader.output_buffer_size().expect("tamanho do buffer");
    let mut buf = vec![0u8; buffer_size];
    let info = reader.next_frame(&mut buf).expect("decodificar PNG");
    buf.truncate(info.buffer_size());
    Decoded {
        width: info.width,
        height: info.height,
        color_type: info.color_type,
        rgba: buf,
    }
}

fn render_fixture(board: &Board, mask: Lset, opts: &CpuRenderOptions) -> CpuRenderOutput {
    render_board_cpu(board, mask, opts).expect("renderizar fixture")
}

#[test]
fn renderiza_fixture_em_png_valido_e_nao_uniforme() {
    let board = load_fixture();
    let opts = CpuRenderOptions {
        width: 640,
        height: 480,
        ..CpuRenderOptions::default()
    };
    let out = render_fixture(&board, all_mask(&board), &opts);
    assert_eq!(out.width, 640);
    assert_eq!(out.height, 480);
    assert!(out.png.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(png_dims(&out.png), Some((640, 480)));
    assert!(
        out.png.len() > 5_000,
        "png muito pequeno: {}",
        out.png.len()
    );
    assert!(out.primitives > 100, "primitivas: {}", out.primitives);
    assert!(out.output_px_per_mm > 1.0);
    let w = out.bounds_max_mm[0] - out.bounds_min_mm[0];
    let h = out.bounds_max_mm[1] - out.bounds_min_mm[1];
    assert!((20.0..200.0).contains(&w), "largura inesperada: {w}");
    assert!((20.0..200.0).contains(&h), "altura inesperada: {h}");
    assert!(out.bounds_max_mm[0] > out.bounds_min_mm[0]);
    assert!(out.bounds_max_mm[1] > out.bounds_min_mm[1]);

    let decoded = decode_png(&out.png);
    assert_eq!((decoded.width, decoded.height), (640, 480));
    assert_eq!(decoded.color_type, png::ColorType::Rgba);
    assert_eq!(decoded.rgba.len(), 640 * 480 * 4);

    let mut colors = HashSet::new();
    let mut changed = 0usize;
    let first = &decoded.rgba[0..4];
    for px in decoded.rgba.chunks_exact(4) {
        colors.insert([px[0], px[1], px[2], px[3]]);
        if px != first {
            changed += 1;
        }
    }
    assert!(colors.len() > 8, "poucas cores na imagem: {}", colors.len());
    assert!(changed > 1_000, "imagem quase uniforme: {changed} pixels");
    assert!(
        decoded.rgba.chunks_exact(4).all(|p| p[3] == 255),
        "fundo deveria ser opaco"
    );
}

#[test]
fn render_e_deterministico() {
    let board = load_fixture();
    let opts = CpuRenderOptions {
        width: 480,
        height: 360,
        ..CpuRenderOptions::default()
    };
    let mask = all_mask(&board);
    let a = render_fixture(&board, mask, &opts);
    let b = render_fixture(&board, mask, &opts);
    assert_eq!(a.png, b.png, "render não determinístico");
    assert_eq!(a.primitives, b.primitives);
    assert_eq!(a.output_px_per_mm.to_bits(), b.output_px_per_mm.to_bits());
    assert_eq!(a.bounds_min_mm, b.bounds_min_mm);
    assert_eq!(a.bounds_max_mm, b.bounds_max_mm);
}

#[test]
fn paleta_diferente_muda_bytes_e_nomes() {
    let board = load_fixture();
    let mask = all_mask(&board);
    let base = CpuRenderOptions {
        width: 400,
        height: 300,
        ..CpuRenderOptions::default()
    };
    let kicad = render_fixture(&board, mask, &base);
    for palette in [
        CpuPalette::Kelvin,
        CpuPalette::Porcelain,
        CpuPalette::KicadClassic,
    ] {
        let opts = CpuRenderOptions {
            palette,
            ..base.clone()
        };
        let out = render_fixture(&board, mask, &opts);
        assert_ne!(out.png, kicad.png, "paleta {:?} não mudou o PNG", palette);
        assert_eq!(out.primitives, kicad.primitives);
        assert_eq!(CpuPalette::from_name(palette.name()), Some(palette));
    }
}

#[test]
fn mascara_edge_cuts_muda_bytes_e_primitivas() {
    let board = load_fixture();
    let opts = CpuRenderOptions {
        width: 480,
        height: 360,
        ..CpuRenderOptions::default()
    };
    let all = render_fixture(&board, all_mask(&board), &opts);
    let edges = render_fixture(&board, Lset::of(&[EDGE_CUTS]), &opts);
    assert!(edges.primitives > 0);
    assert!(
        edges.primitives < all.primitives,
        "edges={} all={}",
        edges.primitives,
        all.primitives
    );
    assert_ne!(edges.png, all.png);
    let decoded = decode_png(&edges.png);
    let first = &decoded.rgba[0..4];
    assert!(decoded.rgba.chunks_exact(4).any(|p| p != first));
    let w = edges.bounds_max_mm[0] - edges.bounds_min_mm[0];
    let h = edges.bounds_max_mm[1] - edges.bounds_min_mm[1];
    assert!((20.0..100.0).contains(&w), "largura Edge.Cuts: {w}");
    assert!((20.0..100.0).contains(&h), "altura Edge.Cuts: {h}");
}

#[test]
fn valida_opcoes_e_erros_claros() {
    let board = load_fixture();
    let mask = all_mask(&board);
    let base = CpuRenderOptions {
        width: 320,
        height: 240,
        ..CpuRenderOptions::default()
    };

    for (w, h) in [
        (0, 240),
        (8, 240),
        (15, 240),
        (8193, 240),
        (320, 8),
        (320, 9000),
    ] {
        let opts = CpuRenderOptions {
            width: w,
            height: h,
            ..base.clone()
        };
        let err = render_board_cpu(&board, mask, &opts).unwrap_err();
        assert!(err.contains("dimensões"), "{err}");
    }

    for margin in [-0.01, 0.45, 0.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let opts = CpuRenderOptions {
            margin,
            ..base.clone()
        };
        let err = render_board_cpu(&board, mask, &opts).unwrap_err();
        assert!(err.contains("margem"), "margin={margin}: {err}");
    }

    let zero_margin = CpuRenderOptions {
        width: 200,
        height: 150,
        margin: 0.0,
        ..base.clone()
    };
    assert!(render_board_cpu(&board, mask, &zero_margin).is_ok());

    let err = render_board_cpu(&board, Lset::EMPTY, &base).unwrap_err();
    assert!(err.contains("máscara"), "{err}");

    let empty_board = Board::default();
    let err = render_board_cpu(&empty_board, Lset::of(&[EDGE_CUTS]), &base).unwrap_err();
    assert!(
        err.contains("nenhum conteúdo") || err.contains("não tem itens"),
        "{err}"
    );
}
