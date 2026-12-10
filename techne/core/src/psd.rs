//! Adobe Photoshop `.psd` import: each visible layer becomes a picture in a
//! storyboard, the same way the Clip Studio importer does. The PSD crate
//! handles the Adobe file; this maps its layers to the board model.

use crate::clipstudio;

pub fn document(bytes: &[u8]) -> Result<clipstudio::Document, String> {
    let psd = psd::Psd::from_bytes(bytes).map_err(|e| format!("PSD: {e}"))?;
    let (w, h) = (psd.width(), psd.height());
    let mut layers = Vec::new();
    // The PSD layer list is top-down; the board stores bottom-to-top.
    let list: Vec<&psd::PsdLayer> = psd.layers().iter().collect();
    for layer in list.into_iter().rev() {
        let rgba = layer.rgba();
        if rgba.len() != (w * h * 4) as usize { continue; }
        let Some(img) = image::RgbaImage::from_raw(w, h, rgba) else { continue };
        layers.push(clipstudio::Layer {
            name: layer.name().to_string(),
            folders: Vec::new(),
            visible: layer.visible(),
            opacity: layer.opacity() as f32 / 255.0,
            blend: blend(&format!("{:?}", layer.blend_mode())),
            blend_approx: None,
            clip: layer.is_clipping_mask(),
            kind: "raster",
            x: 0,
            y: 0,
            image: img,
        });
    }
    let preview = psd.rgba();
    let preview = image::RgbaImage::from_raw(w, h, preview).and_then(|img| {
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).ok().map(|_| out.into_inner())
    });
    Ok(clipstudio::Document { width: w, height: h, dpi: 72.0, layers, preview, skipped: Vec::new() })
}

fn blend(m: &str) -> &'static str {
    match m {
        "Multiply" => "multiply",
        "Screen" => "screen",
        "Overlay" => "overlay",
        "Darken" => "darken",
        "Lighten" => "lighten",
        "ColorDodge" => "color-dodge",
        "ColorBurn" => "color-burn",
        "HardLight" => "hard-light",
        "SoftLight" => "soft-light",
        "Difference" => "difference",
        "Exclusion" => "exclusion",
        "LinearDodge" => "lighter",
        _ => "source-over",
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn um_arquivo_que_nao_e_psd_falha_sem_panico() {
        assert!(super::document(b"not a psd").is_err());
    }
}
