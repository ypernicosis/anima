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
| `.tcinema` | cinema | `Comp` (camadas, keyframes com curva e resposta, efeitos) |
| `.tmodel` | 3D | a cena da modelagem: objetos, transforms, pilha de modificadores, materiais e arrays de vértices/faces (JSON legível) |
| `.tsch` | esquema | componentes, fios, rótulos |
| `.tpcb` | placa | pegadas, pads, trilhas, vias |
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
| **KiCad** | `.kicad_pcb` → pegadas, pads, trilhas, vias, nets | `.kicad_pcb`, Gerber top/bottom, SVG |
| **Altium / Proteus** | — (formatos binários proprietários) | Gerber para fabricação, netlist CSV, SPICE para simulação, KiCad como ponte |
| **ngspice / LTspice / Proteus** | — | `.cir` SPICE |
| **SolidCraft / Blender / CAD** | OBJ na modelagem (e `.clip`/PSD na pintura) | OBJ e STL da cena avaliada; o `.tmodel` guarda a cena inteira |
| **Sistemas de áudio** | WAV/RF64/AIFF (leitura direta), MP3/FLAC/OGG/M4A/AAC/Opus (ffmpeg) | WAV 16/24/float 32 (mix, stems, corte), MP3 |
| **Vídeo** | MP4/MOV/MKV/WebM/AVI/M4V | MP4 H.264 pelo ffmpeg |
| **Imagem** | PNG/JPG/JPEG/WebP/GIF/SVG | PNG/SVG |

O que ainda depende de uma ponte externa está marcado assim de propósito: o
techne não finge ler formatos binários que não implementa. Para Altium e
Proteus, Gerber + CSV + SPICE são o caminho universal; para Adobe e Clip
Studio, o PSD/CLIP entram e os quadros saem em PNG/SVG/PDF.

## O cofre compartilhado

O techne e o ateliet abrem **a mesma pasta**. Cada um tem a sua área de
configuração, sem locks:

- `.obsidian/ateliet/` — preferências e índice do ateliet;
- `.obsidian/techne/` — preferências, obras, LLM, OpenCode, dev, beat;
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
`254016000000`/s). O `.tcinema` guarda a curva de cada chave (`ease`) e a
resposta elástica (`response`) que o `.ecproj` não modela; na exportação para
EffectCraft só o tipo de interpolação (`Bezier`/`Linear`/`Hold`) atravessa — a
curva puxada, a resposta e os marcadores de batida ficam no `.tcinema`.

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
