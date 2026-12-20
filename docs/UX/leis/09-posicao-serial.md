# 09 · efeito de posição serial

> prescrição do vídeo: **coloque o essencial primeiro.** a lei vem da memória,
> mas em interface ela vira decisão de ordem: o que abre a lista, o que fecha a
> linha e o que fica no miolo sem apoio.

## o que é

**definição.** numa sequência, lembramos melhor os primeiros itens (efeito de
primazia) e os últimos (efeito de recência); o miolo é o que menos fica. a
curva de recordação tem forma de U.

**origem.** atribui-se a Hermann Ebbinghaus (1885, *Über das Gedächtnis*) a
primeira descrição: nas listas de sílabas sem sentido que memorizava, itens do
começo e do fim eram retidos com mais facilidade. Bennet Murdock (1962, *The
serial position effect of free recall*) mediu a curva em recall livre com
listas de 10 a 40 palavras: primazia nas ~3–4 primeiras posições, recência nas
~8 últimas, miolo baixo e plano. em listas de 20 palavras, os últimos itens
chegam perto de 100%, os primeiros ficam em torno de 60–70% e o miolo cai para
20–30% (valores aproximados; mudam com tamanho, ritmo e atraso).

**mecanismo.** são dois: os primeiros itens ganham ensaio e entram na memória
de longo prazo (Rundus, 1971); os últimos ainda estão na memória de trabalho
quando a recordação começa. Glanzer e Cunitz (1966) mostraram a dissociação:
contar de trás para diante por 30 s antes de recordar apaga a recência e
preserva a primazia.

**em interface.** o item continua visível, então o efeito não é "esquecer o
botão" — é ordem de varredura, atenção e escolha padrão. o começo molda o
modelo mental; o fim é o que ficou mais fresco na memória de trabalho; o miolo
é o que se pula. Jon Yablonski (Laws of UX) resume: lembramos melhor o
primeiro e o último item de uma série; o menos importante pode ir no meio, e
ações-chave vão nas pontas. o efeito encolhe quando há busca, rótulo claro e
agrupamento — que são justamente o apoio que o miolo pede.

## números e critérios práticos

- **dois polos, não a lista inteira.** o privilégio mora nos ~3 primeiros e
  nos ~3 últimos itens de uma série curta; num menu ou paleta, isso é a
  primeira dobra e a última linha visível.
- **slot 0 = mais frequente ou "continuar".** em menu, lista, abas e paleta, o
  primeiro lugar é do que se usa mais, ou do que retoma o trabalho.
- **último slot = intenção.** ação de conclusão (abrir, salvar, enviar) ou
  destrutiva isolada por separador; nunca destrutiva colada numa ação
  frequente nem como padrão do Enter.
- **miolo precisa de apoio.** busca ou filtro sempre visível acima de ~7–10
  itens; cabeçalhos de grupo; âncoras fixas; nada de truncar em 60 sem avisar;
  ordem estável entre frames (não reordenar pelo uso a cada clique).
- **ordem é decisão, não acidente.** alfabética, de enum ou de histórico de
  implementação é ordem arbitrária: o acaso decide o primeiro e o último item.
- **como medir.** (1) instrumentação local: registrar o índice escolhido
  (posição 0, 1, …, última) em cada lista/paleta e comparar com a frequência
  real de uso de cada item; (2) recall atrasado: mostrar a tela por 5 s, pedir
  3 itens lembrados 30 s depois — o 1º e o último devem dominar; (3)
  first-click: onde as pessoas clicam primeiro na tarefa X; (4) taxa de busca
  como sinal de que a lista não se basta. amostra de 5–8 pessoas já derruba ou
  confirma um menu.

## regras de aplicação (ui desktop egui)

1. **o primeiro item de qualquer lista é escolhido, não herdado.** em
   `show_palette`, `menu` ou `tabs`, fixe o primeiro slot (constante ou
   histórico de uso) e cubra com teste; ordenação alfabética só depois disso.
2. **continuar e recentes primeiro.** o que retoma o trabalho (MRU) ocupa a
   primeira linha; o histórico alimenta a ordem, mas com piso (ex.: 5 usos)
   para não dançar a cada sessão.
3. **o último slot tem dono.** destrutiva vai por último, depois de
   `menu_sep`, com `menu_danger` e confirmação; em diálogo, a ação primária
   fica na primeira posição e o Enter confirma a segura, nunca a destrutiva.
