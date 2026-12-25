# Techne EDA — arquitetura atual e plano de paridade (KiCad 10, Kelvin, Backplane, OpenPE)

> **âmbito:** análise somente-leitura de `/Users/omena/anima/techne` (working tree em `2026-12-25`, Rust 1.100.1, macOS arm64). Nenhum arquivo do `techne` foi editado; este relatório é o único artefato gravado.
>
> **fotografia:** o working tree está **sujo**: `git diff --stat` nos arquivos do PCB mostra **+6.221 / −546 linhas em 9 arquivos** (`Cargo.toml`, `core/src/eda.rs`, `core/src/eda/{checks,fab,kicad}.rs`, `docs/PCB.md`, `src/studios/{chrome,dev}.rs`, `src/studios/dev/pcb_ui.rs`) sobre o HEAD `38c4cc8`. Ou seja, a “fase 2/P1” descrita em `docs/PCB.md` §7 está implementada no working tree, ainda não commitada; os números abaixo são do working tree atual, não dos commits.
>
> **provas executadas nesta análise (offline, com sucesso):**
> - `cargo test -p techne_core --lib --offline eda::` → **76 passed, 0 failed**, 0,69 s (549 filtrados; a lib do core tem 625 testes).
> - `cargo test -p techne --bin techne --offline pcb_ui` → **17 passed, 0 failed**, 0,76 s (362 filtrados; o binário tem 379 testes; a compilação levou 7m45s com cache parcial).
> - `kicad-cli` **não está instalado**; o corpus KiCad **não está baixado** em `/tmp/techne-pcb-corpus`; o teste de corpus é opcional e não rodou.
> - `Cargo.lock`: **729 pacotes**; cache local `~/.cargo/registry/cache` com **487 `.crate`**.

---

## 1. Estrutura do workspace `techne`

### 1.1 Workspace e crates

`techne/Cargo.toml` é um **workspace aninhado dentro do monorepo `anima`** (o workspace pai `/Users/omena/anima/Cargo.toml` tem `anima-core`, `anima`, `anima-clean`; o techne tem lock e target próprios e depende de `../crates/anima-core` por path).

```toml
[workspace]
members = [".", "core", "motor", "cinematica", "godot"]
exclude  = ["character-cli", "character-test"]
```

| crate (path) | papel | linhas / observação |
| --- | --- | ---: |
| `techne` (`.`, bin `techne`) | app desktop: hub dos 5 estúdios (letter, visual, cinema, audio, dev); dev studio contém Engine, IDE e Techne EDA | `src/` ~115k linhas (o EDA é ~14k em `dev*`) |
| `techne_core` (`core`) | “tudo que não depende da janela”: vault, markdown, tipos, modelo 3D, compositor, áudio/DAW, simulador, **EDA** (`core/src/eda*`), formatos nativos (`techne/1`), SPICE | lib com 625 testes; EDA = 11.063 linhas |
| `motor` (`motor`) | engine 3D própria (rasterizador CPU + fluidos/volume + `gpu.rs` com **wgpu 0.20.1/Metal**) | 10.803 linhas, 17 arquivos |
| `cinematica` (`cinematica`) | cidade cinemática (port de kit Blender; render CPU) | 134.838 linhas (não é EDA) |
| `godot_ponte` (`godot`) | ponte de formatos Godot ↔ `.tanima/.tcena/.tmat` | 6.262 linhas (fora do EDA) |
| `anima-core` (`../crates/anima-core`) | dependência do app raiz (não do `techne_core`) | workspace pai |

`core/Cargo.toml`: `techne_core` depende de `motor` (por isso **todo** consumidor de `techne_core` — inclusive o EDA — arrasta wgpu 0.20.1), `rusqlite` bundled, `rquickjs 0.9`, `truce-rack 1.1.5` (VST3/AU), `ort` opcional (ONNX), `tiny-skia 0.12`, `rustybuzz 0.20`, `ttf-parser 0.25`, `hayro 0.8`, `image 0.25`, `flate2`, `sha2`, etc. **Não existe hoje separação de dependências entre EDA e áudio/visão/GPU**; um CLI headless de EDA hoje compilaria o mesmo `techne_core` inteiro.

`Cargo.toml` do binário: `eframe 0.38` com `default-features = false` e features `["wgpu", "default_fonts", "x11", "wayland", "clipboard", "links", "persistence"]`, `egui_extras 0.38`, `raw-window-handle 0.6`, `serde/serde_json`, `notify 8`, `dirs 6`, `resvg 0.50`, `image 0.25`, `rfd 0.15`, `ab_glyph 0.2`, `tree-sitter 0.25` (+ rust/gdscript), `rodio` opcional, `ureq` opcional, `objc2*` no macOS. Features: `default = ["vision","audio"]`, `vision`/`vision-dynamic` mutuamente exclusivas, `screenshot = ["eframe/__screenshot"]`, `clip = ["dep:ureq"]`. Perfis: `dev` compila `techne_core`, `image`, `png`, `zune-jpeg`, `cinematica` com `opt-level = 2`; release com `opt-level = 3`, `incremental`, `strip`, `panic = "abort"`.

**Fatos importantes:**
- `accesskit` **não está habilitado** no `eframe` (a feature `accesskit = ["egui-winit/accesskit"]` não está na lista; `system_fonts` e `web_screen_reader` também não). O crate `accesskit 0.25.2` aparece no lock como dependência direta do `egui`, mas **não há ponte com o sistema operacional** (macOS VoiceOver/Windows UIA/Linux AT-SPI).
- Pontos de screenshot: `ATELIET_SCREENSHOT`/`ATELIET_SCREENSHOT_DELAY` (env, manual) e a feature `eframe/__screenshot`; não há harness de asserção de imagem.
- `semver 1.0.28` está no `Cargo.lock` apenas como dependência transitiva de `rustc_version 0.4.1` (build); **não é usado pelo app**, mas está disponível offline para versionamento do formato próprio/manifesto.

### 1.2 Tamanho e linhas dos arquivos pedidos

Medido com `wc -l` / `ls -l` no working tree:

| arquivo | linhas | bytes |
| --- | ---: | ---: |
| `core/src/eda.rs` | 1.614 | 51.737 |
| `core/src/eda/checks.rs` | 2.462 | 81.802 |
| `core/src/eda/kicad.rs` | 2.807 | 99.010 |
| `core/src/eda/fab.rs` | 1.460 | 53.518 |
| `core/src/eda/gerber.rs` | 1.133 | 38.293 |
| `core/src/eda/sim.rs` | 569 | 19.054 |
| `core/src/eda/connect.rs` | 514 | 16.147 |
| `core/src/eda/sync.rs` | 504 | 17.108 |
| **subtotal `core/src/eda*`** | **11.063** | **376.669** |
| `src/studios/dev/pcb_ui.rs` | **9.608** | **394.724** |
| `src/studios/dev.rs` (estado `Dev`, persistência, undo, histórico, engine/IDE) | 4.479 | 169.463 |
| `src/studios/dev/board_lib.rs` | 1.134 | 26.696 |
| `src/studios/dev/board_drc.rs` | 131 | 4.763 |
| `src/studios/dev/board_spice.rs` | 315 | 10.122 |
| `src/studios/dev/*.rs` (todos: cine, code_lsp/parse/search/terminal, jogo3d, text, board_*, pcb_ui) | 25.744 | — |
| **total `src/studios/dev.rs` + `dev/*.rs`** | **30.223** | — |
| `src/kit.rs` | 723 | 32.032 |
| `src/theme.rs` | 325 | 14.377 |
| `src/studios/chrome.rs` | 257 | 9.280 |
| `src/app.rs` | 3.312 | 156.968 |
| `src/main.rs` | 173 | 6.834 |
| `core/src/dev.rs` (solver DC/transiente + `Circuit`) | 784 | — |
| `core/src/spice.rs` | 1.131 | — |
| `src/studios/dock.rs` (dock de painéis compartilhado) | 2.849 | — |
| `src/studios/history.rs` (histórico unificado) | 1.397 | — |
| `docs/PCB.md` / `ESTUDIOS.md` / `FORMATOS.md` / `UX.md` | 1.953 / 777 / 138 / 246 | — |

`pcb_ui.rs` sozinho tem **quase 400 KB em um único arquivo**; funções gigantes: `schematic_stage` (linhas 2.738–3.474, ~737), `board_stage` (3.475–4.467, ~993), `montage_stage` (5.176–5.648, ~473), `inspector_object` (5.687–6.358, ~672), `inspector_checks` (6.892–7.315, ~424), `sim_drawer` (8.342–8.806, ~465). O `Dev` em `dev.rs` tem >150 campos públicos/privados misturando estado de UI, dados do projeto, undo, persistência e caches. `docs/PCB.md` §4.2 já propunha dividir isso em `studios/dev/pcb/*`; isso não foi feito — o working tree continuou engordando `pcb_ui.rs`.

Contagem de testes (atributos `#[test]`, não executados todos nesta rodada):
`eda.rs` 16 + `checks.rs` 12 + `connect.rs` 3 + `fab.rs` 11 + `gerber.rs` 5 + `kicad.rs` 19 + `sim.rs` 7 + `sync.rs` 3 = **76** (todos passaram); `pcb_ui.rs` **17** (todos passaram); `dev.rs` 22; `board_lib.rs` 3; `board_drc.rs` 2; `board_spice.rs` 2; `core/tests/pcb_fluxo.rs` 2.

### 1.3 Dependências de UI/render disponíveis (Cargo.lock e cache offline)

- **egui/epaint 0.38.0**: `epaint` 0.38 tessela formas na CPU em malhas de triângulos e usa **harfrust 0.15 + skrifa 0.42–0.49 + vello_cpu 0.4** para layout/rasterização de texto/glifos. `egui` depende de `accesskit 0.25.2`.
- **eframe/egui-wgpu 0.38.0** → **wgpu 30.0.2**, `wgpu-core 30.0.2`, `wgpu-hal 30.0.2`, `naga 30.0.2`, `winit 0.30.13`. `egui-wgpu` reexporta `wgpu` (`pub use wgpu`); um callback de canvas pode usar o mesmo device/queue do eframe.
- **motor** → **wgpu 0.20.1** / `wgpu-core 0.21.1` / `wgpu-hal 0.21.1` / `naga 0.20.0`. **Há duas gerações de wgpu no mesmo binário** (custo de compilação, binário, duas cópias de backend Metal; o `techne_core` puxa a 0.20 via `motor`, o eframe puxa a 30).
- **Render/vetor/texto já no lock/cache**: `tiny-skia 0.12`, `kurbo 0.13.1`, `resvg/usvg 0.50`, `rustybuzz 0.20.1`, `ttf-parser 0.25.1`, `ab_glyph 0.2.32`, `font-types`, `harfrust 0.15`, `skrifa`, `vello_cpu 0.3/0.4`, `vello_common`, `peniko 0.6.1`, `read-fonts`, `write-fonts`, `image 0.25.10`, `png 0.18.1`, `bytemuck 1`, `rayon 1.12`, `pollster`, `serde 1.0.229`, `serde_json 1.0.154`, `sha2 0.10.9`, `flate2 1.1.11`, `quick-xml 0.41`, `roxmltree 0.21.2`, `nom 8`, `winnow 1.0.5`, `semver 1.0.28`, `rquickjs 0.9`, `tree-sitter 0.25.10`, `accesskit 0.25.2`, `winit 0.30.13`, `arboard 3.7`, `rfd 0.15.4`, `notify 8.2.2`.
- **Ausentes do lock e do cache offline** (exigiriam rede/vendoring): `gpui`, `iced`, `slint`, `xilem`/`masonry`, `rune`/`rune-core`, `vello` GPU, `parley`, `cosmic-text`, `swash`, `lyon`, `criterion`, `egui_kittest`, `proptest`, `egui_inspection`. O cache tem 487 crates e o build offline funciona para o que está no lock.

