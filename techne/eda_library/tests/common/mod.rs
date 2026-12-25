use std::collections::BTreeSet;
use std::path::PathBuf;

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

pub fn decode_rgba(png_bytes: &[u8]) -> Rgba {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().expect("PNG legível");
    let size = reader.output_buffer_size().expect("PNG com tamanho");
    let mut buf = vec![0u8; size];
    let info = reader.next_frame(&mut buf).expect("quadro PNG");
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    let data = &buf[..info.buffer_size()];
    let pixels = match info.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(data.len() / 3 * 4);
            for px in data.chunks_exact(3) {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity(data.len() * 4);
            for &v in data {
                out.extend_from_slice(&[v, v, v, 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity(data.len() / 2 * 4);
            for px in data.chunks_exact(2) {
                out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
            out
        }
        other => panic!("tipo de cor PNG inesperado: {other:?}"),
    };
    Rgba {
        width: info.width,
        height: info.height,
        pixels,
    }
}

pub fn unique_colors(rgba: &Rgba) -> usize {
    let mut set = BTreeSet::new();
    for px in rgba.pixels.chunks_exact(4) {
        set.insert([px[0], px[1], px[2], px[3]]);
    }
    set.len()
}

pub fn assert_valid_png(png: &[u8], width: u32, height: u32) {
    assert!(
        png.starts_with(b"\x89PNG\r\n\x1a\n"),
        "assinatura PNG ausente"
    );
    assert_eq!(
        techne_eda_library::png_dimensions(png),
        Some((width, height))
    );
    let rgba = decode_rgba(png);
    assert_eq!((rgba.width, rgba.height), (width, height));
    assert_eq!(
        rgba.pixels.len(),
        (width * height * 4) as usize,
        "quantidade de pixels inesperada"
    );
    assert!(
        unique_colors(&rgba) > 1,
        "PNG uniforme (imagem em branco ou cor única)"
    );
}
