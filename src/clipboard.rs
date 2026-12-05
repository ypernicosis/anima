//! The system clipboard for images.
//!
//! Text goes through egui's `TextEdit`, which talks to `egui-winit` and needs
//! the `clipboard` feature of `eframe` (see `Cargo.toml`). Images take a
//! different route: egui 0.38 reports a copied image as
//! [`egui::Event::PasteImage`], and the app saves it as an attachment. Older
//! integrations only report an empty paste, so the system clipboard is read
//! directly as a fallback.

use eframe::egui;

/// The image being pasted in this frame, encoded as a PNG with straight alpha,
/// or `None` when the paste is text (or there is nothing to paste).
pub fn pasted_image_png(ctx: &egui::Context) -> Option<Vec<u8>> {
    let from_event = ctx.input(|i| {
        i.events.iter().find_map(|event| match event {
            egui::Event::PasteImage(image) => Some(png_from_color_image(image)),
            _ => None,
        })
    });
    if from_event.is_some() {
        return from_event;
    }

    // A paste key/empty paste only reaches this point when the integration did
    // not turn it into `PasteImage`. Read the system clipboard as a fallback.
    let wants_image = ctx.input(|i| {
        i.events.iter().any(|event| match event {
            egui::Event::Paste(text) => text.is_empty(),
            egui::Event::Key { key: egui::Key::V, pressed: true, modifiers, .. } => modifiers.command,
            _ => false,
        })
    });
    if !wants_image {
        return None;
    }
    let mut clipboard = arboard::Clipboard::new().ok()?;
    // Text wins: let egui's TextEdit insert it.
    if clipboard.get_text().is_ok_and(|text| !text.is_empty()) {
        return None;
    }
    let image = clipboard.get_image().ok()?;
    Some(ateliet_core::board::tile::encode_png(&image.bytes, image.width as u32, image.height as u32))
}

/// Encode an egui image as a PNG. `ColorImage` stores premultiplied colors;
/// the PNG encoder and the rest of the app expect straight alpha.
pub fn png_from_color_image(image: &egui::ColorImage) -> Vec<u8> {
    let [width, height] = image.resolution();
    let mut rgba = Vec::with_capacity(width * height * 4);
    for pixel in image.pixels() {
        rgba.extend_from_slice(&pixel.to_srgba_unmultiplied());
    }
    ateliet_core::board::tile::encode_png(&rgba, width as u32, height as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn red_green() -> egui::ColorImage {
        egui::ColorImage::new(
            [2, 1],
            vec![egui::Color32::from_rgb(255, 0, 0), egui::Color32::from_rgb(0, 255, 0)],
        )
    }

    #[test]
    fn color_image_becomes_rgba_png() {
        let png = png_from_color_image(&red_green());
        let decoded = image::load_from_memory(&png).expect("PNG").to_rgba8();
        assert_eq!(decoded.dimensions(), (2, 1));
        assert_eq!(decoded.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(decoded.get_pixel(1, 0).0, [0, 255, 0, 255]);
    }

    #[test]
    fn paste_image_event_is_encoded() {
        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        input.events.push(egui::Event::PasteImage(std::sync::Arc::new(red_green())));
        let mut png = None;
        let _ = crate::testutil::run_pass(&ctx, input, |ctx| png = pasted_image_png(ctx));
        let png = png.expect("the event must produce a PNG");
        let decoded = image::load_from_memory(&png).expect("PNG").to_rgba8();
        assert_eq!(decoded.dimensions(), (2, 1));
    }

    #[test]
    fn text_paste_is_left_to_the_text_editor() {
        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        input.events.push(egui::Event::Paste("texto".into()));
        let mut png = None;
        let _ = crate::testutil::run_pass(&ctx, input, |ctx| png = pasted_image_png(ctx));
        assert!(png.is_none());
    }
}
