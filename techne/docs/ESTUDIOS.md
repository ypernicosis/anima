# Os estúdios do techne

O techne é uma casa com cinco estúdios e um lugar onde os produtos deles se
encontram: a **obra**. Não há modo de notas aqui; as notas ficam no ateliet.
Os dois apps compartilham o mesmo cofre e podem ficar abertos ao mesmo tempo.

```
techne (hub)
├── letter studio       livros, fanfics, roteiros
├── visual studio       pintura (Clip Studio) e modelagem 3D (Blender)
├── cinema studio       composição, keyframes, motion, luz, MP4
├── audio studio        arranjo, mixer, corte, gravação, beat
├── dev studio          jogo, código, placa
└── obras               o pipeline que junta os cinco
```

## Telas

| | |
| --- | --- |
| ![O hub](screenshots/hub.png) | ![Uma obra](screenshots/obra.png) |
| ![Letter](screenshots/letter.png) | ![Pintura](screenshots/visual.png) |
| ![Cinema](screenshots/cinema.png) | ![Cinema: .ecproj](screenshots/cinema-ecproj.png) |
| ![Modelagem 3D](screenshots/modelagem-3d.png) | ![Materiais](screenshots/materiais.png) |
| ![Audio](screenshots/audio-arranjo.png) | ![Cinema: luz](screenshots/cinema-luz.png) |
| ![Dev: jogo](screenshots/dev-jogo.png) | ![Dev: esquema](screenshots/dev-esquema.png) |
| ![Dev: placa](screenshots/dev-placa.png) | ![Baixar da internet](screenshots/download.png) |

## O cromo dos estúdios

Cada estúdio pega a **arquitetura de informação** do programa que segue, não a
pele. O cinema tem a linha de menus, a barra de ferramentas à esquerda, o
projeto e as camadas à esquerda, o visualizador com zoom e área segura ao
centro, o inspetor de efeitos à direita e a timeline embaixo — a disposição do
EffectCraft. O dev tem as abas de camada (F.Cu, B.Cu, F.SilkS, Edge.Cuts), a
rail de ferramentas, o painel **aparência** com camadas e sobreposições e a
barra de status com coordenadas — a disposição do KiCad. A modelagem tem o
seletor objeto/editar, a rail de ferramentas, o painel item/vista e o rodapé —
a disposição do Blender; a pintura tem páginas, rail, cor/camadas e a tira de
quadros — a disposição do Clip Studio Paint.

A voz continua a do ateliet: títulos em Playfair, rótulos em versalete
espaçado, fios de cabelo em vez de barras cheias, ícones mudos e nenhum
cinza-azulado de IDE. `src/studios/chrome.rs` guarda essa linguagem comum
(menu, rail, cabeçalho de painel, olho de camada, swatch e barra de status);
os estúdios só dizem o que querem em cada lugar.

## O motor do dev

A aba **motor** do estúdio dev é uma engine 3D própria, o crate `motor`: lê um
`.glb`, anima o esqueleto, rasteriza o personagem com sombra e atravessa um
volume de fluidos estáveis (Stam) raymarchado. Roda em CPU, sem GPU e sem
janela, então o mesmo código desenha a prévia e exporta o filme. O visualizador
roda numa linha de execução própria; a interface só sobe o último quadro.

`cargo run -p motor --release --example film -- modelo.glb /tmp/filme` escreve
a sequência em PPM para o ffmpeg montar o MP4; o botão **exportar filme** da aba
faz o mesmo caminho. A arquitetura e as convenções estão em `motor/README.md`.

## Baixar vídeos e áudio

`core/src/fetch.rs` chama o `yt-dlp` instalado (`YT_DLP` aponta outro) para
YouTube, Instagram, X/Twitter, TikTok, Vimeo e qualquer site suportado. O
cinema baixa em MP4 (qualidade best/1080/720/480/360) e o audio em MP3; o
histórico fica em `.obsidian/techne/downloads.json`. O download roda numa
thread, entra no cofre e aparece na mídia do estúdio. O techne não raspa os
sites: usa o extrator que já é mantido fora dele.

