# Formatos do techne

O techne não guarda o trabalho em um banco: guarda arquivos. Cada estúdio tem
um formato nativo próprio, e todos usam o mesmo **pacote techne** por baixo.

## O pacote techne

Um arquivo `.t*` é um zip com:

```
manifest.json     formato, versão, tipo, título, gerador, data, assets, fonte
content.json      o modelo do estúdio (texto, comp, malha, esquema, placa…)
assets/…          imagens, áudio, vídeo, texturas, fontes (quando embutidos)
preview.png       uma prévia opcional
```

O `manifest.json` começa com `"format": "techne/1"`. A implementação é
`core/src/native.rs`; ler e gravar é a mesma função para todos os tipos. O
arquivo pode ser aberto por qualquer versão futura que entenda o `kind`; o
`content.json` é versionado pelo próprio modelo.

| formato | tipo | conteúdo |
| --- | --- | --- |
| `.ttext` | texto | Markdown + metadados |
| `.tbook` | livro | capítulos, autor, sinopse |
| `.taudio` | áudio | sessão (faixas, clipes, fades, ganho, BPM, marcadores) ou o antigo corte/beat |
| `.tcinema` | cinema | pacote `techne.tcinema/2`: `Comp` (camadas motion, keyframes com curva/resposta, efeitos) + `export` (codec/bitrate/resolução), `stages3d` (`Stage3D`: fontes `.tmodel`/`.glb`/`.gltf`/OBJ, trilhas de objeto/câmera/luz, ossos/skinning, shape keys, actions), `anim2d` (`Animation2D`: fonte `.storyboard`/`.clip`/PSD/imagem — convertível em `.storyboard` editável —, fps, holds/loop/papéis, onion/light table) e `edit` (`NleTimeline`: faixas, clipes, transições, cor). Campos novos são opcionais: `.tcinema` antigo e `.comp.json` continuam abrindo |
| `.tmodel` | 3D | a cena da modelagem: objetos, transforms, pilha de modificadores, materiais, arrays de vértices/faces e chaves de transform (`interp` linear/ease/constant/bezier com `ease` Bézier opcional) (JSON legível) |
| `.tanima` | projeto 3D | projeto nativo tipado da Engine de jogos (`[tanima format=2]`, análogo a `project.godot`): `uid`, seções `application` (nome, cena principal, cenas, `assets_dir`), `autoload`, `input`, `layer_names`, `rendering`, `physics`, `meta` e seções/campos desconhecidos preservados; `get_setting`/`set_setting`; JSON legado `anima.projeto` v1 continua sendo lido e migra ao salvar. Ver [TIPAGEM_ARQUIVOS.md](TIPAGEM_ARQUIVOS.md) |
| `.tcena` | cena 3D | **exclusivo** da cena nativa da Engine de jogos (`[tcena format=2]`, análogo a `.tscn`): UID, raiz explícita, nós tipados (`[node]` com tipo, pai, owner, groups, `unique_name_in_owner`), propriedades tipadas (`Transform3D`, `NodePath`, `Variant`), `[ext_resource]`/`[sub_resource]`, instância de subcena e `pack`/`instantiate`; JSON legado `anima.cena` v1 é lido e migra ao salvar. Projetos de cidade/cenário usam `.tcidade` |
| `.tcidade` | cidade/cenário | projeto da ferramenta de construção de cidade/cenários (`cinematica`, JSON `techne.tcidade`): `shot` (câmera/luz/céu), `look` (atmosfera/grau), `scene` (geradores de quarteirões, cidade, árvores, trânsito, pessoas etc.) e `meta`. Não é um formato de filme: é a origem da skill `cinematic-blender-shots` transformada em construtor de cenários para jogos. Arquivos antigos `.tcena` com `format: "techne.tcena"` são detectados pelo campo `format`, lidos e migrados para `.tcidade` ao salvar |
| `.trec` | recurso 3D | recurso nativo tipado (`[trec format=1 type="Material|Mesh|Environment|Texture|Animation|Script|..."]`): `uid`, propriedades `Variant`, `ExtResource`/`SubResource`, recursos embutidos; `ResourceLoader`/`ResourceSaver` com cache e resolução por UID + fallback por caminho |
| `.tmat` | material 3D | alias legado de recurso Material: JSON antigo `anima.material` v1 e arquivos tipados são aceitos na leitura; ao salvar grava o recurso tipado (formato `.trec`/Material, mantendo a extensão `.tmat` como alias) com `uid`, `albedo` RGBA, mapas opcionais, `metallic`, `roughness`, `emission` e `meta` |
| `.tscript` | script 3D | recurso Script tipado (análogo a `.gd`): `uid`, `extends`, `class_name`, `signals`, `exports`, `methods` com corpo preservado; anexável a nós (`Node.script`). Sem runtime de execução/GDScript (metadado tipado; lacuna documentada) |
| `.timport` | importação 3D | sidecar tipado de importação (análogo a `.import`): `source`, `importer`, `options`, `dest`, `hash`, `uid` e `needs_reimport`; hash determinístico e detecção de reimportação |
| `.tsch` | esquema | pacote snapshot (`manifest.json` + `content.json`) de componentes, fios, rótulos e pegadas atribuídas |
| `.tpcb` | placa | pacote snapshot de pegadas, pads, trilhas, vias, contorno e dados preservados |
| `.twork` | obra | produtos ligados (reservado) |
| `.storyboard` | visual | o formato de storyboard já existente |
| `.tlight` | luz | preset de luz de sprite (o cinema/dev podem salvar a receita; hoje o efeito vive no `.tcinema`) |