---

## 2. Arquitetura de UI atual

### 2.1 Bootstrap e shell

- `src/main.rs` (173 linhas): `eframe::run_native` com `ViewportBuilder` (1280×820 padrão, mínimo **640×400**, `persist_window: true`, `fullsize_content_view` no macOS, ícone PNG), `--studio=letter|visual|cinema|audio|dev`, `--continue`, `TECHNE_STUDIO_KIND`, `ATELIET_WINDOW` (tamanho fixo p/ screenshots). `App::new` cria o app; `enter_studio_kind`/`enter_studio` abrem o estúdio.
- `src/app.rs` (3.312 linhas): `App` guarda vault, abas de notas, estúdios (`Studio`), histórico, paleta do IDE, tracker, wallpaper, etc. `impl eframe::App for App` (linhas 1.914–2.176): captura close request, screenshot por env, aplica tema na primeira volta, drena eventos de ponteiro, faz autosave de abas de notas (900 ms), desenha `studio_ui` ou notas.
- `src/studios/mod.rs` (797 linhas): `Kind { Home, Literature, Visual, Cinema, Audio, Dev }`; `Studio { visual, model, lace, literature, cinema, audio, dev, bridge, history, dock, ... }`; `header()` desenha breadcrumb + botões (cofre, enviar para obra, ateliet, notas, histórico, menu de painéis) em 46 px e trata `1..5` para trocar de estúdio (bloqueado com texto focado/popup/diálogo). `Studio::new`/save persistem `.anima/techne/<estúdio/estado>` e `.anima/techne/workspaces/<estúdio>.json` via `dock.rs`.
- **Estúdios** desenham cada um sua própria UI em egui imediato, com `kit.rs` (botões, chips, tabs, progresso, search_field, segmented, menu_item etc., alvos 32 px / piso 28, `HIT=32`, `BTN_H=32`, etc.), `theme.rs` (`Palette` + `apply`), `chrome.rs` (`menu`, `breadcrumb`, `tool_rail`, `panel_head`, `status_bar`, `status_bar_hints`).

### 2.2 Dev studio e Techne EDA

`src/studios/dev.rs` (4.479 linhas) é o **estado e motor de sessão** do dev studio: `Mode { Engine, Ide, Pcb }`, `EngineWorkspace { Jogo3D, Cidade }`, `PlacaView { Esquema, Placa, Montagem, Biblioteca, Sim }`, `Dev` com todos os campos do EDA, persistência/backup/undo/histórico/autosave/verificação externa, `dev_ui` (despacho por modo, chama `st.dev.placa(ui, root, p)`), além de Engine (jogo3d/cidade) e IDE. `src/studios/dev/pcb_ui.rs` (9.608 linhas) é a **UI inteira do Techne EDA**: palco, inspetor, drawers, folhas, paleta, visualizador Gerber, montagem, 3D isométrico, teclado, cores de canvas e testes.

O EDA tem:
- **3 palcos**: `esquema`, `placa`, `montagem` (`placa_view.stage()`); `biblioteca` e `simulação` são drawers (`library_open`, `sim_open`, F6); `verificação` é aba do inspetor; `fabricação` é folha; `bancada` (`split_open`) divide em 3 vistas (3D + placa + esquema) com câmeras independentes (`split_stage`, `split_panes`, `draw_assembly_3d`, `iso_tests`).
- **Canvas 100% `egui::Painter`**: cada palco aloca um `Rect` com `ui.allocate_*`/`fill_rect`, chama `ui.painter()` e desenha grade, trilhas, pads, vias, ratsnest, rótulos, contorno, marcador de achado, etc. em coordenadas de tela obtidas por funções de câmera (`fit_scale`, `world_origin`, `to_screen`, `to_world`, `zoom_at`, `center_on`; zoom no ponteiro, pan). Não há cena retida, culling, LOD, batching, GPU ou shader: o “3D” da montagem (`draw_assembly_3d`, linhas 9.344–9.594) é projeção isométrica desenhada com `painter`; o visualizador Gerber também é `painter`. O único uso de wgpu é o backend global do eframe (egui-wgpu).
- **Interação**: `handle_pcb_keys` global (pcb_ui 474–561) consome atalhos se `!egui_wants_keyboard_input()` e `!any_popup_open()`; atalhos por palco (`schematic_stage` 2.740+, `board_stage` 3.477+): `W,L,A,R,F,E,Del/Backspace,Esc` no esquema; `X,V,A,F,R,PgUp/PgDn,Del,Esc,Enter` na placa; `⌘K/⌘P` paleta (`open_pcb_palette`), `⌘Z/⇧⌘Z` undo/redo unificado, `⌘S` salvar, `F8` sync, `B` biblioteca, `F6` simulação, `⌥C` verificação. `Esc` fecha biblioteca/gesto; sheets usam `Enter`/`Esc`. O canvas é interativo por `ui.interact(rect, id, Sense::click_and_drag())` + hit-tests manuais (`pad_at`, `via_at`, `track_at`, `fp_at`, `sch_hit_comp`, `sch_hit_label`); arraste/rota usam campos de `Dev` (`drag_fp`, `drag_pad`, `drag_track`, `drag_via`, `route_start`, `route_base`, `wire_start`, `edit_before`...). Modalidade: `modal` booleano desabilita a barra (`ui.add_enabled_ui(!modal, ...)`), pula teclado, desenha `kit::scrim` e cada palco recebe `modal`.
- **Foco/teclado/IME**: só alguns campos chamam `request_focus()` (busca da biblioteca, campo da paleta, via `gained_focus`/`lost_focus` nos editores de propriedades). Não há foco de canvas, traversal `Tab` próprio, foco visível para canvas, `focus` ao fechar sheet/drawer de volta ao gatilho, nem checagem explícita de composição de IME (só `egui_wants_keyboard_input`/`any_popup_open`). `E` apenas seleciona a aba `objeto` do inspetor; `⌥C` apenas seleciona a aba `verificação`; nenhum dos dois move foco de fato. O canvas não publica nós semânticos para leitores de tela; existem listas equivalentes parciais (redes, montagem, verificação), não para todos os objetos editáveis do canvas.
- **Layout/responsividade**: larguras fixas no código — rail `40 px`, inspetor `328 px` (esquema/placa) e `310 px` (montagem), status `20 px`, canvas recebe o resto; `ui.horizontal_wrapped` nas faixas de ferramentas/chips. A janela mínima é 640×400; a única quebra responsiva do app é para notas (`<960 px`, `app.rs:2094`) e não há para o EDA (em 640 px o canvas sobra ~236 px). Inspetor não é redimensionável/colapsável; a `bancada` tem proporções fixas (`split_panes`). O dock compartilhado (`dock.rs`, abas/divisões/persistência de 4 painéis: obras/notas/cofre/atalhos) **não** é usado pelo Techne EDA; ele só aparece como dock inferior do estúdio nas áreas Engine/IDE ou em outros estúdios.
- **Temas**: `theme.rs` deriva `Palette` de `config::Appearance` (claro/escuro, cor de acento, tema CSS do cofre, fontes embutidas). Marca: papel `#fcfbf8`/nanquim, acento azul `#9bd3ea`, `accent_strong` calculado por `contrast()`/`readable()` para ≥4,5:1; `apply()` configura `Visuals`, `TextStyle` (UI 13,5, small 11,5, monospace 12,5), espaçamentos (`interact_size 32×30`), cantos, scroll. Cores de canvas do EDA são fixas em `pcb_ui.rs` (`board_bg #0f3d2e`, `copper_top #c9a227`, `copper_bottom #6090d0`, `canvas_*`), independentes do tema; tons de UI (`ui_warn`, `ui_ok`) variam por tema claro/escuro. Não há `reduced motion` (há `animate_bool_with_time` em `kit.rs` e `app.rs`), alto contraste/forced-colors, escala de UI do EDA (o `font_size` do cofre é tipografia das notas), nem testes de contraste automatizados (existe a função `theme::contrast`).
- **Persistência/autosave**:
  - `main.rs`: geometria da janela via `persist_window`.
  - `.anima/techne/dev.json` (`Cfg`: folder, command, schematic, pcb, mode, engine_workspace, jogo3d_project); `Dev::refresh` relê tudo; `Dev::save` grava cfg + `pcb_save_now` + buffers do IDE.
  - `Dev/*.json` do EDA: `esquema.json`, `placa.json` (ou `pcb_rel`), `biblioteca.json`, `drc-regras.json`, `circuito.json`, `montagem.json`, `preferencias-pcb.json`; derivados: `Dev/historico/*.json` (até 40 revisões, dedupe por conteúdo), `Dev/backups/<AAAAMMDD-HHMMSS>-pcb/` (antes de novo/importar), `Dev/importadas/<slug>/` (cópia intocada do `.kicad_pcb` original), `Dev/fabricacao/<slug>/` (pacote gerado), `Dev/relatorio-verificacao.md`, `Dev/esquema.cir`, `Dev/netlist.csv`, `.tsch`/`.tpcb` (pacotes `techne/1` em `core/src/native.rs`, zip + `manifest.json` + `content.json` + assets).
  - Escrita: `core/src/vault.rs::write_atomic_bytes` (cria temp no diretório de destino, `sync_all`, rename, `sync_dir` no unix); `dev.rs` tem um `write_atomic_bytes` local (temp+sync+rename, **sem** fsync do diretório) e `write_atomic` textual; `fab::write_fab_package` grava textos via `write_atomic` depois de `String::from_utf8_lossy` (ver lacunas).
  - Autosave: `pcb_poll` (chamado por `dev_ui`) grava após **300 ms** sem edição se `pcb_dirty`, marca `salvando/salvo` e erro; verificação em idle é agendada para **400 ms** (`schedule_checks`) e roda de forma **síncrona** (`recompute_checks` calcula DRC+ERC+paridade); watcher externo compara hashes de 3 arquivos (`esquema.json`, `placa`, `drc-regras.json`) a cada **800 ms** e abre folha de decisão (recarregar com undo / manter). `montagem.json`, `biblioteca.json`, `preferencias` e histórico **não** são vigiados. `pcb_save_now` regrava **todos** os arquivos do EDA a cada save (não só os alterados).
  - Undo: snapshots completos `PcbSnap { schematic, pcb, rules, montagem }` em pilha de 128 (`remember_pcb_label`, `push_pcb_snapshot`, `undo_pcb`, `redo_pcb`) + feed para `history`; rota/gesto “base” para 1 passo; campo captura snapshot no foco (`pcb_field_focus`) e comita na primeira mudança (`pcb_field_changed`).
- **Testes de screenshot/UI**: `ATELIET_SCREENSHOT` (delay padrão 1600 ms, `ctx.request_screenshot`, PNG salvo em `docs/screenshots/` ou `docs/evidencia/`), usado manualmente; `docs/screenshots/dev-{esquema,placa,bancada,jogo}.png` (20 MB no total na pasta) e `docs/evidencia/dev-*.png` (18 MB). **Não há testes automatizados de render, diff de imagem, clique/teclado sintético ou acessibilidade.** Os 17 testes de `pcb_ui` exercitam estado/lógica (`palette_items`, `open_sync`/`apply_sync`, `undo_pcb`, backup, histórico, exclusão, reload externo, gerber, editor de peça, prefs), não a UI egui em si.

