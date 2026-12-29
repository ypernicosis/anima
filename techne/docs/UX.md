# ux — o hub e o cromo dos estúdios

> regra da casa: abrir no último trabalho em uma ação; nada de wizard; o cofre
> é a fonte da verdade. este documento mede o antes e o depois, não promete o
> que não foi feito.

## 1. princípios

1. **uma continuação, uma tecla.** o hub abre com uma faixa `continuar` para a
   última obra ou o último estúdio. `enter` (ou `c`) abre; um clique na faixa
   faz o mesmo. sem menu, sem wizard.
2. **o índice é o atalho.** os cinco estúdios aparecem como `1`..`5`; o número
   é desenhado como keycap, não como enfeite. a mesma tecla funciona no
   cabeçalho de um estúdio, para trocar sem voltar ao hub.
3. **estado vazio com uma saída.** sem produto, a linha do estúdio diz
   `nada ainda · comece por aqui`; sem obra, a faixa diz o que fazer e o botão
   `nova obra` está no mesmo lugar. o primeiro uso cabe em duas linhas.
4. **dados reais.** contagem do cofre, `mtime` do último arquivo e
   `Work::missing()` são as únicas fontes. nenhum progresso é inventado.
5. **o teclado respeita o texto.** nenhum atalho dispara com campo de texto
   focado, diálogo aberto ou popup aberto. no editor de modelo, `1`/`2`/`3`
   continuam sendo vértice/aresta/face; ali a troca por número fica desligada.
6. **três cores, fios de cabelo.** papel, nanquim e o azul não-fotográfico.
   sem emoji, sem sombra pesada, tudo minúsculo.
7. **a barra de status ensina.** o rodapé mostra só os atalhos que funcionam
   naquela tela, em keycaps pequenos.

## 2. mapa de atalhos

| tecla | onde | o que faz | guarda |
| --- | --- | --- | --- |
| `1` | hub e cabeçalho de estúdio | abre o letter studio | sem texto/diálogo; desligado no editor de modelo |
| `2` | hub e cabeçalho de estúdio | abre o visual studio | idem |
| `3` | hub e cabeçalho de estúdio | abre o cinema studio | idem |
| `4` | hub e cabeçalho de estúdio | abre o audio studio | idem |
| `5` | hub e cabeçalho de estúdio | abre o dev studio | idem |
| `enter` ou `c` | hub | abre a faixa `continuar` | sem texto/diálogo |
| `n` | hub | abre `nova obra` | sem texto/diálogo |
| `esc` | obra aberta | volta para o hub | sem texto/diálogo |
| `enter` | diálogo `nova obra` | cria a obra com o título digitado | título não vazio |
| `⌘⇧e` | qualquer tela | entra/sai dos estúdios (atalho existente) | — |
| `⌘p` | qualquer tela | paleta de comandos (existente) | — |
| clique em `notas` | hub e estúdios | fecha o estúdio e volta às notas | — |
| clique em `ateliet` | hub e estúdios | abre o ateliet no mesmo cofre | — |

o botão `notas` existe no hub e em todos os cinco estúdios; `ateliet` usa o
mesmo ícone e a mesma voz nos dois lugares (`chrome::notes` e
`chrome::ateliet`).

## 3. fricção medida

contagem: **1 ação = 1 clique ou 1 tecla**. digitação não entra na conta;
varredura visual (procurar a obra na lista) entra como observação, porque é
tempo real de fricção mesmo quando o número de cliques é igual.