## Importar e exportar

Implementado e testado neste repositório:

| origem/destino | entra | sai |
| --- | --- | --- |
| **EffectCraft / ArtCraft** | `.ecproj` → composição | `.ecproj` de uma composição (texto, sólido, forma, imagem, vídeo, transform, opacidade, keyframes) |
| **Adobe / PhotoCraft** | `.psd`/`.psb` → storyboard em camadas | PNG/SVG/PDF pelas exportações de imagem; MP4/MOV/WebM pelo cinema |
| **Clip Studio Paint** | `.clip` → storyboard em camadas | PNG/SVG pelos quadros |
| **WordCraft / Word** | `.docx`, `.odt` → nota Markdown; `.md`/`.txt`/`.html` | `.docx`/`.epub`/`.pdf` pelo Scriptorium; `.ttext`/`.tbook` |
| **`.teda`** | **Techne EDA** | projeto nativo Techne EDA v1.0.0: zip determinístico com JSON canônico, coordenadas em nanômetros inteiros (`Nm` = `i64`), ângulos `Angle` (1e-4°), documentos (`project.json`, `board.json`, `schematic.json`, `sheets/*.json`, `libraries/*`, `edits/board.json`, `rules.json`, `assembly.json`, `simulation.json`), manifest com sha256/bytes/kind, `source/` imutável, `preserved/`, `history/` deduplicado por hash, `derived/`; edições tipadas versionadas no histórico; CLI `teda` (`new/info/verify/commit/log/extract/diff/restore`), `teda-kicad` (`import-project`/`export-project` + inspect/normalize), `teda-edit`, `teda-check`, `techne-render`; ver seção abaixo e [PARIDADE_TECHNE_EDA.md](PARIDADE_TECHNE_EDA.md) |
| **KiCad** | `.kicad_pcb` KiCad 6–10 (`version` até `20260206`): pegadas, pads (número, rede, forma retângulo/arredondado/oval/círculo, furo THT/NPTH, rotação), trilhas F.Cu/B.Cu, vias passantes, contorno por `gr_rect`/`gr_line`/`gr_poly`/`gr_arc`/`gr_circle` em `Edge.Cuts`, origem; zonas, gráficos, textos, dimensões, grupos, camadas internas, arcos e vias cegas ficam **preservados** (re-emitidos) e listados na cobertura; lê `.kicad_mod`/`.kicad_sym` como biblioteca aproximada, Gerber X2/RS-274X e Excellon produzidos pelo app | `.kicad_pcb` KiCad 10 (`version 20260206`, `generator "techne"`), Gerber X2 (F.Cu, B.Cu, F.Mask, B.Mask, F.SilkS, B.SilkS, Edge.Cuts — seda simplificada), Excellon `furos.drl`, `.svg`, `bom.csv`, `posicao.csv`, `manifest.json`, `FABRICACAO.md`, `ibom.html` opcional, `Dev/historico/*.json` e (verificação) `Dev/relatorio-verificacao.md`; o visualizador Gerber relê o pacote e confere contra a netlist |
| **Altium / Proteus** | — (formatos binários proprietários) | Gerber X2 + Excellon + BOM/posição para fabricação, netlist CSV e SPICE; KiCad como ponte |
| **ngspice / LTspice / Proteus** | — | `.cir` SPICE |
| **Godot 4 (texto) — ponte opcional** | `project.godot`, `.tscn`, `.tres` → `.tanima`/`.tcena`/`.tmat` via `godot_ponte` (importador/exportador externo opcional; a tipagem nativa **não** depende de Godot); `.gd`, `.glb` e demais assets copiados; `.res` binário opaco | `.tscn`, `.tres`, `project.godot` e assets (detalhes e limites em [GODOT.md](GODOT.md)) |
| **SolidCraft / Blender / CAD** | OBJ/glTF/GLB (incluindo skins e morph targets no cinema) na modelagem; `.clip`/PSD na pintura | OBJ e STL da cena avaliada; o `.tmodel` guarda a cena inteira; o palco 3D com rig/morph/animação vive no `.tcinema` |
| **Sistemas de áudio** | WAV/RF64/AIFF (leitura direta), MP3/FLAC/OGG/M4A/AAC/Opus (ffmpeg) | WAV 16/24/float 32 (mix, stems, corte), MP3 |
| **Vídeo** | MP4/MOV/MKV/WebM/AVI/M4V | MP4 H.264 pelo ffmpeg |
| **Imagem** | PNG/JPG/JPEG/WebP/GIF/SVG | PNG/SVG |