---

## 3. Inventário honesto do Techne EDA (o que existe × o que `PCB.md` promete)

### 3.1 O que já está implementado (working tree atual)

| domínio | arquivo(s) | implementado | testes |
| --- | --- | --- | ---: |
| Modelo do esquema | `core/src/eda.rs` | 12 símbolos (`Resistor, Capacitor, Inductor, Diode, Led, Source, Ground, Ic, Transistor, Pnp, Crystal, Connector`) com pinos fixos; `Comp { reference, value, symbol, x, y, rotation, footprint }`; `Wire { a, b }`; `Label { text, x, y }`; `Schematic { comps, wires, labels, extra }`; `add_demo`; `to_csv`; `to_spice`; referência livre (menor número); rótulos de mesmo nome unem redes; `pin_nets` | 16 em `eda.rs` |
| Modelo da placa | `core/src/eda.rs` | `Pad { number, net, x, y, w, h, round, rotation, kind(Smd/ThruHole/NpThruHole), drill }`; `FpMeta { side, library_id, origin, preserved: Vec<String>, uuid }`; `Footprint { reference, value, x, y, rotation, pads }`; `Track { a, b, width, layer, net }`; `Via { x, y, size, drill, net }`; `Pcb { name, width, height, footprints, tracks, vias, origin, outline, meta, preserved, kicad_version, origin_path, extra }`; `outline_points`, `pad_world`, `plan_sync` em `sync.rs` | 16 + 3 |
| Conectividade | `core/src/eda/connect.rs` (514) | DSU por rede sobre pads/trilhas/vias com distância exata retângulo-girado/segmento/ponto; `ratsnest` (Prim entre ilhas, só entre ilhas não ligadas); `net_island_count`, `net_length`, `pads_connected`, `board_nets` | 3 |
| DRC/ERC/paridade | `core/src/eda/checks.rs` (2.462) | **27 ids de regra** (`RULE_IDS`): 17 de placa (fora da placa, pad mínimo, borda, clearance pad-pad/trilha-trilha/trilha-pad/trilha-via/via-pad/via-via, largura, via tamanho/furo/anel, furo, furo-furo, curto, conexões abertas), 6 de ERC (`ref_duplicada, pino_solto, fio_solto, rotulo_solto, conflito_de_driver, rede_sem_driver`) e 4 de paridade (`sem_pegada, extra, rede, valor`); geometria exata com retângulos girados (`PadBox`, `segment_conflict` para rota); severidade por regra (`RuleSeverity::Error/Warning/Off`); `DrcExclusion { rule, side, net, refs, text, comment }` com `matches`; `DrcFix` automático só para largura de trilha, tamanho/furo de via e tamanho de pad; `report_markdown`; resumo `CheckSummary`; cobertura “parcial” só textual na UI p/ zonas preservadas | 12 |
| Sync esquema→placa | `core/src/eda/sync.rs` (504) | `plan_sync`/`apply` com revisão `SyncReport { added, updated, removed, kept, no_footprint, changes, warnings }`; usa `Comp.footprint`/templates de biblioteca e mapeia pads por número de pino; preserva pegadas só da placa (`origin: "placa"`); UI mostra folha de revisão F8 antes de aplicar; salva | 3 |
| Simulação | `core/src/eda/sim.rs` (569) + `core/src/dev.rs` (784) + `core/src/spice.rs` (1.131) + `dev/board_spice.rs` (315) | `derive_circuit(netlist)`: R/C/L/fonte/terra por símbolo ou rótulo GND, sufixos de engenharia (`k,M,m,u,n,p`), lista de não suportados; `Circuit`/`solve` (MNA linear; R, fonte V, corrente, C, L, fontes controladas VCVS/VCCS), DC/transiente/varredura; painel com tabela/gráfico (`sim_plot_ui`), modo manual avançado com `Dev/circuito.json`, import/export `.cir` | 7 + 2 (`board_spice`) |
| KiCad placa | `core/src/eda/kicad.rs` (2.807) | parser S-expr próprio com spans e texto cru; `import_pcb` aceita `.kicad_pcb` até `MAX_KICAD_VERSION = 20260206` (recusa versões maiores com mensagem), lê pegadas/pads (ret/roundrect/oval/circle, SMD/THT/NPTH, drill, rotação, lado), trilhas retas, vias, nets, contorno por `gr_rect/gr_line/gr_poly/gr_arc/gr_circle` em `Edge.Cuts`; preserva nós desconhecidos (zonas, gráficos, textos, dimensões, grupos, camadas internas, `setup`) em `pcb.preserved`/`meta.preserved` (strings); relatório de cobertura `ImportReport`; `export_pcb` grava versão `20260206`, `generator "techne"`, `generator_version "10.0"`, reemite preservados | 19 no módulo |
| KiCad biblioteca/esquema | `core/src/eda/kicad.rs` | `import_mod` lê `(footprint …)` (6+) e `(module …)` (5): pads aproximados (rect/roundrect/oval/circle → retângulo arredondado/aviso), sem silk/3D; `import_sym` lê `(kicad_symbol_lib …)`, mapeia para glifo embutido mais próximo e guarda valor/ref/pinos em tags; **`import_sch`/`export_sch` existem no core** (testes em `kicad.rs`), mas **não estão ligados à UI** (grep em `src/` = 0): leem símbolos por `lib_id`, fios, labels, recentralizam/escalam em 120×80 mm, ignoram folhas hierárquicas/bus/geometria custom; exportam `(kicad_sch (version 20231120) …)` | incluídos nos 19 |
| Fabricação | `core/src/eda/fab.rs` (1.460) | Gerber X2 F.Cu/B.Cu (RS-274X, 4.6, `%TF.FileFunction`/`%TF.GenerationSoftware`/`%TF.FilePolarity`, atributos `%TO.P`/`%TO.N`), F.Mask/B.Mask, Edge.Cuts, F.SilkS/B.SilkS **simplificadas** (contorno de pads + cruz de pin-1, sem texto/arte); Excellon `furos.drl` (vias + pads THT/NPTH); `.svg`; `bom.csv`; `posicao.csv`; `fab_files`; `manifest.json` (sha256, contagens, `generated_at`); `FABRICACAO.md`; `preflight`; `write_fab_package` em `Dev/fabricacao/<slug>/`; `ibom_html` offline (HTML/CSS/JS inline, busca, filtro por lado, checkboxes em `localStorage`, sem mapa gráfico) | 11 |
| Visualizador/conferência Gerber | `core/src/eda/gerber.rs` (1.133) + UI `gerber_sheet` | parser Gerber RS-274X/X2 (FS/MO/AD C/R/O/P, D01/D02/D03, G01/G02/G03 aproximado, G36/G37, `%TF.FileFunction`, LPD/LPC) e Excellon; `load_fab_dir` lê 7 Gerbers + drill; `verify_dir` refaz cobre de flashes/traços/furos, liga por contato (tolerância 0,02 mm), liga pads (SMD por lado; PTH/NPTH nas duas), vias; reporta flashes/traços/furos/pads sem flash/abertas/curtos/avisos; veredito `ok/problemas/inconclusivo`; UI: chips por camada, pan/zoom, recarregar, relatório | 5 |
| UI EDA | `src/studios/dev/pcb_ui.rs` (9.608) | 3 palcos; inspetor com abas `objeto/redes/camadas/verificação`; rail; biblioteca drawer (busca sem caixa/acento, recentes, cartões, colocação com fantasma, importar `.kicad_mod/.kicad_sym`, editor simples de peça); simulação drawer (derivada + avançada manual, gráfico); paleta `⌘K/⌘P` com prefixos `>`/`@`/`#`/`!`/`/`; folhas de sync/importar/novo projeto (4 modelos: vazio, divisor, fonte, filtro RC); fabricação; visualizador Gerber; montagem 2D + 3D isométrico; histórico; troca externa; undo/redo unificado; autosave; cross-seleção esquema↔placa↔bancada; marcador/jump de achado; `corrigir` inline; `exportar relatório`; iBOM | 17 |
| Persistência/sessão | `src/studios/dev.rs` | undo 128 snapshots (`Schematic+Pcb+DrcRules+montagem`), autosave 300 ms, checks em idle 400 ms, histórico 40 revisões, backup antes de novo/importar, cópia do `.kicad_pcb` original em `Dev/importadas/<slug>/`, watcher de 3 arquivos (800 ms), preferências, relatório | 22 em `dev.rs` (inclui Engine/IDE) |
| Integração | `src/studios/dev.rs` | `Dev` é o dono do estado; `Cfg`/`dev.json`; envs de screenshot (`TECHNE_DEV_MODE=pcb`, `TECHNE_DEV_TAB=…`, `TECHNE_PCB_3D`, `TECHNE_PCB_GERBER`, `TECHNE_PCB_SPLIT`); `dev_ui` integra header/estúdio/dock | — |

### 3.2 Lacunas reais frente ao que `PCB.md` promete e às referências

**Formato e semântica KiCad 10 (a maior distância):**
- **Sem `.kicad_pro` e `.kicad_dru`**: net classes, design settings, matriz de severidades, exclusões do KiCad, `erc.pin_map`, regras custom em S-expression do `.kicad_dru` não são lidos nem escritos. A UI não lê/edita esses arquivos; o `.kicad_pro` irmão fica intocado mas o projeto exportado não o gera/atualiza. Custom rules (comprimento, tuning, pares diferenciais, clearance por classe/região, silk, courtyard, sliver de cobre etc.) não existem.
- **`.kicad_sch` não é suportado de fato**: o core tem `import_sch/export_sch` não conectados à UI, e mesmo esses são genéricos (sem `lib_symbols` com geometria de pinos, hierarquia de folhas, buses/bus entries, junctions/no-connect, textos/gráficos, imagens, rule areas, instâncias/UUID de sheet); export usa versão `20231120`, não a versão de arquivo do KiCad 10. Pela própria `PCB.md` §5.2 isso era P1 e continua pendente de produto; o código atual é um embrião não exposto.
- **`.kicad_mod`/`.kicad_sym`**: só formato antigo `(footprint)`/`(module)` e `(kicad_symbol_lib)`; o escritor novo de KiCad (`(kicad_footprint_lib …)`, conforme estudo §2.5) **não é aceito**; geometria de símbolo/pinos, silk/fab/courtyard, texto, 3D, numeração/rotação/furo de pad no editor nativo não são modelados (Pads nativos só têm `round: bool`, sem shape enum, número/rotação? nativo tem rotation/kind/drill, mas editor de peça só cria pads x/y/w/h/round e glifos embutidos). Import de biblioteca é aproximado e avisado.
- **Placa**: 2 camadas de cobre editáveis; camadas internas, arcos, zonas, atributos, modelos 3D, dimensões, grupos ficam só como texto preservado (não desenhados, não editados, não verificados); `outline` só polígono/segmentos aproximados (`gr_arc` aproximado); pads `custom`/formas compostas aproximados; sem via cega/enterrada/microvia/backdrill; sem zonas de cobre/preenchimento (refill), keepouts/rule areas; sem net classes/larguras por classe; sem teardrops; sem trilhas em arco; sem par diferencial/tuning/ajuste de comprimento; roteador só 45°/reto ponto-a-ponto com bloqueio de conflito, sem walkaround/shove/push-and-shove/autorouter; sem comprimento por rede na aba redes? (há `net_length` no core e na aba redes provavelmente; confirmar limitação ampla).
- **Preservação**: `Pcb.preserved`/`FpMeta.preserved` são listas de strings por objeto, não uma árvore com spans/mapeamento por nó; se um objeto é editado, o preservado daquele objeto some e não há reconstrução fina; import de `.kicad_pcb` ainda não cobre `.kicad_pro/.dru` nem atualiza os irmãos; export não é “KiCad 10 completo”, é subconjunto declarado.
- **Simulação**: apenas linear (R/C/L/V/I/fontes controladas); semicondutores (D/LED/Q/cristal/CI) só saem no `.cir`; sem análise AC/small-signal, Fourier, ruído, temperatura, Monte Carlo, modelos de fornecedor, extração de parasitários, IR drop/DC de cobre, térmica/EMC/PI; sem ngspice embutido/invocado; execução é **síncrona** na UI (`run_sim` chama `board_spice::run` direto), sem thread/cancelamento; sem validação contra ngspice.
- **Fabricação**: Gerber X2 só de subconjunto, sem arte/texto de seda (só contorno de pads + pin-1), sem zonas/preenchimento, sem painelização, stencil, DXF, IPC-2581, ODB++, Gerber X3, atributos X2 completos (ex.: `%TA.AperFunction` de pad), perfis de fábrica/JLCPCB/PCBWay; `manifest` tem timestamp (`generated_at`) e não é determinístico; `write_fab_package` converte bytes por `from_utf8_lossy` e grava com `write_atomic` textual; preflight é básico (DRC, abertas, contorno, pads); sem oráculo `kicad-cli`; conferência Gerber×netlist é geométrica conservadora (regiões G36/G37 não entram, LPC/macros/arcos aproximados/avisados, “inconclusivo”), sem prova formal; não há validade de furos/annular por arquivo contra o board além do subset.
- **Montagem/3D**: lista 2D + progresso persistido + vista isométrica de caixas (sem STEP/GLB/WRL, sem modelos de componente, sem rotação real, sem explosão, sem materiais/ray tracing); iBOM sem mapa gráfico nem MPN/fornecedor/estoque/preço; sem pick-and-place visual/verificação.
- **Biblioteca**: 12 símbolos e 10 pegadas embutidos + biblioteca do usuário JSON + import aproximado KiCad; sem bibliotecas KiCad externas (“.pretty”/“.kicad_sym” de sistema) gerenciadas, sem versionamento/procedência real, sem editor vetorial de símbolo/pegada (desenho de contorno, pinos, silk, courtyard, arrays, pin table/pad table), sem atribuição de modelos 3D.