## Rasterizador (tinyrenderer)

`core/src/model/render.rs` é o rasterizador de software da modelagem:
transformação de visão, projeção perspectiva ou ortográfica, clipping do plano
próximo, preenchimento baricêntrico com z-buffer (`1/z`), normais suaves por
vértice, materiais por face, três luzes de estúdio e grade/eixos. A câmera
orbital, o gizmo e o picking ficam no `egui`; o quadro vem do rasterizador.
Sem GPU e sem renderer externo. O `core/src/raster.rs` continua sendo o
rasterizador antigo usado pela renda e pela prévia do visual.

## Luz de sprite: cinema e dev

`core/src/sprite_light.rs` implementa a técnica do vídeo "rim lighting on 2D
sprites in caveman terms": a luz só acende o rim quando está **atrás** do
sprite (elevação negativa), o lado vem do dot product entre a direção do
normal (normal map colorido R=x, G=y, B=z, ou gerado pela silhueta) e a luz, e
o `flip` inverte o dot product. Uma sombra suave é projetada para o lado
oposto. O resultado sai com transparência.

O bug que trocava os rims de cima e de baixo está corrigido: o normal map
gerado pela silhueta é **OpenGL (verde para cima)**. O eixo y da imagem cresce
para baixo, então o gradiente é convertido uma vez, em `normal_map`. Mapas
DirectX (verde para baixo) têm a opção **normal DirectX** (`flip_green`), tanto
no cinema quanto no dev.

A ferramenta saiu do visual e vive onde o produto dela é usado:

- **cinema → luz** (`Tab::Light`): o painel de luz de sprite; **aplicar à
  camada** cria ou atualiza o efeito `rim light` da camada escolhida. É a luz
  de motion design.
- **dev → jogo** (`Tab::Game`): o mesmo painel como ferramenta de jogo —
  exporta o PNG com alfa, o normal map e o shader GLSL, e mostra o shader e as
  instruções (uniforms, `u_flip_green`, `u_behind`). O cinema usa o mesmo
  efeito; o dev prepara o asset.

## Techne e ateliet ao mesmo tempo

`src/studios/bridge.rs` encontra o executável do ateliet (`ATELIET_BIN`, o app
em `/Applications`, ou o build em `ateliet/target/{debug,release}`) e o abre
no cofre ou numa nota. O botão **ateliet** do hub abre o cofre; o **abrir no
ateliet** do letter abre a nota do livro selecionado. O contrário também
funciona: `techne <vault> --studio=letter` pode ser chamado de fora.

Os dois apps não usam IPC nem locks. O cofre é a fonte da verdade: o watcher
do techne atualiza o índice e o do ateliet faz o mesmo, então o que um grava
o outro lê. `core/src/vault_layout.rs` separa as responsabilidades: `.md` e
companhia são do ateliet; `.t*`, `.storyboard`, `.ecproj`, `.forma`, KiCad e
Gerber são do techne; imagens, áudio e vídeo são mídia compartilhada. O hub
mostra a contagem e as regras em [FORMATOS.md](FORMATOS.md).

## O que veio do ateliet

| no ateliet | no techne | código |
| --- | --- | --- |
| modo imagem | Visual → `materiais` (a biblioteca) | `src/images_ui.rs`, `src/studios/visual.rs` |
| modo storyboard | Visual → `pintura` | `src/board_ui.rs`, `src/board_ui/studio.rs`, `core/src/board/` |
| escrita de livro | Literature → estante, manuscrito, mundo, capa, diagramação… | `src/sc/`, `core/src/scriptorium/` |

O motor é o mesmo: `.storyboard`, as notas `scriptorium: livro/capitulo`, as
coleções e o cofre.

## Cinema: EffectCraft como referência e como formato

`core/src/compositor.rs` é um compositor de camadas com:

- `Comp` (largura, altura, fps, duração, fundo, trilha) e `Layer` (texto,
  sólido, forma, imagem, vídeo, áudio);
- `Transform` com posição, escala, rotação e âncora animáveis;
- `Animated<T>` com chaves `hold`, `linear`, `easeIn`, `easeOut` e `easeInOut`;
- **curvas** (`core/src/motion.rs`): cada chave pode carregar uma curva
  cúbica puxável (os presets de `PRESETS`, de `linear` a `quique`) e uma
  **resposta elástica** — a cauda que carrega a velocidade de chegada para
  além da chave, nos modos `oscila`, `impacto`, `assenta` e `onda`. A curva
  vive no `.tcinema`; o `.ecproj` recebe só o tipo de interpolação
  (`Hold`/`Linear`/`Bezier`), então curvas puxadas e respostas ficam no
  arquivo do techne;
- **alinhamento** (`motion::aligned_center`, `distribute`, `spread`): a caixa
  visual de cada camada (conteúdo × escala × âncora, com a extensão da
  rotação) contra a composição ou contra a seleção, com margem e vão;
- **batida** (`Comp::markers`): a régua recebe as marcas de um BPM com
  deslocamento; o ímã encosta o playhead na marca mais próxima;
- opacidade, blend (normal, add, screen, multiply, overlay) e efeitos blur,
  glow, sombra, rim light, **retícula** (padrão círculo, ponto ou linha, com
  tamanho, contraste e as cores de tinta e papel) e **bordas rasgadas**
  (equilíbrio, suavidade, contraste e cores), empilháveis na ordem em que
  aparecem no inspector;
- importação do `.ecproj` do EffectCraft: composição ativa, camadas, textos,
  formas, sólidos, footages, transform e keyframes. Tempo do projeto em
  ticks `254016000000` por segundo;
- render CPU com `tiny-skia` e texto com `ab_glyph` (Inter), e exportação MP4
  com ffmpeg por pipe de RGBA (sem PNGs temporários por quadro).

A UI (`src/studios/cinema.rs`) tem painel de projeto, camadas, preview no
playhead, inspector de transform/opacidade/efeitos (inclusive **rim light**),
timeline com chaveiros, botão **importar .ecproj**, exportação **.ecproj**,
salvar/abrir **.tcinema** e o painel **baixar da internet**. O painel direito
tem cinco abas: **camada** (o inspector), **curva** (EaseIt: a curva da chave
escolhida, os presets, a resposta e copiar/colar/inverter), **alinhar**
(AlignIt: a grade 3×3, alvo composição/seleção, margem, distribuir, empilhar,
tamanho e espelho), **rápido** (QuickIt: aparecer, sumir, pipoca, deslizar,
girar, cair, escalonar e limpar; abaixo, a **batida** com BPM, início,
marcar/limpar e ímã) e **luz** (o rim light do estúdio dev como efeito da
camada). Cmd-clique na lista escolhe várias camadas; clique num
losango da timeline abre a chave na aba curva. O teste `o_ecproj_do_effectcraft_importa_texto_e_chaves`
usa um projeto real do EffectCraft; `exporta_um_mp4_do_compositor` verifica o
MP4 com ffprobe.

Limite conhecido: o vídeo é decodificado por quadro; o compositor é para
motion graphics e montagem curta, não para um NLE de horas.

## Visual: pintura e modelagem

O visual tem **dois modos**, e as ferramentas que alimentam os dois ficam na
barra do estúdio, não escondidas em abas:

```
pintura   modelagem              materiais   renda   retícula
```

### Pintura