O que ainda depende de uma ponte externa está marcado assim de propósito: o
techne não finge ler formatos binários que não implementa. Para Altium e
Proteus, Gerber + CSV + SPICE são o caminho universal; para Adobe e Clip
Studio, o PSD/CLIP entram e os quadros saem em PNG/SVG/PDF.

## `.teda` — projeto nativo do Techne EDA

O `.teda` é um zip determinístico (ordem fixa, `stored`, sem relógio) com JSON
canônico (chaves ordenadas), coordenadas em nanômetros inteiros e histórico
endereçado por hash. Ele é a **fonte da verdade**; os formatos KiCad são
projeções/importações e os originais importados ficam intactos em `source/`.

```
manifest.json          formato, versão, min_reader, lista de arquivos (bytes/sha256/kind)
project.json           nome, gerador, origem, cobertura, import (pro/kicad_pcb/schematics/libraries)
board.json             resumo tipado da placa em nm (camadas, redes, pegadas, pads, trilhas, arcos, vias, zonas, desenhos)
schematic.json         resumo tipado do esquema (símbolos, fios/buses, rótulos, folhas, junções, no-connect, lib_symbols)
sheets/*.json          resumos das demais folhas hierárquicas
libraries/...          resumos de pegadas/símbolos locais (o original fica em source/)
edits/board.json       edições tipadas sobre a placa preservada: { schema: "techne.teda.board_edits/1", edits: [BoardEdit...] }
history/index.json     linha do tempo (hash, pai, rótulo, autor, tempo lógico)
history/<hash>.json    snapshot canônico dos documentos (inclui edits/board.json) — restauração por hash
source/...             originais imutáveis (projeto, placa, folhas, regras, bibliotecas, fp-lib-table/sym-lib-table, .kicad_prl/.kicad_wks e modelos SPICE/IBIS; caminhos reais, inclusive espaços/acentos)
derived/...            derivados/caches (por exemplo relatórios DRC/ERC, renders), nunca fonte da verdade
```

- **`edits/board.json`**: lista ordenada de operações tipadas —
  `move_footprint { reference, x_nm, y_nm, rotation_deg? }`,
  `set_footprint_value { reference, value }`, `add_net { name }`,
  `add_track { layer, start_nm, end_nm, width_nm, net? }` e
  `add_via { at_nm, diameter_nm, drill_nm, net? }`. O `.teda` guarda a origem
  imutável + a receita de edição; o texto KiCad atual é sempre regenerado pelo
  engine Kelvin de forma **determinística** (UUIDs UUIDv5 para itens novos e
  `Kiid::with_scene_ids` para UUIDs gerados na carga), então render, DRC/ERC,
  exportação e diff são reprodutíveis. `edits/board.json` entra nos snapshots
  de `history/`; restaurar uma revisão restaura também as edições.