**UX/UI e fluxo (vs KiCad 10, Kelvin, Backplane, OpenPE):**
- **Edição/roteamento**: sem seleção por caixa (marquee) e seleção múltipla (a própria §7.2 admite), sem alternar candidato sob o ponteiro, sem `M` mover, sem setas para nudge, sem `Tab`/navegação de foco no canvas, sem `E` focar de fato o inspetor; sem editar comprimento/arcos/zonas; sem “Find contextual” sob o ponteiro (OpenPE), sem split com câmeras independentes além da bancada fixa, sem `Link Selection` completo; paleta `⌘K` existe no EDA mas não compartilha o mesmo componente/registro de comandos do IDE nem do CLI.
- **Revisão de agente**: não há modo Review/Auto/Trusted, propostas com preview, delta de DRC, Aceitar/Rejeitar, undo de execução nem API de agente (Backplane, OpenPE, Kelvin, `PCB.md` P1 “modo revisão para o agente” pendente).
- **Verificação**: não há estado por check com “rodando/cancelado/incompleto/desatualizado” alimentado por jobs; `checks_stale` + “verificando…” é básico; `recompute_checks` é síncrono no caminho de edição; sem aba “regras” completa (severidades/exclusões existem na UI, mas não há editor de classes de rede nem regras custom); sem marcadores persistentes/múltiplos, sem “próximo/anterior achado” com `Shift+Enter`, sem Zoom to issue com seleção de âncora múltipla; cobertura parcial só para zonas (não para camadas internas/arcos preservados, apesar de `PCB.md` §5.4 prometer “relatório marca parcial” para `royalblue54L_feather` — o core nem lê camadas internas; o aviso é só o texto condicional de `zone` no inspetor).
- **Undo/sessão**: undo unificado por snapshot cobre `Schematic + Pcb + DrcRules + montagem` (`PcbSnap` em `dev.rs:261-266`); biblioteca do usuário, preferências e histórico não entram no snapshot (apesar de `PCB.md` §3.16 listar biblioteca no undo); sem undo de projeto inteiro com histórico por documento/transações inversas, sem revisão por ator, sem checkpoints/git (histórico local JSON de 40 snapshots), sem autosave só de arquivos alterados (regrava tudo), sem fsync de diretório no `write_atomic` local, sem sync de arquivos irmãos KiCad.
- **Persistência/watcher**: watcher só de 3 arquivos e polling de 800 ms por hash (sem FSEvents/inotify, sem vigiar montagem/biblioteca/preferências); sem merge campo a campo; projeto único por cofre (`Dev/`), sem multi-placa/multi-documento/abas de projetos, sem variantes.
- **Responsividade/acessibilidade**: painéis fixos (40/328/310 px), sem inspetor redimensionável ou colapsável, sem breakpoints no EDA, `accesskit` desligado, canvas sem árvore acessível, sem foco de canvas/Tab order, sem `reduced motion`, sem tema alto contraste, sem testes de teclado/IME.
- **Estados vazios/erros/copy**: boa parte entrou (scrim, tiles, próximos passos, iBOM, etc.), mas ainda há divergências docs×código: `PCB.md` §7.2 diz “não entrou `.kicad_sch`” enquanto o core agora tem `import_sch/export_sch`; `ESTUDIOS.md:749` ainda diz `KiCad/Gerber/SVG → Dev/placas/` enquanto o código grava `Dev/fabricacao/<slug>/`; `docs/PCB.md` números de linha da fase 1 (ex.: `dev.rs` 5.360) estão defasados; `docs/FORMATOS.md` não menciona `.kicad_sch` apesar do código; o tamanho do inspetor documentado (304/300 px) difere do código (328 px).

**Desempenho/arquitetura (limitações concretas medidas no código):**
- `board_stage` chama `self.pcb.ratsnest()` **a cada quadro** (pcb_ui:3.796) quando ratsnest visível; `inspector_board_summary` também chama `self.pcb.ratsnest().len()` a cada quadro (pcb_ui:6.474). `connect::net_islands` é O(n²) por rede (DSU sobre todos os itens da rede) e `ratsnest` refaz o Prim entre ilhas; numa rede GND grande isso é caro mesmo com placa média.
- `checks::drc` monta `items` = todos pads + trilhas + vias e compara **todos os pares** (checks.rs:625–626, O(n²) sem índice espacial). `pic_programmer` (63 pegadas/247 pads/370 trilhas/6 vias = 623 itens de cobre) → 193.753 pares por execução; uma placa de 2.500 itens → 3,1 M pares; 16.000 itens → ~128 M pares. A UI chama `recompute_checks()` em dezenas de pontos de edição (não só em idle) e `recompute_checks` roda ERC+DRC+paridade completos de forma síncrona.
- Esquema: `netlist()` é O(fios × pontos) e `pin_nets()` é chamado em vários caminhos por quadro (`schematic_stage` 3.119, `inspector` 5.880/6.712, paleta 7.657) — sem cache por revisão, apesar de `PCB.md` §3.16 prometer cache por revisão e índice espacial. `checks_stale` existe, mas os relatórios não têm cache incremental real.
- Simulação roda na thread de UI sem cancelamento; fabricação escreve arquivos de forma síncrona; biblioteca/placa grandes não têm teste de desempenho nem benchmark.

**Resumo do gap:** o Techne EDA atual é um **editor funcional de 2 camadas com fluxo ponta a ponta** (esquema→placa→verificação→simulação linear→fabricação→montagem) e uma UX cuidada, mas está a **distância de produto** de paridade com KiCad 10/Kelvin/OpenPE/Backplane em: modelo/documento completo (multi-camada, zonas, arcos, net classes, hierarquia, variantes), roteador interativo avançado, regras/verificação completas e escaláveis, simulação, fabricação/interoperabilidade, 3D/STEP, bibliotecas/editores, acessibilidade, docking, automação/agente e próprio formato de projeto. O teto de referência (Kelvin ~880k linhas, KiCad décadas de casos de borda) mostra que “paridade completa” é um programa de engenharia multi-fase, não uma rodada.

---

## 4. Avaliação técnica: UI e renderização em Rust para paridade

### 4.1 O que o egui atual entrega e onde ele limita

**Entrega bem:** texto/IME (via winit/egui), clipboard, file dialog (`rfd`), foco de campos e traversal de widgets padrão, listas/scroll, popups, tooltips, fontes embutidas + shaping complexo (`harfrust/skrifa`), backend wgpu 30 maduro, DPI, janela. É a “casa” do app inteiro (5 estúdios, ~115k linhas) e tem tema/kit próprios.

**Limita nitidamente para EDA de paridade:**
1. **Cena retida**: egui é imediato; toda forma vira primitiva → tesselação CPU → triângulos a cada quadro. Para 10k–100k itens (trilhas/pads/vias/textos) e zoom/pan contínuos, isso custa CPU por quadro e impede batching/instancing, culling no device, LOD e upload incremental. Hoje o canvas piora porque recompõe ratsnest/netlist no meio do quadro.
2. **Texto no canvas**: `painter.text` re-layouta texto no zoom corrente; atlas de glifos do epaint é rasterizado em tamanho de fonte (mudar zoom gera novas entradas); para milhares de refs/valores em PCB, falta atlas com escala/SDF e cache por objeto.
3. **GPU/3D**: o 3D da montagem é isométrico 2D em painter; STEP/GLB/WRL, iluminação, transparência, seleção por objeto 3D e Gerber viewer grande precisam de cena wgpu própria (o motor já usa wgpu, mas em 0.20).
4. **Docking/tabs/edição complexa**: o dock atual (`dock.rs`) é um layout de 4 painéis fixos com divisões; KiCad/Kelvin/OpenPE pedem painéis dockáveis/abas múltiplas, inspetor redimensionável, múltiplos documentos, split com câmeras independentes/link selection. Fazer isso em egui é possível, mas vira UI própria dentro do egui (já é o caso do `dock.rs`, 2.849 linhas) e continua sem árvore de acessibilidade por canvas.
5. **Acessibilidade e teclado**: canvas `Sense` + hit-test manual não gera papel/nome/valor no AccessKit; foco de canvas/Tab/roving focus/IME guard completo não existem; `accesskit` está desligado no eframe. EDA é denso em teclado e precisa de foco determinístico, anúncio de objetos/achados e navegação por leitor de tela.
6. **Estado**: UI imediata + estado mutável gigante (`Dev` com >150 campos, `pcb_ui.rs` 9.6k linhas) dificulta undo transacional, jobs assíncronos, preview/commit e testes de UI. Parte do problema é arquitetura (não do egui), mas um toolkit retido com comandos/observers reduz esse acoplamento.

### 4.2 Opções comparadas