4. **miolo com apoio.** acima de 7–10 itens: busca no topo, grupos com
   cabeçalho (`kit::section` / `eyebrow`), cabeçalho fixo ao rolar; corte
   visível ("60 de 120") em vez de truncar em silêncio.
5. **atalhos e rodapés: no máximo 3 dicas, a principal primeiro.** em
   `status_bar_hints` a ordem do slice é a ordem lida; a dica primária não
   pode cair no índice do meio.
6. **destrutiva longe do polegar apressado.** lixeira nunca na ponta da
   recência ao lado de duplicar/criar; ou vai para menu de contexto com
   `menu_danger`, ou ganha separador e confirmação.
7. **medir antes e depois.** contador local do índice escolhido + recall com
   5 pessoas em 15 minutos; sem isso, "ficou melhor" é gosto.

## como o anima, ateliet e techne estão hoje

**lançador** (`crates/anima/src/main.rs`)
- `[parcial]` os cartões são fixos: `ateliet` à esquerda, `techne` à direita (`crates/anima/src/main.rs:1758-1759`); o último modo (`805`) só ganha mais largura, 58/42 (`1744-1748`) — a primazia é sempre do ateliet.
- `[ruim]` rodapé com cinco dicas: `"1 ateliet   2 techne   enter abrir   t tema   esc sair"` (`crates/anima/src/main.rs:1601`); a ação principal `enter abrir` é o item do meio (3º de 5), e a recência fica com `t tema` / `esc sair`.
- `[bom]` o cartão mostra `continuar: <arquivo>` (`1376-1384`) e fecha com o botão `abrir  ↵` (`1406-1422`); o modal de atualização também põe `fechar` como último botão (`1181`).
- `[parcial]` recentes: `self.config.recent().iter().take(4)` (`crates/anima/src/main.rs:1526-1527`) em MRU, mas a config guarda cinco (`crates/anima-core/src/lib.rs:607-612`) — o 5º vault nunca aparece.

**techne: hub, chrome e estúdios**
- `[bom]` o hub sobe "continuar" para a primeira faixa acionável (`techne/src/studios/home.rs:614-644`, `continue_band` em `346-456`): o essencial primeiro, de fato.
- `[ruim]` os cinco estúdios são sempre `letter, visual, cinema, audio, dev` (`techne/src/studios/home.rs:654-656`, `techne/src/studios/mod.rs:96-106`) e o teste fixa isso (`home.rs:1412-1428`); o uso não move nada — quem vive no `audio` (4º) mora no miolo.
- `[ruim]` rodapé do hub: `hints = [("1–5","estúdios"), ("n","nova obra")]` com `insert(1, ("↵","continuar"))` (`home.rs:542-545`); `status_bar_hints` desenha o slice da esquerda para a direita (`techne/src/studios/chrome.rs:172-196`), então lê-se `1–5 estúdios · ↵ continuar · n nova obra` — a dica primária no meio.
- `[ruim]` diálogo "enviar para obra": o padrão é `st.works.items.first()` (`home.rs:1175-1178`) e a lista de rádio segue `st.works.items` (`1199-1209`), ordem de registro (a obra mais velha primeiro), enquanto o hub ordena por `updated` desc (`684-690`).
- `[bom]` `workspace_menu` põe `menu_sep` antes dos presets e termina em "fechar todos os painéis" (`chrome.rs:235-255`): destrutiva por último e separada (reversível, ícone neutro).
- `[parcial]` no trabalho, `excluir a obra` fica no rodapé depois de um separador (`home.rs:988-1000`), longe do topo; mas é `quiet`, sem perigo nem confirmação, e remove direto (`1065-1070`).
- `[parcial]` os produtos da obra listam em `work.assets` (`home.rs:946-985`), ordem de inserção, sem agrupar por estúdio nem pôr o último enviado no fim.