- **Edição**: `teda-edit apply <entrada.teda> <ops.json> [--out saida.teda]`
  valida e aplica de forma transacional (se qualquer operação falhar, nada
  muda), registra revisão e grava atomicamente; `teda-edit board` materializa
  o `.kicad_pcb` atual (com edições); `teda-edit show` inspeciona as edições.
- **Compatibilidade**: `teda-kicad import-project` importa `.kicad_pro` +
  `.kicad_pcb` + `.kicad_sch` + `.kicad_dru` + bibliotecas locais; a mesma
  pasta de um `.teda` pode ser exportada de volta. Sem edições, `export-project`
  reexporta os bytes de `source/` (roundtrip byte a byte); com edições, a placa
  exportada vem do modelo `source/ + edits/board.json` e os demais arquivos
  continuam sendo os originais. `--normalize` relê/reescreve pelo engine.
- **Render/checagem**: `techne-render` gera PNG de placa (GPU wgpu/Kelvin,
  fallback CPU tiny-skia automático, ou `--backend cpu`) e de folha
  esquemática; `techne-render teda`/`teda-sch` aplicam as edições antes de
  desenhar. `teda-check teda` aplica as edições antes do DRC; `teda-check pcb`
  e `teda-check sch` retornam DRC/ERC estruturado (paridade com o CLI Kelvin).
- **Camadas/versões**: v1.0.0, leitura compatível via `semver`/`min_reader`;
  documentos desconhecidos são preservados como blobs; caminhos são
  neutralizados contra traversal; escrita atômica (`fsync` + rename).

## Engine de jogos 3D (motor)

O projeto é uma pasta com um `.tanima` (projeto nativo tipado em texto novo;
JSON `anima.projeto` v1 legado ainda abre e migra ao salvar), cenas `.tcena`
(`[tcena format=2]`; JSON `anima.cena` v1 legado ainda abre e migra), recursos
`.trec`, materiais `.tmat` (alias legado de Material) e scripts `.tscript`,
além dos sidecars `.timport` e assets (`.glb`, `.tmodel`, texturas). A tipagem
nativa é semanticamente equivalente à do Godot — projeto em seções, cena com
raiz/nós/propriedades tipadas, `ext_resource`/`sub_resource`, instância de
subcena, `Variant`, `NodePath`, UIDs estáveis e `ResourceLoader`/`ResourceSaver`
com cache —, mas é própria do motor, sem interoperabilidade nem dependência de
Godot; detalhes em [TIPAGEM_ARQUIVOS.md](TIPAGEM_ARQUIVOS.md). O `motor` lê e
grava esses arquivos, resolve caminhos confinados à raiz do projeto
(`assets_dir` incluído), roda física 3D determinística em passo de 1/60 s e
gera prévia em CPU sem janela/GPU. Os materiais `.tmat` aceitam
`albedo_texture` e os mapas opcionais `normal_texture` (OpenGL),
`roughness_texture`, `ao_texture` e `height_texture`; a aba **peel** e a aba
**mapsynth** gravam esses PNGs em `assets/texturas/` e atualizam o `.tmat` do
nó alvo (veja `docs/PEEL.md` e `docs/MAPSYNTH.md`). O `godot_ponte` permanece
como importador/exportador **externo opcional** (ponte Godot), fora da
tipagem nativa.

O bundle de distribuição é uma pasta `anima.game` v2 com `manifest.json`
(`format: "anima.game"`, `version: 2`, `engine: "anima-engine-3d"`, projeto,
cenas, materiais, assets, scripts e `missing`) e os arquivos referenciados. A
importação/exportação Godot 4 usa a crate `godot_ponte` (mesma pasta de
projeto, CLI `godot-ponte importar|exportar` e menu **Godot…** do workspace
Jogo 3D). O `motor` lê `.glb` e `.tmodel` como `mesh` de um `mesh_instance`; **não lê
`.obj`** (nem `.gltf` separado). O cinema pode exportar `.obj`/`.tmodel`, mas
apenas `.tmodel` é carregável pelo `motor` (e a exportação Godot omite
`.tmodel`/`.obj` com aviso, mantendo o nó e o transform); para levar um modelo
ao `motor`, use `.glb` ou `.tmodel`. Para o mapa completo de nós, campos e
limitações, veja [ESTUDIOS.md](ESTUDIOS.md), [motor/README.md](../motor/README.md)
e [GODOT.md](GODOT.md).