| fluxo | antes | depois | ganho |
| --- | --- | --- | --- |
| abrir o último trabalho, app recém-aberto no hub | 1 clique na obra + varrer a lista `as obras` | `enter` (1 tecla) ou 1 clique na faixa `continuar`; sem varrer | mesma contagem, zero varredura e uma tecla |
| abrir o último trabalho de dentro de um estúdio | 1 clique em `techne` + 1 clique na obra + varredura = **2 ações** | 1 clique em `techne` + `enter` = **2 ações**, sem varredura | mesma contagem, menos leitura |
| abrir o último estúdio quando ainda não há obra | 1 clique em `techne` + 1 clique na linha = **2 ações** | `enter` na faixa `continuar` = **1 tecla** | 2 → 1 |
| criar obra a partir do hub | 1 clique em `nova obra` + digitar + 1 clique no tipo + 1 clique na opção + 1 clique em `criar` = **4 cliques + digitação** | `n` + digitar + `enter` = **2 teclas + digitação** (tipo padrão: livro; trocar o tipo custa +2 cliques) | 4 → 2 |
| trocar de estúdio a partir do hub | 1 clique na linha | `1`..`5` = **1 tecla** | mesma contagem, sem mira |
| trocar de estúdio de dentro de outro estúdio | 1 clique em `techne` + 1 clique na linha = **2 cliques** | `1`..`5` = **1 tecla** | 2 → 1 |
| voltar às notas a partir de um estúdio | `⌘⇧e` (2 teclas, atalho não visível) | 1 clique em `notas` (ou `⌘⇧e`) | descoberta: 0 → 1 botão visível |
| ver o que falta numa obra | abrir a obra e contar os nós do pipeline | a linha da obra diz `falta ...` e `done/total` no hub | 1 clique + leitura → 0 cliques |

observações honestas:

- `1`..`5` não trocam de estúdio no editor de modelo, porque lá `1`/`2`/`3`
  são modos de seleção do blender. é uma exceção deliberada, não um bug.
- a faixa `continuar` guarda o último toque em
  `.anima/techne/hub.json`. sem esse arquivo, ela cai na obra com `updated`
  mais recente e, sem obra, no arquivo de estúdio com `mtime` mais recente.
- a contagem de ações não mede o tempo de mira; por isso a coluna de ganho
  registra quando a varredura sumiu, mesmo com o mesmo número de cliques.

## 4. o que mudou no cromo

- cabeçalho de estúdio de 54 px para 46 px, com breadcrumb `techne / estúdio`
  e as portas `notas` e `ateliet` no mesmo lugar em todos os estúdios;
- barra de status fixa no hub e na obra, com keycaps contextuais;
- a obra aberta mostra `falta ...` e `done/total` já na lista do hub;
- o diálogo `nova obra` foca o título ao abrir e cria com `enter`;
- o hub inteiro em minúsculas, com os cinco nomes (`letter`, `visual`,
  `cinema`, `audio`, `dev`) no lugar de `Literature studio` etc.

## 5. o que ficou de fora

- trocar de estúdio por número dentro do editor de modelo (conflito com
  `1`/`2`/`3` do blender);
- arrastar a faixa `continuar` para fixar outra obra (o registro já tem
  `updated`, mas não há gesto de fixar);
- onboarding em mais de duas linhas: a casa não quer wizard.

## 6. as 20 leis de ux (2026-12-20)

> mapa completo em `docs/UX/LEIS.md` (raiz do monorepo) e um estudo por lei
> em `docs/UX/leis/`. aqui fica só o que mudou no techne.

- **kit** (`src/kit.rs`, igual ao do ateliet): `HIT = 32`, `HIT_MIN = 28`,
  `ROW_H`/`BTN_H`/`MENU_H = 32`, `CHIP_H`/`SEG_H = 30`, `TAB_H = 40`;
  `icon_button` 28→32, `icon_button_sized` com piso 28, `toggle` com hit
  40×28; estado pressionado imediato em linha/aba/segmentado/chip/menu;
  novos `group`, `done_row`, `progress` (+ `clamp_fraction`), `danger_quiet`,
  `danger` com texto por contraste; `setting` com rótulo e controle a 12 px.
- **hub e cromo** (`studios/home.rs`, `chrome.rs`): `↵ continuar` é a
  primeira dica; uma frase de obra por tela; «nova obra» só primário sem
  `continuar`; «coletar obra» só primário quando pronta; obra com
  `kit::progress` «etapa X de Y · falta(m) N»; lista de obras em
  `kit::group`; «excluir a obra» afastada, em `danger_quiet`, com dois
  cliques; «nova obra» cancela com `esc`; «enviar para obra» ordena por
  `updated` e aceita `esc`/`enter`; trilho 32 px e olho 28 px.
