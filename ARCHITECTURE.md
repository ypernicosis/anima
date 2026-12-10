# Arquitetura do Ateliet

```
┌──────────────────────────────── src/ (crate `ateliet`, interface em egui) ────────────────────────────────┐
│ main.rs     janela (eframe 0.38/wgpu), ícone, vault inicial                                                    │
│ app.rs      estado: vault, abas, painéis, histórico, salvamento, ações, arrastar/colar, modelos            │
│ panes.rs    a árvore de painéis do centro: lado a lado ou empilhados, divisórias, encaixe ao arrastar      │
│ editor.rs · live.rs · markdown.rs   editor com realce, Live Preview por bloco, árvore e desenho do Markdown│
│ align.rs · typo.rs · media_ui.rs    alinhamento por nota, tipografia do tema, players e PDF nas notas      │
│ media_ui/native.rs                vídeos das notas desenhados pelo AVKit, encaixados no retângulo do embed  │
│ panels.rs · commands.rs · settings_pages.rs   barras laterais, paleta e atalhos, configurações             │
│ images_ui.rs · vision.rs   modo imagens, coleções, visualizador, moodboards, busca por descrição (CLIP)    │
│ board_ui.rs, board_ui/   storyboard: quadros, camadas, pincéis, ferramentas, referências, exportações      │
│ quadro_ui/  Quadro: Kanban e Excalidraw no canvas (desenho, ponteiro, edição, painéis e menus)             │
│ journal_ui/ · journal_mode.rs   Journal: estante, página dupla, ferramentas, painéis de material          │
│ tracker_ui/ · tracker_mode.rs   Ateliê: projetos, obra, etapa, hábitos, tarefas, quadro, revisão e editores  │
│ sc/         Scriptorium, Enredo, Mundo, Mapas, Diagramação, Capa, Compositor, Trilha                       │
│ dv.rs · templater.rs · daily.rs   Dataview, Templater, notas diárias e calendário                          │
│ vault.rs · host.rs · config.rs · update.rs   arquivos e watcher, caches, configurações, autoatualização    │
└──────────────────────────────────────────────────┬────────────────────────────────────────────────────────┘
                                                   │ chamadas diretas (sem IPC)
┌──────────────────────────────────────────────────▼────────────────────────────────────────────────────────┐
│ core/ (crate `ateliet_core`, sem janela, testável)                                                        │
│   text.rs · syntax.rs · metadata.rs · render.rs   frontmatter, wikilinks, tags, callouts, metadados        │
│   search.rs · vault.rs · relink.rs                busca com a sintaxe do Obsidian, listagem, renomear links │
│   dataview/ · script/ (QuickJS) · calendar.rs · datefmt.rs   Dataview, dataviewjs, Templater, datas         │
│   images.rs · clip.rs · pictogrep.rs · pinterest.rs · moodboard.rs   imagens, CLIP, Pictogrep, moodboards  │
│   board/ · clipstudio.rs                          storyboard: documento, pintura, composição, .clip       │
│   quadro/                                         Kanban, Excalidraw, LZString, traço rabiscado, PNG      │
│   journal/ · capture/ · canvas.rs                 cadernos e páginas, trechos e caixa de entrada, geometria│
│   tracker/                       projetos (etapas + sessões), hábitos (tabela), tarefas e revisões          │
│   scriptorium/ · typeset/                         livros, enredo, mundo; composição de páginas e PDF       │
│   css_theme.rs · texmath.rs · texlayout.rs        temas (cores, tipografia, fontes), TeX em texto e caixas │
│   mermaid.rs, mermaid/ · media.rs                 diagramas Mermaid; páginas de PDF, vídeo pelo ffmpeg     │
└───────────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

## Crates

O repositório é um workspace com dois crates, mais um terceiro vazio:
- **`core/` (`ateliet_core`)**: tudo o que não depende de janela. A busca de imagens por CLIP (ONNX Runtime) entra pelas features `ort-bundled` e `ort-dynamic`.
- **`.` (`ateliet`)**: a janela principal é desenhada com egui, sem GTK. O player auxiliar usa AVKit e, somente para YouTube, uma WKWebView do sistema no macOS. As features são `vision` (CLIP com ONNX Runtime embutido, padrão), `vision-dynamic` (ONNX Runtime do sistema) e `audio` (rodio, padrão).
- **`compat/tauri` (`tauri-compat`)**: um crate sem código, ligado como dependência `tauri`. Existe só para que o atualizador da versão anterior do Ateliet (feita com Tauri), que compila com `--features tauri/custom-protocol` e roda `build.sh` antes, consiga compilar esta versão e trocar o executável instalado por ela.

## Plataformas

O núcleo e a interface são os mesmos nos três sistemas; só as bordas mudam.

- **macOS**: AVKit para o vídeo de trabalho e AVFoundation para o vídeo das notas e do fundo; `bundle-macos.sh` monta o `.app` e reassina ad hoc.
- **Linux**: egui/wgpu sem GTK; áudio por ALSA (feature `audio`); vídeo pelo `ffmpeg` do sistema; `bundle-linux.sh` instala em `~/.local` e registra o `.desktop`.
- **Windows**: MSVC Build Tools; `build.rs` embute ícone, versão e manifesto de DPI/long paths via `winres`; o subsistema de janela evita o console em release; vídeo pelo `ffmpeg`; `bundle-windows.ps1` instala em `%LOCALAPPDATA%\Programs\Ateliet`.

## Princípios

1. **O vault é a fonte da verdade.** Nada fica num banco próprio. O índice é recalculado a cada abertura e mantido por eventos do watcher.
2. **Escrita mínima e cirúrgica nos arquivos compartilhados.** As configurações de `.obsidian/` são gravadas com *merge* das chaves alteradas, preservando as desconhecidas. O que é só do Ateliet fica em `.obsidian/ateliet/`.
3. **Nada de trabalho pesado na thread da janela.** Índices, imagens, composição de páginas, scripts e a atualização rodam em threads e entregam o resultado por canais; a janela redesenha quando ele chega.

## Fundo e papel

O projeto e o estudo estão em [docs/WALLPAPER.md](docs/WALLPAPER.md).
`src/wallpaper.rs` pinta a cena, imagem, GIF ou vídeo na camada de fundo do
egui e faz a transição entre fundos e efeitos; `src/wallpaper/effects.rs`
imprime dither, ASCII, retícula ou scanlines no quadro antes da textura;
`src/wallpaper/scene.rs` tem as cenas desenhadas à mão e as oficiais do
`theme-examples`; `src/wallpaper/parallax.rs` compõe as camadas do Zeron;
`src/wallpaper/video.rs` e `native/wallpaper_video.m` decodificam vídeo no
macOS, com ffmpeg nos outros sistemas. Os painéis são papel sólido ou uma
lavagem uniforme da cor do tema por cima do fundo
(`surface_at`/`surface_card`), sem desfoque nem refração. O layout `column`
deixa a arte nítida em volta de uma coluna de papel.

## Vídeo durante o trabalho

O projeto e os critérios de UX estão em [docs/VIDEO.md](docs/VIDEO.md).
`core/src/work_video.rs` valida fontes e mantém os recentes;
`src/work_video.rs` mantém uma sessão global, independente das abas, com
seletor na interface e acesso pela paleta. No macOS, `native/work_video.m`
desenha uma janela auxiliar com AVKit para arquivos e WKWebView para o player
oficial do YouTube. A janela principal continua em egui; a webview é criada
somente ao solicitar YouTube. Fechar o player libera mídia e preserva a posição.

## Vídeo nas notas

`![[clipe.mp4]]` é um embed como o de uma imagem: `media_ui.rs` reserva o
retângulo na proporção real do arquivo (um vertical fica retrato) e, quando o
ffmpeg não existe, `media_ui/native.rs` coloca sobre ele uma superfície do
AVKit (`native/inline_video.m`) recortada pela viewport da nota. Enquanto a
nota está em edição, o mesmo cartão é desenhado no fluxo, abaixo do texto. A posição é sincronizada no fim do quadro, depois de menus e diálogos;
um vídeo fora da vista é pausado e escondido, e a posição se conserva. Nos
outros sistemas o mesmo embed passa pelo `core/src/media.rs` com ffmpeg. O
player tem vida própria por caminho (um por embed visível), separado da sessão
global de vídeo do trabalho. A aba Vídeos do painel de apoio (`panels.rs`) lista
os arquivos do cofre pela extensão e insere pelo mesmo `insert_pictures` das
imagens, sem índice paralelo.

## Autoatualização (`src/update.rs`)

`build.rs` grava no binário o commit (`ATELIET_GIT_COMMIT`), o caminho do clone (`ATELIET_SOURCE_DIR`) e as features usadas (`ATELIET_FEATURES`). O app roda `git fetch` no clone e compara o upstream com o commit gravado; para atualizar, roda `git pull --ff-only` e `cargo build -p ateliet --release` com as mesmas features, copia `target/release/ateliet` (ou `ateliet.exe`) para o lado do executável em uso (`.ateliet-update`), troca os dois por renomeação e, no macOS, reassina o `.app` ad hoc. No Windows o `.exe` em execução pode estar travado; nesse caso um `.cmd` destacado espera o processo terminar, troca o arquivo e só inicia a versão nova se a pessoa pediu reinício. Um binário que está no próprio `target/` do clone é recompilado no lugar, com o mesmo perfil. Como o `release` usa `incremental = true`, cada build deixaria uma sessão nova em `target/release/incremental`; ao fim da instalação o atualizador mantém só as sessões do build que acabou e apaga as antigas (`prune_incremental`), e `scripts/clean.sh` faz a mesma limpeza à mão.

## Layout do editor (`src/editor.rs`)

O editor (Live Preview e código-fonte) é um único `TextEdit` com a nota inteira, para que a seleção atravesse qualquer número de linhas. O layout é refeito por linha: `HighlightCache` guarda, para cada linha, o que ela herda das de cima (frontmatter, bloco de código, níveis de lista), se o cursor ou uma tabela desenhada está nela, as suas seções e as suas linhas visuais. Uma edição compara o texto novo com o anterior pelo começo e pelo fim, refaz o realce e o layout só das linhas que mudaram (ou cujo contexto mudou, como o resto do texto depois de abrir um bloco de código) e desloca as demais, em todos os núcleos; quando nenhuma linha muda de número de linhas visuais (uma letra digitada, o cursor andando), tudo é reescrito no lugar. A galley da nota guarda uma única seção: ninguém lê as seções nem os números de seção dos glifos depois do layout, e mantê-los obrigaria cada edição a mover centenas de milhares delas.

O layout é progressivo. Ao abrir uma nota, só as linhas até o fim da área visível são compostas de fato; as de baixo recebem um substituto barato (um glifo por caractere numa posição estimada, sem malha, logo invisível). Quando a largura ou o alinhamento mudam, só as linhas visíveis são refeitas na hora e as outras perdem a malha. Uma linha sem malha é barata de deslocar: o cursor e a seleção do egui usam o retângulo da linha visual, e os glifos dela ficam onde estavam até ela ser refeita. O restante é composto por `HighlightCache::advance`, chamado pelo app antes da área de rolagem da nota, em lotes, só quando a pessoa está parada (sem teclas, ponteiro ou rolagem há 150 ms). Se uma linha pendente entra na área visível, ela é composta no próprio quadro. O que as linhas acima da área visível cresceram ou encolheram desloca a rolagem no mesmo quadro (`heights::keep_view`), para o texto à vista não se mexer.

São guardados dois layouts, porque o `TextEdit` monta o layout uma vez antes das teclas do quadro e outra depois delas, segurando o primeiro enquanto o segundo é feito. A cópia de reserva é feita em outra thread, com as linhas visuais copiadas em paralelo, depois que o layout fica completo, e é descartada quando o editor fica 20 s sem o teclado. Enquanto o `TextEdit` roda, o cache não mantém referência forte ao layout que emprestou: o egui pinta a seleção dentro da galley e, se ela é compartilhada, copia a galley inteira antes. O editor devolve a galley depois do quadro e a seleção pintada é retirada antes do próximo uso. Os testes comparam o resultado incremental e o progressivo com um layout feito do zero.

## Notas desenhadas (`src/heights.rs`)

O Live Preview em repouso e a vista de leitura desenham a nota como uma coluna de blocos. Cada bloco guarda a altura medida, pela combinação de conteúdo, largura e tipografia. Fora da tela, um bloco só ocupa esse espaço, sem ser desenhado. Um bloco ainda não medido ocupa uma estimativa e é medido fora de vista, alguns por quadro. Quando um bloco acima da área visível muda de altura ao ser medido, a rolagem do quadro seguinte compensa a diferença antes de a área de rolagem ser mostrada.

## Resolução de links

A ordem de tentativa é a mesma do Obsidian:
1. caminho exato (com e sem `.md`);
2. caminho relativo à pasta da nota de origem;
3. por nome, sem diferenciar maiúsculas: se houver vários candidatos, vence o da mesma pasta, senão o de caminho mais curto.

## Ferramentas embutidas (`core/src/dataview/`, `core/src/script/`, `core/src/calendar.rs`)

Dataview, Templater, Calendar e o Moodboard do Pictogrep eram plugins e agora fazem parte do Ateliet. A lógica está no núcleo; `src/dv.rs`, `src/templater.rs` e `src/daily.rs` só desenham e aplicam o resultado.

- **Índice** (`dataview/index.rs`): cada nota vira uma página com frontmatter, campos inline (linha inteira `chave:: valor`, `[chave:: valor]` e `(chave:: valor)` fora de código, sob o nome original e o canônico, minúsculo e com `-`), tags (com as tags-pai em `file.tags`), links resolvidos na mesma ordem do Obsidian, back-links, itens de lista e tarefas (texto, status, filhos, seção, datas com emoji 📅 ✅ ➕ 🛫 ⏳), e `file.day` a partir do nome ou do campo `date`. O índice é construído em paralelo 3 s depois de o vault abrir, ou na primeira consulta, e os eventos do watcher do vault relêem só os caminhos alterados.
- **Valores e expressões** (`value.rs`, `parse.rs`, `eval.rs`): os tipos do Dataview (texto, número, booleano, data, duração com partes de calendário, link, lista, objeto, função), a mesma ordenação entre tipos, campos com `-` no nome, `row["Nome com espaço"]`, `this`, indexação de listas que mapeia (`rows.file.link`), links que dão acesso aos campos da nota (`[[A]].status`), lambdas e cerca de 70 funções. `date(today)` e `dur(1 week)` são literais.
- **Consultas** (`query.rs`): `FROM` monta o conjunto (tags com subtags, pastas ou nota, `[[link]]` = quem aponta para ela, `outgoing([[link]])`, `and`/`or`/negação). Depois as operações rodam na ordem escrita. `TASK` usa as tarefas como linhas, com os campos da página por baixo, e mostra subtarefas sob a tarefa-mãe. O resultado sai como JSON com datas e durações já formatadas (formato Luxon das configurações, nomes em inglês ou português).
- **Scripts** (`script/`): cada bloco roda num runtime QuickJS novo, com limite de memória e de tempo (o tempo esperando o usuário num prompt não conta). O `prelude.js` monta `dv` (com `DataArray` por Proxy, que faz o `pages.file.name` funcionar), `tp`, `DateTime`/`Duration` e `moment` sobre uma única função do host (`__host(nome, json)`), que responde do índice em Rust. O `dv.el`/`dv.container` gravam uma árvore de elementos e as tabelas e listas entram nela na ordem em que o script as cria. O Templater é compilado para o corpo de uma função assíncrona (`tR += …`), então as variáveis de `<%* %>` valem nos `<% %>` seguintes. Os prompts e suggesters vão para a janela do app, enquanto a thread do script espera a resposta.

## Storyboard (`core/src/board/`, `src/board_ui.rs`, `src/board_ui/`)

- **Clip Studio** (`core/src/clipstudio.rs`): o arquivo é uma sequência de chunks depois de `CSFCHUNK`; `SQLi` é um banco SQLite (lido com rusqlite) com a árvore de camadas e `Exta` guarda os pixels em blocos zlib de 256×256 (plano alfa + BGRx), ligados ao banco por `Layer.LayerRenderMipmap → Mipmap → MipmapInfo → Offscreen.BlockData`. Pastas são achatadas (visibilidade, opacidade e máscaras descem), máscaras ativas são aplicadas, o papel vira cor, preenchimentos chapados vêm de `GradationFillInfo`. Os testes comparam pixel a pixel com o clip_to_psd quando `ATELIET_CLIP_SAMPLE` e `ATELIET_CLIP_REFERENCE` estão definidos.

## Quadro (`core/src/quadro/`, `src/quadro_ui/`)

- **Modelo** (`mod.rs`): um `Board` com colunas (`Lane`), cartões soltos (`Card`), elementos de desenho e as imagens deles (`FileRef`), mais o que cada formato precisa para ser regravado igual (`Kept`: frontmatter, configurações e recuo do Kanban; cabeçalho, seções e cena do Excalidraw). `detect` decide o formato pelo nome e pelo frontmatter.
- **Elementos** (`element.rs`): cada elemento é o objeto JSON do Excalidraw como foi lido; os acessores leem e escrevem os campos usados, e o resto passa intacto. `rev` (de um contador global, para os caches) muda a cada alteração; `stamp` sobe `version` antes de gravar.
- **Kanban** (`kanban.rs`): lê linha a linha como o parser do plugin (colunas por título, `**Complete**` traduzido, continuação recuada, `<br>`, `^id`, arquivo depois de `***`) e grava com o mesmo `boardToMd` do plugin. O bloco `%% ateliet:quadro %%` vai antes das configurações, com `` ` `` e `%` escapados no JSON. Os testes conferem a ida e volta byte a byte; com `QUADRO_FIXTURES=<pasta>`, também os arquivos dessa pasta (gerados pelos plugins).
- **Excalidraw** (`excalidraw.rs`, `lz.rs`): as mesmas expressões do plugin para achar `## Drawing` e as seções; a cena guarda a ordem das chaves (os elementos e os arquivos entram no lugar de onde saíram) e é impressa como o `JSON.stringify(…, null, "\t")` do plugin. O LZString trabalha em unidades UTF-16, como o JavaScript, e os testes comparam com saídas da biblioteca original.
- **Desenho** (`rough.rs`): a geometria do rough.js com as opções do Excalidraw (desvio por `seed`, duas passadas, curvatura, elipses com sobreposição, hachura a -41°, pontas de seta por tipo, tracejado), em coordenadas do mundo. A tela (com malhas do egui, polígonos triangulados por orelhas) e o PNG desenham a mesma geometria.
- **Layout** (`layout.rs`): onde ficam cabeçalho, cartões, imagem, tags e data; cada lado mede o texto com as suas fontes (egui na tela, `FontDb` no PNG). **PNG** (`export.rs`): a cena vira itens do compositor (`typeset::Item`) e passa pelo rasterizador dos PDFs.
- **Interface**: `quadro_ui/mod.rs` guarda o estado (vista, ferramenta, seleção, desfazer por instantâneos do `Board`, salvamento atômico, releitura do disco e a cópia do bloco do Quadro em `.obsidian/ateliet/quadro/`); `draw.rs` desenha; `input.rs` trata ponteiro e teclado; `edit.rs` faz as mudanças (acerto do clique, grupos, setas que seguem os alvos quando eles se movem, texto dentro de formas, cartões entre colunas, área de transferência); `panel.rs` tem a barra, o painel de estilo, os menus e a exportação em segundo plano. A aba do app guarda o editor em `Tab::quadro`; as prévias em notas passam por `Host::quadro`.

