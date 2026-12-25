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
| `.tcinema` | cinema | pacote `techne.tcinema/2`: `Comp` (camadas motion, keyframes com curva/resposta, efeitos) + `export` (codec/bitrate/resolução), `stages3d` (`Stage3D`: fontes `.tmodel`/`.glb`/`.gltf`/OBJ, trilhas de objeto/câmera/luz, actions), `anim2d` (`Animation2D`: fonte `.storyboard`/`.clip`/PSD/imagem, fps, holds/loop/papéis, onion/light table) e `edit` (`NleTimeline`: faixas, clipes, transições, cor). Campos novos são opcionais: `.tcinema` antigo e `.comp.json` continuam abrindo |
| `.tmodel` | 3D | a cena da modelagem: objetos, transforms, pilha de modificadores, materiais, arrays de vértices/faces e chaves de transform (`interp` linear/ease/constant/bezier com `ease` Bézier opcional) (JSON legível) |
| `.tanima` | projeto 3D | projeto da Engine de jogos (`anima.projeto` v1): nome, cena principal, cenas, `assets_dir`, gravidade e `meta` |
| `.tcena` | cena 3D | cena da Engine de jogos (`anima.cena` v1): nós, transform, primitivas, câmera, luzes, colisão, corpo e `meta`. Também é a extensão do documento de cidade cinemática (`techne.tcena`); o `format` distingue os dois |
| `.tmat` | material 3D | material da Engine (`anima.material` v1): `albedo` RGBA, textura, `metallic`, `roughness`, `emission` e `meta` |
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
| **KiCad** | `.kicad_pcb` KiCad 6–10 (`version` até `20260206`): pegadas, pads (número, rede, forma retângulo/arredondado/oval/círculo, furo THT/NPTH, rotação), trilhas F.Cu/B.Cu, vias passantes, contorno por `gr_rect`/`gr_line`/`gr_poly`/`gr_arc`/`gr_circle` em `Edge.Cuts`, origem; zonas, gráficos, textos, dimensões, grupos, camadas internas, arcos e vias cegas ficam **preservados** (re-emitidos) e listados na cobertura | `.kicad_pcb` KiCad 10 (`version 20260206`, `generator "techne"`), Gerber X2 (F.Cu, B.Cu, F.Mask, B.Mask, Edge.Cuts), Excellon `furos.drl`, `.svg`, `bom.csv`, `posicao.csv`, `manifest.json`, `FABRICACAO.md` em `Dev/fabricacao/<slug>/` |
| **Altium / Proteus** | — (formatos binários proprietários) | Gerber X2 + Excellon + BOM/posição para fabricação, netlist CSV e SPICE; KiCad como ponte |
| **ngspice / LTspice / Proteus** | — | `.cir` SPICE |
| **Godot 4 (texto)** | `project.godot`, `.tscn`, `.tres` → `.tanima`/`.tcena`/`.tmat`; `.gd`, `.glb` e demais assets copiados; `.res` binário opaco | `.tscn`, `.tres`, `project.godot` e assets (detalhes e limites em [GODOT.md](GODOT.md)) |
| **SolidCraft / Blender / CAD** | OBJ na modelagem (e `.clip`/PSD na pintura) | OBJ e STL da cena avaliada; o `.tmodel` guarda a cena inteira |
| **Sistemas de áudio** | WAV/RF64/AIFF (leitura direta), MP3/FLAC/OGG/M4A/AAC/Opus (ffmpeg) | WAV 16/24/float 32 (mix, stems, corte), MP3 |
| **Vídeo** | MP4/MOV/MKV/WebM/AVI/M4V | MP4 H.264 pelo ffmpeg |
| **Imagem** | PNG/JPG/JPEG/WebP/GIF/SVG | PNG/SVG |

O que ainda depende de uma ponte externa está marcado assim de propósito: o
techne não finge ler formatos binários que não implementa. Para Altium e
Proteus, Gerber + CSV + SPICE são o caminho universal; para Adobe e Clip
Studio, o PSD/CLIP entram e os quadros saem em PNG/SVG/PDF.

## Engine de jogos 3D (motor)

O projeto é uma pasta com um `.tanima` (`anima.projeto`), cenas `.tcena`
(`anima.cena`), materiais `.tmat` e assets (`.glb`, `.tmodel`, texturas e
scripts copiados sem execução). O `motor` lê e grava esses arquivos, resolve
caminhos confinados à raiz do projeto (`assets_dir` incluído), roda física 3D
determinística em passo de 1/60 s e gera prévia em CPU sem janela/GPU.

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
- `.t*`, `.storyboard`, `.ecproj`, `.forma`, `.kicad_pcb`, Gerber — os
  produtos do techne;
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
desenhos e seus holds (`duration` em quadros) lidos pela animação 2D.

O dev usa a ideia do KiCad (schematic → netlist → PCB, pads/trilhas/vias, DRC,
Gerber). A modelagem reescreve a arquitetura do Blender (data-blocks, BMesh,
depsgraph, modificadores, operadores, contexto) em Rust original — nada de
código GPL do Blender ou do KiCad foi copiado. O estudo completo está em
[MODELAGEM.md](MODELAGEM.md).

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