- **dev** (`studios/dev.rs`, `studios/dev/jogo3d.rs`,
  `studios/dev/cine.rs`): três áreas no seletor superior — **techne engine**
  (abre direto na engine de jogo 3D), **ide** e **techne eda**; a antiga
  divisão de duas abas no topo saiu. A **cidade** é uma
  ferramenta de **construção de cidade/cenários para jogos** (quarteirões,
  cidade, árvores, trânsito, pessoas, módulos) dentro da techne engine: a
  origem na skill `cinematic-blender-shots` é só referência — o produto não é
  um formato de filme. Abre pelo botão `cidade` nos widgets flutuantes do
  editor 3D (e fecha por `← jogo 3d`); o palco 3D é tela cheia e projeto, abas, cenário, inspetor,
  câmera, transporte e ferramentas são widgets flutuantes que podem ser
  fechados sem encolher a prévia (o `viewport` rasteriza em paralelo por
  faixas e reduz a resolução interna só durante arrasto/play). A doca de
  ferramentas da cidade tem `cena · câmera & luz · atmosfera · texturas · cycles ·
  mantaflow · exportar`; `cycles` expõe amostragem adaptativa, denoise
  nativo, AgX e névoa/grau; `mantaflow` assa fumaça/vapor em thread com
  preview e exporta `.tsteam`. Paleta com `↑/↓`/PgUp/PgDn e `enter` sobre o
  item selecionado; consulta vazia com 5 comandos fixos + até 7 + «mais N»;
  `⌘P`/`⇧⌘P` abrem a paleta; `exit_dialog` salva com `enter`; `esc` sai da
  ferramenta e limpa a seleção; no Jogo 3D o `play` fica nos widgets
  (`f5` jogar, `f6` pausar/seguir, `f8` parar) e «apagar nó e filhos» usa
  confirmação em dois cliques. O diálogo de saída inclui o projeto 3D
  ("projeto 3D") quando sujo; salvar um projeto novo sem caminho grava em
  `<cofre>/Dev/jogo3d/projeto.tanima`, e descartar recarrega o salvo (ou o
  starter limpo). Exportar bundle escolhe a pasta-pai e cria uma subpasta
  única `<slug>-anima-game`; o starter do play usa a câmera de acompanhamento
  (`camera.active = false`), com a câmera ativa de nó tendo prioridade.
  `dev.json` continua aceitando as chaves antigas (`jogo`, `motor`,
  `cinematica`, `cidade`), mas abrir a techne engine sempre cai no jogo 3D;
  `TECHNE_DEV_TAB=cidade` abre a ferramenta de cidade para capturas/testes.
- **cinema** (`studios/cinema.rs`): um só botão de exportar preenchido (barra
  × fila conforme a aba); faixa `done_row` «filme exportado» com «abrir» e
  «mostrar na pasta»; transporte 32/28, timeline 28, olho 24; composição nova
  suja pede confirmação; `save` guarda o erro e mantém `dirty`; «baixar
  vídeo…» mora no menu arquivo; rodapé com 3 dicas.
- **visual** (`studios/visual.rs`): sem subtítulo no cabeçalho, sem a
  segunda porta para a biblioteca, sem a fileira de micro-ações (tudo no
  menu de contexto do cartão), diálogo de saída com uma frase.
- **visual: references e pintura** (`studios/visual.rs`, `images_ui.rs`,
  `images_ui/moodboard.rs`, `board_ui/studio.rs`): o antigo modo imagem saiu
  da tela paralela e virou o modo **references** ao lado de pintura e
  modelagem (biblioteca do cofre + moodboards; novo moodboard em 1 clique,
  canvas com pan/zoom/notas/cores/seções/crop/foco/exportação SVG, salvar
  automático no cofre, enviar ao storyboard como referência, camada ou
  decalque). A pintura virou **canvas-first**: palco full-bleed e widgets
  flutuantes (páginas/quadros, ferramentas, cor & camadas, pincel,
  referências, linha do tempo) em `egui::Area(Foreground)`, com cabeçalho
  arrastável, fechar, barra lançadora de um clique e layout testado em
  1280×800 e 900×600; sem colunas fixas. O canvas continua recebendo
  desenho/pan quando os widgets estão fechados.
- **áudio** (`studios/audio.rs`, `audio/arrange.rs`, `audio/beat_ui.rs`):
  M/S 28×22 com vão 6; passos do beat 28×28; transporte em `Frame` próprio
  com play/pause 34×30; «tocar beat» secundário; `done_row` «exportado».
- **atualização** (`panels.rs`): «tentar novamente» chama `u.update()` de
  verdade; estado pronto mostra 3 linhas de commits fora de «detalhes»;
  «escolher pasta…» foi para dentro dos detalhes.
