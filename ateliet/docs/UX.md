# ux — ateliet depois da fronteira

> o ateliet ficou com o caderno; o techne ficou com os estúdios. esta rodada
> fecha a porta entre os dois e enxuga o cromo. medidas em ações (1 clique ou
> 1 tecla); digitação não entra na conta.

## 1. a ponte

| fluxo | antes | depois |
| --- | --- | --- |
| abrir um `.storyboard` | abria no app do sistema (fora do fluxo) | abre no **techne visual**, no mesmo cofre, com toast |
| abrir um `.clip` | app do sistema | **techne visual** (importa o arquivo) |
| ir de uma nota para o letter/visual/cinema/audio/dev | não existia | paleta: `abrir no techne: …` (5 comandos) |
| ir direto ao visual | não existia | `⌘⌥T` / `Ctrl+Alt+T` |
| techne não instalado | — | toast com o caminho esperado e fallback para o app do sistema |

A ponte é `src/techne.rs`: no macOS `open -a Techne --args <alvo>
--studio=<estúdio>`; nos outros sistemas procura `techne` no `PATH` (ou
`%LOCALAPPDATA%`). Nada de IPC: os dois apps olham o mesmo cofre.

## 2. cromo e navegação

- a paleta de comandos ganhou o grupo **techne**, separado de nota, arquivo,
  journal e leitor; os comandos removidos na fronteira não aparecem mais;
- os atalhos aparecem ao lado dos comandos (o `⌘⌥T` do visual é o único atalho
  direto; os outros quatro ficam na paleta para não roubar teclas do editor);

## 3. mapa de atalhos (novos)

| tecla | ação | guarda |
| --- | --- | --- |
| `⌘⌥T` / `Ctrl+Alt+T` | abrir o cofre no techne visual | sem campo de texto focado |
| `⌘P` | paleta; digite `techne` para os cinco estúdios | existente |
| `⌘⇧E` | entrar/sair dos estúdios do techne | existente |

## 4. o que não mudou

- o editor, o Journal, o Leitor, o tracker e o Quadro continuam sendo do
  ateliet;
- a cor de destaque continua vindo do cofre, não da marca; a anima não impõe
  tema ao ateliet;
- `.storyboard` no Journal continua sendo **prévia de leitura**; editar é no
  techne.

## 5. lacunas

- não há indicador de "techne aberto" em tempo real (só instalado/não);
- o retorno do techne para o ateliet não traz foco para a nota de origem;
- o diálogo de escolha de estúdio é a paleta; não há um menu visual dedicado.

## 6. cromo final (2026-12-10)

- a barra lateral tem cabeçalho **arquivos**, filtro por nome (com campo
  dedicado) e estado vazio; o menu de um arquivo oferece **abrir no techne**
  para `.storyboard`/`.clip` e o **app do sistema** como fallback.
- a faixa de abas ganhou o menu **todas as abas** (fechar as outras, fechar à
  direita) e o chevron que o abre.
- a barra de status mostra **cofre**, **modo** (nota/journal/leitor/tracker),
  palavras, caracteres, backlinks e o indicador **techne** (instalado/não),
  atualizado sem varrer o disco a cada frame.
- a paleta mantém o grupo **techne** com os cinco estúdios e o `⌘⌥T` do visual.
- evidência: `docs/evidencia/ateliet-cromo.png` e `ateliet-abas.png`.

## 7. as 20 leis de ux (2026-12-20)

> mapa completo em `docs/UX/LEIS.md` (raiz do monorepo) e um estudo por lei
> em `docs/UX/leis/`. aqui fica só o que mudou no ateliet.

- **kit** (`src/kit.rs`, igual ao do techne): `HIT = 32`, `HIT_MIN = 28`,
  `ROW_H`/`BTN_H`/`MENU_H = 32`, `CHIP_H`/`SEG_H = 30`, `TAB_H = 40`;
  `icon_button` 28→32, `icon_button_sized` com piso 28, `toggle` com hit
  40×28; pressionado imediato em linha/aba/segmentado/chip/menu; novos
  `group`, `done_row`, `progress` (+ `clamp_fraction`), `danger_quiet`,
  `danger` com texto por contraste; `setting` com rótulo e controle a 12 px.
- **paleta** (`src/commands.rs`): com consulta vazia mostra 7 comandos
  fixados (`PINNED`: nova nota, alternar, buscar, salvar, modo leitura,
  journal, tracker) + «mais N — digite para filtrar»; `enter` sem consulta
  cria nota nova; `App` e destrutivos ficam no fim; `⇧⌘P` também abre.
- **painéis** (`src/panels.rs`): `ask_dialog` com «cancelar» (96×32) à
  direita e perigo à esquerda, `enter` não confirma exclusão, lista cortada
  em 8 nomes + «e mais N»; estado vazio com «nova nota» primário; fios no
  ribbon; barra de status sem o modo duplicado e «techne ausente» só quando
  ausente.
- **tracker** (`src/tracker_ui/{mod,hoje,projetos}.rs`): abas `hoje` …
  `panorama`; onboarding «passo 1 de 2» / «passo 2 de 2 · 1 de 2 hábitos»
  enquanto houver menos de 2 hábitos; «faltam N», «x de y», «etapa x de y»
  no próximo passo e no `step_notice`; chip «Tarefas · n em aberto»; anel de
  concluir etapa com hit 28 px.
- **configurações** (`src/settings_pages.rs`): «instalar» dos temas é
  `kit::button`; atalhos com alvos 28; «remover o fundo» em `danger_quiet`
  afastado, com dois cliques; nome/erro do arquivo junto aos botões.
- **vídeo** (`src/work_video.rs`): a barra compacta e o dock reservam 80 px
  para os dois botões novos de 32 px (antes 72 para dois de 28) e o campo de
  url usa `kit::HIT` — o painel de apoio não cresce mais ao alternar a
  fonte.

### 7.1 segunda onda

- **foco e atalhos** (`app.rs`, `commands.rs`, `reader_mode.rs`, `live.rs`):
  `Tab.focus_pending` (aberta por paleta/link/`⌘O`/`--continue`/arquivo do
  sistema) consome o foco uma vez no editor; `Palette.focused` pede foco só
  no primeiro quadro; `⌘⌥L/T/C/A/D` abrem letter, visual, cinema, audio e dev
  direto da paleta (teste dos cinco estúdios).
- **sessão e arquivos** (`app.rs`): `save_session` grava com
  `ateliet_core::vault::write_atomic` e avisa em toast persistente quando
  falha; `delete`/`rename` avisam «nada foi excluído/renomeado: não consegui
  salvar …» em vez de retornar calados.
- **tracker**: «focar» do cabeçalho da obra vira `kit::button` (um primário só).
- **vault core**: `write_atomic` com `sync_all` + `sync_dir`; o kit alinha
  `chip` ao formato do techne (retângulo arredondado, nunca pílula) e ganha
  as mesmas constantes de forma (`BTN_RADIUS`, `BTN_ICON`, `BTN_FONT`,
  `CHIP_RADIUS`).
