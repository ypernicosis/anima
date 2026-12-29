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

The built-in Dataview, Templater and Calendar tools (`core/src/dataview/`, `core/src/script/`, `core/src/calendar.rs`, `src/dv.rs`, `src/templater.rs`, `src/daily.rs`) reimplement the query language, script APIs and behaviour of the Dataview (https://github.com/blacksmithgu/anima-dataview), Templater (https://github.com/SilentVoid13/Templater) and Calendar (https://github.com/liamcain/anima-calendar-plugin) plugins for Anima, all distributed under the MIT License, so that notes written for them keep working. No code from those projects is included.

The audio plugin host (`core/src/daw/plugin.rs`) uses the truce-rack crates (https://github.com/truce-audio/truce-rack, MIT OR Apache-2.0) for VST3 and Audio Unit discovery/processing. The VST3 bindings come from the `vst3` crate (MIT OR Apache-2.0). No Steinberg SDK code is vendored. Audio Unit access uses the `objc2` bindings (MIT OR Apache-2.0).

The script engine embeds QuickJS (https://bellard.org/quickjs/, MIT License, Copyright (c) 2017-2021 Fabrice Bellard and Charlie Gordon) through the rquickjs crate (MIT License).

The procedural PBR material generator **MapSynth** (https://github.com/xirtus/Mapsynth) is vendored under `techne/vendor/mapsynth` at revision `8b407c5f54c63415d3c180255ff3d35b8b10f9b9` and distributed under the Mozilla Public License 2.0 (MPL-2.0). The vendored copy keeps `Cargo.toml`, `build.rs`, `src/`, `presets/`, `fits/`, `LICENSE` and `README.md`; `docs/`, `examples/`, `tests/` and `scripts/` were left out, and `Cargo.toml` was trimmed to drop the references to those omitted examples/tests (the Rust source files themselves are unmodified). The full license text is in `techne/vendor/mapsynth/LICENSE` and at https://mozilla.org/MPL/2.0/. The integration (`techne/core/src/synth.rs` and the mapsynth tab in `techne/src/studios/dev/synth.rs`) uses MapSynth as a library; the `gpu` feature is not enabled.

## Portuguese hyphenation patterns

`core/assets/hyph-pt.txt` holds the patterns of `hyph-pt.tex` from the hyph-utf8 package (Copyright (C) 1987, 1994, 1996, 2015 Pedro J. de Rezende, 1996, 2015 J. Joao Dias Almeida, 2024 Leonardo Araujo and Aline Benevides), under the BSD 3-clause licence reproduced at the top of that file.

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

The cinematica crate (`cinematica/`, procedural city engine) is an independent Rust port inspired by [cinematic-city-blender](https://github.com/0xGoldTooth/cinematic-city-blender) (MIT License, Copyright (c) 2026 the Cinematic City Blender contributors). The preset files `cinematica/exemplos/kit/harbour/{shot,look}.json` and `cinematica/exemplos/kit/village/{shot,look}.json` are unmodified copies of that repository's `examples/` files, included under the MIT License (see `cinematica/exemplos/kit/LEIA-ME.md` for the full notice). The `pessoas` and `veiculos` generators (and the shot/look compatibility API) are original Rust implementations inspired by the repository's `source/assets/people.py`, `vehicles.py` and material palettes; no Python code is copied or executed. The repository's MIT License is reproduced below:

```text
MIT License

Copyright (c) 2026 the Cinematic City Blender contributors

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

## Interfaces studied (behaviour, not code)

The studios follow the interaction grammar of programs the user asked us to
study. Where the reference is permissively licensed, ideas and file formats
were reused with attribution; where it is GPL, only observable behaviour and
layout were studied, and no source line was copied.

| reference | licence | what we studied |
| --- | --- | --- |
| [EffectCraft](https://github.com/storytold/effectcraft) | MIT OR Apache-2.0 | the dock, the timeline, the viewer, the `.ecproj` format; the cinema studio reimplements the workflow in Rust |
| [Godot](https://github.com/godotengine/godot) | MIT | the scene tree, inspector, output and play grammar of the game mode |
| [Blender](https://github.com/blender/blender) | GPL-2.0-or-later | the workspace tabs, object/edit modes and G/R/S grammar; behaviour only |
| [Zed](https://github.com/zed-industries/zed) | GPL-3.0 | the command palette, project tree and editor chrome; behaviour only |
| [KiCad](https://github.com/KiCad/kicad-source-mirror) | GPL-3.0 | the schematic/board tabs, layers and DRC grammar; behaviour only |

EffectCraft's `.ecproj` reader/writer in `core/src/compositor` was written for
this project; the EffectCraft source was used as a reference for the format.


## Techne EDA — base Kelvin (GPL-3.0-or-later)

`vendor/kelvin/` contém código derivado do projeto **Kelvin** (https://github.com/hridaya423/kelvin, workspace 0.2.5, licença GPL-3.0-or-later), por sua vez um port em Rust do **KiCad** 10.0.8 (GPL-3.0-or-later). A licença e o NOTICE originais estão em `vendor/kelvin/LICENSE` e `vendor/kelvin/NOTICE`. Uso pessoal autorizado pelo dono do projeto; qualquer distribuição pública deste workspace derivado deve observar a GPL-3.0. O relatório de pesquisa e o plano de paridade ficam em `docs/PARIDADE_TECHNE_EDA.md` e `docs/pesquisa/eda/`.
