# Os estúdios do techne

O techne é uma casa com cinco estúdios e um lugar onde os produtos deles se
encontram: a **obra**. Não há modo de notas aqui; as notas ficam no ateliet.
Os dois apps compartilham o mesmo cofre e podem ficar abertos ao mesmo tempo.

```
techne (hub)
├── letter studio       livros, fanfics, roteiros
├── visual studio       pintura (storyboard), references (biblioteca + moodboards) e modelagem 3D (Blender)
├── cinema studio       motion, animação 3D, 2D quadro a quadro, edição NLE, luz, MP4
├── audio studio        arranjo, mixer, corte, gravação, beat
├── dev studio          engine (jogo 3d + construção de cidade/cenários), ide, techne eda
└── obras               o pipeline que junta os cinco
```

## Telas

| | |
| --- | --- |
| ![O hub](screenshots/hub.png) | ![Uma obra](screenshots/obra.png) |
| ![Letter](screenshots/letter.png) | ![Pintura](screenshots/visual.png) |
| ![Cinema](screenshots/cinema.png) | ![Cinema: .ecproj](screenshots/cinema-ecproj.png) |
| ![Modelagem 3D](screenshots/modelagem-3d.png) | ![References](screenshots/materiais.png) |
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

O crate `motor` é a engine própria do techne e tem dois papéis que a área
**Engine** organiza em workspaces:

- **jogo 3d**: o núcleo de jogos 3D (`.tanima`, `.tcena`, `.trec`, `.tmat`,
  `.tscript`, `.timport`, `World` com física determinística, `render_preview`
  em CPU e bundle `anima.game` v2), editado no workspace **Jogo 3D** (veja
  "Dev: três áreas, três referências"). A **tipagem nativa** é própria da
  engine (texto determinístico com seções, `Variant`, `UID`, `NodePath`,
  `ExtResource`/`SubResource`, `pack`/`instantiate`, `ResourceLoader`/
  `ResourceSaver`, `get_setting`/`set_setting`), com JSON legado aceito e
  migrado ao salvar — sem depender de Godot nem de `godot_ponte` (a ponte é
  opcional). Matriz Godot → techne e lacunas honestas em
  [`TIPAGEM_ARQUIVOS.md`](TIPAGEM_ARQUIVOS.md);
- **construção de cidade/cenários**: a ferramenta de mapas do crate
  `cinematica`, originada da skill `cinematic-blender-shots` (a skill é só
  referência/proveniência), dentro da mesma techne engine — não é um modo de
  filme nem uma aba separada. Gera quarteirões, cidade procedural, ruas,
  árvores detalhadas (`arvores`), pessoas, trânsito, módulos e importa `.tmodel`;
  tem **prévia 3D ao vivo em tela cheia** com widgets flutuantes (cenário,
  inspetor, câmera, atmosfera, texturas, Cycles, Mantaflow, exportar) e
  exporta `.tmodel`/`.obj` para usar nos cenários do jogo (veja
  `docs/CINEMATICA.md`);
- **prévia de filme**: o antigo visualizador de personagem/fluidos (`.glb`,
  esqueleto, sombra e fluidos estáveis de Stam) foi acomodado como a aba
  **prévia de filme** dentro de Engine → Jogo 3D — não é mais um modo solto.
  Ele roda numa linha de execução própria; a interface só sobe o último quadro;
  `cargo run -p motor --release --example film -- modelo.glb /tmp/filme` escreve
  a sequência em PPM para o ffmpeg montar o MP4 e o botão **exportar filme**
  faz o mesmo caminho. A arquitetura e as convenções estão em
  `motor/README.md`.

A ponte **Godot** é opcional e externa (`godot_ponte`, menu `ponte Godot
(opcional)` da barra da cena): abre `.tscn`/pasta Godot 4, assa cenas em
runtime e exporta para uma pasta Godot nova; lê também o texto novo do
`motor`, mas a engine e seus formatos funcionam sem ela (veja
[`GODOT.md`](GODOT.md)).

## Baixar vídeos e áudio

`core/src/fetch.rs` chama o `yt-dlp` instalado (`YT_DLP` aponta outro) para
YouTube, Instagram, X/Twitter, TikTok, Vimeo e qualquer site suportado. O
cinema baixa em MP4 (qualidade best/1080/720/480/360) e o audio em MP3; o
histórico fica em `.anima/techne/downloads.json`. O download roda numa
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
- **dev**: o antigo modo jogo 2D e a aba de luz de sprite (`assetlib`/luz)
  foram aposentados com o fluxo 2D; o painel de luz de sprite continua no
  cinema (`Tab::Light`), onde o produto é aplicado à camada. A Engine 3D do dev
  trabalha com `.glb`, `.tmodel`, `.tmat` e o preview opaco do `motor`.

## Techne e ateliet ao mesmo tempo

`src/studios/bridge.rs` encontra o executável do ateliet (`ATELIET_BIN`, o app
em `/Applications`, ou o build em `ateliet/target/{debug,release}`) e o abre
no cofre ou numa nota. O botão **ateliet** do hub abre o cofre. O letter
studio é nativo do techne (estante + oficina do livro) e não cria abas de
nota; o contrário também funciona: `techne <vault> --studio=letter` pode ser
chamado de fora.

Os dois apps não usam IPC nem locks. O cofre é a fonte da verdade: o watcher
do techne atualiza o índice e o do ateliet faz o mesmo, então o que um grava
o outro lê. `core/src/vault_layout.rs` separa as responsabilidades: `.md` e
companhia são do ateliet; `.t*`, `.storyboard`, `.ecproj`, `.forma`, KiCad e
Gerber são do techne; imagens, áudio e vídeo são mídia compartilhada. O hub
mostra a contagem e as regras em [FORMATOS.md](FORMATOS.md).

## O que veio do ateliet

| no ateliet | no techne | código |
| --- | --- | --- |
| references | Visual → `references` (biblioteca + moodboards) | `src/images_ui.rs`, `src/images_ui/moodboard.rs`, `src/studios/visual.rs` |
| modo storyboard | Visual → `pintura` (palco em tela cheia, widgets flutuantes) | `src/board_ui.rs`, `src/board_ui/studio.rs`, `core/src/board/` |
| escrita de livro | Literature → estante nativa + oficina (manuscrito, elenco, enredo, mundo e mapas, trilha, capa, diagramação, exportar) | `src/studios/literature.rs`, `src/studios/literature/`, `core/src/scriptorium/` |