| opção | disponibilidade offline | prós | contras | veredito |
| --- | --- | --- | --- | --- |
| **A. Só egui + helpers de painter** | sim (já instalado) | menor custo imediato; mantém tema/estilo; bom para formulários/paleta | teto de performance em placas grandes; 3D/STEP ruim; a11y/teclado de canvas limitados; docking e LOD ficam trabalhosos | **não serve como alvo**; apenas transição |
| **B. egui para cromo/formulários + `techne_render` (wgpu 30 retido, instanciado) + `techne_ui` (widgets/foco/a11y/dock) com backend egui** | **sim**: wgpu 30 já vem pelo eframe; harfrust/skrifa/vello_cpu/tiny-skia/rustybuzz/ttf-parser/accesskit no lock | incremental e sem quebra; canvas 60 fps com 100k primitivas; 3D/STEP no mesmo device; CPU fallback p/ headless; preserva 30k+ linhas de UI/egui; permite migrar telas por vez | dois modelos de render temporariamente; callback wgpu acoplado ao eframe (device/queue); precisa disciplina de traits e testes de paridade pixel/quadro; ainda usa egui para texto/dock até migrar | **recomendado** (faseado; alvo final é o próprio `techne_ui`/`techne_render` sob winit+wgpu) |
| **C. UI própria completa (winit + wgpu + AccessKit + editor de texto/IME)** | sim para winit/wgpu/accesskit; `egui-winit` já mostra a complexidade de IME/plataforma | controle total: leveza, performance, a11y nativa, foco/teclado/dock sob medida; sem imediate-mode no caminho crítico | custo alto: editor de texto rico/IME/clipboard/undo, menus, diálogos nativos, layout, a11y, 3 SOs; estimativa realista 15–25k linhas + meses para paridade de widgets, mais o shell EDA; arrisca regressões em 5 estúdios | **alvo de longo prazo** construído por baixo de B; não fazer big-bang |
| **D. Rune + wgpu (stack do Kelvin)** | **não** (ausente do lock/cache) | mesmo modelo de retenção/GPU do Kelvin | reescrita total do cromo; Rune é o stack do Kelvin (GPL-3.0; código não pode ser copiado); ecossistema/ferramentas fora do offline | rejeitar; usar só como referência de UX (já estudada) |
| **E. GPUI** | **não** no cache | GPU-first, usado pelo Backplane; bom para apps de alto desempenho | API ainda em evolução; reescrita de todo o app; docking/editor de texto/IME/a11y e maturidade multiplataforma a validar; licença/upstream a conferir; Backplane escreveu muita UI própria em cima | rejeitar para migração atual; reavaliar só se houver vendorização e maturidade |
| **F. iced** | **não** | Elm/MVU limpo, wgpu, widgets prontos | reescrever todo o código imediato em MVU; canvas custom via widget próprio; docking/tabelas virtuosas e a11y menos maduros; integração 3D/STEP teria que ser própria | rejeitar como base de migração |
| **G. Slint** | **não** | declarativo, leve, AccessKit, foco em embarcado/desktop | DSL separada + compilador; UI densa/procedural (canvas EDA, inspetor dinâmico) exige muita lógica no backend; licença GPL/comercial (conferir termos); reescrita de 30k linhas | rejeitar |
| **H. Xilem/Masonry, Floem, Dioxus native, Makepad, Freya** | **não** | ideias boas (reativo, GPU) | imaturidade/API instável, ecossistema menor, sem docking/a11y/editor maduros; custo de reescrita igual ao C sem o controle | rejeitar |
| **I. Vello (GPU) como renderizador** | **não** (só `vello_cpu` via epaint) | paths vetoriais GPU de alta qualidade | 0.x, churn de API, GPU-only, adiciona dependência pesada; PCB é dominado por retângulos/segmentos/círculos/arcos e texto — um renderer instanciado próprio é mais simples, previsível e leve | não como base; usar `vello_cpu`/`tiny-skia` como fallback CPU |

**Conclusão:** manter **egui como host e para formulários/paleta/edição de texto** durante a migração, mas **escrever a biblioteca própria** `techne_render` (wgpu 30 retido, executado como paint callback do `egui-wgpu` inicialmente, e depois sobre superfície winit própria) e `techne_ui` (widgets, foco/teclado, AccessKit, docking, temas, tabelas virtualizadas, command palette), migrando o canvas e depois o shell. O lemma “se egui limitar, escrever biblioteca própria” se aplica exatamente em canvas grande, 3D, docking e acessibilidade; não se justifica trocar de framework de terceiros (todos exigem reescrita equivalente e nenhum está offline).

### 4.3 Números de desempenho e alvos técnicos

- `egui`/epaint: cada quadro re-tesselaria todas as formas do canvas; para 20k primitivas (≈10k trilhas + 5k pads + vias + refs) são ordem de 10^5–10^6 triângulos/quadro na CPU, mais layout de textos; a 60 fps isso é dezenas de ms só de tesselação em máquinas médias. Um renderer wgpu instanciado desenha 20k–100k primitivas em poucos draw calls (<1 ms de CPU de cena + <4 ms GPU), com buffers atualizados só quando a revisão muda.
- **Alvos propostos (a calibrar com baseline na fase 0):**
  - Placa 10k trilhas + 2k pads + 500 vias a 1440×900: construir/atualizar cena ≤ 2 ms; frame total ≤ 8 ms (60 fps) com gizmos e texto; zoom/pan sem realocar cena.
  - DRC/ERC/paridade: placa de 16k itens de cobre em ≤ 100 ms com índice espacial (grade 1 mm ou R-tree, sweep por camada) e filtro por bbox/net; incremental após uma edição ≤ 10 ms; ratsnest por revisão ≤ 2 ms (cache + DSU incremental; nunca por quadro).
  - Import/export KiCad 10 (placa `pic_programmer`, ~0,3 MB): import ≤ 50 ms, export ≤ 50 ms em release; round-trip sem perda semântica.
  - Memória: < 300 MB RSS para 100k primitivas + caches de texto; sem cópias por quadro.
  - Simulação: rodar em job com cancelamento; >100 ms sai da thread de UI com progresso/cancelar (hoje `run_sim` é síncrono).
- **Texto/fontes**: harfrust 0.15 + skrifa/font-types (no lock via epaint) ou rustybuzz 0.20 + ttf-parser 0.25 (no lock via core) para shaping; atlas de glifos próprio com buckets de escala/SDF para refs/valores em zoom arbitrário; manter o cache de galley do epaint para UI. Suportar português/acentos, símbolos (`Ω`, `µ`, `°`) e fallback de fontes do sistema.
- **GPU/fallback**: `techne_render` usa wgpu 30 (`eframe::egui_wgpu::wgpu` ou dependência direta `wgpu = "30.0.2"`), MSAA 4× ou AA analítico em linhas finas, picking por ID (render target RGBA8/32 bits) ou hit-test no modelo com índice espacial; fallback CPU `tiny-skia 0.12` / `vello_cpu 0.4` para máquinas sem GPU, CI e screenshots determinísticos. Resolver a duplicação de wgpu migrando `motor/src/gpu.rs` de 0.20.1 para 30.0.2 (ou isolar `motor` atrás de feature; o EDA não deve depender dele).
- **Acessibilidade**: habilitar `accesskit` no eframe já (mudança de 1 feature) para o chrome; para canvas, arquitetura de **objeto acessível virtual** (`role`, `name`, `description`, ações, seleção, posição) + navegação por teclado (Tab entra no canvas, setas percorrem objetos/achados, Enter seleciona, Espaço alterna, Esc sai), anúncio de mudanças de verificação e de estado “desatualizado/parcial”. `techne_ui` deve emitir `accesskit::Node` por widget e por objeto de canvas.
- **Movimento/tema**: tokens do `theme.rs`/`kit.rs` viram tokens de `techne_ui`; `reduced_motion`, escala de UI (zoom 80–200%), alto contraste e contraste ≥4,5:1 (a função `theme::contrast` já existe).

---

## 5. Arquitetura-alvo de crates e migração incremental

### 5.1 Princípios

1. **Engine puro, sem UI, sem GPU, sem audio/visão**: modelo, geometria, documentos, sessão, checks, roteador, formatos e fabricação em crates que compilam em segundos e rodam em CLI/CI/headless.
2. **Documento único com IDs estáveis e transações**: toda edição é um comando validado que gera um `Transaction` (antes/depois, revisão, rótulo); undo/redo, autosave, histórico, agente e CLI compartilham o mesmo caminho.
3. **Revisão antes de aplicar**: sync, import, refill de zonas, autorouter, propostas de agente e correções em lote produzem preview + delta de DRC/ERC e só aplicam com `Enter`/Apply (modelo OpenPE/Kelvin/Backplane).
4. **Cobertura honesta**: todo import/export/check devolve `{lido, preservado, aproximado, ignorado, não verificado}`; relatório nunca diz “ok” para o que não foi verificado.
5. **Tudo Rust, nativo, leve**: sem Electron/JS/browser embutido; runtime JS (rquickjs) só em plugins/script de cofre existente, fora do caminho crítico do EDA; `ngspice`/`kicad-cli`/`FreeCAD` são opcionais externos, nunca requisito do fluxo principal.
6. **Originalidade/licenças**: ideias de UX das referências; nenhum código GPL do KiCad/Kelvin copiado; Backplane (MIT) e OpenPE (Apache-2.0) só como estudo de padrões.

### 5.2 Crates propostos (workspace `techne`, depois extraíveis)

```
techne_eda_model     — documento, IDs, unidades (nm), schemas, regras, variantes, manifesto, migrações
techne_eda_geom      — geometria exata (retângulo girado/arredondado, arcos, poligonos c/ furos, transform),
                       índice espacial (grid/R-tree), hit-test, snap, offsets/clearance
techne_eda_engine    — sessão/revisão, comandos/transações/undo, seleção, conectividade incremental,
                       sync, checks DRC/ERC/paridade, roteador, zonas, montagem, jobs assíncronos
techne_eda_formats   — núcleo de formatos: AST S-expr com spans, mapa de preservação, relatório de cobertura
  ├─ techne_eda_kicad   — adaptador KiCad 10 completo (.kicad_pcb/.kicad_sch/.kicad_pro/.kicad_dru/
  │                        .kicad_sym/.kicad_mod/.kicad_wks/jobset), leitura/escrita e preservação
  └─ techne_eda_fab     — Gerber X2/X3, Excellon, IPC-2581, ODB++, DXF, SVG/PDF, BOM/CPL, iBOM,
                          preflight/DFM, manifesto determinístico, verificador Gerber×netlist
techne_eda_sim       — netlist SPICE, solver linear AC/DC/transiente, modelos não lineares (D/BJT/MOS),
                       ponte opcional ngspice/xyce, IR drop/parasitários (fase própria)
techne_eda_api       — catálogo tipado de comandos/queries (fonte única p/ UI, CLI, agente, plugins),
                       JSON-RPC/IPC local, propostas/review transacional, permissões/auditoria
techne_eda_cli       — binário `teda`/`techne-eda` headless (check, sync, export, render, diff, migrate,
                       bench, corpus), `--json`, exit codes; NÃO depende de egui/motor/audio/visão
techne_eda_plugins   — API de plugins (Rust trait nativo → depois WASM sandbox com wasmtime; rquickjs só
                       se necessário), manifesto/assinatura, capacidades (read/propose/fs/network negados)
techne_render        — render 2D/3D retido em wgpu 30: primitivas instanciadas, atlas de glifos, camadas,
                       culling/LOD, picking, MSAA, 3D (placa extrudada + STEP/GLB/WRL), fallback CPU
                       tiny-skia/vello_cpu, render headless p/ PNG/PDF
techne_ui            — toolkit própria: tokens/tema, widgets (botões, chips, tabs, árvores, tabelas
                       virtualizadas, campos, menus, sheets, paleta), docking/abas/split, foco/teclado/IME,
                       AccessKit, zoom/alto contraste/reduced motion; backend inicial `egui` (adapter),
                       backend nativo `techne_render` (winit + wgpu)
techne_eda_app       — composição da janela Techne EDA (shell, abas de documentos, inspetor, canvas,
                       drawers, folhas, histórico, revisão de agente), usando engine + techne_ui/render
techne_eda_testkit   — corpus, fixtures, golden PNG, benchmark, gerador de placas sintéticas, conformance
```