## Moodboards (`core/src/moodboard.rs`, `src/images_ui/moodboard.rs`)

Eram o plugin Moodboard do Pictogrep. Os quadros continuam no formato e no lugar do plugin: com biblioteca compartilhada, `data/plugins/moodboard.json` da pasta do Pictogrep (as chaves `index`, `board:<id>` e `prefs`); sem ela, `.obsidian/ateliet/moodboard.json` no cofre. Uma imagem é guardada pelo id do Pictogrep (SHA-256 do caminho absoluto), então os quadros abrem nos dois apps. Cada gravação relê o arquivo e troca só as próprias chaves. O núcleo tem o documento, a geometria (rotação, caixas, alinhamento por guias, organizar, recorte) e a paleta; a interface desenha o quadro com o `Painter` do egui (imagens como malhas com UV, para girar, recortar e espelhar) e usa as prévias do modo imagens no tamanho em que aparecem.

## Journal (`core/src/journal/`, `core/src/capture/`, `src/journal_ui/`)

O plano está em [docs/JOURNAL.md](docs/JOURNAL.md), com o que já foi feito na seção 14; o do Leitor (EPUB, PDF e quadrinhos) em [docs/LEITOR.md](docs/LEITOR.md), com o estado na seção 10.

## Ateliê (`core/src/tracker/`, `src/tracker_ui/`, `src/tracker_mode.rs`)

