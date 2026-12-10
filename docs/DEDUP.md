# dedup — ateliet × techne

> auditoria e corte da fronteira. o ateliet é o modo **pensar** (notas, journal,
> leitor, tracker e a leitura de mídia do vault); o techne é o modo **fazer**
> (letter, visual, cinema, audio, dev). uma função, um dono.

## 1. o que existia

Medido no checkout `agent/dedup` antes do corte (`wc -l`; só o app, sem o núcleo):

| módulo | arquivos | linhas | o que era |
| --- | ---: | ---: | --- |
| `src/sc/` | 23 | 17.768 | Scriptorium: biblioteca, manuscrito, elenco, fichas, enredo, mundo, mapas, diagramação, capa, páginas compostas, trilha, exportação, picker, foco/sprints |
| `src/board_ui.rs` + `src/board_ui/` | 10 | 5.439 | editor de storyboard `.storyboard`, páginas, spread, linha do tempo, ferramentas, referências, exportação, tela inicial |
| `src/images_ui.rs` + `src/images_ui/` | 4 | 5.187 | modo imagens: mosaico, coleções, visualizador, CLIP, Pinterest, moodboards |
| `src/music.rs` | 1 | 550 | trilha do livro no app Música, mini player, playlists |
| `src/writing.rs` | 1 | 460 | menu "/" e barra de seleção de capítulos |
| `src/form.rs` | 1 | 135 | formulários do Scriptorium (livro, capítulo, personagem) |
| `src/vision.rs` | 1 | 195 | CLIP local para busca de imagens |
| **total** | **41** | **29.734** | |

Além disso, `app.rs`, `panels.rs`, `commands.rs` e `settings_pages.rs` tinham
pontos de entrada, menus, atalhos, páginas de configuração e ramos de
salvamento para esses módulos.

### o que o techne já tem

O techne **não depende** deste repositório para essas funções: ele já carrega
as próprias cópias e as usa nos estúdios.

| no techne | linhas | quem usa |
| --- | ---: | --- |
| `techne/src/sc/**` | 17.768 | `studios/literature.rs` (letter: biblioteca, manuscrito, fichas) |
| `techne/src/board_ui*` | 4.390 | `studios/visual.rs` (storyboard/animatic) |
| `techne/src/images_ui*` | 3.572 | biblioteca de imagens, journal, referências |
| `techne/src/studios/{literature,visual,cinema,audio,dev}.rs` | 5.973 | os cinco estúdios |

Ou seja: mover código do ateliet para o techne seria duplicar de novo. O
trabalho desta onda é só **tirar do ateliet**.

## 2. a fronteira

| função | dono | onde fica agora |
| --- | --- | --- |
| notas, editor, busca, links, abas, painéis | ateliet | `src/app.rs`, `editor.rs`, `live.rs`, `markdown.rs`, `panels.rs` |
| journal, cadernos, páginas, trechos | ateliet | `src/journal_ui/`, `core/src/journal/`, `core/src/capture/` |
| leitor (EPUB/PDF/quadrinhos) | ateliet | `src/reader_ui/`, `core/src/reader/` |
| tracker (projetos, hábitos, tarefas) | ateliet | `src/tracker_ui/`, `core/src/tracker/` |
| Quadro (Kanban/Excalidraw) | ateliet | `src/quadro_ui/`, `core/src/quadro/` |
| leitura de mídia: imagem, áudio, vídeo, PDF nas notas | ateliet | `src/media_ui.rs`, `src/host.rs`, `core/src/media.rs` |
| seletor de imagens do vault para o Journal | ateliet (leitura) | `src/pictures.rs` (293 linhas, só o vault: busca por nome + miniaturas) |
| livros, enredo, mundo, mapas, capa, diagramação, PDF | techne letter | `techne/src/sc/`, `techne/src/studios/literature.rs` |
| pintura, storyboard, modelagem, têxtil | techne visual | `techne/src/board_ui/`, `techne/src/studios/visual.rs` |
| biblioteca de imagens, CLIP, Pinterest, moodboards | techne visual (media) | `techne/src/images_ui/`, `techne/core/src/images.rs` |
| composição, keyframes, motion, render | techne cinema | `techne/src/studios/cinema.rs` |
| trilha, mix, gravação, VST | techne audio | `techne/src/studios/audio.rs` |
| código, jogo, placa, simulação | techne dev | `techne/src/studios/dev.rs` |

## 3. o corte executado

### prioridade 1 — modo imagens (feito)