O motor é o mesmo: `.storyboard`, as notas `scriptorium: livro/capitulo`, as
coleções e o cofre.

## Literature: estante e oficina nativas

O letter studio (`src/studios/literature.rs` + `src/studios/literature/`) foi
reescrito como workspace imersivo do techne, sem sair para abas de nota do
ateliet e sem a antiga tela de “simulando N páginas”. A **estante** é a
entrada editorial: livro selecionado em destaque, últimos 14 dias de escrita,
estante agrupada por série, novo livro/importar, ações rápidas e busca.

Abrir um livro mantém `Kind::Literature` na tela, com um trilho persistente de
oito ferramentas:

- **manuscrito** — capítulos colapsáveis e coluna de escrita (frontmatter
  preservado; `⌘S` salva, `esc` volta à estante);
- **elenco** — fichas de personagem (atributos, relações, seções);
- **enredo** — board, escaleta e linhas de cena;
- **mundo e mapas** — código do mundo + mapa em canvas nativo;
- **trilha** — faixas do livro, links e arquivos;
- **capa** — capa aberta real, lombada e exportação PNG/PDF;
- **diagramação** — estilos, formato e preview real da página;
- **exportar** — formatos do livro, `.ttext`/`.tbook` e importação.

`Alt+1…8` troca de ferramenta quando nenhum campo tem foco; os dados continuam
nas notas `scriptorium:` do cofre (o ateliet lê e escreve as mesmas notas), o
que preserva a interoperabilidade sem transformar o estúdio em editor de notas.
A interface segue as leis da casa: um acento por tela, serifa de display nos
títulos, Inter nos controles, monoespaçada nos números, agrupamento por espaço
e fios finos em vez de cartões pesados, estados vazios com uma ação e erros que
mantêm o buffer sujo para não perder edição.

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

### Cinema unificado: animação 3D, 2D quadro a quadro e edição (NLE)

O cinema deixou de ser só motion: agora tem três workspaces novos ao lado dos
clássicos (`inicial`, `composição`, `animação`, `render`):

- **3d** (`Workspace::TresD`): importa `.tmodel`, `.glb`/`.gltf` (clipes de
  transform do glTF viram actions) e OBJ do visual studio (`Stage3D` em
  `core/src/anim3d.rs`); timeline de canais com losangos (dope sheet), playhead
  e transporte; inspetor de objetos (chaves de transform), câmera (posição,
  alvo, lente, órbita/orto) e luzes (nome, intensidade, cor, posição), com
  chaveamento no playhead; editor de curva da chave selecionada com **alças
  Bézier arrastáveis** e os quatro modos `linear`/`suave`/`constante`/`bézier`;
  render pelo rasterizador do próprio `model` (`StageRenderer`), sem Blender;
  “→ linha do tempo” cria o clipe `Stage3D`. Atalhos `K` (chavear objeto) e
  `Shift+K` (chavear câmera). O motor de chaves é o módulo compartilhado
  `core/src/anim.rs` (o mesmo que o `.tmodel` reexporta), com `Track<T>`
  genérica e curvas Bézier persistidas em `ease`.
- **2d** (`Workspace::DoisD`): abre `.storyboard`, `.clip`, PSD/PSB ou imagem
  (`Animation2D` em `core/src/anim2d.rs`) e mostra a **folha de exposição**
  (desenhos numerados, holds em quadros editáveis por +/− e DragValue, loop
  A/B em desenhos, faixa de tempo com playhead, camadas com papéis
  `arte-final`/`cor`/`fundo`/`outra` e visibilidade). O viewer renderiza o
  desenho atual com **papel-cebola** e **mesa de luz** (config do onion do
  storyboard); o compositor é o mesmo `board::compose`. Holds, novo/duplicar/
  apagar desenho e visibilidade gravam atomicamente no `.storyboard` de origem
  (fontes `.clip`/PSD/imagem são somente leitura para holds). “abrir na
  pintura” leva o mesmo arquivo ao visual studio; “sequência PNG…” exporta um
  PNG por desenho; “→ linha do tempo” cria o clipe `Animation2D`. Atalhos de
  animador: `,`/`.` ou setas andam um quadro no fps da animação, `[`/`]`
  desenho anterior/seguinte, `O` alterna papel-cebola, `L` mesa de luz,
  espaço toca/pausa.
- **edição** (`Workspace::Edicao`): timeline unificada (`NleTimeline` em
  `core/src/nle.rs`) com faixas de vídeo (V) e áudio (A) e clipes de fonte
  `Motion` (as camadas da própria composição), `Stage3D`, `Animation2D`,
  `Video`, `Audio`, `Image`, `Title`, `Solid`. A barra da timeline oferece
  “+ faixa vídeo/áudio”, “+ clipe” (com as cenas 3D/2Ds do projeto), fatiar
  no playhead / faixa (`B`), aparar início/fim, mover para o playhead, ripple
  delete, duplicar (`⌘D`), apagar (`Delete`); clipes podem ser selecionados e
  arrastados (mover; bordas esquerda/direita aparam). O inspetor edita o
  clipe (nome, início, duração, offset, velocidade, opacidade, volume, fades,
  transições de entrada/saída dissolver/dip-to-black/wipe e cor/curvas/LUT),
  a faixa (visível/mudo/opacidade/volume), o grade mestre e a **saída**
  (codec h264/h265/vp9, bitrate/CRF, resolução W×H, bitrate de áudio). O
  preview usa o próprio viewer (preview/proxy); o clipe `Motion` renderiza as
  camadas clássicas, 3D/2D usam `StageRenderer`/`Renderer2D` em cache, vídeo
  usa `media::video_frame`, títulos usam `render_title_rgba` (Inter), e o
  áudio é misturado pelo decoder do DAW (`daw::render`) com volume/fades.
- **render/fila**: `Comp::export_scaled` delega ao exportador NLE quando há
  timeline; `ExportSettings` entra no `.tcinema` e é fotografado em
  `RenderJob.settings`; `RenderJob::dims()` combina resolução escolhida e
  proxy; o worker usa `export_scaled_with` com cache de quadros por job em
  `.anima/techne/cinema-cache/job-<id>/frame_XXXXXXXX.rgba` — se o render cair,
  o job volta à fila e os quadros já desenhados são reutilizados; no sucesso o
  cache é apagado. O `.tcinema` é gravado como pacote atômico (inclusive pelo
  worker, via `save_document` ciente de `.tcinema`) e reaberto sem perdas com
  todas as seções.