O plano, os modelos e o formato estão em [docs/TRACKER.md](docs/TRACKER.md).

- **Projetos** (`tracker/projects.rs`): `Project` (nome, frente, estágio, cor, ícone, prioridade, prazo, progresso manual, etapas e sessões), `Stage` (Ideia, Explorando, Em obra, Polindo, Lançando, Pausado, Concluído), `Milestone`, `Session` e os seis modelos (álbum, jogo, PCB, livro, software, pesquisa). Lê `tracker: projeto` e as seções `## Etapas` (checkboxes) e `## Sessões` (`| Data | Min | Nota |`); grava trocando só essas partes e as chaves do tracker, preservando o corpo e as chaves desconhecidas. Calcula progresso pelas etapas (ou pelo número manual), próxima etapa, última sessão, dias parado, minutos por período, pulso semanal, totais por frente, CSV e a revisão mensal.
- **Hábitos** (`tracker/model.rs`): `Habit` (nome, grupo, cor, ícone, cadência, meta, unidade, passo, início, arquivado, descrição, registros) e `Cadence` (`Daily`, `Days`, `Weekly`, `Monthly`, `Every`). Lê o frontmatter com `serde_yaml` e a tabela `## Registros`; `pular` é um registro neutro.
- **Estatísticas** (`tracker/stats.rs`): sequência atual/recorde por dia, semana ou mês; consistência (feitos ÷ esperados, pulos fora do denominador, período em curso só entra quando atinge a meta); força com peso exponencial de meia-vida de 14 dias; mapa de dias, resumo da semana e a nota de revisão.
- **Tarefas** (`tracker/tasks.rs`): lê **apenas** a nota `Rotina/Tarefas.md` (campos inline e a sintaxe de emoji do plugin Tasks, se ela aparecer), monta listas inteligentes, quadrantes, prioridade e ordenação; a captura grava nessa mesma nota. O Ateliê não varre o resto do cofre: um `- [ ]` numa lista de leitura não é uma tarefa.
- **Interface** (`src/tracker_ui/`): estado carregado do cofre, `Panorama` (quadro de cinco colunas, lentes, frentes, busca, arrastar entre estágios, cartões, lista), `obra.rs` (a obra: mesa, bloco Agora, etapa em capítulo com o editor Live Preview, brief, tarefas, materiais, decisões, questões, check-ins, sessões e foco com intenção), `projetos.rs` (painel rápido, etapas, sessões, pulso, Hoje), `Hoje`, `Semana`, `Tarefas`, `Ritmo` e `Hábitos`, os formulários do projeto, da sessão, do hábito e do registro, com ícones Lucide (sem emoji). `src/tracker_mode.rs` liga o modo à janela: abrir uma nota, marcar/adicionar tarefas na nota própria, iniciar e encerrar cronômetros ao sair.
- **Formato compartilhado**: cada projeto é uma nota em `Rotina/Projetos/` (ou em qualquer pasta) com `tracker: projeto`; cada hábito é uma nota com `tracker: hábito`; a revisão mensal vira `Rotina/Revisões/AAAA-MM-atelie.md`, a semanal `Rotina/Revisões/AAAA-Www.md`, e os CSVs saem em `Rotina/projetos.csv` e `Rotina/habitos.csv`. Tudo abre e é consultável no Obsidian.

