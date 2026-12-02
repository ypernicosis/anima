# Third-party sources used by the wallpaper and glass

These folders hold the upstream files this implementation is built from. They
are not separate crates: the app is an egui/glow window, and the Liquid Glass
projects below are standalone wgpu 30 applications, which cannot be linked into
eframe 0.31's wgpu 24 renderer. Their shaders, materials and art are vendored
here as the source of truth, and the GLSL in `src/wallpaper/glass.rs` and the
effect recipes in `src/wallpaper/effects.rs` are direct ports of them.

## zeron (`zeronsh/zeron`, MIT)

- `third_party/zeron/effects.luau` — the print effects (ordered dither, ASCII,
  halftone, scanlines) and the window-anchored wallpaper/framing code.
- `third_party/zeron/parallax-scenes.luau` — the scene list and layer names.
- `assets/zeron/parallax/<scene>/*.webp` — Zeron's own parallax art (45 layers,
  14 scenes), copied unchanged. `src/wallpaper/parallax.rs` composes them with
  per-depth pointer parallax and vendored them into the app's wallpaper picker
  (`Crepúsculo`, `Farol`, `Aurora do Zeron`, etc.).
- License: `third_party/zeron/LICENSE`.

## rust-glass (`MasterKPG/rust-glass`, Apache-2.0 OR MIT)

- `third_party/rust-glass/glass.wgsl`, `common.wgsl`, `material.rs` — the
  reference for the squircle SDF, bevel, lens, dispersion, rim, shadow, presets
  (`REGULAR`, `CLEAR`, `THICK`, `LENS`, `BLOB`) and the `Material` units.
- `src/wallpaper/glass.rs` is the GLSL 150 port used by the egui paint
  callback; it now captures the real framebuffer backdrop and builds a mip
  chain, so the glass refracts the app's own text and panels (the multi-pass
  idea of rust-glass).
- License: `third_party/rust-glass/LICENSE-APACHE`.

## liquid-rust (`al1h3n/liquid-rust`, MIT OR Apache-2.0)

- `third_party/liquid-rust/` holds the upstream source and shaders.
- **It is linked and used at runtime**: `Cargo.toml` depends on
  `liquid-rust 0.2.6` and `wgpu 30`. `src/wallpaper/liquid.rs` captures the
  OpenGL framebuffer behind each large pane, hands it to
  `liquid_rust::Renderer::render` with a one-element `Scene`, reads the
  composite back and blits it to OpenGL. Every glass pane — page, bars,
  tabs, status, dialogs — goes through the library; the GLSL shader is only
  a fallback if no wgpu adapter exists.
- License: `third_party/liquid-rust/LICENSE-MIT` / `LICENSE-APACHE`.

## Anthropic `theme-examples`

The composition of the Condado scenes (art on the side margins, a feathered
reading column, floating glass pills) and printed scenes (dither dunes,
halftone dawn) are informed by the official Claude Desktop theme examples.
Their TypeScript/SVG scenes are not copied; `src/wallpaper/scene.rs` draws the
scenes natively.