- **evidência**: `techne/docs/evidencia/cinema-anim3d.png`,
  `cinema-anim2d.png`, `cinema-edicao.png`; testes de núcleo
  `anim3d::tests::*`, `anim2d::tests::*`, `nle::tests::*`, `color::tests::*`,
  `anim::tests::*`; testes de app `o_visual_alimenta_3d_e_2d_e_a_linha_do_tempo_unificada`
  e `o_projeto_unificado_exporta_pela_fila_e_reabre` (fluxo de aceite).
- **rigs e shape keys (3D)**: glTF `skins`/`JOINTS_0`/`WEIGHTS_0` e morph
  targets `POSITION` entram como ossos (`Bone`), `SkinBinding` e
  `MorphBinding`; o render aplica linear blend skinning + morph weights por
  quadro. O inspetor 3D lista/escolhe actions, ossos (com loc/rot/esc e
  “chavear osso”) e shape keys (peso + “chavear”); ossos e shapes aparecem no
  dope sheet. Autoria de armature/deltas no visual modeling fica fora (o rig
  entra por glTF; o cinema salva, anima e renderiza).
- **2D export/edição**: além de PNG por desenho, há **GIF** (holds viram
  delay) e **MP4 direto** pelo mesmo `ExportSettings`; fontes `.clip`/PSD/
  imagem podem ser convertidas numa cópia `.storyboard` editável (“converter
  em .storyboard”) para gravar holds.
- **cor e áudio no NLE**: o inspetor tem editor gráfico de **curvas de tom**
  master/R/G/B (clique adiciona ponto, arrasta, clique secundário remove),
  além de sliders e LUT `.cube`; o som embutido de clipes de vídeo entra na
  mixagem (além de clipes de áudio e `Comp::audio`); codecs `h264`, `h265`,
  `vp9` e `mpeg4`; `NleCache.frames` cacheia quadros da timeline (64 MiB) e o
  cache de quadros por job continua dando retomada.
- **limites honestos**: NLA com blend de múltiplas faixas de action fica fora
  (actions tocam uma por vez, selecionáveis); rigs não são autorados no visual
  modeling nem exportados no `.tmodel` (vivem no `.tcinema`/glTF); luzes 3D
  são exposição/tinta (sem sombras por luz); `.tcena` do `cinematica` não
  entra como Stage3D; desenhar traços 2D continua na pintura; transições são
  entrada/saída em clipes sequenciais; legendas/multicâmera não fazem parte do
  escopo.

## Visual: pintura, references e modelagem

O visual tem **três modos**, e as ferramentas que alimentam os modos ficam na
barra do estúdio, não escondidas em abas:

```
pintura   references   modelagem              renda   retícula
```

### Pintura

`src/board_ui/studio.rs` desenha o modo pintura **canvas-first**: o palco
ocupa toda a área útil do estúdio e as **páginas/quadros**, as
**ferramentas**, **cor & camadas**, as **propriedades do pincel/ferramenta**,
as **referências** e a **linha do tempo** (animáticas/pranchas) são widgets
flutuantes em `egui::Area` (`Order::Foreground`), com cantos arredondados,
sombra curta, cabeçalho arrastável, botão de fechar e uma barra lançadora no
canto inferior esquerdo que abre/fecha cada widget em um clique. Widgets
fechados não deixam área morta; o canvas continua recebendo pan/zoom/desenho.
O padrão abre ferramentas, cor & camadas e pincel; páginas, referências e
linha do tempo ficam a um clique. A linha do tempo é um cartão flutuante de altura
conforme o conteúdo (não uma faixa fixa).

O motor é o mesmo `.storyboard` de sempre — pincéis (lápis, caneta, pincel,
marcador, borracha), tiles de 512 px, camadas com mescla, recorte e bloqueio,
papel de cebola, desfazer e autosave, páginas/quadros, balões, linha do tempo
e exportações (PNG/PDF/contato/WebM). O editor clássico continua disponível
para quem abre um `.storyboard` numa aba; `BoardEditor::paint_layout` escolhe
o desenho.

Novo: `.clip`/PSD entram como storyboard em camadas; a renda entra como
referência ou camada; a retícula continua a galeria de filtros.

### References

`src/studios/visual.rs` + `src/images_ui.rs` + `src/images_ui/moodboard.rs`
formam o modo **references**, dentro do Visual studio (não há mais tela
paralela de modo imagem). A barra superior alterna `biblioteca` e
`moodboards`, cria um **novo moodboard em um clique** e mostra o storyboard de
destino. A biblioteca lê o cofre (e a biblioteca compartilhada do Pictogrep, se
configurada): scan assíncrono, miniaturas em worker, busca por nome, coleções,
pastas, visualizador com zoom/pan, ações de enviar ao storyboard (referência,
camada ou decalque), inserir em nota, mandar ao Journal, retícula e Pinterest.
O **moodboard** é um canvas infinito persistido no cofre
(`.anima/ateliet/moodboard.json`, ou o armazenamento do Pictogrep quando há
biblioteca compartilhada): lista/criação/duplicação/exclusão, pan/zoom,
galeria lateral, imagens/notas/amostras de cor/seções, mover/redimensionar/
rotacionar, crop, guias de alinhamento, paleta extraída, modo foco (Tab),
desfazer/refazer, exportação SVG autocontida em `Moodboards/` e envio da
seleção ao storyboard. Salvar é automático (debounce) e flush ao sair/trocar.

### Modelagem

`core/src/model/` é a reescrita em Rust da arquitetura do Blender descrita em
[MODELAGEM.md](MODELAGEM.md):

- **`Main`** — data-blocks com ids estáveis: objetos, malhas, materiais,
  coleções; objetos apontam para malhas e slots, como no Blender;
- **`BMesh`** — a malha editável com tabela de arestas explícita e loops de
  face; extrudar, inset, subdividir, corte em anel, juntar, preencher,
  inverter, recalcular normais e **faca** (`bisect_plane`: corta por um plano
  e devolve quantas faces dividiu);
- **modificadores** — Catmull-Clark, espelho, matriz, espessura, chanfro e
  **booleano** (união, subtração e interseção CSG contra outro objeto de
  malha, com transform relativo), avaliados numa cópia (copy-on-write), com a
  malha original preservada;