## O cofre compartilhado

O techne e o ateliet abrem **a mesma pasta**. Cada um tem a sua área de
configuração, sem locks:

- `.anima/ateliet/` — preferências e índice do ateliet;
- `.anima/techne/` — preferências, obras, LLM, OpenCode, dev, beat;
- `.md`, `.canvas`, `.base`, `.pdf` — as notas do ateliet;
- `.t*` (`.ttext`, `.tbook`, `.tmodel`, `.tanima`, `.tcena`, `.tcidade`,
  `.trec`, `.tmat`, `.tscript`, `.timport`, `.tcinema`, `.tsch`, `.tpcb`,
  `.twork`, `.tlight`…), `.storyboard`, `.ecproj`, `.forma`, `.kicad_pcb`,
  Gerber — os produtos do techne;
- imagens, áudio e vídeo — mídia compartilhada.

`core/src/vault_layout.rs` classifica cada arquivo e o hub mostra a contagem.
O botão **ateliet** abre o outro app no mesmo cofre; o **abrir no ateliet** do
letter abre a nota do livro. Os watchers dos dois veem as gravações um do
outro.

## Formatos de projeto dos apps de referência

O cinema usa o modelo do EffectCraft (comp, layers, props, keyframes, ticks
`254016000000`/s). O `.tcinema` é o formato nativo versionado do cinema (e do
motion design): guarda a curva de cada chave (`ease`), a resposta elástica
(`response`), marcadores de batida e, na v2, as seções unificadas `stages3d`,
`anim2d`, `edit` e `export`. Na exportação para EffectCraft (`.ecproj`) só o
tipo de interpolação (`Bezier`/`Linear`/`Hold`) atravessa — curvas puxadas,
resposta, marcadores e o projeto unificado ficam no `.tcinema`. O `.tcinema`
é gravado como pacote atômico (`Package::save`); `open` aceita pacote e, por
compatibilidade, um JSON plano antigo. O `.storyboard` do visual guarda os
desenhos e seus holds (`duration` em quadros) lidos pela animação 2D; as
notas do plano (`notes.scene`, `shot`, `camera`, `action`, `dialogue`,
`sound`) alimentam a prancha de apresentação e são lidas pelo modo Filme do
Ateliet ao importar o storyboard.

A área Techne EDA do dev usa a ideia do KiCad (schematic → netlist → PCB,
pads/trilhas/vias, DRC, Gerber). A modelagem reescreve a arquitetura do
Blender (data-blocks, BMesh, depsgraph, modificadores, operadores, contexto)
em Rust original — nada de código GPL do Blender ou do KiCad foi copiado. O
estudo completo está em [MODELAGEM.md](MODELAGEM.md).

## Renda

A renda procedural não usa o pacote `.t*`: os produtos ficam lado a lado em
`Modelos/Renda/`.

| arquivo | conteúdo |
| --- | --- |
| `.renda.json` | a receita (`LaceSpec`) com estilo, motivo, fundo, fios, tecido, dobra e semente |
| `.svg` | o rapport plano, em milímetros, com grupos por material |
| `.obj` + `.mtl` | a malha 3D sobre o pano, com materiais por grupo |
| `.png` | a prévia de estúdio |

O `.obj` é o produto que entra na obra como **renda 3D**; a receita reabre a
peça inteira (o mesmo desenho e a mesma semente).

### Sobre um desenho

O modo **arte** grava o composto e a sobreposição em `Imagens/Renda/`
(`<nome>-renda.png` e `<nome>-overlay.png`), no tamanho do desenho. A textura
plana com alfa para decal/alpha no 3D sai em `Modelos/Renda/<slug>-textura.png`.
