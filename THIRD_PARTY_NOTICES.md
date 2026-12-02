# Third-party notices

The shared picture library (`core/src/pictogrep.rs`, `core/src/pinterest.rs`, `src/images_ui.rs`) and the storyboard's graphite pencil and storyboards-folder format (`core/src/board/`, `src/board_ui/`) follow the file formats, naming rules, plugin API, Pinterest reading approach and drawing code of Pictogrep (https://github.com/tiagohierath/pictogrep), reimplemented in Rust. Pictogrep is distributed under the MIT License:

```text
MIT License

Copyright (c) 2026 Tiago Hierath

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

The Clip Studio Paint reader (`core/src/clipstudio.rs`) follows the `.clip` format as worked out by clip_to_psd (https://github.com/dobrokot/clip_to_psd), reimplemented in Rust. clip_to_psd is distributed under the MIT License:

```text
MIT License

Copyright (c) 2024  

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

The built-in Dataview, Templater and Calendar tools (`core/src/dataview/`, `core/src/script/`, `core/src/calendar.rs`, `src/dv.rs`, `src/templater.rs`, `src/daily.rs`) reimplement the query language, script APIs and behaviour of the Dataview (https://github.com/blacksmithgu/obsidian-dataview), Templater (https://github.com/SilentVoid13/Templater) and Calendar (https://github.com/liamcain/obsidian-calendar-plugin) plugins for Obsidian, all distributed under the MIT License, so that notes written for them keep working. No code from those projects is included.

The script engine embeds QuickJS (https://bellard.org/quickjs/, MIT License, Copyright (c) 2017-2021 Fabrice Bellard and Charlie Gordon) through the rquickjs crate (MIT License).

## Portuguese hyphenation patterns

`core/assets/hyph-pt.txt` holds the patterns of `hyph-pt.tex` from the hyph-utf8 package (Copyright (C) 1987, 1994, 1996, 2015 Pedro J. de Rezende, 1996, 2015 J. Joao Dias Almeida, 2024 Leonardo Araujo and Aline Benevides), under the BSD 3-clause licence reproduced at the top of that file.

## Liquid Glass

The Liquid Glass material (`src/wallpaper/glass.rs`) adapts the optics of
[rust-glass](https://github.com/MasterKPG/rust-glass), by Mohammad Amara: the
squircle signed distance, the quarter-circle bevel lens, the chromatic
dispersion that flips on the side facing away from the light, the dark inner
line, the Gaussian specular rim, the brightness range compression and the
tint that follows the backdrop. The egui/glow paint callback, the wallpaper
textures, the material selection and the floating page are Ateliet's.
rust-glass is distributed under the MIT License:

```text
MIT License

Copyright (c) 2026 Mohammad Amara

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

[liquid-rust](https://github.com/al1h3n/liquid-rust) (MIT OR Apache-2.0) is
linked through wgpu 30: its `Renderer`/`Scene` draws the large glass panes in
`src/wallpaper/liquid.rs`, with the OpenGL framebuffer as content. The source
and licenses are kept under `third_party/liquid-rust`.

Anthropic's `theme-examples` (Apache-2.0): the official `halftone-dawn` scene
source and its generated SVGs are included under `third_party/theme-examples`
and `assets/theme-examples`; `src/wallpaper/scene.rs` rasterizes them with
`resvg` for the Alvorada/Crepúsculo em retícula wallpapers.

The study of [Zeron](https://github.com/zeronsh/zeron) (MIT), especially its
`ds/effects.luau` and `ds/wallpaper.luau`, informed the print effects (ordered
dither, ASCII, halftone, scanlines), the window-anchored picture and the
framing dialog; the Rust code here is an independent implementation of those
ideas. Zeron's 14 parallax scenes and their 45 WebP layers are included
unchanged under `assets/zeron/parallax/` (see `third_party/zeron`), and are
composed with per-depth pointer parallax in `src/wallpaper/parallax.rs`. Anthropic's `theme-examples` plugin informed the kinds of scenes (a
pastoral scene with a feathered reading column, printed dunes, a koi pond);
no scene code is copied.

The study of [liquidrune](https://github.com/theatlasteam/liquidrune)
(Snell-law ray table, Schlick Fresnel, 13-tap frost) and
[argui-effects](https://github.com/ExtraBinoss/argui) (seven-channel
dispersion, directional inner rim) informed the light and dispersion choices;
no code from those projects is included.