- **`render`** — rasterizador de software com câmera orbital, z-buffer,
  normais suaves, materiais por face, grade, eixos, luz de estúdio, picking
  por raio e render de quadro com supersampling AA e redução box filter;
- **`sculpt`** — seis pincéis de escultura por vértices (inflar, suavizar,
  puxar, desenhar, achatar, pinçar) com raio, força e falloff radial;
- **`gltf`/`export_glb`** — exporta a cena avaliada em GLB 2.0 (malhas,
  normais, UVs quando há, materiais PBR básicos e transforms; sem câmeras,
  luzes, skin ou animação) além do `.gltf`/`.glb` de importação;
- **RNA pequena** — `get_prop`/`set_prop` por caminho (`location/y`,
  `scale/x`), para a UI e os operadores não dependerem de um `if` por campo;
- **undo** — snapshot do `Main` antes de cada operador, como o memfile undo do
  Blender em escala de modelo.

A UI tem dois modos (objeto/editar), a seleção de vértice/aresta/face, o
outliner, os painéis objeto/modificador/material/cena/render e o rodapé com
contagens. Todos os workspaces funcionam: escultura com os seis pincéis, UV
com projeções, animação com a linha do tempo de chaves, e render com prévia
em worker, presets de resolução, AA 1x/2x/4x, fundo escuro/claro/transparente
e `salvar PNG…` na resolução cheia com gravação atômica. O `.tmodel` é JSON
legível; OBJ, STL e GLB saem com a pilha aplicada e o transform do mundo. O
teste `o_tmodel_ida_e_volta_preserva_a_malha` cobre o formato.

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

### References, renda e retícula

- **References**: a biblioteca de imagens do cofre (e a compartilhada do
  Pictogrep), com busca por nome, coleções, pastas, visualizador e miniaturas
  justificadas, mais os moodboards. Cada imagem pode ir para o storyboard como
  referência, camada (quadro) ou decalque, para o 3D como referência ou
  textura, para a retícula, para uma nota ou para o Journal.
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

## Dev: três áreas, três referências

O dev studio tem três áreas explícitas no seletor superior: **techne engine**,
**ide** e **techne eda**. O estado fica em `.anima/techne/dev.json` com
`mode: "engine" | "ide" | "pcb"`, `engine_workspace: "jogo3d" | "cidade"` e
`jogo3d_project` (último `.tanima` aberto). `TECHNE_DEV_MODE` aceita as chaves
novas e as antigas; `TECHNE_DEV_TAB` continua abrindo a aba/ferramenta certa e
`TECHNE_DEV_PLAY` inicia o play do Jogo 3D para captura/QA.

A antiga divisão de duas abas no topo **não existe mais**:
abrir a techne engine (`mode: "engine"`) cai sempre na engine de jogo 3D; a
cidade virou um conjunto de ferramentas de construção de mapas dentro do
mesmo editor, aberto pelo botão `cidade` nos widgets flutuantes do Jogo 3D e
fechado por `← jogo 3d`. Compatibilidade das chaves antigas de `dev.json`:
`"jogo"`/`"game"`/`"godot"`/`"motor"`/`"cinematica"`/`"cine"`/`"cidade"` e o
antigo `"engine"` sem `engine_workspace` → techne engine (Jogo 3D);
`"codigo"`/`"code"`/`"zed"` → IDE; `"placa"`/`"board"`/`"kicad"`/`"pcb"` →
Techne EDA. O arquivo ainda grava `engine_workspace` para compatibilidade,
mas ele não sequestra mais a tela inicial; `TECHNE_DEV_TAB=cidade` / o botão
`cidade` abrem a ferramenta de cidade. Ao salvar, o dev escreve sempre o
formato novo. O antigo `Dev/jogo.json` **não é mais carregado**: se existir no
cofre, fica preservado intocado no disco e a barra da Engine mostra um aviso
discreto de que o projeto 2D foi aposentado. O modelo 2D antigo
(`dev/game.rs`), sua física 2D, o export `anima.game` v1, o runner 2D e o
depurador GDScript foram removidos junto com o fluxo 2D.

As referências continuam as mesmas: Engine é a engine própria (`motor` +
`cinematica`), IDE é o Zed, Techne EDA é o KiCad.

### Engine → Jogo 3D × motor

`src/studios/dev/jogo3d.rs` é o editor 3D que abre na **techne engine**. O palco
ocupa toda a área útil; projeto/cena, abas (`cena 3d · filme · peel · mapsynth ·
cidade`), árvore da cena e inspetor são widgets flutuantes que podem ser
fechados sem encolher o viewport. O projeto é um
`.tanima` (`anima.projeto`: nome, cena principal, lista de cenas, `assets_dir`,
gravidade e `meta`), as cenas são `.tcena` (`anima.cena`: nós `node3d`,
`mesh_instance`, `camera`, luzes, corpos, `area`, `collision_shape`,
`environment`, `marker`, `script`) e os materiais `.tmat` (`anima.material`).
Tudo é lido e gravado pelo crate `motor`; `meta` de projeto/cena/material é
preservado.

- **projeto**: abrir `.tanima` ou `.tcena` (uma `.tcena` dentro da pasta do
  projeto entra na lista `scenes`; solta, vira a cena principal de um projeto
  novo na pasta dela), novo projeto, novo cena, salvar/salvar como, escolher a
  cena ativa e definir a cena principal. O botão **novo** cria um starter em
  memória (ainda sem arquivo) com câmera, luz direcional, chão em primitiva
  box com colisão e um `character_body` para o play começar jogável; salvar
  como… grava `.tanima` e `cenas/main.tcena`. O starter implícito ao abrir o
  estúdio não conta como não salvo; trocar de cena, criar cena nova, importar
  bundle ou abrir/novo projeto salvam antes todo trabalho 3D sujo (projeto,
  cena e materiais) e, se o projeto ainda não tem `.tanima`, se recusam com
  aviso em vez de descartar. **salvar como…** em outra pasta copia as demais
  cenas de `project.scenes`, materiais, texturas/assets/scripts encontrados,
  preservando caminhos relativos e sem sobrescrever arquivo existente.
  Caminhos de cena/material/assets são validados com `safe_relative`
  (absoluto, `..` ou escape viram erro de "caminho inválido" na status).
- **árvore**: hierarquia por `parent`/`id`, seleção, adicionar qualquer um dos
  14 kinds do motor pelo `+`, renomear, e apagar o nó com toda a subárvore
  (confirmação em dois cliques). Desfazer/refazer da cena (`⌘Z`/`⇧⌘Z`) grava a
  cena restaurada e participa do histórico unificado (`Origin::Jogo`).