**paletas de comandos**
- `[ruim]` ateliet: consulta vazia ordena por grupo e título (`ateliet/src/commands.rs:604-606`, grupos em `155-166`): primeiro `alternar modo leitura`, último `atualizar o ateliet`; `Nova nota` fica no grupo `arquivo`, depois de dez itens de `nota` — `Ctrl+P` + `Enter` alterna o modo do arquivo ativo.
- `[ruim]` techne: ordena pelo nome cru (`techne/src/commands.rs:629-631`): no macOS começa em `Abrir configurações` e termina em `Vídeo: Pausar ou continuar` (sem os comandos de vídeo, o último muda); e não tem os cabeçalhos de grupo que o ateliet ganhou (`ateliet/src/commands.rs:680-691`).
- `[parcial]` arquivos recentes: consulta vazia mostra `app.recent` em MRU (`ateliet/src/commands.rs:616-620`, `techne/src/commands.rs:641-645`; `ateliet/src/app.rs:714-716` põe no topo, corta em 30); some ao digitar a primeira letra e a lista trunca em 60 sem aviso (`639` / `664`).
- `[ruim]` dev: paleta com ordem hardcoded (`salvar`, `abrir pasta`, `rodar`, `parar`…, `techne/src/studios/dev.rs:3397-3411`) + arquivos alfabéticos (`3412-3414`); `Enter` escolhe `filtered.first()` (`3451-3453`) ignorando `palette_sel`, que nenhuma seta move; corte em 60 (`3460`).

**ateliet e tracker**
- `[bom]` estado vazio do centro: ações primeiro (`Nova nota`, `Ir para arquivo`, `Nota de hoje`, `ateliet/src/panels.rs:1635`) e `Recentes` com até 6 no fim (`1646-1655`) — começo e fim aproveitados.
- `[ruim]` tracker: abas fixas `Panorama, Hoje, Semana, Tarefas, Ritmo, Hábitos` (`ateliet/src/tracker_ui/mod.rs:1246-1264`), padrão `Panorama` (`230`); `Hoje`, o uso diário mais provável, é a 2ª de 6, e `Tarefas` a 4ª (miolo). `sort_projects` (`367-375`) é estável, mas projeto selecionado por `last_worked` (`347-353`) só no detalhe; hábitos ordenam por grupo e nome (`322`).
- `[ruim]` confirmação de exclusão: em `right_to_left`, `Excluir` (`kit::danger`) é adicionado primeiro e fica à direita; `Cancelar` vai para a esquerda, e `Enter` confirma (`ateliet/src/panels.rs:1679-1686`) — a destrutiva é o último item lido e o padrão do Enter.

**dev**
- `[ruim]` barra do jogo: `right_to_left` adiciona `parar`, `pausar`, `play`, `exportar` (`dev.rs:1640-1664`); lê-se `exportar · play · pausar · parar` — o `play` no miolo, `parar` na recência. no editor de código o `rodar` fica na ponta direita (`2911-2941`): mesma casa, convenções opostas.
- `[ruim]` cabeçalho de "cena": `apagar nó` é o primeiro em `right_to_left` (`dev.rs:1780-1793`), logo o mais à direita, colado em `duplicar nó` (`1794-1805`) e `+ criar nó` (`1806-1813`), sem separador nem confirmação; o clique apaga na hora (`1909-1915`), com undo por snapshot (`1596-1615`).
- `[bom/parcial]` menus do PCB: `arquivo` termina em exportações (`dev.rs:4968-4980`) e `placa` termina em `limpar trilhas e vias` depois de `menu_sep` (`5000-5004`); mas `esquema` termina em `limpar fios` sem separador (`4427-4430`), e os três usam `menu_item`, não `menu_danger` (que existe em `techne/src/kit.rs:441-443`).
- `[parcial]` árvore de arquivos do código: `out.sort_by_key(|p| p.to_lowercase())` (`dev.rs:1118`); `walk` parte do `read_dir` (`5895-5919`) e o sort alfabético apaga qualquer primazia de aberto/recente.

## mudanças propostas (esta rodada)