Direção de dependências: `model ← geom ← engine ← {api, cli, plugins, app}`; `formats` depende de `model`/`geom` e é usado por `engine`/`fab`/`app`/`cli`; `render` não conhece EDA (recebe cenas); `ui` não conhece EDA (recebe widgets/eventos); `app` liga os três. `techne_core::eda` vira **shim de reexportação** durante a migração (e depois sai); `core/src/dev.rs`/`spice.rs` migram para `techne_eda_sim`; `techne_core` deixa de depender de `motor` no caminho EDA (ou `motor` sai do core por completo; hoje `core` só usa `motor::math`/`engine`, pode ir para crate separado).

### 5.3 Estratégia de migração incremental (sem quebrar o app)

Cada fase abaixo é um **incremento horizontal completo** (código + testes + screenshot + docs + feature flag de rollback), não um “MVP” descartável. O app atual continua sendo a referência de comportamento até a fase seguinte passar nos critérios de saída.

| fase | objetivo | entregas | critérios de saída | rollback |
| --- | --- | --- | --- | --- |
| **F0. Guardrails e extração** | medir antes de mexer; tirar lógica de UI do `pcb_ui.rs`/`dev.rs` para biblioteca | `techne_eda_session` (undo, autosave, histórico, backup, watcher, prefs, consultas da paleta) extraído com `pub use`; harness de benchmark; golden screenshots atuais; baseline de tempos; CI com `fmt`/`clippy` por crate novo; lista de fixtures legadas | testes atuais verdes (76+17+2 e suíte do binário); nenhum comportamento ou arquivo alterado; benchmarks reproduzem baseline; screenshots atuais arquivadas como golden | reverter extras; UI continua chamando o mesmo código |
| **F1. Modelo v2 + geometria + sessão transacional** | documento único, nm inteiros, IDs estáveis, comandos/transações, índice espacial, checks incrementais | `techne_eda_model`, `techne_eda_geom`, `techne_eda_engine` com comandos para todo o modelo atual (esquema, placa, regras, montagem, biblioteca), undo por transação, import/export do legado `Dev/*.json` e `.tsch/.tpcb`, cache por revisão, índice espacial, DRC/ERC/paridade diferenciais contra o motor atual em todos os fixtures; motor antigo continua default | paridade de resultados (hashes de relatórios/DRCs) nos fixtures; testes de propriedades/geometria; DRC 16k itens ≤ 100 ms; nenhum campo de UI alterado | feature `eda_v1` (motor atual) x `eda_v2` (novo) selecionável em runtime/feature |
| **F2. Formato próprio + KiCad 10 completo** | `.teda` nativo versionado e adaptador KiCad 10 lossless | `techne_eda_formats`, `techne_eda_kicad`: AST com spans/mapa de preservação; `.kicad_pcb/.kicad_sch/.kicad_pro/.kicad_dru/.kicad_sym/.kicad_mod` (incl. `kicad_footprint_lib`)/`.kicad_wks`; leitura/escrita integral ou preservação declarada; import/export de Gerber/Excellon; migrador `Dev/*.json → .teda`; tool `diff` e `coverage`; UI ganha “abrir projeto KiCad”/“exportar KiCad 10” usando o novo adaptador | corpus KiCad real: round-trip sem perda de contagens/redes/geometria/preservados; nenhuma perda silenciosa; teste de diferença semântica zerado nos fixtures; `kicad-cli` (quando instalado/CI) aceita arquivos exportados e DRC/ERC do KiCad não acusa sintaxe; build de UI ainda com `eda_v1` como fallback | flag `kicad_v2`; arquivos originais nunca sobrescritos; backups e cópia em `importadas/` mantidos |
| **F3. Render próprio e canvas retido** | `techne_render` + `techne_ui` base; trocar painter do EDA por cena wgpu/CPU | cena retida 2D (grade, cobre, pads, vias, trilhas, arcos, zonas, silk, textos, ratsnest, marcadores), picking por ID, câmera/zoom LOD, atlas de glifos; callback `egui_wgpu` sobre o device do eframe; fallback CPU; render headless PNG; módulos `pcb/stage_*` separados de `pcb_ui.rs`; inspetor redimensionável/colapsável, tabs de documentos (multi-placa), layout responsivo | paridade visual por golden PNG (pixel diff tolerado) em 1×/2×, claro/escuro; 20k primitivas a 60 fps; 10k/2k/500 em ≤ 8 ms; nenhum teste de UI/estado quebrado; egui painter só como backend “legacy” | trait `CanvasBackend`: `EguiPainter` x `WgpuScene`; selecionável por feature/env |
| **F4. Motor de verificação/roteamento e fluxo de ferramentas** | paridade de ferramentas de placa e schematic | regras DRC/ERC/paridade completas por classes/região/camada, regras custom (subconjunto suportado do `.kicad_dru`, relatório `parcial` p/ não suportado), severidades/exclusões importadas/exportadas do `.kicad_pro`; índice espacial + incremental + jobs em idle com estados running/stale/incomplete/cancelled/failed; marcadores múltiplos, “ir para o problema” com múltiplas âncoras, próximo/anterior, zoom to issue; roteador interativo walkaround/shove, vias cegas/enterradas/microvias e backdrill (somente com >2 camadas), pares diferenciais/tuning, teardrops, arcos de trilha, zonas com refill/preenchimento e regras de ilha; editor de net classes; seleção por caixa/múltipla, candidato alternável sob ponteiro, mover/nudge; biblioteca KiCad completa e editores vetoriais de símbolo/pegada; cross-probe completo e Link Selection | matriz de regras x testes positivo/negativo; corpus com DRC/ERC comparado (deviations documentadas) e relatório de cobertura; fluxo de teclado E2E; zero operação síncrona > 100 ms no UI thread; benchmarks dentro dos alvos | comandos novos no engine; UI antiga usa comandos existentes; flags por regra/ferramenta |
| **F5. Fab/interoperabilidade/3D** | paridade de saída e visualização | fabricação X2/X3 completo (máscara/silk/texto/arte, zonas, painelização, stencil, DXF, IPC-2581, ODB++, Gerber X3, perfis de fábrica, DFM/preflight por regra, manifesto determinístico com hashes e sem timestamp volátil), import de Gerber/ODB/IPC e viewer com layers/medição/diff/back-annotation; 3D com STEP/GLB/WRL, placa extrudada, modelos reais, vistas ortogonais, materiais/ray tracing opcional, montagem 3D; iBOM com mapa gráfico, MPN/fornecedor/estoque/preço; pick-and-place / CPL com variantes | arquivos gerados abrem em KiCad 10/GerbView/verificador e comparam contra netlist; conferência Gerber formal/geométrica com cobertura honesta; golden 3D + import STEP; manifesto reprodutível (mesmo hash em duas execuções); testes de fábrica por perfil | adaptadores atrás de traits; export antigo continua disponível até F5 sair |
| **F6. Simulação completa, automação, agente e plugins** | fechar fluxo de engenharia e automação | `techne_eda_sim`: AC/small-signal complexo, transiente com modelos não lineares (diodo/BJT/MOSFET), temperatura, subcircuitos/modelos, `.cir` completo, ponte externa ngspice opcional, IR drop/DC de cobre; `techne_eda_api` (catálogo único de comandos/queries, JSON-RPC local), `techne_eda_cli` (`teda`), agente com Review/Auto/Trusted: proposta→preview no canvas→delta de DRC/ERC→Aceitar/Rejeitar→um undo→auditoria; plugins sandbox (WASM/QuickJS) com manifesto/capacidades; importação de outros EDA (Altium Eagle Allegro P-CAD gEDA) via adapters prioritários | CLI cobre o fluxo inteiro sem UI; testes de review com proposta obsoleta/cancelamento/rollback; API estável versionada; simulação validada contra ngspice no corpus; plugin malicioso contido (capabilities); undo/redo e auditoria E2E | CLI/API são aditivos; agente desligado por padrão; plugin só instalado por ação explícita |
| **F7. Shell própria e consolidação** | `techne_ui` nativa (winit+wgpu+AccessKit) substitui egui no EDA (e depois nos outros estúdios) | editor de texto/IME nativo, menus, diálogos, docking/abas, tabelas virtualizadas, command palette compartilhada, a11y completo, tema/zoom/reduced motion/high contrast, screenshots determinísticos; remoção do egui/eframe do binário EDA quando paridade de features; `techne_core` sem EDA/motor; `techne_eda_*` extraíveis | paridade funcional e visual com F3–F6; a11y auditada com VoiceOver/Narrator/Orca; binário/consumo de memória menores; suíte completa 3 SOs; documentação e matriz de cobertura fechadas | egui mantido atrás de feature `ui_egui` até a última tela migrar; remoção só no fim |

**Ordem e dependências:** F0→F1→F2 podem correr em paralelo parcial com F3 (render depende de F1 para cena, mas pode começar com modelo atual); F4 depende de F1/F2; F5 depende de F2/F3; F6 depende de F1/F2/F4; F7 por último. **Escala honesta:** F0–F2 ≈ 8–14 semanas de um engenheiro sênior; F3–F4 ≈ 4–9 meses; F5–F6 ≈ 6–12 meses; F7 ≈ 3–6 meses; paridade ampla de features KiCad (regras exóticas, stackups HDI, etc.) continua como programas incrementais após F7. É um programa de 18–36 meses para um time pequeno, não uma sprint; a alternativa de “embutir KiCad” foi descartada em `PCB.md` (e traria GPL, IPC, processos pesados e perda de leveza).

---

## 6. Formato próprio Techne EDA e camada de compatibilidade

### 6.1 Formato nativo `.teda`

**Container:** zip (reutilizar `core/src/board/zip.rs` usado por `native.rs`/`techne/1`), sem compactação nos arquivos pequenos ou deflate; `manifest.json` como raiz; escrita atômica (temp no mesmo diretório + fsync + rename + fsync do diretório) e verificação de hashes. Alternativa de “projeto pasta” (`projeto.teda/`) para Git avançado pode ser suportada pela mesma camada (o zip é só empacotamento).

```
projeto.teda/
  manifest.json                 # formato "anima.teda", versão semver (ex. 2.0.0), min_reader,
                                # gerador, hashes sha256, capacidades requeridas, criado/modificado lógico
  project.json                  # configurações, unidades (nm), net classes, variantes, jobs de saída,
                                # referências de bibliotecas, prancha/paper, caminhos
  sheets/<uuid>.json            # folhas do esquema: símbolos (instâncias com UUID), pinos, fios/bus,
                                # junções, labels local/global/hier, no-connect, textos, gráficos,
                                # links de hierarquia, anotações
  board.json                    # stackup/camadas, pegadas (UUID, lib_id, lado, rotação, campos),
                                # pads (shapes, drill, camadas, uuid), trilhas/arcos, vias (through/blind/
                                # buried/micro), zonas (outline/fill/prioridade/regras), gráficos,
                                # dimensões, keepouts/rule areas, grupos, embutidos, netlist?
  library/symbols/<lib>.json    # definições de símbolo: pinos (número, nome, tipo elétrico, forma),
                                # gráficos, unidades, aliases, proveniência
  library/footprints/<lib>.json # pegadas: pads completos, silk/fab/courtyard, 3D refs, atributos
  rules.json                    # constraints, net classes, severidades por regra, exclusões com comentário,
                                # regras custom em AST própria (não string opaca), regras de região
  assembly.json                 # variantes/DNP, placements, progresso de solda (montagem)
  simulation.json               # análises, modelos de dispositivo, diretivas, resultados? (resultados em derived)
  source/                       # cópia imutável dos arquivos importados (.kicad_* originais) + hashes
  preserved/                    # nós/AST preservados de origem com mapa de spans e fingerprints
  history/                      # revisões (dedup por hash), autor lógico, rótulo, timestamp lógico
  derived/                      # fabricação, relatórios, renders, ibom (fora da fonte da verdade; hash no manifesto)
  plugins.lock                  # versões/assinaturas de plugins usados
```

