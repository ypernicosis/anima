# pesquisa — interfaces de referência

> o que estudamos, o que copiamos (comportamento), o que não copiamos (código),
> e onde está a evidência.

## 1. licenças (checado em 2026-12-09)

| projeto | licença | o que podemos fazer |
| --- | --- | --- |
| [EffectCraft](https://github.com/storytold/effectcraft) | MIT OR Apache-2.0 | ler código, citar trechos com atribuição, reimplementar |
| [Godot](https://github.com/godotengine/godot) | MIT | ler código, citar com atribuição |
| [Zed](https://github.com/zed-industries/zed) | GPL-3.0 (e AGPL no servidor) | **somente observar comportamento/UI**; nenhuma linha copiada |
| [KiCad](https://github.com/KiCad/kicad-source-mirror) | GPL-3.0 | **somente observar comportamento/UI**; nenhuma linha copiada |
| [Blender](https://github.com/blender/blender) | GPL-2.0-or-later | **somente observar comportamento/UI**; nenhuma linha copiada |

Regra da casa: interface é ideia; código é texto. Ideia se estuda, texto não se
copia de GPL. Onde a referência é MIT/Apache, o trecho citado leva crédito no
`THIRD_PARTY_NOTICES.md`.

## 2. EffectCraft — cinema

Referência local: `/Applications/EffectCraft.app` (0.26) e fonte em
`.work/refs/effectcraft-main` (MIT/Apache).

Layout observado (dock, tema escuro, acento azul):

```
┌ barra de ferramentas (seleção, mão, zoom, câmera, formas, caneta, texto,
│  pincel, borracha, puppet, ímã) + workspaces (inicial, revisão, aprender…)
├───────────────┬────────────────────────────────┬──────────────────┐
│ projeto       │ composição / camada            │ preview          │
│ (busca,       │ (viewer, checkerboard, régua)  │ (player, time)   │
│  lista,       │                                ├──────────────────┤
│  colunas)     │                                │ propriedades     │
│               │                                │ efeitos, alinhar │
├───────────────┴────────────────────────────────┴──────────────────┤
│ linha do tempo | fila de renderização                              │
│ (camadas, chaves, curvas, marcadores)                              │
└───────────────────────────────────────────────────────────────────┘
```

Fatos de implementação que valem para nós:

- O dock é uma árvore de splits + abas, com painéis arrastáveis; o estado é
  serializado (versão 4 no workspace). Nós já temos `egui_tiles`? Não; o
  techne desenha splits fixos. Para a paridade L1, splits fixos com abas
  bastam; o encaixe arrastável fica para L2.
- O viewer tem zoom/pan, régua, guias, grade de transparência, canais RGB, e
  um "home" com botão primário "nova composição".
- A timeline mostra camadas, chaves (losangos), curvas (graph editor),
  marcadores e columns configuráveis.
- Painéis: Project, Composition, Layer, Preview, Properties, Align, Audio,
  Brushes, Paint, EffectsPresets, Footage, Timeline, RenderQueue.
- Tema: superfícies quase pretas, separadores de 1 px, acento azul, tipografia
  pequena. Nós trocamos o azul pelo azul não-fotográfico e o preto pelo nanquim
  do ateliet.

O que já existe no techne: `Core/compositor` com camadas, keyframes, efeitos,
blend, render e export; `cinema.rs` com menu, viewer, timeline, curvas,
alinhamento, presets e batidas. Falta a **forma do dock** e os painéis do
EffectCraft, não o motor.

## 3. Blender — modelagem

Referência: Blender 4.x instalado em `/Applications/Blender.app`.

Layout canônico:

```
┌ topo: arquivo editar render janela ajuda | layout modelagem sculpt uv shading…
├───────┬───────────────────────────────┬──────────────────────────┐
│ rail  │ viewport 3D                   │ outliner (coleções)      │
│ (sel, │ (grade, eixos, gizmo, câmera, │                          │
│ mover,│  objeto/editar, snap)          ├──────────────────────────┤
│ girar,│                               │ propriedades             │
│ escala│                               │ (transform, modificadores│
│ ...)  │                               │  materiais, render)      │
├───────┴───────────────────────────────┴──────────────────────────┤
│ linha do tempo / dope sheet                                      │
└──────────────────────────────────────────────────────────────────┘
```

Gramática: `Tab` objeto↔editar; `G/R/S` mover/girar/escalar; `Shift+A` adicionar;
`X` apagar; `E` extrudar; `Ctrl+R` loop cut; `1/2/3` vértice/aresta/face;
`N` painel lateral; `T` barra de ferramentas; `Z` shading; botão do meio orbita;
`Shift+botão do meio` pan; roda zoom. O techne já tem `model.rs` com data-blocks,
BMesh, depsgraph, catmull-clark, espelho, matriz, espessura, chanfro, viewport
por software, `.tmodel`/OBJ/STL. Falta a **cara de Blender** (workspaces, rail,
outliner, propriedades, gizmo, modos) e atalhos.

## 4. Godot — motor de jogos

Referência: Godot 4.x em `/Applications/Godot_mono.app`.

Layout: botões 2D / 3D / Script / AssetLib no topo; play/pause no canto; dock
Scene (árvore) à esquerda; FileSystem embaixo dela; Inspector à direita;
viewport central; bottom panel com Output, Debugger, Audio, Animation,
Shader. Gramática: criar nó (Ctrl+A), salvar cena (Ctrl+S), rodar (F5), parar
(F8), alternar inspector, arrastar nó para outro, sinais.

No techne, o dev studio já tem um motor 3D próprio (`motor`), luz de sprite,
normal map e shader. A entrega é a **cara de Godot** em volta de um projeto de
jogo: cena, inspector, output, play.

## 5. Zed — editor de código

Referência: Zed instalado em `/Applications/Zed.app`.

Layout: barra de título com projeto e botões; árvore de arquivos à esquerda;
abas + breadcrumbs; editor central com gutter, syntax highlight, seleção
múltipla, command palette (Cmd+Shift+P), busca (Cmd+F), git gutter; painel de
colaboração/IA à direita; terminal embaixo (`Ctrl+``). Gramática: Vim/helix
opcional, mas o essencial é abrir rápido, editar sem lag, navegar por símbolos.
No techne, o dev studio tem editor de projeto e execução de comandos; a entrega
é a **cara de Zed** + integração com o código do jogo (abrir o script do nó,
salvar e recarregar a cena).

## 6. KiCad — eletrônica

Referência: KiCad 8/9 (não instalado; estudo por documentação e screenshots).

Layout: project manager; Eeschema (esquema) e Pcbnew (placa) em janelas/abas;
rail de ferramentas à esquerda; propriedades à direita; camadas (F.Cu, B.Cu,
silkscreen…) com cores; DRC; ratsnest; footprint editor. O techne dev já tem
esquema, fios, netlist, placa, pegadas, pads, trilhas, vias, ratsnest, DRC e
exportação KiCad/Gerber/SVG. A entrega é a **cara de KiCad** (abas, rail,
camadas, DRC) sobre esse motor.

## 7. princípios de interface que extraímos

1. **Uma barra de menus fina + uma barra de ferramentas** — nunca três níveis
   de cromo antes do conteúdo.
2. **Painéis com cabeçalho pequeno em versalete** — o conteúdo manda.
3. **Atalhos de uma tecla para as ações de todo dia** — espaço toca, Tab muda
   de modo, G move.
4. **Estado vazio com uma ação primária** — "nova composição", "abrir cena".
5. **Densidade alta, respiro por hierarquia** — 11–12 px de texto, 1 px de
   separador, 4/8 px de grade.
6. **Cor é informação** — acento só no que está ativo/selecionado; o resto é
   papel, nanquim e cinza.
7. **Nada de gradiente decorativo, sombra pesada ou ícone genérico** — a marca
   é geometria, não enfeite.

## 8. ferramentas e bibliotecas pesquisadas

- `egui`/`eframe` 0.38 — já é a base dos dois apps; imediato, sem webview.
- `egui_tiles` — dock com abas e splits arrastáveis (candidato para L2).
- `tree-sitter` + `tree-sitter-rust`/`gdscript` — syntax highlight real para o
  editor de código (L2; L1 usa o tokenizador da casa).
- `rustybuzz`/`cosmic-text` — texto e shaping, se o egui não bastar.
- `wgpu` — já usado pelo eframe; o motor 3D próprio já desenha em CPU/GPU.
- `notify` — watcher de vault já usado.
- `cargo-nextest`, `insta` — testes rápidos e snapshots (QA).
- `sccache` — cache de compilação se o disco/CPU apertar.
- `launchd` — agente de limpeza no macOS (sem cron).
- `starship`/`just` — atalhos de tarefas; `just` para os comandos do repo.

## 9. o que não vamos fazer

- Copiar código GPL de Blender/KiCad/Zed.
- Reimplementar 100% de quatro aplicativos de décadas nesta rodada.
- Usar Electron/webview para "parecer" nativo.
- Inventar uma quarta linguagem de plugin; o contrato é arquivo + CLI.

## 10. links

- EffectCraft: https://github.com/storytold/effectcraft
- Blender: https://github.com/blender/blender — manual: https://docs.blender.org/manual/en/latest/
- Godot: https://github.com/godotengine/godot — docs: https://docs.godotengine.org/
- Zed: https://github.com/zed-industries/zed — docs: https://zed.dev/docs
- KiCad: https://github.com/KiCad/kicad-source-mirror — docs: https://docs.kicad.org/