- **inspetor**: nome, transform (translação, rotação editada em Euler em graus
  e convertida para quatérnio `[x,y,z,w]`, escala), visível, primitiva
  (`nenhuma`/box/sphere/plane/capsule e dimensões), câmera (`fov`, `near`,
  `far`, `active`, `projection` perspectiva/ortográfica/frustum e `size`), luz
  (cor, energia, alcance, ângulo, sombra; `attenuation`/`spot_angle_attenuation`
  preservados), colisão (todas as 8 formas do motor — box, sphere, capsule,
  cylinder, world_boundary, convex_polygon, concave_polygon e unknown; as
  aproximadas aparecem com aviso na física e são preservadas; `trigger`
  honrado em StaticBody/RigidBody/CollisionShape e sempre ativo em Area, com
  rótulo/tooltip explicando), corpo (`mass`, `speed`, `run`, `jump`,
  gravidade própria ou do projeto), caminhos relativos de malha, material e
  script com seletor de arquivo, e campos do projeto (gravidade, `assets_dir`,
  cena principal). Escolher um arquivo fora da raiz do projeto copia-o para
  `<raiz>/assets/<nome-único>` (sem sobrescrever) e grava o relativo
  `assets/...`; caminho digitado à mão e inseguro é rejeitado ao salvar com
  mensagem na status, sem pânico.
- **material `.tmat`**: ao selecionar um nó com `material`, o inspetor lê o
  arquivo (ou cria um padrão em memória se ainda não existe) e edita `albedo`
  RGBA, `albedo_texture` e os mapas opcionais `normal_texture`,
  `roughness_texture`, `ao_texture` e `height_texture` (todos com seletor),
  `metallic`, `roughness` e `emission`; **salvar material** grava o `.tmat` (e
  o salvar do projeto também grava materiais sujos).
- **viewport**: `motor::render_preview(&World, 640, 360)` em CPU, numa thread
  de fundo com pedido sob demanda (uma renderização em voo; novo pedido só
  depois de editar/andar), então a interface não bloqueia. A textura egui é
  atualizada por `ColorImage::from_rgba_unmultiplied`; a seleção aparece no
  rodapé do viewport. O preview amostra `albedo_texture` nos modelos e
  primitivas (UVs de caixa/plano/esfera/cápsula, UVs do `.glb` e projeção
  planar do `.tmodel`). Limitações honestas do preview: é opaco e simples, sem
  transparência, sem skinning/animação de `.glb`, sem sombras e só a primeira
  luz direcional importa (as demais luzes são ignoradas); normal/rugosidade/
  oclusão/altura ficam no `.tmat` mas não mudam o sombreamento do preview; o
  piso quadriculado e os eixos são auxiliares fixos.
- **aba peel**: a terceira aba do Jogo 3D tira texturas de fotos e assenta no
  modelo (`techne/docs/PEEL.md`). Abre a foto, retifica o quadrilátero de
  quatro cantos por homografia com proporção real estimada pela perspectiva,
  fecha a emenda com **stitch** (busca o período e mistura a sobreposição),
  gera **relevo** do brilho (normal OpenGL, rugosidade, oclusão, altura) e
  grava os PNGs em `assets/texturas/`, criando/atualizando o `.tmat` do nó
  alvo. Vistas foto/textura/telha 2×2; atalhos `1`/`2`/`3`; exporta os PNGs
  para qualquer pasta.
- **aba mapsynth**: a quarta aba do Jogo 3D gera materiais PBR procedurais
  com o MapSynth vendorizado (MPL-2.0, sem `gpu`) e assenta no modelo
  (`techne/docs/MAPSYNTH.md`). Seletor com busca entre os ~120 presets, seed
  (com botão aleatório), resolução 256/512/1024/2048 (padrão 1024, aviso de
  custo em 2048), geração em **thread de fundo + mpsc** sem bloquear a UI,
  prévia nos mapas cor/normal/rugos./oclusão/altura e vistas textura/telha
  2×2 (`1`/`2`). **aplicar no nó selecionado** grava os cinco PNGs em
  `assets/texturas/`, cria/atualiza o `.tmat` (albedo branco + texturas),
  marca a cena suja e recarrega a prévia pelo mesmo `apply_texture_set` do
  peel; **exportar PNGs…** salva os mapas numa pasta.
- **play** (`f5` jogar, `f6` pausar/seguir, `f8` parar): monta
  `motor::World::from_project_and_scene` a partir de uma cópia do projeto/cena
  em memória (então parar descarta o mundo e a cena editada continua intacta),
  avança por `update_running`/`dt` com `PlayerInput` — WASD/setas movem,
  espaço pula, shift corre e arrastar o mouse no viewport gira yaw/pitch da
  câmera de acompanhamento (a câmera do starter nasce com `active: false` para
  o play usar o acompanhamento; uma câmera de nó ativa tem prioridade, como no
  Godot) — e desenha o preview animado. As dicas do viewport/status dizem que
  o mouse gira a câmera de acompanhamento quando ela está em uso.
  `missing_assets` do mundo aparece no rodapé/log do play. A física é a do
  `motor`: AABB, esferas e cápsulas verticais (cilindro aproximado por
  cápsula; world_boundary/convex/concave/unknown por caixa), sem rotação de
  colisor, juntas nem ragdoll.
- **bundle**: **exportar bundle…** pede a pasta-pai e cria nela uma subpasta
  única `<slug-do-projeto>-anima-game` (`unique_dir`), chamando
  `motor::export_game` para gerar um bundle `anima.game` v2 (`manifest.json`
  + `.tanima` + cenas + `.tmat` + assets + scripts; referências ausentes vão
  em `missing`; o motor recusa destino existente não vazio e pasta dentro da
  raiz do projeto). **importar bundle…** chama `motor::import_game`, salva o
  trabalho 3D sujo antes de substituir (ou recusa projeto novo sem `.tanima`)
  e deixa o bundle aberto como projeto editável.