`src/board_ui/studio.rs` desenha o modo pintura com a arquitetura de informação
do Clip Studio Paint: as **páginas** na coluna da esquerda, a **rail de
ferramentas** ao lado do papel, a **barra de propriedades do pincel** em cima,
a **cor** e as **camadas** à direita (com o seletor de cores e a paleta), as
**referências** dobradas abaixo e a **linha do tempo** embaixo nas animáticas.
O motor é o mesmo `.storyboard` de sempre — pincéis (lápis, caneta, pincel,
marcador, borracha), tiles de 512 px, camadas com mescla, recorte e bloqueio,
papel de cebola, desfazer e autosave. O editor clássico continua disponível
para quem abre um `.storyboard` numa aba; `BoardEditor::paint_layout` escolhe
o desenho.

Novo: `.clip`/PSD entram como storyboard em camadas; a biblioteca de imagens
(o que veio do Pinterest) entra na pintura pelo painel **materiais**; a renda
entra como referência ou camada; a retícula continua a galeria de filtros.

### Modelagem

`core/src/model/` é a reescrita em Rust da arquitetura do Blender descrita em
[MODELAGEM.md](MODELAGEM.md):

- **`Main`** — data-blocks com ids estáveis: objetos, malhas, materiais,
  coleções; objetos apontam para malhas e slots, como no Blender;
- **`BMesh`** — a malha editável com tabela de arestas explícita e loops de
  face; extrudar, inset, subdividir, corte em anel, juntar, preencher,
  inverter e recalcular normais;
- **modificadores** — Catmull-Clark, espelho, matriz, espessura e chanfro,
  avaliados numa cópia (copy-on-write), com a malha original preservada;
- **`render`** — rasterizador de software com câmera orbital, z-buffer,
  normais suaves, materiais por face, grade, eixos, gizmo e picking por raio;
- **RNA pequena** — `get_prop`/`set_prop` por caminho (`location/y`,
  `scale/x`), para a UI e os operadores não dependerem de um `if` por campo;
- **undo** — snapshot do `Main` antes de cada operador, como o memfile undo do
  Blender em escala de modelo.

A UI tem dois modos (objeto/editar), a seleção de vértice/aresta/face, o
outliner, os painéis objeto/modificador/material/cena e o rodapé com
contagens. O `.tmodel` é JSON legível; OBJ e STL saem com a pilha aplicada e o
transform do mundo. O teste `o_tmodel_ida_e_volta_preserva_a_malha` cobre o
formato.

### Personagem low-poly

O método do vídeo `j1Hxb3S3-Dc` ("semi realistic low poly characters", 4RW%)
está em `core/src/character/` e no manual [LOWPOLY.md](LOWPOLY.md):

- **`HeadSpec` + `head()`** — casco simétrico e fechado, 99,5% quads, com anéis
  exatamente na linha dos olhos, base do nariz, boca e testa;
- **`HairSpec` + `hair()`** — bob com abertura para o rosto e mechas cônicas
  agrupadas, determinístico pela semente;
- **`check`** — o portão: quads, manifold, bordas abertas, simetria, orçamento;
- **`RefSheet`** — frente e perfil medidos em unidades de cabeça;
- **`recipe`** — o método em 7 atos, com os tempos do vídeo e o equivalente no
  techne.

No app: `visual studio → modelagem → objeto → personagem low-poly` gera a
cabeça, o cabelo e roda o portão. O CLI `techne-character` faz o mesmo fora do
app (`demo`, `head`, `hair`, `check`, `sheet`, `recipe`). As fotos são medidas
por `tools/lowpoly/reference.py` (MediaPipe FaceMesh), e o MCP `lowpoly` expõe
tudo a um agente.

### Retrato 3D

`docs/lowpoly/RETRATO.md` documenta o caminho foto → malha 3DMM → textura →
render, com as ferramentas em `tools/portrait/` e o resultado em
`models/retrato_final/` (38.365 v / 76.074 tris). É uma superfície facial 3D
(textura projetada da foto), não uma cabeça fechada; o documento lista as
tentativas de busto e por que a retopologia ainda é necessária.

### Materiais, renda e retícula

- **Materiais**: a biblioteca do cofre, com busca por nome/pasta e miniaturas
  em tamanho de cartão. Cada imagem pode ir para as referências, para o quadro
  como camada, para o 3D como referência ou textura, ou para a retícula.