**Regras canônicas:**
- **Unidades inteiras**: coordenadas/espessuras em **nanômetros (`i64`)**; ângulos em micrograus ou 1e-4° inteiros; tempo em ns/ps quando aplicável. Motivo: KiCad usa nm internamente e mm com até 6 casas; inteiros eliminam deriva de ponto flutuante, tornam o round-trip exato e os diffs determinísticos. A UI converte para mm (`f32`) só na apresentação/GPU.
- **IDs estáveis**: UUID (v7/ULID ou hash sha256 de (projeto, tipo, uuid original)) em todo objeto; `reference`/`value`/nome de rede são atributos editáveis, nunca chaves de identidade (corrige o atual mapeamento por `reference`). Cross-refs entre folhas/placa/biblioteca usam UUID.
- **JSON canônico**: chaves ordenadas, UTF-8, `\n`, listas ordenadas por ID (ou por ordem explícita com índice), números inteiros; nada de timestamps voláteis no conteúdo canônico (tempo lógico/versão no manifesto; `generated_at` fica só em `derived/`). Opcionalmente CBOR/zip empacotado para performance, mas JSON é a fonte diffável para Git.
- **Evolução**: `manifest.format`, `version` semver (avaliada com `semver`, já no lock), `min_reader`; leitores recusam major maior com mensagem clara, avisam minor maior; campos desconhecidos preservados (`extra`/mapa) e nunca descartados em round-trip; migrações explícitas `v1→v2` com backup atômico; fixtures de todas as versões no `testkit`.
- **Transações/undo**: `history/` guarda snapshots deduplicados por hash (ou deltas) com rótulo e autor; em memória, comandos/transações com revisão incremental; autosave grava só arquivos alterados; um “Salvar como” exporta `.teda` consistente.
- **Compatibilidade com o legado**: adaptador lê `Dev/esquema.json`, `placa.json`, `drc-regras.json`, `biblioteca.json`, `circuito.json`, `montagem.json`, `preferencias-pcb.json`, `.tsch`/`.tpcb` (`techne/1`) e gera `.teda` + relatório de migração; durante a transição o session pode escrever snapshot legado para manter o app antigo/testes vivos. Nunca remove/renomeia campos antigos na leitura.

### 6.2 Camada de compatibilidade KiCad 10 (primeiro alvo)

- **Cobertura de arquivos**: `.kicad_pcb` (KiCad 10, `version` de referência **`20260206`** conforme estudo; ler até a última versão do KiCad 10.0.x e recusar acima com mensagem; tratar o novo frame de pegada com `(transform)` para versões ≥ `20260616` que venham de KiCad 10/11 e documentar), `.kicad_sch` (versão de arquivo do KiCad 10.0.x — extrair da tag 10.0.x do fonte; **não** assumir `20261130` que é do 11.0-rc1 nem `20231120` do export atual), `.kicad_pro` (JSON schema 4: net classes, design settings, severities, exclusões, ERC pin map), `.kicad_dru` (regras custom em S-expr), `.kicad_sym`, `.kicad_mod` (incluindo `(kicad_footprint_lib …)` novo), `.kicad_wks`/jobset; Gerber X2/X3, Excellon, STEP/GLB/WRL; opcionalmente `.kicad_prl` (preferências locais, não fonte de verdade).
- **Modelo de preservação**: AST S-expression completa com spans, ordem e texto cru; mapa `UUID ↔ nó(s)` + fingerprint do conteúdo tipado. Na exportação: nó inalterado → emite os bytes originais exatamente; nó alterado → emite sintaxe canônica KiCad 10 com o mesmo UUID; nós desconhecidos → reemitidos no pai correto; órfãos → relatório e decisão (nunca descarte silencioso). `Pcb.preserved`/`FpMeta.preserved` atuais (strings) são substituídos por essa árvore; recursos não modelados (zonas, camadas internas, arcos, custom pads, silk, dimensões, grupos, imagens, 3D, regras, netclasses) passam a ser **lidos, preservados e listados na cobertura**, com checks marcados `parcial` enquanto não editáveis.
- **Escrita segura**: importar nunca sobrescreve o arquivo original; exportar para KiCad grava novos arquivos (ou cópia com backup atômico e diff/revisão); arquivos irmãos `.kicad_pro/.kicad_dru` são lidos e, quando o projeto nativo for editado, atualizados de forma preservativa ou explicitamente não gerados — com aviso. Detecção de mudança externa por hash + locks cooperativos (arquivo `.teda.lock`/aviso; sem lock obrigatório) para não perder edição concorrente do KiCad.
- **Conformidade**: testes de round-trip por recurso (matriz feature×fixture), `kicad-cli pcb drc/erc/export` em CI com KiCad 10 (quando disponível; hoje não está instalado), comparação de relatórios DRC/ERC e lista de divergências declarada; corpus versionado por commit/sha256 fora do repositório (script `pcb-corpus.sh` expandido), incluindo `pic_programmer` (63 fp/247 pads/370 segs/6 vias/111 nets/1 zona/contorno 5 pontos), `royalblue54L_feather` (8 camadas, 71 pegadas, 4 subfolhas), `video`, `stickhub`, `cm5_minima`, exemplos OpenPE e `qa/data` do KiCad.
- **Depois do KiCad**: adaptadores priorizados por demanda (Eagle XML, Altium ASCII, Allegro, P-CAD, gEDA/Lepton, DSN/OrCAD), todos mapeando para o modelo nativo com relatório de cobertura; saídas neutras (Gerber/Excellon/IPC-2581/ODB++/DXF/SVG/PDF/BOM/CPL/SPICE/STEP/GLB) permitem interoperabilidade mesmo sem importador dedicado. “Recusar em vez de omitir”: capacidade não suportada falha com explicação ou marca `parcial`, nunca exporta arquivo silenciosamente incompleto.

### 6.3 Interoperabilidade e preservação (política)

1. Origem intocada: toda importação copia o original para `source/` (com hash) e referencia no manifesto.
2. IDs e UUIDs do KiCad preservados; novos objetos recebem UUID estável; reordenações não mudam IDs.
3. Cobertura falada em toda operação: `{lido, preservado, aproximado, ignorado, não_verificado, avisos}` exibida/registrada em `manifest`/relatório; DRC/ERC/paridade reportam `completo/parcial/falhou` e motivo.
4. Migração aditiva com defaults; nunca renomear/remover campo; arquivos antigos como fixtures.
5. Escrita atômica e retomada: crash no meio não corrompe; erro visível; backups em `Dev/backups`-equivalentes dentro do `.teda` ou ao lado (com retenção configurável).
6. Derivados (`fabricacao/`, `renders/`, `reports/`) podem ser refeitos e não são fonte da verdade; originais/importadas e backups nunca são apagados automaticamente.

---

## 7. Plano de verificação

### 7.1 Corpus real e conformidade de formatos

- **Pinned corpus (fora do repositório, script + sha256 + licenças)**: ampliar `scripts/pcb-corpus.sh` (hoje clona raso só `demos/pic_programmer` e `demos/royalblue54L_feather` via checkout esparso do KiCad mirror) para um commit fixo e um manifesto de hashes; incluir os demos citados no estudo (`pic_programmer` 20260206, `royalblue54L_feather` 20241229, `video`, `stickhub`, `cm5_minima`), exemplos OpenPE (Apache-2.0), `qa/data/pcbnew` e `qa/data/eeschema` do KiCad (milhares de placas/esquemas/pegadas/símbolos, tamanho controlado por subconjunto), fixtures próprias de cada versão (KiCad 5/6/7/8/9/10, `.kicad_pcb`/`.kicad_sch`/`.kicad_pro`/`.kicad_dru`/`.kicad_mod` novo/antigo) e projetos legados `Dev/*.json`/`.tsch`/`.tpcb`.
- **Matriz de conformidade por fixture**: parse OK; contagens (pegadas/pads/trilhas/arcos/vias/zonas/redes/folhas/símbolos); contorno fechado; cobertura `{lido, preservado, aproximado, ignorado, não verificado}`; round-trip sem perda (comparação estrutural do modelo + preservados + `diff` de bytes onde intocado); export aceito por `kicad-cli` 10 (instalado em CI macOS/Linux/Windows) com DRC/ERC de sintaxe e comparação de violações (divergências documentadas, não escondidas).
- **Oráculo externo**: `kicad-cli pcb drc --format json`, `sch erc`, `pcb export gerbers` em CI noturno (matriz de versões KiCad 10.x); `ngspice` para validar `.cir` e simulação; comparação Gerber×netlist interna + inspeção de Gerber aceito por KiCad/GerbView.
- **Fuzzing/diferencial**: parser S-expr, Gerber/Excellon, JSON de formato e geometria com fuzz determinístico em CI (corpus de mutações) até `cargo-fuzz` nightly; testes de propriedades (round-trip, invariantes de DSU/índice espacial, distâncias exatas vs amostragem densa, transformações de pad/pegada).
- **Números atuais como linha de base**: `pic_programmer` (63/247/370/6/111, 1 zona, 5 pontos de contorno — segundo `PCB.md` §7.3; não reverificado aqui por ausência do corpus), placa de 8 camadas (só F.Cu/B.Cu editáveis, resto preservado → cobertura parcial), os 76 testes EDA + 17 de UI + 2 de `pcb_fluxo`.

### 7.2 Testes headless e de UI

- **Modelo/engine (headless, sempre no CI)**: todos os testes atuais preservados; novos testes por regra DRC/ERC/paridade (positivo/negativo, âncoras, severidade, exclusão, fix, undo), sync (novas/alteradas/removidas/mantidas/sem pegada), conectividade incremental (ilhas, ratsnest, comprimento), roteador (45°/reto/arcos/via/clearance/undo), zonas (refill/idempotência/regras de ilha), simulação (contra solução analítica e ngspice), fabricação (golden bytes de Gerber/Excellon/CSV, hashes determinísticos, manifesto reprodutível), formatos (corpus).
- **UI headless**: harness de eventos sintéticos em torno de `egui::Context::run` (`RawInput` com `PointerMoved/Button`, `Key`, `Text`, `Ime`, `Modifiers`, foco), com o renderizador CPU determinístico e captura PNG; se `egui_kittest` for vendorizado, adotá-lo, senão manter harness próprio no `techne_eda_testkit`; com `techne_ui` nativa, harness equivalente sobre a árvore de widgets/testkit. Cobertura obrigatória: **todo atalho** (`⌘K/⌘P`, `⌘Z/⇧⌘Z`, `⌘S`, `F6`, `F8`, `A/B/E/⌥C`, `W/L/R/Del/Esc`, `X/V/PgUp/PgDn/F`, `↑/↓/Enter/Espaço/Tab`, `⌘Enter`) em cada palco e modalidade; nenhum atalho dispara com texto focado/popup/sheet/IME compondo; foco volta ao gatilho ao fechar sheet/drawer; `Esc` em dois estágios; foco visível; paleta com prefixos e limite; estados vazios/erro/stale; drag/rota/undo com eventos reais de ponteiro (não só chamadas de função).
- **Screenshots/golden**: render headless determinístico (CPU `tiny-skia`/`vello_cpu`) de cada tela/estado em 1× e 2×, claro/escuro/tema custom, janelas 640×400, 1024×768, 1440×900, 2940×1836; matriz de estados (`hover/focus/disabled/loading/empty/error/stale`, seleção, rota em andamento, achado marcado, folhas, drawers, paleta, bancada, Gerber viewer, 3D); comparação pixel a pixel com tolerância e revisão visual versionada; GPU smoke em macOS (Metal) e Linux (Vulkan/llvmpipe) para paridade com o fallback. Substituir o atual `ATELIET_SCREENSHOT` manual (que continua útil para debug) por suíte de regressão no CI.
- **Regressão de documentos**: `cargo fmt --check`, `clippy -D warnings` por crate novo (o baseline atual tem centenas de warnings; não bloquear a fase 0, limpar por crate); CI em macOS + Linux + Windows para engine/CLI/render CPU, macOS para app completo.