- **Godot**: o menu **Godot…** da barra da cena usa a crate `godot_ponte`
  (`techne/docs/GODOT.md`). **importar projeto Godot…** pede a pasta com
  `project.godot`, cria o projeto Anima em `<cofre>/Dev/godot/<slug>` e o abre
  já editável (cenas shell/estáticas viram `.tcena`, materiais viram `.tmat`,
  scripts/assets são copiados; GDScript não executa); **assar cena em
  runtime…** roda o projeto Godot original em cópia temporária (nunca o
  original), executa o `_ready()`/módulos em `Godot --headless` e converte a
  árvore resultante em `cenas/<stem>_assado.tcena` + `.tmat` + GLBs/PNGs em
  `<assets_dir>/assados/<stem>/` (terreno/casas/estações/câmera/luzes/
  colisões; MultiMesh/LOD e HUD ficam em `meta.godot_assado`/fora do preview;
  `ShaderMaterial` vira `.tmat` de fallback com shader preservado em meta);
  o bake roda em thread de fundo e abre a cena assada. É o caminho para o
  mundo real do Lady of Steel, cujas `.tscn` são shells geradas por GDScript.
  **exportar para Godot…** salva o projeto atual e escreve um projeto Godot 4
  novo em `<pasta escolhida>/<slug>-godot`, sem sobrescrever a origem, usando
  exatamente o `.tanima` aberto (`exportar_anima_de` com `project_path`, em
  vez de preferir `projeto.tanima`/varrer a pasta) e mostrando no status o
  relatório de cenas/nós/materiais/assets/opacos. O original nunca é tocado;
  o fluxo de importação não usa `${TMPDIR}` (tudo fica no cofre e na pasta
  escolhida); o bake usa um temp descartável. A lib também tem CLI
  `godot-ponte importar|exportar|assar`.
- **saída/salvamento**: o `Dev::save` salva o projeto 3D novo (sem `.tanima`
  e sujo) em `<cofre>/Dev/jogo3d/projeto.tanima` antes de trocar de
  modo/workspace ou sair; os guardas de voltar/notas/fechar e o diálogo de
  alterações não salvas incluem o Jogo 3D ("projeto 3D"). No diálogo,
  **salvar** grava buffers e o projeto 3D (inclusive o novo no caminho
  padrão) e **descartar** recarrega o `.tanima` salvo (ou volta ao starter).
- **prévia de filme**: a segunda aba do Jogo 3D (`filme`) carrega o antigo
  visualizador de filme/personagem (`techne_core::engine`): abrir `.glb`,
  cenas de fluido, tocar/pausar e exportar MP4. A cidade não é outro workspace:
  são as ferramentas de construção abertas pelo botão `cidade`, abaixo.

Limitações de formato/runtime a ter em mente: não há runtime de GDScript (o
campo `script` é só um caminho relativo copiado no bundle; para mundos gerados
por GDScript use o bake de runtime, que gera um retrato estático editável);
`.tmodel` é lido de forma mínima (sem modificadores/animação; recebe UV planar
para textura) e `.gltf` separado não é lido; o preview amostra a textura de
albedo e cores de vértice de GLB, mas os mapas de relevo ficam só no `.tmat`;
corpos com colisão `box` viram cápsula equivalente só para o personagem, e
`cylinder`/`world_boundary`/`convex_polygon`/`concave_polygon`/`unknown` são
aproximados na física própria (a forma original fica preservada no `.tcena`).

### techne engine → construção de cidade/cenários × `cinematica`

As ferramentas de construção de cidade/cenários (botão `cidade` ou
`TECHNE_DEV_TAB=cidade`; `engine_workspace: "cidade"`) usam o crate
`cinematica` — CPU, sem Blender: o mesmo motor do CLI
`cargo run -p cinematica --release --example still -- --project cena.tcidade --out saida.png`.
A origem é a skill `cinematic-blender-shots` (referência/proveniência), mas o
produto é um **construtor de mapas e cenários para jogos**. O projeto é um
`.tcidade` (JSON `techne.tcidade`: `shot` câmera/luz/céu, `look`
atmosfera/grau e `scene` geradores) em `Dev/cenas/<slug>.tcidade`; arquivos
antigos `.tcena` com `format: "techne.tcena"` são lidos e migrados ao salvar
(a extensão `.tcena` é exclusiva das cenas nativas `anima.cena` do motor).
*novo quarteirão* abre o kit de dia (sol 27°, força 6.9, céu 0.115 / 0.52,
look padrão do kit); *abrir* e a lista de `Dev/cenas/` carregam os `.tcidade`
do cofre e os exemplos de `cinematica/exemplos/` (`cidade`,
`cidade_hora_azul`, `cidade_viva`, `quarteirao`). O `.tcidade` é compatível com
o par `shot.json` + `look.json` do repositório oficial da skill (referência): o menu **kit**
(`icons::GLOBE`) da barra do projeto aplica shot+look ao projeto atual sem mexer
na cena, abre um projeto novo do kit (cena vazia, nome da pasta, extras em
`meta["kit"]`, com confirmação se houver edições não salvas) e exporta
`shot.json` + `look.json` do projeto em memória (`Project::{from_kit, apply_kit,
save_kit}` do `cinematica`); os presets reais **harbour** (amanhecer) e
**village** (crepúsculo) aparecem em *presets do repo da skill* na aba cena e
aplicam só câmera, sol, céu, névoa e grau, preservando a cena. A aba cena ainda
expõe manualmente todos os módulos de assets portados (`cinematica/src/assets/`,
via `assets::build(id, &params, seed)`) no painel *adicionar gerador → módulos
do kit* e o tráfego fiel (`traffic`) ao lado do card de veículos (ver
[CINEMATICA.md](CINEMATICA.md)).