- **Renda** (`core/src/lace.rs`): a mesma receita vira PNG com alfa (pintura)
  ou malha com materiais por fio (3D). O `.obj` continua entrando na obra.
- **Retícula** (`src/studios/print.rs` + `core/src/halftone.rs`): a galeria de
  filtros de impressão, agora aberta como ferramenta em qualquer modo.

## Visual: renda procedural

`core/src/lace.rs` é um gerador de renda, não um filtro de textura:

- **a receita** (`LaceSpec`) define estilo, motivo, fundo, largura/altura em
  milímetros, diâmetros de fio e cordonnet, tecido, dobra e semente;
- **o desenho** (`generate`) produz fios 2D: motivos (rosa, margarida, ramo,
  medalhão, paisley, borboleta, flor-de-lis), fundos (tule hexagonal, losango,
  quadrada, correntes, pontos, barras) e borda festonada com picôs;
- **o pano** (`Cloth::build`) é uma superfície `(u,v) → Vec3` com sete campos de
  dobra (cortina, plano, caimento, ondas, vento, corpo, franzido) e sete fibras
  (chiffon, seda, tule, organza, veludo, crepe, algodão), com rigidez, opacidade
  e brilho próprios;
- **os fios em 3D** são tubos de 3 a 7 lados orientados pela normal do pano, com
  um material por face;
- **as saídas** são SVG em milímetros, OBJ + MTL com grupos (`cloth`, `ground`,
  `motif`, `cordonnet`, `bars`, `picot`, `hole`, `stitch`), PNG de estúdio
  (rasterizador por software, 2×) e a receita `.renda.json`.

Sete construções estão prontas: Chantilly, guipure, Alençon, Cluny, crochê,
eyelet (que fura a malha do pano) e point d'esprit. A mesma receita e a mesma
semente dão o mesmo resultado; `humanize` varia a colocação como uma peça feita
à mão. O manual e a pesquisa estão em [RENDA.md](RENDA.md).

A tela abre como **ferramenta** em `visual studio → renda`
(`TECHNE_VISUAL_TAB=renda`), com viewport orbital, planta em milímetros,
inspetor de fios/faces e botões de exportação. De lá a mesma peça vira
referência/camada na pintura ou malha no 3D. O
modo **arte** carrega um desenho do personagem, assenta a renda num quadrilátero
de quatro cantos (homografia, não escalonamento) e grava o composto em
`Imagens/Renda/<nome>-renda.png` ou só a sobreposição transparente
`<nome>-overlay.png`. A textura plana com alfa também sai em
`Modelos/Renda/<slug>-textura.png` para decal/alpha no 3D. O produto entra na
obra como **renda 3D** pelo `.obj` salvo em `Modelos/Renda/`.

## Dev: três modos, três referências

O dev studio tem um seletor no cabeçalho com três modos explícitos (e um
quarto, **motor**, descrito em "motor × cidade cinemática" abaixo). O estado
do modo fica em `.obsidian/techne/dev.json` (`mode`) e sobrevive à sessão;
`TECHNE_DEV_MODE=jogo|codigo|placa|motor` abre direto no modo certo.

### jogo × Godot

`src/studios/dev/game.rs` é o projeto do jogo: nós com id, pai, transform,
visibilidade e script. A cena (`Dev/jogo.json`) é a fonte da verdade, não um
espelho da interface. A barra repete o Godot: `2d | 3d | script | assetlib`,
play/pause/stop, árvore de cena à esquerda, viewport ao centro, inspetor à
direita e painel inferior com `saída`, `depuração` e `animação`.

- criar nó pelo menu `+` (nó 2d, sprite, rótulo, câmera, luz, colisão, área,
  áudio, script), selecionar, renomear no inspetor, duplicar e apagar;
- o inspetor edita nome, transform, visibilidade e script; `novo script` cria
  `Dev/jogo/scripts/<nó>.gd` com o `extends` do tipo e abre no modo código;
