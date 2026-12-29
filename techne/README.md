# techne

<p align="center"><img src="brand/lockup.svg" width="460" alt="techne"></p>

**a casa dos cinco estúdios.**

A porta da suíte é a **anima** ([github.com/ypernicosis/anima](https://github.com/ypernicosis/anima)): um vault, dois modos — o ateliet para pensar e o techne para fazer.

O ateliet é o lugar onde as coisas são pensadas. O techne é onde elas são feitas: cinco estúdios num app só, e as obras que juntam o que cada um produz.

| estúdio | o ofício | o que já funciona |
| --- | --- | --- |
| **letter** | livros, fanfics, roteiros, quadrinhos | estante do Scriptorium, manuscrito em capítulos, personagens, enredo, mundo, mapas, capa, diagramação, PDF, trilha |
| **visual** | desenhos, mangá, storyboard, design, 3D, têxtil | **dois modos**: **pintura**, a mesa do Clip Studio Paint sobre o motor de `.storyboard` (páginas, pincéis, camadas, referências, animática, `.clip`/PSD), e **modelagem**, a arquitetura do Blender reescrita em Rust (data-blocks, BMesh, depsgraph, catmull-clark/espelho/matriz/espessura/chanfro/**booleano**, **faca por plano**, 6 pincéis de escultura, viewport por software, workspace de render de software com AA e PNG, `.tmodel`/OBJ/STL/**GLB**, UV por projeção, animação de transforms, **personagem low-poly** com cabeça, cabelo e portão de malha); **materiais** (biblioteca do Pinterest no cofre) e **renda procedural** (Chantilly, guipure, Alençon, Cluny, crochê, eyelet, point d'esprit) atravessam os dois modos; retícula e bordas rasgadas |
| **cinema** | edição de vídeo, montagem, motion design | compositor de camadas com texto, sólido, forma, imagem e vídeo; transform, opacidade, keyframes, blend e efeitos (blur, glow, sombra, rim light, retícula e bordas rasgadas); **luz** (sprite light, sombra, normal map OpenGL/DirectX, aplicada à camada); **curvas de animação com resposta elástica (EaseIt)**, **alinhar e distribuir camadas (AlignIt)**, **presets de movimento (QuickIt)** e **marcadores de batida (BeatIt, BPM manual)**; importa `.ecproj` do EffectCraft; prévia e MP4 pelo ffmpeg |
| **audio** | trilha, arranjo, mixagem, gravação, dublagem, beatmaking | sessão com faixas e clipes não destrutivos, leitura exata de WAV/RF64/AIFF (float 32, 24-bit), cache de forma de onda, arranjo com snap/fades/marcadores/loop, mixer com ganho/pan, export de mix e stems, **inserts VST3/AU e faixa de instrumento MIDI** (com o FL Studio como AU), importação de pasta de stems com tempo e seções, gravação e sequenciador 4×16 |
| **dev** | programação, engenharia elétrica, jogos 3D, PCB, simulações | três áreas: **techne engine** — abre direto na engine de jogo 3D em Rust (formatos `.tanima`/`.tcena`/`.tmat`, câmera, luzes, primitivas, malhas `.glb`/`.tmodel`, materiais `.tmat`, UVs e preview com textura, física/controlador 3D, preview CPU, play, undo/redo, bundle `anima.game` v2, importação/exportação Godot 4 via `godot_ponte` e bake de cenas geradas em runtime (Godot headless em cópia temporária → `.tcena`/`.tmat`/GLB), a aba **peel** — textura tirada de foto: corte em perspectiva, costura repetível, relevo em normal/rugosidade/oclusão/altura e aplicar no material do nó — e a aba **mapsynth** — materiais PBR procedurais gerados em CPU pelo MapSynth (MPL-2.0): ~120 presets, seed, resolução 256–2048, geração em thread, albedo/normal OpenGL/rugosidade/oclusão/altura no `.tmat`) com o palco 3D em tela cheia e widgets flutuantes; a **cidade** é uma ferramenta de construção de mapas dentro da engine (cena, câmera & luz, look, texturas, **cycles** com path tracer + adaptativo/denoise/AgX, **mantaflow** com fumaça/vapor e `.tsteam`, exportar `.tmodel`/`.obj`), com viewport paralelo por faixas —, **IDE** (árvore de arquivos, tree-sitter Rust/GDScript, LSP, terminal, busca) e **Techne EDA** (palcos esquema, placa e montagem com vista 3D isométrica; biblioteca em drawer com colocação por fantasma e importação `.kicad_mod`/`.kicad_sym`; simulação derivada do esquema; DRC/ERC/paridade com “ir para o problema”, severidade e exclusões com comentário; relatório exportável; busca ⌘K; autosave e undo unificados; fabricação Gerber X2 (cobre, máscara, seda simplificada, contorno) + Excellon + KiCad 10 + BOM/posição + iBOM HTML offline em `Dev/fabricacao/`; visualizador Gerber com conferência independente contra a netlist; importação `.kicad_pcb` com cobertura) |

Plugins: [docs/PLUGINS.md](docs/PLUGINS.md).

A fundo do estúdio de áudio — o que foi estudado no Reaper e no FL Studio, a leitura de WAV/RF64/AIFF e a engine de render — está em [docs/AUDIO.md](docs/AUDIO.md).

## baixar da internet

O cinema (e o audio) têm **baixar da internet**: YouTube, Instagram, X/Twitter,
TikTok, Vimeo e qualquer site que o `yt-dlp` entenda. O destino começa em
`Filmes/Baixados` ou `Áudio/Baixados` no cofre, mas o diálogo mostra o caminho
completo e deixa trocar a pasta: pode ser qualquer pasta do computador (o campo
aceita um caminho absoluto ou `~/…`). A escolha fica guardada por cofre em
`.anima/techne/download-folder.txt`. O histórico fica em
`.anima/techne/downloads.json`. O techne não baixa por conta própria: ele
usa o `yt-dlp` instalado (`brew install yt-dlp`), que é atualizado
separadamente.

## a obra

Uma **obra** é o produto final: um livro, um filme, um quadrinho, um álbum, um jogo, uma placa. Ela tem um pipeline — os estúdios que participam e o que cada um entrega — e guarda um produto de cada estúdio. Um storyboard vira animática e entra no cinema; a trilha do audio vira a música do filme; a capa do visual veste o livro; o código e a placa do dev fecham o jogo ou o hardware.

Cada estúdio tem **enviar para obra**. A obra mostra o que falta, deixa abrir o estúdio de cada etapa, e **coletar obra** copia todos os produtos para `Obras/<título>/`, com um `manifest.json` e uma nota `obra.md` que abre no cofre. O cofre continua sendo a fonte da verdade: produto é arquivo, e a obra é uma pasta que sai do app.

## o que veio do ateliet

O **modo imagem**, o **modo storyboard** e o **modo de escrita de livro** (Scriptorium) foram trazidos para dentro dos estúdios. A biblioteca de imagens é a mesma, o editor de storyboard é o mesmo e a estante de livros é a mesma. O techne não tem um app de notas: as notas ficam no ateliet. Os dois apps usam o mesmo cofre e podem ficar abertos ao mesmo tempo; o botão **ateliet** abre o outro app no cofre ou na nota. O watcher de cada um vê o que o outro grava.

## abrir

```sh
cargo run -p techne              # o hub dos estúdios
cargo run -p techne -- --studio=cinema
```

O techne e o ateliet trabalham no mesmo cofre, mas com arquivos diferentes:
as notas `.md` são do ateliet, os formatos `.t*`, `.storyboard`, `.ecproj`,
`.forma` e os produtos dos estúdios são do techne, e imagens/áudio/vídeo são
mídia compartilhada. A regra completa está em [docs/FORMATOS.md](docs/FORMATOS.md).

Cofres antigos com a pasta de configuração legada (o nome anterior da pasta)
são migrados automaticamente ao abrir: se ela existir e `.anima/` ainda não
existir, a pasta é renomeada de forma atômica para `.anima/`, preservando o
conteúdo. Se `.anima/` já existir, a pasta legada fica intacta e o app usa
`.anima/`; se a renomeação falhar, o app avisa e continua lendo a pasta antiga,
sem apagar nada.

O techne abre no hub, só com os cinco estúdios. `--studio=letter|visual|cinema|audio|developer` (e os nomes antigos `literature`, `dev`) abre um estúdio. As notas ficam no ateliet; os dois apps compartilham o mesmo cofre e podem rodar ao mesmo tempo (o botão **ateliet** do hub e o **abrir no ateliet** do letter abrem o outro app).

A interface segue a estrutura dos programas de referência — a mesa do Clip Studio Paint na pintura, a dualidade objeto/editar do Blender na modelagem, o compositor do EffectCraft no cinema, o fluxo esquema → placa do KiCad no dev — mas com o cromo do ateliet: menus de texto, rails mudos, versalete e fios de cabelo. O módulo comum é `src/studios/chrome.rs`.

A arquitetura e os testes de cada estúdio estão em [docs/ESTUDOS.md](docs/ESTUDOS.md); a análise do Blender e a reescrita em Rust estão em [docs/MODELAGEM.md](docs/MODELAGEM.md); o método do personagem low-poly e a engine estão em [docs/LOWPOLY.md](docs/LOWPOLY.md); os formatos nativos e a tabela de importação/exportação estão em [docs/FORMATOS.md](docs/FORMATOS.md). A pesquisa sobre renda e o manual da ferramenta estão em [docs/RENDA.md](docs/RENDA.md); a aba de texturas de foto da Engine está em [docs/PEEL.md](docs/PEEL.md), a de materiais procedurais (MapSynth) em [docs/MAPSYNTH.md](docs/MAPSYNTH.md) e a ponte/bake do Godot em [docs/GODOT.md](docs/GODOT.md).

## a marca

O símbolo é o painel redondo do ateliet, fechado em tinta, agora usinado como uma engrenagem sólida de doze dentes. As duas medianizes a 13° viraram um rebaixo que termina antes do aro: a peça não é cortada de fora a fora, e os quatro quadrantes de três dentes continuam inteiros. No ateliê esse painel ainda estava em azul não-fotográfico — a parte do desenho que não foi passada a limpo. Aqui ele está inteiro, e o azul ficou no miolo: o eixo em volta do qual a peça gira.

![o símbolo](brand/plate-mark.svg)

## o logotipo

A palavra é Newsreader Italic, a mesma do ateliet, em corpo de display. A engrenagem assenta na linha de base e tem 1,08 da altura das maiúsculas; o espaço até a letra é 0,36 do diâmetro. O logotipo sai em contornos, então nenhuma fonte vai junto.

![o logotipo](brand/plate-lockup.svg)

![o logotipo em fundo escuro](brand/plate-lockup-dark.svg)

## a paleta

Três cores, e a guia. O azul aparece uma vez por peça, sempre no miolo; a guia só em fio de 1 px.

![a paleta](brand/plate-palette.svg)

| cor | valor | uso |
| --- | --- | --- |
| papel | `#F4F2EC` | fundo |
| nanquim | `#18181C` | a peça e a palavra |
| azul não-fotográfico | `#9BD3EA` | o miolo, uma vez por peça |
| guia | `#86C6E3` | fios de 1 px e medidas |

## o ícone

Abaixo de 32 px de diâmetro, o `icon-small` entra no lugar do `icon`: a peça cresce e as medianizes engrossam para o desenho sobreviver ao tamanho.

![os ícones](brand/plate-icons.svg)

## a construção

![a folha de construção](brand/spec.svg)

## arquivos

| arquivo | uso |
| --- | --- |
| `brand/mark.svg` | o símbolo sozinho, sobre fundos claros |
| `brand/mark-mono.svg` | uma cor (`currentColor`), para carimbo e favicon |
| `brand/wordmark.svg` | o logotipo em display (opsz 72) |
| `brand/wordmark-text.svg` | o logotipo em corpo de texto (opsz 16), abaixo de 24 px |
| `brand/lockup.svg` · `brand/lockup-dark.svg` | símbolo + palavra |
| `brand/icon.svg` · `brand/icon-small.svg` | ícone do app, 128 px para cima e 16 a 64 px |
| `brand/spec.svg` | a folha de construção |
| `brand/plate-*.svg` | as pranchas deste README |
| `brand/build.py` | a geometria; escreve todos os SVG |
| `index.html` | a identidade em uma página |

## gerar

```sh
pip install fonttools uharfbuzz skia-pathops
python3 brand/build.py
```

O disco, as medianizes, o miolo e o logotipo saem todos da geometria em `build.py`; nada foi traçado à mão. Newsreader é da Production Type, SIL OFL 1.1. As fontes são baixadas para `~/.cache/techne-brand` e não entram no repositório.
