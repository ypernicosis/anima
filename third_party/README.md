# Third-party sources used by the wallpaper and glass

These folders hold the upstream files this implementation is built from.
Ateliet is an eframe app: since the 0.38 migration it runs on **wgpu 30**, and
`liquid-rust` is a real dependency (`liquid-rust 0.2.6` + `wgpu 30`) rendered
through an `egui_wgpu` paint callback. `rust-glass` is not a crate — the
vendored files are its WGSL material sources and `material.rs` — so it cannot
be linked as a library; its material model is the reference for the glass that
`liquid-rust` now renders. The print effects in `src/wallpaper/effects.rs` are
ports of Zeron's recipes.

## zeron (`zeronsh/zeron`, MIT)

- `third_party/zeron/effects.luau` — the print effects (ordered dither, ASCII,
  halftone, scanlines) and the window-anchored wallpaper/framing code.
- `third_party/zeron/parallax-scenes.luau` — the scene list and layer names.
- `assets/zeron/parallax/<scene>/*.webp` — Zeron's own parallax art (45 layers,
  14 scenes), copied unchanged. `src/wallpaper/parallax.rs` composes them with
  per-depth pointer parallax and they feed the wallpaper picker
  (`Crepúsculo`, `Farol`, `Aurora do Zeron`, etc.).
- License: `third_party/zeron/LICENSE`.

## rust-glass (`MasterKPG/rust-glass`, Apache-2.0 OR MIT)

- `third_party/rust-glass/glass.wgsl`, `common.wgsl`, `material.rs` — the
  reference for the squircle SDF, bevel, lens, dispersion, rim, shadow and the
  presets (`REGULAR`, `CLEAR`, `THICK`, `LENS`, `BLOB`).
- **Why it is not a dependency:** rust-glass is a full wgpu UI framework, not a
  library crate with a stable API, and the vendored subset has no `Cargo.toml`
  or public entry point. Linking it would replace egui rather than add a
  material. Its shader is WGSL written for another pipeline layout; the app
  gets the same material from `liquid-rust`, which is a crate designed to be
  embedded and already implements the frosted-glass compositor.
- License: `third_party/rust-glass/LICENSE-APACHE`.

## liquid-rust (`al1h3n/liquid-rust`, MIT OR Apache-2.0)

- `third_party/liquid-rust/` holds the upstream source and shaders.
- **It is linked and used at runtime**: `Cargo.toml` depends on
  `liquid-rust 0.2.6` and `wgpu 30`. `src/wallpaper/liquid.rs` hands the
  wallpaper and every panel to `liquid_rust::Renderer::render_many_tinted`:
  one `Scene` with a `Container` and all panes, one blur pyramid, one
  composite. `src/wallpaper/wgpu_glass.rs` runs that composite in the
  `egui_wgpu::CallbackTrait::prepare` of the first panel of the frame, uploads
  it once to a texture on egui's device, and `paint` samples it. There is no
  OpenGL bridge and no per-panel readback; the scene is rebuilt only when the
  wallpaper or the panel set changes.
- License: `third_party/liquid-rust/LICENSE-MIT` / `LICENSE-APACHE`.

## Anthropic `theme-examples`

The composition of the Condado scenes (art on the side margins, a feathered
reading column, floating glass pills) and printed scenes (dither dunes,
halftone dawn) are informed by the official Claude Desktop theme examples.
The official **Halftone Dawn/Dusk** SVG was vendored in
`assets/theme-examples/` (`third_party/theme-examples`) and is rasterized with
`resvg`; it is static, so the plugin's CSS animations are not reproduced. The
other scenes are drawn natively in `src/wallpaper/scene.rs`.