- o viewport 2d desenha a grade, o quadro da câmera, a luz, as colisões e as
  áreas tracejadas; arrastar move o nó e grava a cena;
- play roda o comando do projeto (`command`, padrão `cargo run`) e joga a
  saída no painel; stop mata o processo; pause usa `SIGSTOP`/`SIGCONT` no unix;
- `3d` é o motor próprio (`motor/`), `assetlib` é a luz de sprite com normal
  map e shader, e `script` lista os scripts dos nós.

### código × Zed

`src/studios/dev/text.rs` guarda os buffers e o tokenizador. A árvore de
arquivos abre e fecha pastas, as abas mostram o buffer ativo, os breadcrumbs
mostram o caminho, o editor tem números de linha, gutter de modificação e
highlight real para `rs`, `gd`, `json`, `toml` e `md` (comentário, string,
palavra-chave, número e tipo em cores distintas).

- `Cmd/Ctrl+Shift+P` abre a paleta de comandos com ações reais: salvar, abrir
  arquivo, abrir pasta, rodar o jogo, parar, fechar aba, salvar a cena, novo
  script e trocar de modo;
- `Cmd/Ctrl+F` abre a busca no arquivo, com contagem e salto para a ocorrência;
- `Cmd/Ctrl+S` salva; se o arquivo é um script do jogo, a cena é regravada e
  recarregada (`Dev/jogo.json`), fechando o ciclo nó → script → cena;
- o código do jogo entra pelo inspetor (`abrir script`) ou pela aba `script`.

### placa × KiCad

O motor de `core/src/eda.rs` continua o mesmo: esquema, netlist, pegadas,
trilhas, vias, ratsnest, DRC e exportação KiCad/Gerber/SVG. A cara é a do
KiCad: abas `esquema | placa | biblioteca`, rail de ferramentas, painel de
camadas com cores (F.Cu, B.Cu, F.SilkS, Edge.Cuts), seleção de pad/trilha com
propriedades e DRC com contagem e lista. A biblioteca mostra os símbolos
desenhados pelo mesmo `draw_symbol` e as pegadas da placa; clicar num símbolo
arma a colocação no esquema. A simulação DC fica em `simulação dc`, no canto
da barra, sem virar uma quarta aba.

### motor × cidade cinemática

O quarto modo do dev (`motor`, `TECHNE_DEV_MODE=motor`, ícone de cidade) é a
cidade cinemática do crate `cinematica` — CPU, sem Blender: o mesmo motor do
CLI `cargo run -p cinematica --release --example still -- --project cena.tcena --out saida.png`.
O projeto é um `.tcena` (JSON `techne.tcena`: `shot`, `look`, `scene`) em
`Dev/cenas/<slug>.tcena`. *novo quarteirão* abre o kit de dia (sol 27°, força
6.9, céu 0.115 / 0.52, look padrão do kit); *abrir* e a lista de `Dev/cenas/`
carregam os `.tcena` do cofre e os exemplos de `cinematica/exemplos/` (`cidade`,
`cidade_hora_azul`, `quarteirao`).

`src/studios/dev/cine.rs` desenha seis abas: **cena** (entradas com olho, nome,
posição/rotação/escala, geradores `cidade` e `quarteirao`, importar `.tmodel`
do modelagem — copiado para `modelos/` ao lado do `.tcena` — e a construção da
cena com erros e triângulos), **câmera & luz** (lente, aspecto, chaves, sol,
céu, presets dia / hora azul), **look** (todos os dials de névoa e grau),
**texturas** (os 15 mapas procedurais gerados em thread, com miniaturas e
exportação PNG), **render** (prévia e final em thread com barra de progresso e
PNG 16-bit) e **exportar** (`.tmodel` e `.obj` + `.mtl` em `Modelos/`, mapas,
`.tcena` e *enviar para obra*). *abrir no modelagem* leva o `.tmodel` exportado
direto para o visual → modelagem.