- removidos `src/images_ui.rs`, `src/images_ui/{moodboard,pinterest,side_tests}.rs`
  e `src/vision.rs`, mais a feature `vision`/`vision-dynamic`/`clip`, a
  dependência opcional `ureq` e o download do ONNX Runtime;
- removidos o modo, o atalho `Ctrl/Cmd+Shift+I`, a página de configurações
  "Imagens", o painel lateral "Imagens", a busca "semelhantes" do explorador e
  a cópia da biblioteca compartilhada;
- `src/pictures.rs` substitui só o que o Journal precisa: lista as imagens do
  vault, mostra miniaturas e entrega o `Payload::Picture` para arrastar à
  página. Nada de coleções, CLIP, Pinterest ou moodboards;
- a leitura de imagens embutidas nas notas (`host.rs`, `media_ui.rs`) não mudou.

### prioridade 2 — storyboard (feito)

- removidos `src/board_ui.rs` e `src/board_ui/**` (editor, páginas, spread,
  linha do tempo, ferramentas, referências, exportação, home);
- removidos `Tab::board`, a abertura de `.storyboard`, a criação de storyboards,
  o diálogo "novo storyboard", o botão da claquete, os comandos
  `storyboard:new`/`storyboard:new-canvas` e os ramos de arrastar/soltar e de
  salvamento;
- `.storyboard` agora abre no app do sistema, como qualquer arquivo que o
  ateliet não edita;
- o Journal continua desenhando quadros de um `.storyboard` na página
  (`core/src/journal/storyboard.rs`): isso é **leitura de mídia**, não o
  estúdio.

### prioridade 3 — Scriptorium (feito)

- removidos `src/sc/**` (biblioteca, manuscrito, elenco, fichas, enredo, mundo,
  mapas, diagramação, capa, páginas compostas, trilha, exportação, picker,
  foco/sprints), `src/writing.rs`, `src/form.rs` e `src/music.rs`;
- removidos `Tab::view`, a abertura de `scriptorium:*`, o painel "Manuscrito",
  a página de configuração, o modo foco/sprints, o mini player, o menu "/" e a
  barra de seleção de capítulos, os comandos `scriptorium-omena:*`;
- o bloco `playlist` e a página composta (`scriptorium-pagina`) deixaram de ser
  desenhados; links de áudio continuam abrindo no player do sistema;
- `crate::scriptorium` do **core** continua existindo como biblioteca, mas o app
  só usa três funções genéricas dela: `set_frontmatter`, `count_words` e
  `strip_frontmatter`/`body_section` (Journal). O plano da onda 2 é extrair
  essas funções para `core/src/text.rs` e aposentar o resto.

### números do corte

| | antes | depois |
| --- | ---: | ---: |
| linhas de UI dos estúdios no ateliet | 29.734 | **0** |
| `src/pictures.rs` (novo, só leitura) | — | 293 |
| linhas totais de `src/` | 75.113 | 45.180 |
| arquivos `.rs` | 113 no início | 71 no fim (43 removidos, 1 novo) |
| `git diff --stat` | — | 66 arquivos, **+1.599 / −31.446** (inclui docs) |

## 4. o que ficou de propósito

- **`core/src/scriptorium/` (8.653), `core/src/board/` (3.856),
  `core/src/typeset/` (4.955)** e as bibliotecas de imagem
  (`images`, `moodboard`, `pictogrep`, `pinterest`, `clipstudio`): são modelos
  sem janela. O app ainda usa `typeset` no Journal e no Quadro, `board::tile`
  para colar PNG e `scriptorium` para frontmatter/contagem. Tirá-los agora
  quebraria o Journal e o Quadro sem ganho de fronteira; a onda 2 extrai o que
  for comum para um crate `ateliet_core` enxuto.
- **Journal com prévia de storyboard**: lê o arquivo, não o edita. É o mesmo
  caso de um embed de vídeo.
- **Quadro**: não é um estúdio do techne nesta rodada; continua no ateliet.
- **Leitor, tracker, mídia das notas**: ficam inteiros.

## 5. prova

```sh
cd "/Users/omena/Documents/Projeto Padrão/.work/wt-dedup"
export CARGO_TARGET_DIR=/Users/omena/Library/Caches/anima/target-ateliet
cargo check
cargo test
```

- `cargo check`: verde.
- `cargo test`: verde (115 passam, 7 ignorados por opt-in, 0 falham).
- commit: `ateliet: tira os estúdios que agora são do techne`.
