# Third-party sources used by the wallpaper

These folders hold the upstream files this implementation is built from.
Ateliet is an eframe app: it runs on **wgpu 30**, and the wallpaper is drawn
as a texture under flat paper panels. The print effects in
`src/wallpaper/effects.rs` are ports of Zeron's recipes.

## zeron (`zeronsh/zeron`, MIT)

- `third_party/zeron/effects.luau` — the print effects (ordered dither, ASCII,
  halftone, scanlines) and the window-anchored wallpaper/framing code.
- `third_party/zeron/parallax-scenes.luau` — the scene list and layer names.
- `assets/zeron/parallax/<scene>/*.webp` — Zeron's own parallax art (45 layers,
  14 scenes), copied unchanged. `src/wallpaper/parallax.rs` composes them with
  per-depth pointer parallax and they feed the wallpaper picker
  (`Crepúsculo`, `Farol`, `Aurora do Zeron`, etc.).
- License: `third_party/zeron/LICENSE`.

## Anthropic `theme-examples`

The composition of the Condado scenes (art on the side margins, a reading
column) and printed scenes (dither dunes, halftone dawn) are informed by the
official Claude Desktop theme examples. The official **Halftone Dawn/Dusk**
SVG was vendored in `assets/theme-examples/` (`third_party/theme-examples`) and
is rasterized with `resvg`; it is static, so the plugin's CSS animations are
not reproduced. The other scenes are drawn natively in
`src/wallpaper/scene.rs`.
