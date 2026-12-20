# 08 — lei de fitts (distância)

> o custo de clicar cresce com a distância e cai com o tamanho do alvo. o que é importante e frequente fica perto de onde o olho e o cursor já estão; o que é destrutivo fica longe e sozinho.

esta é a metade da **distância** (a lei irmã, 02-fitts-alvo, trata do tamanho do alvo). o W entra aqui só como piso e como vizinhança; a pergunta desta nota é *onde* cada ação mora em relação ao que o usuário está fazendo. prescrição do vídeo: "coloque as ações importantes por perto".

## o que é

**definição.** o tempo para acertar um alvo cresce com a distância (D) até ele e diminui com a largura do alvo (W) medida na direção do movimento. é a lei mais replicada da interação humano-computador: serve para decidir onde colocar cada botão, não para enfeitar a tela.

**origem.**
- fitts (1954, *journal of experimental psychology* 47(6):381–391) mediu tarefas de bater com o dedo e com pinos e propôs o índice de dificuldade `ID = log2(2D/W)`.
- MacKenzie (1992, *human-computer interaction* 7(1):91–139) consolidou a forma de shannon, `MT = a + b · log2(D/W + 1)`, e a ISO 9241-9/411 padronizou o throughput (bits/s) para comparar dispositivos; para mouse, `b` costuma ficar entre 100 e 200 ms por bit.
- **steering law** (accot & zhai, CHI '97, pp. 295–302): quando o movimento é um trajeto restrito a um corredor (menu em cascata, arrastar um divisor, desenhar uma curva), o custo vira `T = a + b · ∫ ds/W(s)` — comprimento dividido pela largura do corredor. corredor estreito e longo custa mais que um clique; por isso arrastar é mais caro que apontar.

**mecanismo.** o movimento tem duas partes: o deslocamento balístico (paga a distância) e a correção final (paga a precisão). alvo maior e mais perto = menos correções. em tela, duas consequências:
- **bordas e cantos são "infinitos"**: o erro para fora é impossível, então a largura efetiva naquela direção cresce sem limite. é por isso que a barra de menu do sistema e os cantos da janela são baratos — e por que um botão no meio de uma barra longa não é.
- **o inverso também vale**: alvo pequeno cercado de outros alvos pequenos é o pior caso; cada pixel de folga vale tanto quanto um pixel de tamanho.

## números e critérios práticos

- **conta de guardanapo** (`ID = log2(D/W + 1)`): um alvo de 28 px a 100 px dá 2,2 bits; o mesmo alvo a 900 px dá 5,0 bits — 2,3× o índice. com b ≈ 150 ms/bit (ilustrativo), ~0,33 s contra ~0,75 s. é ordem de grandeza, não medida da suíte.
- **piso de alvo**: WCAG 2.2 SC 2.5.8 (AA) pede 24×24 px CSS, com exceção de espaçamento (um círculo de 24 px centrado no alvo não pode encostar em outro alvo); SC 2.5.5 (AAA) pede 44×44. em desktop, 28×28 é o mínimo confortável para ícone; 24×24 é o piso duro; 16/20/22 px só com área de clique invisível maior.
- **distância é na direção do movimento**: conta a largura do alvo na horizontal para um movimento horizontal e na vertical para um vertical; um botão baixo e largo é fácil na horizontal e difícil na vertical. em egui isso é o `rect` inteiro do `Response`, não o glifo.
- **destrutivas longe das primárias e das comuns**: nunca no slot que o Enter aciona, nunca colada em "duplicar", "abrir", "trocar" ou "salvar"; separador (ou confirmação/desfazer) e, de preferência, cor de erro.
- **frequentes junto do conteúdo**: a ação mora ao lado do campo, da linha ou da seleção que ela opera — não no extremo oposto do painel. "nova nota" fica no cabeçalho da lista que ela alimenta; "remover" fica na linha selecionada.
- **diálogos**: botões logo abaixo do último campo (30–50 px), agrupados na mesma borda, altura ≥ 30 px e largura ≥ 90 px; a dica de teclado ("↵ cria") ao lado do botão que ela aciona, não na outra ponta; confirmação destrutiva não confirma com Enter.
- **fitts + proximidade**: proximidade (Gestalt) agrupa pelo olho; fitts cobra pelo cursor. se dois controles parecem do mesmo grupo mas um é destrutivo e o outro é rotina, o erro é só questão de tempo.
- **como medir**: para cada gatilho, pegar o centro do alvo e o ponto de onde o cursor vem (fim do campo, linha selecionada, botão anterior) e anotar `dx`, `dy` em px; contar alvos clicáveis com lado < 24 px; contar vizinhos < 8 px de ações opostas (uma destrutiva, outra comum). no egui dá para automatizar com `Response.rect` e os `ui.interact` do próprio app (ver prova).

## regras de aplicação (egui desktop)

1. **alvo mínimo 28×28; piso duro 24×24.** `icon_button` padrão 28; `icon_button_sized` só desce a 24 e nunca a 16/20/22 sem hitbox expandida (`rect.expand2` no `ui.interact`).
2. **a linha é o alvo.** configuração, lista e menu: clique na linha inteira (rótulo + controle), não só no controle de 20 px no extremo direito. `kit::setting` para toggle deve virar linha clicável.
3. **primária junto do campo.** em diálogo, rodapé logo abaixo do último campo; Enter confirma só ação não destrutiva; dica de teclado encostada no botão.
4. **destrutiva isolada.** separador ≥ 8 px ou linha própria, cor de erro (`danger`/`menu_danger`), confirmação ou desfazer; nunca ao lado imediato de "duplicar"/"abrir"/"trocar", nunca como primeiro botão do `right_to_left`.
5. **alvo estável.** seleção não muda a largura nem a posição do botão de ação (abas, cartões): destaque por borda/fundo, não por reflow.
6. **borda e canto com intenção.** ações de janela e o botão principal de abertura podem morar em canto/borda; no meio de uma barra longa, só com rótulo e área generosa.
7. **steering.** divisor de painel com hit ≥ 9–12 px (e duplo clique para igualar); menu em cascata evita túneis longos e estreitos; prefira clique a arrasto para o que é frequente.

## como o anima/ateliet/techne estão hoje

caminhos relativos à raiz do repositório. a lei já aparece do lado certo em alguns lugares: as linhas de estúdio (72 px), obra (66 px) e a faixa "continuar" (58 px) em `techne/src/studios/home.rs:234-235`, `1279-1280` e `354-355` são alvos de largura inteira; o "fechar" do modal de atualização do launcher tem 104×30 (`crates/anima/src/main.rs:1177-1182`); o X do painel do ateliet é 24×24 e só aparece no hover (`ateliet/src/app.rs:2924-2927`); itens de menu têm largura mínima de 220 px e 28 px de altura (`techne/src/kit.rs:445-449`). o problema está nos ícones, nos controles de extremidade e nas ações destrutivas.

### launcher — `crates/anima/src/main.rs`

- **"tema" e "atualizar".** `1224-1236`, `1252-1256`: são textos no topo direito com hit = caixa do texto + 8/6 px (~26 px de altura); "atualizar a suíte" fica a 18 px de "tema" (os hits ficam a ~2 px) e com o mesmo peso visual, mas mexe em arquivos do app.
  custo: alvo pequeno, vizinho perigoso.
- **cartões de modo.** `1406-1422`, `1742-1757`: "abrir ↵" tem 28 px de altura no rodapé do cartão; o cartão selecionado cresce para 58% e o outro encolhe para 42% (`1744-1748`); alternar com `1`/`2` (`1691-1696`) reflowa os dois botões.
  custo: o alvo se move debaixo do cursor.
- **painel do cofre.** `1481-1516`: "escolher…" (90×30) e "revelar" (74×30) no extremo direito, nome do cofre na esquerda; a 1080 px de janela o painel tem 1008 px (`1739`): ~730 px entre o nome e "escolher…" (x≈86 → x≈818 medidos da borda esquerda do painel).
  custo: ação importante longe do contexto.

### ateliet

- **cabeçalho de "arquivos".** `ateliet/src/panels.rs:313-345`: cinco ícones 24×24 com `item_spacing.x = 0.0` (`314`); "Nova nota (Ctrl+N)" (`336`), a ação mais frequente, é ícone sem rótulo colado em "Ordem" (`324`) e "Novo quadro" (`339`).
  custo: frequente pequena e sem folga.
- **abas.** `ateliet/src/panels.rs:1243`, `1294-1296`: a aba ativa ganha +40 px (`tab_w + if active { 40.0 }`) e empurra as outras; o X de fechar é 20×20 (`1295`) dentro da aba de 32 px (`1244`), contíguo à área de seleção.
  custo: alvo móvel + fechar minúsculo.
- **linha de configuração.** `ateliet/src/kit.rs:229-230`, `244-262`; `techne/src/kit.rs:307-308`, `322-340`: `setting` põe o rótulo nos 55% da esquerda e o controle na direita; no corpo de 504 px das configurações (`ateliet/src/panels.rs:1787-1788`) o toggle 34×20 encosta na borda direita, a ~470 px do início da linha e ≥190 px depois da coluna do rótulo (277 px), e a linha não é clicável.
  custo: controle no extremo oposto do painel.
- **remover fundo.** `ateliet/src/settings_pages.rs:231-252`: "Remover o fundo" (lixeira 28×28, `238`) na mesma linha, logo após "Trocar…" (`232`) e "Ajustar…" (`235`), e remove na hora (`249-252`).
  custo: destrutiva colada nas frequentes.
- **atalhos.** `ateliet/src/settings_pages.rs:130-140`: "Voltar ao padrão" 22×22 (`133`) e "+" definir atalho 22×22 (`136`) colados no extremo direito da linha, longe do nome do comando.
  custo: alvo pequeno e reset vizinho do "+".
- **diálogo de exclusão.** `ateliet/src/panels.rs:1679-1687`: `kit::danger("Excluir")` é o primeiro do `right_to_left` (`1680`) — ocupa o slot da primária, à direita — e Enter confirma (`1681`).
  custo: destrutiva no lugar da primária.
- **divisor de painéis.** `ateliet/src/app.rs:2795-2807`, `2846-2851`: hit de 9 px de espessura ao longo de toda a altura/largura do painel; o duplo clique em `2867` ajuda, mas o arrasto continua caro.
  custo: steering — corredor estreito e longo.

### techne — chrome e hub

- **rail e olho.** `techne/src/studios/chrome.rs:72`, `111-121`: `tool_rail` 26×26 e `eye` 20×20; o olho da camada fica no extremo direito da linha, longe do nome (`techne/src/studios/dev.rs:5466-5479`).
  custo: alvo pequeno e distante.
- **"nova obra".** `techne/src/studios/home.rs:663-672`: primário no extremo direito do cabeçalho "obras em montagem", com o rótulo na esquerda de uma coluna de até 920 px (`555`): ~700 px do rótulo até o botão, longe da faixa "continuar" (`634`).
  custo: ação importante longe do contexto.
- **pipeline e exclusão da obra.** `techne/src/studios/home.rs:910-930`, `990-1000`, `1065-1070`: "abrir" e "usar atual" medem 42×20 e ficam a 46 px um do outro — o rótulo "usar atual" é mais largo que o próprio retângulo de clique, e é ele que anexa o produto à obra; "excluir a obra" (quiet, sem confirmação: `works.remove` no clique) fica lado a lado com "abrir a pasta coletada".
  custo: destrutiva colada na benigna + textos de 20 px.
- **diálogos.** `techne/src/studios/home.rs:1141-1151`; `techne/src/studios/cinema.rs:583-605`; `techne/src/studios/dev.rs:981-999`: botões à esquerda e dica/porta ("↵ cria", "vai para techne · esc cancela") no extremo direito via `right_to_left`, ~300 px separados.
  custo: dica longe do botão que ela aciona.

### techne — cinema

- **exportar e baixar.** `techne/src/studios/cinema.rs:4327-4350`: "exportar MP4" no extremo direito da barra superior e, colado à esquerda, um ícone 24×24 com o mesmo glifo `DOWNLOAD` ("baixar vídeo da internet", `4338-4349`).
  custo: vizinhos com a mesma figura, destinos diferentes.
- **transporte e fila de render.** `techne/src/studios/cinema.rs:4550-4596`, `6636-6717`: play/pause 24×24 (`4579-4591`) entre "frame anterior" e "seguinte" 24×24 com `item_spacing.x = 2.0` (`4551`); na fila, quatro botões 20×20 a 22 px de passo (`6687-6689`), o X de remover (`6715`) a 2 px do "repetir" (`6707-6714`).
  custo: a ação mais repetida no menor alvo.
- **duplicar e apagar.** `techne/src/studios/cinema.rs:6073-6124`, `4216-4221`, `5672-5682`: os dois ícones 22×22 lado a lado na barra da timeline; no menu "camada", "apagar camada" vem colado em "duplicar camada", sem separador e sem `menu_danger`.
  custo: destrutiva colada nas comuns.

### techne — dev

- **abas de buffer.** `techne/src/studios/dev.rs:3073-3084`, `3097-3100`, `1200-1209`: o X de fechar é 16×16 (`3081`), a 3 px do chip da aba (`3074`) e da aba seguinte; fechar remove o buffer sem olhar `dirty()` (`1200-1209`).
  custo: o pior alvo do app na ação que mais dói errar.
- **cena e placa.** `techne/src/studios/dev.rs:1777-1814`, `5506-5521`, `5615-5628`: lixeira "apagar nó" 22×22 (`1780-1792`) colada em "duplicar nó" 22×22 (`1793-1805`); na seleção da trilha, chips "F.Cu"/"B.Cu" e "apagar" na mesma linha, remoção imediata (`5518-5520`); "salvar regras" e "padrão" (restaura DRC na hora) lado a lado.
  custo: destrutiva colada nas frequentes, alvos 22 px.

## mudanças propostas

todas cabem nesta rodada; nenhuma depende de mudar o desenho da casa.

- **piso de alvo nos dois kits.** `techne/src/kit.rs:32-49` e `ateliet/src/kit.rs:32-49` (`icon_button_sized`): `let side = side.max(24.0);` e, quando `side < 28.0`, interagir com `rect.expand2(vec2((28.0 - side) / 2.0, ...))` para o hit ter 28 px sem mexer no glifo. os chamadores com 16/20/22 (`dev.rs:3081`, `1780-1801`; `cinema.rs:6687-6689`, `6073-6124`; `settings_pages.rs:133-136`; `chrome.rs:118`) passam a ter 24–28 px sem redesenho.
- **toggle de linha inteira.** `ateliet/src/kit.rs:244-262` e `techne/src/kit.rs:322-340`: criar `setting_toggle(ui, label, desc, &mut bool, p)` em que a linha toda é `Sense::click()` e alterna o valor; o `toggle` vira indicador. sliders e combos ficam como estão.
- **ateliet, lista de arquivos.** `ateliet/src/panels.rs:313-345` (`files`): `item_spacing.x = 8.0`; "Nova nota" vira botão 30×30 com 8 px de folga (ou `primary_icon` "nota" quando a largura passar de 220 px); os outros três ficam num subgrupo com 4 px.
- **ateliet, abas e diálogo.** `ateliet/src/panels.rs:1241-1304` (`tab_bar`): `w = tab_w` fixo (sem +40 px na ativa), o X cabe reservando 58 px na ativa (`range`) e ganha hit 24×24. `ateliet/src/panels.rs:1679-1687` (`ask_dialog`): em `confirm`, "Cancelar" fica à direita (primeiro do `right_to_left`, ≥ 90×30) e `danger("Excluir")` à esquerda com 8 px de folga; Enter só dispara quando `!confirm`.
- **ateliet, fundo e atalhos.** `ateliet/src/settings_pages.rs:231-252` (`wallpaper_page`): "Remover o fundo" sai da fila de "Trocar…"/"Ajustar…" e vira botão de texto na cor de erro com confirmação em dois cliques (estado temporário em `ui.data_mut`, id `wallpaper-confirm-remove`). `settings_pages.rs:130-140` (`hotkeys_page`): 22 → 28 px; reset só no hover e 8 px à direita do "+".
- **ateliet, divisor.** `ateliet/src/app.rs:2795-2807` (`grip` em `central`): hit de 9 para 12 px (a linha visual continua 1 px); o duplo clique em `2867` permanece.
- **launcher.** `crates/anima/src/main.rs`: larguras fixas 50/50 em `1742-1748` (a seleção já é mostrada por borda/fundo em `1296-1316`); "abrir ↵" com 36 px de altura (`1406-1409`); o painel do cofre inteiro chama `pick_vault()` em `1481-1516` (salvo o "revelar"), com "escolher…" 96×32; hit de "tema"/"atualizar" com 28 px de altura e 28 px entre os dois (`1224-1256`).
- **techne, hub e obra.** `techne/src/studios/home.rs`: linha "+ nova obra" de largura inteira (44 px) ao fim da lista de obras (`686-690`), com o botão do cabeçalho (`663-672`) rebaixado a secundário; em `990-1000`, "excluir a obra" vai para a direita (`right_to_left`), em cor de erro e com confirmação em dois cliques; "abrir" e "usar atual" (`910-930`) com 64×28 e 70 px de passo; no diálogo `1141-1151`, primária à direita colada à dica "↵ cria" e "cancelar" 8 px à esquerda.
- **techne, cinema.** `techne/src/studios/cinema.rs`: mover "baixar vídeo da internet" para o menu "arquivo" (`4327-4350`); play/pause 32×32 e passos 28×28 com 4 px (`4552-4623`); botões da fila 24×24 com 6 px e 8 px antes do X (`6685-6717`); "apagar" para o fim da barra da timeline, 28×28, após separador (`6073-6124`); `menu_danger` depois de `menu_sep` em `4219-4221`; 12 px entre "duplicar" e "apagar" em `5672-5682`.
- **techne, dev.** `techne/src/studios/dev.rs`: X da aba 24×24 com 6 px de folga e `close_active` (`1200-1209`) recusa fechar buffer sujo avisando no status (`3081`, `3097-3100`); `game_tree` (`1777-1814`) com alvos 28×28 e 8 px antes da lixeira; "apagar" da trilha em linha própria após separador (`5506-5521`) e "padrão" com confirmação (`5624`).
- **diálogos em geral.** nos três rodapés (`home.rs:1141-1151`, `cinema.rs:583-605`, `dev.rs:981-999`), agrupar os botões na borda direita, abaixo do último bloco de texto, com a dica de teclado ao lado — a mesma regra de "botões perto do campo" para o que não tem campo.

## prova sugerida

- **varredura estática:** `rg -n "icon_button_sized\\(" techne/src ateliet/src` e conferir que nenhum `side` literal é < 24.0; idem `vec2\\([0-9.]+, (20|22|16)\\.0\\)` em `Rect::from_*size` de barras.
- **teste de unidade do piso:** com `crate::testutil::run_ui`, chamar `icon_button_sized(ui, "", "", false, p, 16.0, 10.0)` e afirmar `response.rect.width() >= 24.0 && response.rect.height() >= 24.0`; repetir para 20.0 e 22.0 (ficam 24–28).
- **ask_dialog:** em `ateliet`, abrir `AskKind::ConfirmDelete`, enviar Enter numa passagem com `run_pass`/`run_ui` e afirmar que `app.ask` continua `Some` (não apagou); clicar no centro do botão "Excluir" e afirmar que apagou.
- **close_active:** em `techne`, buffer com `dirty()` e `close_active()` → o buffer continua na lista e `status` avisa para salvar ou descartar.
- **home work_ui:** com uma obra aberta, clicar no centro do antigo retângulo de "excluir a obra" não remove a obra; o primeiro clique no novo botão só arma a confirmação, o segundo remove.
- **launcher:** `ANIMA_SCREENSHOT=...` com a janela em 1080×700, antes e depois; medir no PNG a altura do "abrir ↵" (28 → 36 px) e, com o cursor parado sobre "abrir", alternar `1`/`2` e comparar dois screenshots — o retângulo do botão não pode mais mudar de largura nem de posição.
- **olho:** rodar `cargo test -p ateliet -p techne` na rodada de execução (não nesta auditoria) e capturar a tela de configurações > Aparência e o painel de camadas da placa; conferir que toggle e olho têm 24–28 px de área clicável.