### 7.3 Benchmarks e orçamentos de desempenho

- **Harness (`techne_eda_testkit`)**: gerador de placas sintéticas (2/4/8 camadas, 100–100k primitivas, redes grandes GND/VCC, zonas, arcos, milhares de labels) + corpus real; medições com `criterion` (adicionar via vendor) ou harness próprio de amostras/percentis; baseline salvo em JSON e comparado no CI com limites de regressão.
- **Orçamentos (metas a calibrar em F0/F1):**
  - DRC/ERC/paridade full em 16k itens de cobre ≤ 100 ms (release, 1 thread); incremental pós-edição ≤ 10 ms; índice espacial O(n log n + k);
  - ratsnest/ilhas por revisão ≤ 2 ms para 10k itens; **zero** recomputação de netlist/ratsnest por quadro (cache por revisão, contador incremental);
  - frame 60 fps (≤ 8 ms parede, ≤ 4 ms CPU de cena) para 20k primitivas a 1440×900; 100k primitivas ≥ 30 fps com LOD/culling;
  - import/export KiCad 10 de `pic_programmer` ≤ 50 ms cada; parse de `.kicad_sch`/`.kicad_pcb` grande (5 MB) ≤ 100 ms; autosave atômico ≤ 20 ms; undo/redo ≤ 5 ms em 20k itens;
  - simulação fora da thread de UI se > 100 ms (job cancelável com progresso); nenhum bloqueio > 16 ms no UI thread em operação normal;
  - memória < 300 MB RSS para 100k primitivas; sem vazamento entre abertura/fechamento de projetos e ciclos de undo.
- **Medir hoje antes de mudar**: baseline de `ratsnest()` e `drc()` em `pic_programmer` e placas sintéticas (100/1k/5k/20k itens) e de tempo de quadro no `board_stage`; o O(n²) atual prevê crescimento quadrático (623 itens = 193.753 pares; 2.500 = 3,1 M; 16.000 = 128 M) e deve ser o primeiro gráfico do relatório de F0.

### 7.4 Acessibilidade e teclado

- **Automação**: habilitar `accesskit` no eframe imediatamente (ganho imediato para chrome/forms); para `techne_ui`, exigir que todo controle tenha `role`, `name`, `state`, ações e ordem de foco; teste automatizado que percorre a árvore AccessKit e falha se houver nó interativo sem nome/foco, ou canvas sem lista de objetos equivalente; teste de contraste (≥4,5:1 texto normal, ≥3:1 grandes/gráficos) usando `theme::contrast` em todos os pares de tokens/estados; teste de foco visível (anel/realce presente em todos os widgets focáveis); teste de `reduced_motion` desligando animações; teste de zoom 80–200% sem corte/sobreposição.
- **Teclado**: suíte E2E somente-teclado para o fluxo principal completo (novo projeto → biblioteca/fantasma → fio/rótulo → sync/revisão → rotear/via → verificação/corrigir → simulação → fabricar → montar), com asserts de foco, seleção e estado a cada passo; testes negativos (texto focado, IME, popup, sheet, modal); `Tab`/`Shift+Tab` no canvas/inspetor; anúncios de leitor de tela para achados e estados “desatualizado/parcial/falhou”.
- **Manual matricial**: VoiceOver (macOS), NVDA (Windows), Orca (Linux) em checklist por tela; navegação só de teclado em todas as ferramentas; contraste e themes claro/escuro/alto contraste; screenshots de foco visível.

---

## 8. Riscos, decisões e próximos passos recomendados

| risco | mitigação |
| --- | --- |
| tentar “paridade completa” numa rodada e não fechar nada | fases F0–F7 com entregas verticais completas, feature flags e critérios de saída mensuráveis; `PCB.md`/`FORMATOS.md` atualizados a cada fase |
| perda de dados em KiCad/legado | `.teda` + origem imutável + AST com spans + backup atômico + `diff` antes de aplicar + corpus round-trip no CI |
| performance de UI em placas grandes | `techne_render` retido/wgpu 30 + índice espacial + cache por revisão + jobs assíncronos; benchmarks como gate |
| dívida de egui/dual wgpu | `techne_render` compartilha wgpu 30 via eframe; migrar `motor` para wgpu 30 e retirar `motor` do `techne_core`/EDA; `techne_ui` nativa por último |
| acessibilidade ficar para depois | ativar AccessKit já em F0; contrato de a11y no `techne_ui` desde F3; testes automatizados e manuais em cada fase |
| licenças | clean-room: nenhum código GPL de KiCad/Kelvin; Backplane/OpenPE só padrões; registrar decisões e fontes |
| escopo de regras KiCad infinito | motor de regras com AST + cobertura honesta (`parcial/não verificado`) e lista de divergências; suportar subconjunto completo por classe de regra, nunca fingir “ok” |
| código atual frágil (`pcb_ui.rs` 9.6k linhas, `Dev` >150 campos) | F0 extrai sessão/undo/persistência para biblioteca e quebra a UI em módulos `pcb/*` antes de trocar render/engine; testes existentes como rede |

**Recomendação executiva:** aprovar (1) o caminho **híbrido egui-host → `techne_ui`/`techne_render` nativos**, (2) a criação dos crates `techne_eda_*` + `techne_render`/`techne_ui` com F0 (guardrails/extração) e F1 (modelo/engine transacional) imediatos, (3) o formato `.teda` + adaptador KiCad 10 com preservação por spans como condição de entrada de F2, e (4) o plano de verificação (corpus pinado + `kicad-cli` 10 em CI + golden screenshots + benchmarks + a11y) como contrato de aceite de cada fase. Sem isso, o Techne EDA continua um bom editor de 2 camadas, mas não alcança paridade de fluxo/ferramentas com KiCad 10, Kelvin, Backplane e OpenPE.

---

### Apêndice — evidências rápidas por arquivo (working tree)

- `core/src/eda.rs`: `Symbol` 12 variantes; `Comp.footprint`; `Schematic.extra`; `Schematic::add` menor número livre; `netlist` une labels de mesmo nome; `Pad/PadKind/FpMeta/Footprint/Track/Via/Pcb`; `DrcError { error, text, rule, x, y, refs, net, layer, side, fix }`; `DrcFix { TrackWidth, ViaSize, ViaDrill, PadSize }`; `DrcExclusion::matches`/`describe`; `DrcRules { clearance, min_track_width, min_via_size, min_via_drill, min_annular_ring, min_pad_size, edge_clearance, min_hole_clearance, severity, exclusions }`; `DrcReport`.
- `core/src/eda/checks.rs`: `RULE_IDS` (27); `default_severity`; `apply_severities`; `apply_fix`; `drc` (pads/trilhas/vias por item + pares O(n²) linhas 625–626); `erc`/`parity` (impl em `Schematic`/`Pcb`); `report_markdown`; `segment_conflict` (checagem ao vivo da rota).
- `core/src/eda/connect.rs`: `PadBox`, distâncias exatas, `net_islands` O(n²) por rede, `ratsnest`, `net_island_count`, `net_length`, `pads_connected`, `board_nets`.
- `core/src/eda/gerber.rs`: `parse_gerber`, `parse_excellon`, `load_fab_dir`, `verify_dir`; avisos para `G36/G37`, `LPC`, macros, arcos.
- `core/src/eda/fab.rs`: `gerber_layer`, `gerber_mask`, `gerber_edge`, `gerber_silk`, `excellon_drill`, `svg`, `bom_csv`, `pos_csv`, `fab_files`, `manifest_json` (sha256 + `generated_at`), `fabricacao_md`, `preflight`, `write_fab_package` (`from_utf8_lossy` + `write_atomic` texto), `ibom_html`, `write_ibom`.
- `core/src/eda/kicad.rs`: `MAX_KICAD_VERSION=20260206`; parser S-expr com `raw()`; `import_pcb` (relatório, preservados, contorno `gr_rect/line/poly/arc/circle`); `export_pcb` (versão 20260206, generator techne 10.0); `import_mod` só `footprint`/`module`; `import_sym`; `import_sch`/`export_sch` (export `version 20231120`, sem UI).
- `core/src/eda/sim.rs`: `parse_eng`, `Unsupported`, `Derived`, `derive_circuit`.
- `core/src/eda/sync.rs`: `PadTemplate`, `FootprintTemplate`, `SyncKind`, `SyncReport::summary`, `plan_sync`.
- `src/studios/dev/pcb_ui.rs`: cores de canvas (linhas 19–89), câmera (92–165), helpers de hit/rota (167–240), `Dev::placa` (412), `handle_pcb_keys` (474), `top_bar` (562), `open_sync` (948), `apply_sync` (964), `apply_import` (979), sheets (1.223+), `gerber_sheet` (2.357), `schematic_stage` (2.738), `board_stage` (3.475), `inspector`/abas (5.667+), `inspector_checks` (6.892), paleta (7.398–8.000), `library_drawer` (8.009), `run_sim` síncrono (8.277), `sim_drawer`/plot (8.342/8.806), testes (8.904+), `iso_tests` (9.595).
- `src/studios/dev.rs`: `Mode/EngineWorkspace/PlacaView`; `Cfg`/`dev.json`; `Dev` (campos 407–614); `refresh` (838), `save` (1.069), `remember_pcb_label`/`pcb_touch`/`pcb_field_changed`/`pcb_field_focus`/`pcb_field_blur`/`schedule_checks`/`recompute_checks` (1.190–1.300), `pcb_save_now` (1.309), `record_history` (~1.360), `restore_history`, `watched_disk_files`/`check_external_change` (1.500+), `backup_pcb` (1.677), `undo_pcb`/`redo_pcb` (1.708/1.726), `save_pcb_prefs`, `pcb_poll` (1.641), `dev_ui` (3.188).
- `src/app.rs`: `screenshot_if_requested` (1.877–1.910); `impl eframe::App::ui` (1.916–2.176); breakpoint 960 px em 2.094; `src/main.rs`: `ATELIET_WINDOW` (105), `with_inner_size` (113), `NativeOptions`/`run_native` (123–173).
- `Cargo.toml` raiz: features/deps/perfis acima; `.github/workflows/ci.yml`: `cargo test -p techne --features screenshot` + `cargo build --release -p techne` em `macos-latest`, sem lint/Windows/Linux/corpus.