`src/studios/dev/cine.rs` usa o mesmo palco de tela cheia com widgets
flutuantes: projeto e doca de ferramentas no topo, ferramentas de visão no
canto inferior esquerdo e câmera/medidas no canto inferior direito. A doca tem
**cena**, **câmera & luz**, **atmosfera**, **texturas**, **cycles**, **mantaflow** e
**exportar**. Em **cena**, o viewport 3D ocupa toda a área e os painéis de
cenário (olho, nome, posição/rotação/escala), inspetor e «adicionar peça» são
widgets flutuantes fecháveis; o rasterizador do viewport (`viewport.rs`) agora
é paralelo por faixas (`rayon`) com sky/shading/grade por linhas, sombra
paralela cacheada e resolução interna adaptativa (alta em repouso, reduzida
durante arrasto/play). O catálogo de peças mantém `cidade`, `quarteirao`,
`pessoas` e `veiculos` — os dois últimos são ports fiéis de
`people.py`/`vehicles.py`, com formulários próprios de quantidade, área ou
comprimento/faixas/largura e semente, posicionados em z=0 em torno da origem —
e o segmento *módulos do kit*, um `ComboBox` com todos os geradores de assets
portados (`backdrop`, `blockout`, `casters`, `kit_roof`, `harbour`, `mid`,
`r1`, `r1_roof`, `r2`, `r2_roof`, `signs`, `street`, `tower`, `tower_roof`,
`traffic`, `veiculos`, `trees`, `triple`, `village`), semente padrão 7 e
params JSON opcional validado — vazio/inválido vira `Value::Null` com aviso no
status, sem panic. O widget de ferramentas também abre o plantio de árvores
(`árvores`: gerador `arvores`, semente, quantidade, espécie/variante, escala e
modo calçadas/área — as árvores detalhadas de `assets/trees.rs`, com galhos e
cachos de folhas compartilhados por `InstanceSet`, substituem os antigos blobs
low-poly de `city.rs`; o módulo de kit `trees` continua intacto). O inspetor
mantém posição/rotação/escala e params editáveis; importar `.tmodel` do
modelagem copia o modelo para `modelos/` ao lado do `.tcidade`. O construtor de
cena passou a consumir `Collection`/`InstanceSet` antes do registry `Vec<Part>`,
então `village`/floresta mostra a floresta real (~28 mil instâncias em 14
malhas-fonte compartilhadas) em vez de 14 peças. **câmera & luz** cobre lente, aspecto, chaves, sol, céu e presets
dia / hora azul; **atmosfera** cobre os dials de névoa e grau; **texturas** gera e
exporta os 15 mapas procedurais em thread; **cycles** é o render final em path
tracing (Cycles-Rust) com largura, spp, quadro, névoa, grau de imagem ou view
transform **AgX**, amostragem adaptativa (erro 2%) e denoise nativo À-Trous,
em thread com barra de progresso e PNG 16-bit; **mantaflow** assa
fumaça/vapor com o solver Mantaflow-Rust (presets exaustor grande / chaminé /
vazamento largo, resolução em voxels, quadros, quadro alvo, spp, semente,
estilo `steam.py`) em thread, mostra a prévia volumétrica e exporta o cache
`.tsteam`; **exportar** grava `.tmodel` e `.obj` + `.mtl` em `Modelos/`
(para levar o cenário ao jogo), mapas, `.tcidade` e *enviar para obra*.
*abrir no modelagem* leva o `.tmodel` exportado direto para o visual →
modelagem.

Os produtos circulam pelo cofre: `.tcidade` (projeto de cidade/cenário) em
`Dev/cenas/`, PNGs em `Dev/cenas/saidas/` e mapas em `Dev/cenas/texturas/`
(mídia compartilhada, visível nos estúdios); `.tmodel` e `.obj` em
`Modelos/` (modelagem, jogo e obra). As ferramentas de construção de cidade
continuam produzindo os mesmos artefatos, dentro da techne engine ao lado do
Jogo 3D e sem uma aba/divisão fixa no topo.

### IDE × Zed

A área IDE aparece na interface como **techne IDE** (o identificador interno
continua `Mode::Ide` / `dev.json` `"ide"`, e as chaves antigas `"código"`,
`"code"` e `"zed"` seguem aceitas). O estudo de Zed e Neovim que orienta a
evolução (P0/P1, modelo de buffers, keymap, busca/LSP assíncronos, sessão e
terminal) está em [TECHNE_IDE.md](TECHNE_IDE.md).

`src/studios/dev/text.rs` guarda os buffers e o tokenizador. A árvore de
arquivos abre e fecha pastas, as abas mostram o buffer ativo, os breadcrumbs
mostram o caminho, o editor tem números de linha, gutter de modificação e
highlight real para `rs`, `gd`, `json`, `toml` e `md` (comentário, string,
palavra-chave, número e tipo em cores distintas). O terminal integrado, a
busca global e o LSP opcional continuam no modo IDE.

- `Cmd/Ctrl+Shift+P` abre a paleta de comandos com ações reais: salvar, abrir
  arquivo/pasta, rodar comando do projeto (`command`), parar, fechar aba, busca
  global, terminal e trocar de área/ferramenta (techne engine → Jogo 3D ou
  construção de cidade/cenários, IDE, Techne EDA);
- `Cmd/Ctrl+F` abre a busca no arquivo, com contagem e salto para a ocorrência;
- `Cmd/Ctrl+S` salva o buffer; não há mais ciclo automático de cena 2D nem
  criação de script pelo inspetor (scripts do Jogo 3D são só caminhos).

### Techne EDA × KiCad

O motor de `core/src/eda.rs` (e submódulos `eda/connect`, `eda/checks`,
`eda/kicad`, `eda/fab`, `eda/sim`, `eda/sync`) cobre o fluxo inteiro sem
KiCad instalado: esquema com pegada atribuída, netlist, conectividade real por
ilhas de cobre, DRC com âncoras, ERC, paridade, simulação linear derivada do
esquema, fabricação e montagem. O estudo de UX, os princípios de UI/UX (seção
8), as decisões e as limitações estão em [PCB.md](PCB.md).

- **palcos**: `esquema · placa · montagem` na barra do projeto (nome, tamanho
  e estado `salvo · hh:mm` / `salvando…` / erro). `biblioteca` e `simulação`
  (F6) são drawers; `verificação` é uma aba do inspetor; `fabricar…` abre a
  folha de fabricação. O rail tem selecionar, fio/trilha, via, girar, apagar.
- **inspetor** (304 px): abas `objeto · redes · camadas · verificação`.
  Propriedades editam com undo por campo + autosave + DRC em idle; `redes`
  destaca a rede nos dois palcos e mostra comprimento/ilhas; `camadas` tem
  olhos, camada ativa, sobreposições, tamanho da placa e zoom; `verificação`
  mostra ERC/DRC/paridade agrupados, clicáveis ("ir para o problema" seleciona,
  centraliza e marca) e as regras com `restaurar padrão` em dois cliques.
- **biblioteca**: drawer com busca sem caixa/acento, recentes, cartões de
  símbolo (mesmo `draw_symbol`) e de pegada; um clique arma a colocação com
  fantasma no canvas (símbolo no esquema, pegada na placa). Importar abre
  `.kicad_pcb` com relatório de cobertura.
