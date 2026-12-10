# relatório — a suíte anima nesta rodada

> data: 2026-12-10. tudo aqui tem prova em commit, teste ou screenshot; o que
> não ficou pronto está dito como lacuna.

## 1. o que existe agora

| peça | estado | onde |
| --- | --- | --- |
| **anima** (porta da suíte) | repo público, lançador nativo, cli, temas, `.app` | https://github.com/ypernicosis/anima |
| **marca anima** | engrenagem aberta, wordmark, ícones, spec | `anima/brand/` |
| **marca techne** | engrenagem sólida, ícone do app regenerado | `techne/brand/`, `techne/icons/` |
| **cinema** | shell EffectCraft (dock, viewer, projeto, propriedades, timeline, fila) | `techne/src/studios/cinema.rs` |
| **visual/modelagem** | shell Blender (workspaces, viewport, outliner, propriedades, objeto/editar) | `techne/src/studios/model.rs` |
| **dev** | modos jogo (Godot), código (Zed) e placa (KiCad) | `techne/src/studios/dev.rs` |
| **home/ux** | continuação, keycaps 1–5, obras com `falta …` | `techne/src/studios/home.rs` |
| **ateliet** | notas/journal/leitor/tracker; estúdios fora; ponte para o techne | `ateliet/` |
| **limpeza** | `anima-clean` em Rust + LaunchAgent instalado | `anima/crates/anima-clean`, `~/Library/LaunchAgents/ai.anima.clean.plist` |
| **inspiração** | 16 imagens medidas, paletas e tokens | `anima/design/` |
| **qa** | 44 testes anima + 125 ateliet + **71 de estúdio/212 da techne**, bugs b1–b8 | `anima/docs/QA.md`, `techne/docs/QA_TECHNE.md` |

## 2. a fronteira ateliet × techne

- `src/` do ateliet: **75.113 → 45.180 linhas** (66 arquivos, +1.599/−31.446).
- saíram: Scriptorium/enredo/mundo/mapas/capa/diagramação, editor de
  storyboard, modo imagens/CLIP/Pinterest, trilha do livro, menu “/”.
- ficaram: notas, journal, leitor, tracker, quadro, prévia de mídia.
- o ateliet agora abre `.storyboard`/`.clip` no **techne visual**, tem a paleta
  `abrir no techne: letter/visual/cinema/audio/dev` e `⌘⌥T` para o visual.
- prova: `cargo test` do ateliet **119 passed**, `docs/DEDUP.md`, screenshots
  `docs/evidencia/ateliet-depois.png` e `ateliet-paleta.png`.

## 3. o que cada estúdio entrega (L0/L1)

### cinema × EffectCraft
dock com projeto/viewer/propriedades/linha do tempo, fila de renderização,
efeitos pesquisáveis, chaves, playhead, atalhos e estado vazio com criação
inline. Importa/exporta `.ecproj`, salva `.tcinema`, exporta MP4. Correção de
escala dupla no compositor. **17 testes** verdes (undo, save atômico, aviso ao sair).
Screenshots: `techne/docs/evidencia/cinema-vazio.png`, `cinema-camadas.png`.
Lacunas: dock arrastável, bezier real, áudio na timeline.

### visual × Blender
workspaces layout/modelagem/sombreamento (os outros aparecem “em breve”),
viewport com grade/eixos/gizmo, outliner, propriedades, objeto/editar
(vértice/aresta/face), G/R/S, extrudar/inset/loop cut, modificadores, materiais,
`.tmodel`/OBJ/STL. **9 testes** verdes (undo, save atômico, aviso ao sair).
Screenshots: `visual-objeto.png`, `visual-editar.png`.
Lacunas: faca, escultura/UV/animação, render de produção, snap a geometria.

### dev × Godot/Zed/KiCad
modos explícitos `jogo`/`código`/`placa`; árvore de cena, inspector, viewport,
saída; editor com abas, números de linha, highlight e paleta; esquema/placa com
camadas, DRC e ratsnest. **32 testes** verdes (undo, saves atômicos, física no play, biblioteca KiCad).
Screenshots: `techne/docs/evidencia/dev-jogo.png` (+ código/placa).
Lacunas: física/colisão, LSP/terminal, biblioteca KiCad, SPICE.

### home
faixa `continuar`, cinco estúdios com keycaps, contagem e último arquivo,
obras com `falta …`, onboarding em duas linhas, status bar contextual.
**20 testes** verdes. Fricção medida em `techne/docs/UX.md`.
Screenshot: `techne/docs/evidencia/home-depois.png`.

## 4. qa

- anima: `cargo fmt --check`, `clippy -D warnings`, `cargo test` → **44 passed**;
  `.app` release validado (`plutil`, Mach-O, `--version`).
- techne: **71 testes de estúdio** e **212 da suíte inteira** (9 ignorados de
  benchmark), clippy limpo; CI em `.github/workflows/ci.yml`.
- ateliet: **128 testes**; CI Linux/Windows verde (macOS local, runner cancelou).
- lote L1+ fechado: undo/⌘Z, saves atômicos, aviso ao sair, física/play,
  biblioteca KiCad e cromo do ateliet. Ver `docs/LACUNAS_FECHADAS.md`.
- clone novo: b8 corrigido (`members` não lista mais `character-cli`, que é
  local e está no `.gitignore`), provado com `git archive`.
- bugs b1–b7: `cargo run` ambíguo, `dist` fora do gitignore, vault morto,
  caminho relativo, `..`, `--studio` silencioso, erros de config descartados.
  b5 (nome de `..`) fica documentado; os demais corrigidos.
- limpeza: dry-run/`--now` testados, lock, symlink, whitelist; instalado.
- o que ainda não é testado: UI egui no Windows/Linux, notarização,
  multiplayer do Zed, plugins de terceiros.

## 5. como abrir

```sh
open /Applications/anima.app          # a porta (instalada)
anima --list                          # modos e último vault
anima --open techne --studio cinema   # direto no estúdio
```

O `anima.app` está em `/Applications/anima.app`; o techne e o ateliet
instalados foram atualizados com os binários release desta rodada (o techne já
mostra a engrenagem sólida no hub). O `anima-clean` e o LaunchAgent estão
instalados. Fim da rodada: **22 GB livres** (o agente de limpeza só age em
2 GB). Os binários podem ser recompilados com `cargo run --release` em cada
repo.

## 6. o que não é

Não são clones completos de Blender, Godot, Zed ou KiCad: são a **gramática de
interface e o fluxo principal** em Rust, com a matriz honesta de paridade em
`anima/docs/PARIDADE.md` e nos `*-paridade.md` de cada estúdio. O que falta está
listado, sem botão que finge funcionar.

## 7. créditos e licenças

EffectCraft (MIT/Apache) e Godot (MIT) foram estudados e citados; Blender,
Zed e KiCad (GPL) foram estudados por comportamento, sem copiar código. Ver
`techne/THIRD_PARTY_NOTICES.md`. Fontes Inter/Newsreader sob SIL OFL 1.1.