## Leitor (`core/src/reader/`, `src/reader_ui/`, `src/reader_mode.rs`)

- **Núcleo**: o traço `Document` (páginas endereçadas por capítulo e página; só o EPUB depende da `View`), a camada de texto (`TextLayer`: glifos com caixa em frações da página, palavra, parágrafo, citação, busca sem acentos) e o `Locator`. `archive.rs` lê zips entrada por entrada e descompacta RAR/7z pelo `bsdtar`; `epub.rs` transforma o XHTML em blocos com um CSS mínimo; `flow.rs` compõe os blocos em páginas com `typeset::lines` e desenha com `typeset::raster`; `pdf.rs` usa o hayro para desenhar e um `Device` para o texto; `marks.rs` lê e grava os grifos na nota do livro; `state.rs` guarda posições e preferências.
- **Interface**: cada livro tem uma thread (`worker.rs`) que abre o arquivo e responde aos pedidos da janela (contagem de páginas, informações da página, imagem, localização, busca, recorte em alta resolução), atendendo primeiro os mais novos; a janela mostra a página anterior ou o papel enquanto espera. `reader_mode.rs` liga o Leitor às abas, ao Journal e às notas ("Ler ao lado"; ao lado das notas, o que o livro manda entra na nota em uso).

- **Modelo** (`journal/mod.rs`): `Item` com caixa em milímetros da página (`x, y, w, h, r`), camada pela ordem, recorte (`Crop` do moodboard), máscara (`Mask`: forma de molde ou contorno), aparência (`Look`: filtro, borda de adesivo, sombra), âncora (legenda presa à imagem), `Flow` (caixa anterior e seguinte de um texto que continua) e o que não conhece em `extra`. O conteúdo de texto não está no item: é a seção da nota (`body`).
- **Papel** (`paper.rs`): tamanhos, papéis e colunas como escritos no frontmatter, e `Layout`, onde caem numa página as linhas da pauta, as linhas de base do texto (no papel liso também, sem aparecer), o cabeçalho e a linha das colunas Cornell (no quadriculado, sobre a grade) e as colunas, espelhadas entre página da esquerda e da direita.
- **Formato** (`format.rs`): a nota-índice (`Notebook`, com as páginas lidas da pasta e ordenadas por `pagina`) e a página (`Page`): o que vem antes da primeira seção, as seções marcadas por `%% j:<id> %%` (comentários, escondidos na leitura; as marcas antigas `## ^j-<id>` ainda são lidas) fora de blocos de código, gravadas na ordem de leitura da página quando ela mudou, as seções sem item (escritas no Obsidian) e o bloco `%% ateliet:journal %%`, com `` ` `` e `%` escapados. O bloco lido é regravado igual quando o valor não mudou, então ler e gravar dá o mesmo texto. `merge` junta uma página mudada aqui e no disco; `restore` devolve um bloco perdido a partir da cópia. `cut.rs` recorta uma imagem com a máscara num PNG com transparência (cobertura do polígono com 4×4 amostras por pixel).
- **Capa, texturas e storyboards**: a capa é a "página 0" de um caderno, guardada na própria nota-índice (o mesmo bloco `%% ateliet:journal %%` depois da consulta Dataview); cor, textura e imagem de fundo ficam no frontmatter (`capa`, `capa-textura`, `capa-imagem`). As mudanças no frontmatter da nota-índice passam pela página carregada da capa, quando ela está aberta, para as duas não se sobrescreverem. `texture.rs` gera as texturas a partir da cor com ruído de valor determinístico; `storyboard.rs` desenha os quadros de um `.storyboard` com o mesmo `frame_rgba` da exportação em PNG.
- **Trechos** (`capture/`): `Snippet` e `SourceRef`, a nota do trecho (callout `[!trecho]`, fonte no frontmatter) e a caixa de entrada, que importa e apaga o que encontra na pasta (arquivos mexidos há menos de dois segundos esperam).
- **Geometria** (`canvas.rs`): caixas, rotação e encaixe, tirados do moodboard (que os reexporta) e estendidos com linhas fixas (margens, colunas, pauta).
- **Filtros**: os quatro novos (granulado com semente fixa por imagem, fotocópia, retícula, impressão caseira) estão em `typeset::compose::filter`, junto dos do compositor, e servem também às páginas compostas.
- **Composição do texto** (`journal/wrap.rs`): o tipógrafo da página. Compõe os textos em ordem de leitura, linha por linha na pauta, cada linha no espaço que a sua linha tem (até as letras de outro texto, uma imagem colada ou o fim da medida); quem vem primeiro tem a linha e empurra o que começou embaixo; um texto começado ao lado de outro faz o primeiro quebrar antes dele; imagens não se movem e o texto as contorna; um texto empurrado guarda `home` e volta. A medição é de quem chama (`Measure`), então o algoritmo é testado com uma fonte monoespaçada de mentira.
- **Interface**: `journal_ui/mod.rs` guarda o estado (estante procurada em segundo plano, caderno aberto, páginas carregadas sob demanda, desfazer por instantâneos das páginas carregadas, salvamento 1,5 s depois da última mudança que relê o disco e junta, cópia do bloco em `.obsidian/ateliet/journal/`) e `Book::settle`, que compõe uma página e escreve de volta a caixa de cada texto, manda o que não cabe para a caixa seguinte (criada na página seguinte, na coluna de mesmo papel), traz texto de volta quando a caixa encurta e passa para a página seguinte o texto sem lugar. `typeset.rs` transforma o Markdown no que é desenhado (marcas escondidas, exceto na linha do cursor), com um mapa de cada caractere desenhado para o caractere do texto; quebra as linhas numa escala fixa (6 px/mm) com as fontes do egui; e desenha cada linha na escala da tela, com o espaçamento entre letras ajustado à largura medida. `typing.rs` é o editor: não há `TextEdit`, o texto digitado entra direto no item; teclas, método de entrada, área de transferência, cursor, seleção e desfazer por pausas. `draw.rs` desenha papel, lombada e itens (imagens como malhas recortadas pelo polígono da máscara, triangulado por orelhas); `input.rs` trata ponteiro, atalhos, recorte e o que é solto na página; `chrome.rs` tem a barra, o balão e os painéis; `shelf.rs` a estante, o caderno novo e as miniaturas. `src/journal_mode.rs` liga o Journal ao app: renomear várias páginas de uma vez (por nomes temporários, com os links reescritos numa passada) e "Mandar ao Journal".