- **esquema**: `W` fio (45° com prévia e ímã), `L` rótulo (nasce onde clica,
  é arrastável, rótulos de mesmo nome unem a rede), `A` biblioteca, `R` gira,
  `Del` apaga, `Esc` cancela/limpa, roda = zoom no ponteiro, botão do meio ou
  `Espaço`+arrastar = pan, `F` enquadra. `F8` abre a revisão do sync (novas,
  alteradas, removidas; pegadas fora do esquema são mantidas).
- **placa**: câmera com zoom no ponteiro/pan/fit; seleção de pad/trilha/via/
  pegada; arraste com snap; `R` gira; `Del` apaga; `PgUp`/`PgDn` troca camada;
  `X` roteia em 45° com prévia, readout vivo (rede, camada, largura,
  comprimento, clearance), `V` insere via e troca de camada; segmento com
  conflito não é firmado. Cada rota é um passo de undo. DRC revalida em idle
  e ratsnest mostra só ilhas ainda não ligadas.
- **simulação** (F6, drawer no esquema): deriva `Circuit` da netlist viva
  (R/C/L/fonte; GND por símbolo ou rótulo; sufixos `k`, `M`, `u`, `n`…),
  lista o que não suporta (D/LED/Q/CI/cristal/conector) e exporta `.cir`;
  modos dc/transiente/varredura com gráfico de linhas; modo manual avançado
  preserva `Dev/circuito.json` e importa `.cir`.
- **fabricação**: folha com pré-voo (DRC, conexões abertas, contorno, pads,
  pegadas), `exportar tudo` para `Dev/fabricacao/<slug>/`: Gerber X2 F.Cu,
  B.Cu, F.Mask, B.Mask, Edge.Cuts; Excellon `furos.drl`; `.kicad_pcb` KiCad
  10 (`20260206`); `.svg`; `bom.csv`; `posicao.csv`; `manifest.json` com
  sha256; `FABRICACAO.md`. Exportações individuais ficam no menu `arquivo`.
  `ver Gerbers` / `arquivo › visualizador Gerber…` abre o visualizador
  (camadas + furos, pan/zoom) e a conferência geométrica independente dos
  Gerbers/Excellon contra pads, vias e redes da placa (`veredito ok /
  problemas / inconclusivo`, abertas, curtos, pads sem flash, avisos).
- **montagem**: palco com placa 2D, lista frente/verso buscável, progresso
  (`kit::progress`), `↑/↓`, `Espaço` marca soldado (persistido em
  `Dev/montagem.json`), clique destaca as pegadas no canvas; alternância
  `2d | 3d` com vista isométrica em egui (órbita por arraste, zoom, pan,
  `F` reenquadra; sem STEP/GLB).
- **biblioteca KiCad**: importa `.kicad_mod`/`.kicad_sym` como pegadas
  (posição/tamanho/redondez dos pads, numeração 1..n) e símbolos (glifo
  embutido mais próximo + valor/ref/pinos em tags), com avisos de aproximação.
- **verificação**: cada achado pode ser excluído com comentário obrigatório
  (persistido em `Dev/drc-regras.json`, removível, undo); `exportar relatório`
  gera `Dev/relatorio-verificacao.md`.
- **iBOM e mudança externa**: exporta `Dev/fabricacao/<slug>/ibom.html`
  offline (BOM + montagem + checkboxes em `localStorage`); folha avisa quando
  esquema/placa/regras mudam no disco com recarregar (undo) ou manter.
- **bancada e histórico**: visualização simultânea 3D + placa + esquema com
  seleção cruzada; revisões automáticas em `Dev/historico/` com restauração
  (undo); editor de pegada/símbolo e modelos de projeto (divisor, fonte,
  filtro RC); `corrigir` inline em achados simples e regra `furo_furo`.
- **busca**: `⌘K`/`⌘P` abre a paleta unificada com prefixos `>` comando,
  `@` peça, `#` rede, `!` problema, `/` menu; vazia mostra ≤5 comandos do
  palco. `⌘Z`/`⇧⌘Z` desfazem esquema+placa+regras juntos; `⌘S` salva; `Esc`
  cancela gesto/ferramenta e depois limpa a seleção.
- **dados**: `Dev/esquema.json`, `Dev/placa.json`, `Dev/biblioteca.json`,
  `Dev/drc-regras.json` (limites, severidades e exclusões com comentário),
  `Dev/relatorio-verificacao.md`, `Dev/circuito.json`, `Dev/montagem.json`,
  `Dev/backups/<data>-pcb/`; `.tsch`/`.tpcb` continuam pacotes de snapshot.
- **testes**: `techne_core` (EDA, DRC/ERC/paridade, conectividade, sync,
  import/export KiCad 10, Gerber/Excellon/fabricação, simulação derivada) e
  `core/tests/pcb_fluxo.rs` (fluxo completo sem janela). O teste de corpus é
  opcional: `TECHNE_PCB_CORPUS=<pasta> cargo test -p techne_core eda::kicad`
  (o `pic_programmer` importa 63 pegadas, 247 pads, 370 trilhas, 6 vias, 111
  redes e preserva 1 zona).
- **limitações atuais**: sem zonas editáveis/preenchidas, arcos, >2
  camadas de cobre, HDI, autorouter, pares diferenciais, import `.kicad_sch`,
  biblioteca KiCad externa, 3D com STEP/GLB ou verificador formal; o 3D
  isométrico e o visualizador/conferência Gerber estão implementados como P1.
  ver a lista completa e o backlog P1/P2 em [PCB.md](PCB.md).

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
Outro). O registro fica em `.anima/techne/obras.json`; **enviar para obra**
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
| beat | `.anima/techne/beat.json` |
| `.forma` + `.glb` | `Modelos/` |
| `.obj` da malha | `Modelos/` |
| esquema | `Dev/esquema.json` |
| placa | `Dev/placa.json` (ou `Dev/placas/*.pcb.json`) |
| KiCad/Gerber/SVG | `Dev/placas/` |
| projeto/jogo 3D | `.tanima` + cenas `.tcena` (`anima.cena`) + `.tmat` (raiz do projeto ou `assets_dir`) |
| bundle de jogo | pasta `anima.game` v2 com `manifest.json` |
| construção de cidade/cenário | `.tcidade` (`techne.tcidade`) em `Dev/cenas/` (legado `.tcena` de cidade migra ao salvar) |
| projeto 2D antigo | `Dev/jogo.json` (aposentado, preservado sem ser carregado) |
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