- **configurações** (`settings_pages.rs`): «instalar» dos temas é
  `kit::button`; atalhos com alvos 28; «remover o fundo» em `danger_quiet`
  afastado, com dois cliques; nome/erro do arquivo junto aos botões.

### 6.1 segunda onda

- **hub**: `vault_layout::summarize(&v.files)` em memória no lugar de
  `scan(&root)` a cada quadro (teste no core).
- **paleta principal** (`commands.rs`): `PINNED` com 7 comandos (`NewNote`,
  `Switcher`, `Search`, `Save`, `ToggleMode`, `JournalMode`, `TrackerMode`),
  grupos por assunto, «mais N — digite para filtrar» com consulta vazia,
  `enter` no vazio cria nota, `⌘P`/`⇧⌘P`, `⇧⌘J`/`⇧⌘T`; `App` e destrutivos
  no fim dos empates.
- **boot e saída** (`app.rs`, `main.rs`, `studios/mod.rs`): `leave_studio()`
  salva o estúdio antes de abrir nota/trocar de cofre; `techne --continue`
  retoma o último estúdio ou obra do `hub.json` (fallback: hub); sem refresh
  duplicado quando o estúdio acabou de ser criado.
- **cinema**: preview em thread (`PreviewJob`/`poll_preview`, textura anterior
  fica até a nova chegar, descarta quadro obsoleto; no play aceita quadro da
  mesma revisão); fila com «faltam n quadros» (`queue_frames_left`,
  `queue_running_label`) e barra com trilho + preenchimento.
- **áudio**: render FL (pgrep/preparo de pastas) dentro da thread; parada de
  gravação assíncrona (`StopJob` + `try_wait` no poll, deadline 2 s);
  `done_row` «render do FL pronto» em `plugins_ui.rs`.
- **dev**: esquema (Techne EDA) com 6 chips fixos + `glyph_menu` «mais símbolos…»
  (12 no total), contadores no tooltip; a antiga aba de luz de sprite saiu do
  dev (segue no cinema); testes dos 6 símbolos e do novo Jogo 3D (`.tanima`/
  `.tcena`/`.tmat`, preview CPU, play e bundle `anima.game` v2).
- **modelagem** (`studios/model.rs`): todos os workspaces ativos — render
  com presets de resolução, AA 1x/2x/4x, fundo escuro/claro/transparente,
  prévia em worker limitada a 960 px e `salvar PNG…` em worker com gravação
  atômica; rail com faca (`K`) no lugar do botão «em breve»; modificador
  booleano com chips de operação e combo de alvo; menu arquivo exporta `.glb`;
  escultura com os seis pincéis.
- **scriptorium e tracker**: «novo livro» só é primário com a estante vazia;
  «focar» do cabeçalho da obra vira `kit::button` (o primário é «focar nesta
  etapa»).
- **vault core**: `write_atomic_bytes` com `sync_all` + `sync_dir`.

## 7. Techne EDA (fase 2)

- **três palcos, quatro abas**: `esquema · placa · montagem` na barra do
  projeto; inspetor com `objeto · redes · camadas · verificação`; biblioteca
  (`B`/`A`) e simulação (`F6`) em drawers; `fabricar…` abre uma folha de
  pré-voo e saída. O chip de verificação na barra mostra erros/avisos e leva
  ao painel; clicar num achado chama `go_to_finding` (seleciona, centraliza e
  marca o lugar).
- **teclado**: `⌘K`/`⌘P` busca unificada (`>` comando, `@` peça, `#` rede,
  `!` problema, `/` menu); `⌘Z`/`⇧⌘Z` undo/redo de esquema+placa+regras;
  `⌘S` salva; `F8` revisa/atualiza a placa; `W` fio, `L` rótulo, `A`
  biblioteca/pegada, `X` trilha, `V` via (na rota: via + troca de camada),
  `R` gira, `PgUp`/`PgDn` camada ativa, `Del` apaga, `F` enquadra, `Esc`
  cancela gesto/ferramenta e depois limpa a seleção; roda = zoom no ponteiro,
  botão do meio ou `Espaço`+arrastar = pan. Na montagem, `↑/↓` navega e
  `Espaço` marca soldado.
