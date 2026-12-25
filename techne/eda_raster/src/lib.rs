//! Fallback CPU/headless rasterizer for Techne EDA boards.
//!
//! Renders a `Board` with tiny-skia using the Kelvin palettes and layer
//! metadata.  It intentionally avoids GPU/wgpu and `techne_render` so it can
//! run in minimal environments and in tests.

use kelvin_engine::pcb::board::Board;
use kelvin_engine::pcb::board_bbox::document_extents;
use kelvin_engine::pcb::footprint_bbox::{compute_bounding_box, BoardVisibility};
use kelvin_engine::pcb::layer::Lset;
use kelvin_render::pcb::Palette;
use serde::{Deserialize, Serialize};

mod draw;

pub const MIN_SIDE: u32 = 16;
pub const MAX_SIDE: u32 = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CpuPalette {
    Kelvin,
    Porcelain,
    Kicad,
    KicadClassic,
}

impl CpuPalette {
    pub fn from_name(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "kelvin" => Some(CpuPalette::Kelvin),
            "porcelain" | "porcelana" => Some(CpuPalette::Porcelain),
            "kicad" | "ki-cad" => Some(CpuPalette::Kicad),
            "kicad-classic" | "kicadclassic" | "kicad_classic" | "classic" => {
                Some(CpuPalette::KicadClassic)
            }
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            CpuPalette::Kelvin => "kelvin",
            CpuPalette::Porcelain => "porcelain",
            CpuPalette::Kicad => "kicad",
            CpuPalette::KicadClassic => "kicad-classic",
        }
    }

    fn kelvin(self) -> Palette {
        match self {
            CpuPalette::Kelvin => Palette::Kelvin,
            CpuPalette::Porcelain => Palette::Porcelain,
            CpuPalette::Kicad => Palette::KiCad,
            CpuPalette::KicadClassic => Palette::KiCadClassic,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CpuRenderOptions {
    pub width: u32,
    pub height: u32,
    /// Margin as a fraction of the smaller image side (0.06 = 6%).
    pub margin: f64,
    pub palette: CpuPalette,
}

impl Default for CpuRenderOptions {
    fn default() -> Self {
        CpuRenderOptions {
            width: 1600,
            height: 1100,
            margin: 0.06,
            palette: CpuPalette::Kicad,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CpuRenderOutput {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub output_px_per_mm: f64,
    pub bounds_min_mm: [f64; 2],
    pub bounds_max_mm: [f64; 2],
    pub primitives: usize,
}

fn validate_options(opts: &CpuRenderOptions) -> Result<(), String> {
    if !(MIN_SIDE..=MAX_SIDE).contains(&opts.width) || !(MIN_SIDE..=MAX_SIDE).contains(&opts.height)
    {
        return Err(format!(
            "dimensões {}x{} fora do intervalo {MIN_SIDE}..={MAX_SIDE}",
            opts.width, opts.height
        ));
    }
    if !opts.margin.is_finite() || !(0.0..0.45).contains(&opts.margin) {
        return Err(format!("margem {} inválida (use 0.0 a 0.45)", opts.margin));
    }
    Ok(())
}

fn unpremultiply(channel: u8, alpha: u8) -> u8 {
    if alpha == 0 {
        return 0;
    }
    let value = (u32::from(channel) * 255 + u32::from(alpha) / 2) / u32::from(alpha);
    value.min(255) as u8
}

fn encode_png(pixmap: &tiny_skia::Pixmap) -> Result<Vec<u8>, String> {
    let width = pixmap.width();
    let height = pixmap.height();
    let data = pixmap.data();
    let mut rgba = Vec::with_capacity(data.len());
    for px in data.chunks_exact(4) {
        let a = px[3];
        if a == 255 {
            rgba.extend_from_slice(px);
        } else if a == 0 {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            rgba.push(unpremultiply(px[0], a));
            rgba.push(unpremultiply(px[1], a));
            rgba.push(unpremultiply(px[2], a));
            rgba.push(a);
        }
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Balanced);
    encoder.set_filter(png::Filter::Sub);
    let mut writer = encoder
        .write_header()
        .map_err(|e| format!("falha ao escrever cabeçalho PNG: {e}"))?;
    writer
        .write_image_data(&rgba)
        .map_err(|e| format!("falha ao escrever dados PNG: {e}"))?;
    writer
        .finish()
        .map_err(|e| format!("falha ao finalizar PNG: {e}"))?;
    Ok(out)
}

/// Renderiza a placa usando só CPU (tiny-skia), respeitando a máscara de camadas (`mask`).
pub fn render_board_cpu(
    board: &Board,
    mask: Lset,
    opts: &CpuRenderOptions,
) -> Result<CpuRenderOutput, String> {
    validate_options(opts)?;
    if !mask.any() {
        return Err("máscara de camadas vazia: nenhuma camada visível".into());
    }

    let visibility = BoardVisibility {
        visible_layers: mask,
        ..BoardVisibility::default()
    };
    let mut bbox = compute_bounding_box(board, &visibility, false, false);
    if bbox.width() <= 0 && bbox.height() <= 0 {
        bbox = document_extents(board, &visibility);
    }
    if bbox.width() <= 0 && bbox.height() <= 0 {
        return Err("nenhum conteúdo visível nas camadas selecionadas".into());
    }

    let min = bbox.origin();
    let max = bbox.end();
    let margin_px = opts.margin * f64::from(opts.width.min(opts.height));
    let camera = kelvin_render::Camera::fit(min, max, (opts.width, opts.height), margin_px);

    let rendered = draw::rasterize(board, mask, opts, &camera)?;
    if rendered.primitives == 0 {
        return Err(
            "nenhum conteúdo visível nas camadas selecionadas (a placa não tem itens desenháveis)"
                .into(),
        );
    }
    let png = encode_png(&rendered.pixmap)?;
    Ok(CpuRenderOutput {
        png,
        width: opts.width,
        height: opts.height,
        output_px_per_mm: camera.pixels_per_nm * 1e6,
        bounds_min_mm: [f64::from(min.x) / 1e6, f64::from(min.y) / 1e6],
        bounds_max_mm: [f64::from(max.x) / 1e6, f64::from(max.y) / 1e6],
        primitives: rendered.primitives,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paletas_por_nome() {
        assert_eq!(CpuPalette::from_name("kelvin"), Some(CpuPalette::Kelvin));
        assert_eq!(
            CpuPalette::from_name(" Porcelain "),
            Some(CpuPalette::Porcelain)
        );
        assert_eq!(CpuPalette::from_name("KiCad"), Some(CpuPalette::Kicad));
        assert_eq!(
            CpuPalette::from_name("kicad-classic"),
            Some(CpuPalette::KicadClassic)
        );
        assert_eq!(
            CpuPalette::from_name("classic"),
            Some(CpuPalette::KicadClassic)
        );
        assert_eq!(CpuPalette::from_name("nope"), None);
        for p in [
            CpuPalette::Kelvin,
            CpuPalette::Porcelain,
            CpuPalette::Kicad,
            CpuPalette::KicadClassic,
        ] {
            assert_eq!(CpuPalette::from_name(p.name()), Some(p));
        }
    }

    #[test]
    fn opcoes_padrao() {
        let d = CpuRenderOptions::default();
        assert_eq!((d.width, d.height), (1600, 1100));
        assert!((d.margin - 0.06).abs() < 1e-12);
        assert_eq!(d.palette, CpuPalette::Kicad);
    }
}
