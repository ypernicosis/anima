//! Test-only helpers for the egui 0.38 pass API.
//!
//! `FullOutput` now owns a `TexturesDelta` that panics when dropped with
//! pending uploads. Tests do not paint, so they clear the deltas and keep
//! the shapes and viewport output.

use eframe::egui;

pub fn run_ui(ctx: &egui::Context, input: egui::RawInput, f: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
    let mut out = ctx.run_ui(input, f);
    out.textures_delta.clear();
    out
}

pub fn run_pass(ctx: &egui::Context, input: egui::RawInput, f: impl FnMut(&egui::Context)) -> egui::FullOutput {
    let mut out = ctx.run_pass(input, f);
    out.textures_delta.clear();
    out
}

/// The old root level entry point, as `App::update` expects it.
pub fn run_root(ctx: &egui::Context, input: egui::RawInput, f: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
    let mut out = ctx.run_ui(input, f);
    out.textures_delta.clear();
    out
}