1. **P0 · `ateliet/src/commands.rs` — `show_palette` (Kind::Commands).** com consulta vazia, ordenar por `PINNED` (constante com `NewNote`, `Switcher`, `Search`, `Save`, `ToggleMode`…) antes dos grupos; o grupo `Note` deixa de abrir com `alternar modo leitura`. gancho de frequência: contar escolhas em `app.json` (`"commandUsage"`), subir só com ≥ 5 usos, desempate estável. o grupo `App` continua fechando a lista.
2. **P0 · `techne/src/commands.rs` — `show_palette` (Kind::Commands).** trazer `Group`/`PINNED` para `techne-core` (ou módulo compartilhado) e espelhar o ateliet: grupos com cabeçalho, mesmo primeiro slot, mesma ordenação por uso; matar `items.sort_by(|a, b| a.1.cmp(&b.1))` (`629-631`).
3. **P0 · `techne/src/studios/dev.rs` — `palette_ui`.** `Enter` usa `filtered.get(self.palette_sel)` (`3451-3453`); `ArrowUp/Down` mudam `palette_sel`; comandos fixos primeiro (salvar, rodar, busca, terminal), depois recentes e arquivos; trocar `contains` por `fuzzy`. aceite: `Ctrl+P` + `Enter` executa "salvar arquivo".
4. **P0 · `techne/src/studios/dev.rs` — `game_tree` e `jogo`.** mover `apagar nó` para o menu de contexto com `menu_danger` + confirmação (ou para o fim esquerdo, atrás de `ui.separator()`), nunca à direita de duplicar; no `jogo`, `play` vira o primeiro de `right_to_left` (ponta direita) e `parar` vai para a esquerda, separado.
5. **P1 · `techne/src/studios/home.rs` — `hub_ui` e `studio_dialogs`.** `hints.insert(0, ("↵", "continuar"))` (`544`) para a dica primária abrir a linha; no diálogo "enviar para obra", ordenar por `updated` desc (mesmo critério de `684-685`) e default = primeira da lista ordenada, não `items.first()`.
6. **P1 · `ateliet/src/tracker_ui/mod.rs` — barra de abas.** ordem `Hoje, Tarefas, Semana, Hábitos, Ritmo, Panorama` (ou a última aba usada persistida): `Hoje` na primazia, `Panorama` na recência; `Tab` padrão continua `Panorama` só na primeira abertura.
7. **P1 · `crates/anima/src/main.rs` — `footer` e cartões.** rodapé começa por `enter abrir` (`1601`); o modo selecionado (último usado) ocupa o cartão da esquerda, trocando a posição e não só a largura (`1742-1748`, `1758-1759`); recentes: `take(4)` → mostrar o 5º ou remover o truncamento invisível.
8. **P1 · `ateliet/src/panels.rs` — `ask_dialog` (confirmação).** em `right_to_left`, adicionar `Cancelar` primeiro (ponta direita) e `Excluir` depois; `Enter` só confirma quando não é exclusão (ou exige foco no botão).
9. **P2 · `techne/src/studios/dev.rs` — `list_files`/`walk`.** ordenar as entradas de cada diretório antes de recursar, para a árvore não depender do `read_dir`; manter alfabética (é previsível), com um grupo "abertos" acima se a medição pedir.
10. **P2 · `techne/src/studios/home.rs` — `work_ui`.** `excluir a obra` passa a `menu_danger`/pedido de confirmação (`1065-1070`); produtos agrupados por estúdio na ordem do pipeline (`864-935`) em vez da ordem de inserção.

## prova sugerida

- **testes de unidade (sem janela):** em `ateliet/src/commands.rs`, `paleta_vazia_abre_no_primeiro_fixado` (primeiro item = `PINNED[0]`, último pertence a `Group::App`); o mesmo em `techne/src/commands.rs`, mais um teste de paridade dos dois `PINNED`; em `dev.rs`, `enter_respeita_a_selecao` e `setas_movem_a_selecao`; em `home.rs`, `hint_de_continuar_vem_primeiro` e `dialogo_ordena_obras_por_updated`; no tracker, `aba_hoje_vem_primeiro`.
- **teste manual de 10 minutos (por modo):** abrir `Ctrl+P` sem digitar e anotar 1º e último item; abrir `Ctrl+O` sem digitar e conferir que o topo é o último arquivo aberto; no hub, conferir a ordem lida do rodapé; no dev, `Ctrl+Shift+P` + `Enter` e ver o que acontece.
- **teste de recall atrasado (5–8 pessoas):** mostrar o hub (ou a paleta) por 5 s, pedir 3 itens lembrados após 30 s; repetir depois da mudança. critério: o item fixado no 1º slot aparece em ≥ 80% das respostas e some da metade inferior.
- **medição local:** registrar `(tela, lista, índice, total)` em memória e gravar um resumo diário em `.obsidian/ux/posicao.jsonl` (sem rede); comparar distribuição dos índices escolhidos com a frequência de uso. critério de aceite: nenhuma ação destrutiva no último slot de barra de ícones nem como padrão do Enter; primeiro item da paleta = comando mais escolhido em ≥ 50% das sessões com consulta vazia.
- **evidência visual:** dois PNGs (antes/depois) de hub, paleta e barra do jogo em `docs/evidencia/`, como já se faz com o lançador.