Os produtos circulam pelo cofre: `.tcena` em `Dev/cenas/`, PNGs em
`Dev/cenas/saidas/` e mapas em `Dev/cenas/texturas/` (mídia compartilhada,
visível no cinema e nas referências do visual); `.tmodel` e `.obj` em
`Modelos/` (modelagem, jogo e obra). O `3d` do modo jogo continua sendo o
motor próprio `motor/` (personagens e fluidos); o modo `motor` do dev é a
cidade cinemática.

## Audio

`core/src/audio.rs` continua com duração, picos do editor antigo,
`trim_cmd` (fades 8/20 ms e ganho), `record_cmd` (AVFoundation/DirectShow/
PulseAudio) e `export_trim`. A engine nova está em `core/src/daw/`:
`wav` (WAV/RF64/RIFX/AIFF, inclusive float 32 e 24-bit), `meta` (ffprobe),
`peaks` (envelopes e cache `.tpk`), `session` (faixas, clipes, tempo,
marcadores, snap), `midi` (tempo, compasso, marcadores, notas), `import`
(pasta de stems → sessão) e `render` (mix sample-accurate, click, WAV e
stems). A cadeia de inserts VST3/AU está em `plugin.rs` e `src/studios/audio/plugins_ui.rs`; o FL Studio e os limites dos plugins nativos estão em [PLUGINS.md](PLUGINS.md). `src/studios/audio.rs` tem o arranjo, o mixer, o inspetor, o player
rodio, a biblioteca antiga, a gravação e o sequenciador 4×16. O estudo e os
atalhos estão em [AUDIO.md](AUDIO.md).

## A obra

`core/src/techne.rs`:

```rust
Works { items: Vec<Work> }
Work { id, title, kind, brief, assets, created, updated }
Asset { studio, path, title, role }
```

`WorkKind` decide o pipeline (Livro, Quadrinho, Filme, Álbum, Jogo, Placa,
Outro). O registro fica em `.obsidian/techne/obras.json`; **enviar para obra**
existe no cabeçalho de cada estúdio, **usar atual** em cada etapa da obra, e
**coletar obra** copia os produtos para `Obras/<slug>/` com `manifest.json` e
`obra.md`, listando o que faltou.

## Formatos

| produto | onde |
| --- | --- |
| `.storyboard` | cofre (`core/src/board/`) |
| `.comp.json` / `.ecproj` | `Filmes/` (importa o EffectCraft) |
| MP4 | `Filmes/*.mp4` (ffmpeg) |
| áudio cortado/gravado | `Áudio/Editados/`, `Áudio/Gravações/` |
| beat | `.obsidian/techne/beat.json` |
| `.forma` + `.glb` | `Modelos/` |
| `.obj` da malha | `Modelos/` |
| esquema | `Dev/esquema.json` |
| placa | `Dev/placa.json` (ou `Dev/placas/*.pcb.json`) |
| KiCad/Gerber/SVG | `Dev/placas/` |
| livro | notas `.md` do Scriptorium |
| obra coletada | `Obras/<slug>/` |

## Dependências

- **ffmpeg/ffprobe** para cinema, áudio e vídeo;
- **ateliet** para as notas; `ATELIET_BIN` aponta outro;
- microfone para gravar áudio (permissão do sistema).
- A modelagem é nativa (`core/src/model`), sem CLI externo. O Forma continua
  como ferramenta legada de DSL/LLM para quem quiser um `.glb` paramétrico.

## Verificar

```sh
cargo test -p techne_core
cargo test --bin techne
cargo test -p techne_core lace          # a renda procedural
cargo test -p techne_core model::       # BMesh, modificadores, cena, IO
cargo test -p techne_core sprite_light:: # o rim light, incluindo o eixo y
cargo run -p techne -- --studio=visual
```

Os testes de ffmpeg/Forma se pulam com uma linha no stderr quando o programa
não está instalado.