- **revisão antes de aplicar**: `atualizar placa` (F8), importar KiCad e novo
  projeto mostram folha com o que muda; `Enter` aplica, `Esc` cancela;
  pegadas fora do esquema são mantidas. Novo/importar copiam o projeto atual do
  Techne EDA para `Dev/backups/<data>-pcb/` antes de substituir.
- **autosave e undo**: cada edição aplicada agenda autosave atômico (300 ms)
  com indicador `salvo/salvando…/não salvou`; campos do inspetor confirmam no
  blur/Enter e viram um passo de undo; cancelar rota/fio restaura o estado
  anterior.
- **estados**: vazio do esquema aponta `A`/`⌘K`; placa vazia aponta `F8`;
  verificação distingue `desatualizado`, `sem resultados`, `tudo em ordem` e
  `relatório parcial` (zonas preservadas); simulação lista o que não suporta
  e mostra o motivo do erro; fabricação mostra pré-voo e `done_row` com
  `abrir pasta`; depois de exportar, `ver Gerbers` abre o visualizador.
- **visualizador Gerber e conferência**: janela sobre o palco com camadas
  Gerber + furos ligáveis, pan/zoom e recarregar do disco; abaixo, a
  conferência independente dos Gerbers + `.drl` contra pads/redes/vias da
  placa (`✓ OK`, `✕ PROBLEMAS`, `? INCONCLUSIVO`, contagens e listas de
  abertas/curtos/pads sem flash/avisos).
- **verificação**: cada achado tem `excluir` (exige comentário); exclusões
  ativas ficam em `regras drc` com `remover`; `exportar relatório` grava
  `Dev/relatorio-verificacao.md`. severidade e exclusões persistem em
  `Dev/drc-regras.json` e entram no undo.
- **montagem 3D**: chip `2d | 3d` no palco montagem; arraste orbita, roda faz
  zoom, botão do meio faz pan, `F` reenquadra; preferência persiste.
- **biblioteca KiCad**: `importar KiCad (.kicad_mod/.kicad_sym)…` no drawer
  (e `arquivo › importar biblioteca KiCad…` / `⌘K`) acrescenta pegadas e
  símbolos aproximados a `Dev/biblioteca.json`, avisando o que foi aproximado.
- **iBOM**: menu `arquivo › exportar iBOM HTML`, `⌘K` ou botão na folha de
  fabricação grava `Dev/fabricacao/<slug>/ibom.html` offline com BOM,
  busca/filtros e checkboxes de soldado persistentes no navegador.
- **mudança externa**: se `Dev/esquema.json`, o arquivo da placa ou
  `Dev/drc-regras.json` mudarem fora do app, uma folha avisa com resumo e
  `[recarregar do disco]` (entra no undo) ou `[manter o meu]` (`Esc`); JSON
  inválido mostra o erro e bloqueia o reload.
- **bancada multipainel**: chip `bancada` (ou `⌘K › abrir bancada`) mostra 3D,
  placa e esquema ao mesmo tempo, com câmeras independentes e seleção cruzada
  (clicar numa peça destaca nos três painéis).
- **histórico**: `arquivo › histórico…` lista revisões automáticas em
  `Dev/historico/` (até 40), mostra contagens da revisão e restaura com undo.
- **editor de peça**: `nova pegada`/`novo símbolo` no drawer da biblioteca ou
  `⌘K` criam entradas em `Dev/biblioteca.json`; `novo projeto` oferece os
  modelos `vazio`, `divisor`, `fonte` e `filtro RC`.
- **correção e teclado**: achados com correção segura mostram `corrigir`
  (largura de trilha, via, tamanho de pad); `⌥C` abre verificação; `⌘K`
  navega com ↑↓/PgUp/PgDn/Home/End e rola até o item; a busca da biblioteca
  recebe foco ao abrir; folhas esmaecem e bloqueiam o fundo (scrim).
- **dados**: ver [PCB.md](PCB.md) e [FORMATOS.md](FORMATOS.md). Limitações
  atuais (sem zonas editáveis, arcos, >2 camadas, autorouter, import
  `.kicad_sch`, 3D com STEP/GLB, verificador formal) estão declaradas em
  [PCB.md](PCB.md).
- **princípios de UI/UX**: diretrizes e checklist de pré-entrega do Techne EDA
  na seção 8 de [PCB.md](PCB.md).
