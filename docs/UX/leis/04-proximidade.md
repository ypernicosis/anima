# lei 04 — proximidade

> prescrição do vídeo: "agrupe informações relacionadas". a lei explica por quê: o olho agrupa pela distância antes de ler o texto, então o espaçamento decide o que é um bloco e o que é outro.
> fontes: max wertheimer, *untersuchungen zur lehre von der gestalt II* (psychologische forschung 4, 1923, pp. 301–350; trad. inglesa em w. d. ellis, *a source book of gestalt psychology*, 1938, pp. 71–88); jon yablonski, *laws of ux* (lawsofux.com/law-of-proximity); código de `anima`, `ateliet` e `techne`.
> auditoria: só leitura, 20/12/2026. citações `arquivo:linha` relativas a `anima/`.

## o que é

**definição.** elementos percebidos como mais próximos tendem a ser lidos como um grupo; elementos distantes, como grupos separados. jon yablonski resume em *laws of ux*: "objects that are near, or proximate to each other, tend to be grouped together". a consequência de projeto é direta: o usuário deve saber o que pertence a quê sem precisar interpretar.

**origem.** max wertheimer descreve o "fator de proximidade" em *untersuchungen zur lehre von der gestalt II* (psychologische forschung 4, 1923, pp. 301–350), o primeiro dos fatores de agrupamento que examina. a demonstração clássica são fileiras de pontos: com espaçamento igual vemos uma fileira; com pontos aos pares vemos pares — mesmos pontos, outro objeto. wertheimer mostra o mesmo com o tempo (batidas próximas viram um grupo sonoro). a tradução inglesa de 1938 (ellis, *a source book of gestalt psychology*, pp. 71–88) popularizou a lei fora da alemanha.

**mecanismo.** o agrupamento por distância é rápido e não depende de intenção; por isso vence a hierarquia tipográfica quando os dois discordam. duas consequências práticas:

- a proximidade é **relativa**: decide a razão entre o vão interno de um grupo e o vão até o grupo vizinho, não o valor absoluto de um deles. 6 px dentro e 8 px fora não formam dois grupos; 6 px dentro e 20 px fora formam.
- a proximidade é **local**: um rótulo continua colado ao bloco de cima mesmo quando, no código, pertence ao de baixo. quando o vão de cima é menor ou igual ao de baixo, o título se junta ao grupo errado.

**o limite.** proximidade não é a única força: contorno fechado (região comum) e linha/realce contínuo (conectividade uniforme, lei 17) vencem a distância quando discordam — por isso um cartão com borda mantém junto o que está longe dentro dele. e proximidade só funciona com ritmo constante: se cada tela inventa seus vãos, o olho para de confiar neles e volta a ler tudo.

## números e critérios práticos

a proporção importa mais que o número; a tabela é o ponto de partida da casa (px lógicos, egui a 1×):

| relação | dentro | entre | razão alvo |
|---|---|---|---|
| ícone + rótulo, valor + unidade, rótulo + campo | 2–6 px | 10–16 px | ≥ 2× |
| itens de um grupo (botões de uma ação, chips, opções) | 6–8 px | 16–24 px | ≥ 2× |
| grupos / seções de uma página ou painel | 8–12 px | 24–32 px | ≥ 2,5× |
| linhas de formulário (campos distintos) | 4–6 px (rótulo → campo) | 14–18 px (campo → próximo rótulo) | ≥ 2,5× |

critérios derivados, que valem como teste:

- **rótulo + controle**: juntos, ≤ 8 px (ideal 2–6). descrição, 2–4 px abaixo do rótulo. nunca um na ponta esquerda e outro na ponta direita de uma linha larga.
- **erro e estado junto ao campo**: ≤ 6 px abaixo do controle, antes do próximo campo; erro de arquivo ou seleção, abaixo dos botões daquela linha. toast de rodapé serve para confirmação global, não para dizer que um campo específico falhou.
- **ação junto ao conteúdo afetado**: mesma linha ou mesmo bloco, ≤ 16–24 px do objeto. ação destrutiva nunca a 8 px de uma ação benigna sem divisória: ≥ 24 px, linha própria ou na outra ponta.
- **coluna de controles**: quando há muitos controles iguais, a coluna alinhada cria proximidade por alinhamento; mas o vão rótulo → controle não deve passar de ~16 px, ou a linha vira duas colunas soltas.

**como medir.** (1) tire screenshot 1× e meça pela tinta visível, não pela caixa do widget: borda da letra até borda da letra, do controle, da linha. (2) no egui, `ui.add_space(n)` **soma** ao `item_spacing` do tema (aqui `(8, 6)` em `techne/src/theme.rs:294` e `ateliet/src/theme.rs:271`; `(8, 8)` em `crates/anima/src/main.rs:542`): o vão real é `item_spacing + add_space`, e um `add_space(2.0)` entre dois rótulos são 8–10 px, não 2. (3) teste cego: cubra os títulos e diga, só pela distância, o que forma par. (4) teste do rótulo: cubra o rótulo; o controle ainda se explica? se não, o par está frouxo.

## regras de aplicação (desktop egui)

1. **um vão, uma relação.** fixe três escalas no kit (2–4 íntimo, 6–8 grupo, 16–32 seção) e nunca use o vão de seção dentro de um grupo, nem o de grupo entre seções.
2. **rótulo colado ao seu controle.** em formulário e ajuste, coloque rótulo e controle na mesma linha com 8–12 px (ou empilhe com 2–4 px); descrição abaixo do rótulo. não empurre o controle para a margem direita de uma linha de 500 px.
3. **erro, ajuda e contagem ficam no campo.** logo abaixo ou ao lado do controle; se o erro é da linha, desenhe antes da divisória que fecha a linha.
4. **ação ao lado do que ela afeta.** "tirar" perto do item, "cancelar" perto do progresso, "excluir" longe de "abrir". ações globais (tema, configurações, cofre) podem ir para o canto, mas agrupadas por escopo com 12–16 px entre escopos.
5. **título mais perto do próprio conteúdo.** `kit::section` precisa de mais ar antes que depois; lembre que `add_space` soma ao `item_spacing` e calcule o vão final, não o nominal.
6. **linha de lista é uma unidade.** realce de hover e alvo de clique cobrem a linha inteira (é o que hoje salva `studio_row` e a paleta de comandos); sem realce, separe linhas com divisória e 10–12 px, não com 6 px.
7. **padronize pelo escopo.** em vez de `add_space` espalhado, ajuste `ui.spacing_mut().item_spacing` e margens de `Frame` no bloco; o construtor do kit carrega o número.
8. **espaço primeiro, contorno depois.** proximidade resolve; borda, fundo e divisória reforçam (região comum), sobretudo quando há rolagem ou colunas.

## como está hoje — auditoria do anima, ateliet e techne

achados corretos:

- `techne/src/studios/chrome.rs:35` — o breadcrumb fixa `item_spacing.x = 5.0`; `‹ techne / obras` lê-se como uma trilha só.
- `techne/src/kit.rs:475-481` — `menu_sep` põe 3 px + linha + 3 px (≈ 9 px de cada lado com `item_spacing.y = 6`), contra 6 px entre itens de 28 px (`techne/src/kit.rs:448`); usado em `techne/src/studios/chrome.rs:235-255`, separa "quais painéis" de "layout / todas em abas / fechar todos".
- `techne/src/studios/home.rs:632-660` — no hub: `continuar` → 4 px → faixa → 16 px → `os estúdios` → 4 px → linhas → 24 px → `obras em montagem`. com `item_spacing.y = 6`, dá 10 px dentro e 22–30 px entre seções; o agrupamento lê certo.
- `techne/src/studios/home.rs:234-235` e `315-334` — `studio_row` é um alvo de clique único de 72 px, com realce de hover na linha inteira; o "abrir" na ponta direita fica ancorado pelo realce (região comum), não solto.
- `techne/src/settings_pages.rs:36-41` (igual em `ateliet/src/settings_pages.rs:36-41`) — "Pasta das notas novas" só aparece logo abaixo de "Onde ficam as notas novas" quando a opção é `folder`: o controle dependente nasce colado ao que o fez nascer.
- `techne/src/settings_pages.rs:181-189` — progresso da cópia e "Cancelar" na mesma linha, 8 px um do outro.
- `ateliet/src/commands.rs:665-690` — paleta com `item_spacing = (0, 0)`, campo → divisória → lista, e 6 px extras só entre grupos de comando; busca e resultados são um bloco (fora da lista prioritária, serve de referência).

achados errados ou frágeis:

- **rótulo longe do controle.** `techne/src/kit.rs:322-340` e `ateliet/src/kit.rs:244-262` (`setting`): o rótulo ocupa uma coluna de 55% e o controle é alinhado à direita. no corpo de 504 px da janela de configurações (`ateliet/src/panels.rs:1787-1789`: 560 − 2×28), a coluna do rótulo tem ~277 px: "Tema escuro" (~75 px) termina a ~390 px do interruptor de 34 px; sliders de 140–150 px ficam a ~230–250 px, combos de 220 px a ~110–175 px. a linha só se sustenta pela divisória (12 px + linha + 12 px, `kit.rs:336-338`), não pela distância.
- **seção quase simétrica.** `kit.rs:98-102` nos dois kits: `add_space(4.0)` antes e `add_space(2.0)` depois viram 10 px antes e 8 px depois com `item_spacing.y = 6` (8 e 6 no corpo das configurações, `ateliet/src/panels.rs:1789`). o título fica quase tão perto do bloco anterior quanto do próprio conteúdo; só funciona onde o chamador compensa (ex.: `techne/src/images_ui/moodboard.rs:2703-2720`, que soma 6 px antes de cada seção).
- **rótulo de campo tão longe do seu campo quanto do próximo.** `techne/src/studios/home.rs:1099-1126`, diálogo "nova obra": "título" → 6 px → campo → 6 px → "tipo" → 6 px → combo (`item_spacing.y = 6.0` do tema). nada distingue o par rótulo-campo do par campo-rótulo seguinte.
- **erro depois da divisória.** `techne/src/settings_pages.rs:338-360` e `ateliet/src/settings_pages.rs:231-253` (`wallpaper_page`): o nome do arquivo — e o erro "Nenhum arquivo", em `p.error` — é desenhado depois de `kit::setting` retornar, isto é, depois de `add_space(12)` + divisória + `add_space(12)` (`techne/src/kit.rs:336-338`). fica 33–37 px abaixo dos botões "Trocar…/Ajustar…", atrás de uma linha, com cara de pertencer ao bloco seguinte. `app.wallpaper.error()` (`techne/src/settings_pages.rs:372-374`, `ateliet/src/settings_pages.rs:265-267`) sofre do mesmo.
- **destrutiva colada na benigna.** `techne/src/studios/home.rs:990-1000`: "excluir a obra" e "abrir a pasta coletada" dividem o mesmo `ui.horizontal` com 8 px entre si (`item_spacing.x = 8.0`), depois de uma divisória que separa as duas do conteúdo — mas não uma da outra.
- **cabeçalho do hub: cinco escopos no mesmo ritmo.** `techne/src/studios/home.rs:573-608`: configurações, notas, ateliet, baixar e "cofre · {nome}" são separados por `ui.add_space(2.0)` (≈ 10 px reais) cada. trocar de cofre, baixar mídia e abrir configurações têm a mesma distância que "notas" e "ateliet".
- **atalhos: nomes empilhados a 6 px, atalho longe.** `ateliet/src/settings_pages.rs:130-142` e `techne/src/settings_pages.rs:130-142` (`hotkeys_page`): cada linha é um `ui.horizontal` com nome à esquerda e atalho + botões à direita, seguida de `add_space(2.0)` (6 px reais entre linhas). a coluna de nomes lê como um bloco só; o par nome → atalho só existe pela linha imaginária.
- **rodapé do lançador: a etiqueta encosta no controle.** `crates/anima/src/main.rs:1607-1618` e `1664-1670`: a caixa de "manter aberto" (11 px, centrada em `text_x - 12.0`) fica a 6,5 px do próprio rótulo; "rust · local-first" é alinhado à direita em `text_x - 24.0`, a 6,5 px da caixa. a etiqueta decorativa está tão perto do controle quanto o rótulo dele: "rust · local-first ☐ manter aberto".
- **recentes: chip mais perto do cofre acima do que do próprio título.** `crates/anima/src/main.rs:1761-1766` põe a linha `recent` em `vault_y + 78.0` (o painel do cofre termina em `vault_y + 66.0`), e `recent` desenha os chips em `rect.top() - 6.0` (`main.rs:1545`): 6 px abaixo do painel do cofre. o primeiro chip começa em `rect.left() + 78.0` (`main.rs:1538`), ~21 px depois do fim do rótulo "recentes" (~57 px em 9 pt com tracking), e os chips seguintes ficam a 8 px (`main.rs:1585`; `recent` em `main.rs:1521-1525`).
- **legenda "vault" longe do valor.** `crates/anima/src/main.rs:1441-1455`: a legenda fica em `x`, nome e caminho em `x + 64.0` (~30 px de vão depois de "vault"); os botões "escolher…" e "revelar" ficam a 8 px um do outro (`main.rs:1481-1502`). o cofre é um bloco, mas a legenda flutua.
- **erro de ação vira toast no rodapé.** `ateliet/src/app.rs:592-597`, `644-647`, `670`, `683`: falhas ao abrir link ou arquivo viram toast; `ateliet/src/panels.rs:1734-1750` desenha todos em `CENTER_BOTTOM` a 44 px da borda, por 4 s (igual em `techne/src/panels.rs:1744-1760`). quem clicou num link no topo da nota procura o erro no topo; ele está no rodapé e some.
- **"nenhum resultado" depois do botão de fechar.** `ateliet/src/find.rs:120-131`: a mensagem de fracasso vem depois de contador, ↑, ↓ e ×, longe do campo de busca (também fora da lista prioritária; é o mesmo defeito de vínculo).
- **trilho de ferramentas: apagar no mesmo ritmo.** `techne/src/studios/chrome.rs:68-77` (`tool_rail`): botões de 26 px com `item_spacing.y = 3.0`; em `techne/src/studios/dev.rs:4587` e `5092`, "apagar" é o quarto item, a 3 px de "girar"/"via", sem divisória nem ar.
- **suspeita a conferir no render.** `techne/src/studios/home.rs:416-451` (`continue_band`): "abrir" é ancorado em `right - 14.0` (~24 px de palavra) e a seta é posicionada pelo **centro** em `right - 36.0` (20 px de caixa); pela conta, a seta cai sobre o fim de "abrir", e o keycap ↵ em `right - 70.0` é o que sobra. conferir com screenshot antes de tratar como bug.

## mudanças propostas (esta rodada)

| # | arquivo / função | mudança | efeito |
|---|---|---|---|
| 1 | `techne/src/kit.rs` e `ateliet/src/kit.rs` → `setting` (e variante `setting_note`) | primeira linha com `label` e controle no mesmo `ui.horizontal`, `item_spacing.x = 12.0` (sem `add_space`); segunda linha com `desc` sob o rótulo, largura `w - 224`. nota/erro opcional entra abaixo do controle, dentro da linha. mantém 12 px + divisória + 12 px entre linhas. | rótulo → controle cai de 110–390 px para 12 px; os maiores pares ("Onde ficam as notas novas" ~170 px + combo 220 px) cabem nos 504 px; assinatura e chamadores não mudam. |
| 2 | `kit.rs` (dois) → `section`; `ateliet/src/panels.rs:1812` e `techne/src/panels.rs:1827` | `add_space(10.0)` antes, zero depois; remover o `add_space(6.0)` que precede `section("Cores e tipografia")` nos painéis. | vão título → conteúdo 6 px (techne) e 4 px (configurações), contra 16 px (ou 14 px sem o 6) antes. |
| 3 | `techne/src/settings_pages.rs` e `ateliet/src/settings_pages.rs` → `wallpaper_page` | mover o `label` (nome/erro do arquivo) e `app.wallpaper.error()` para `setting_note` na linha "Imagem/Vídeo"; apagar as linhas soltas 360/253 e 372–374/265–267. | "Nenhum arquivo" volta a ficar a ≤ 6 px dos botões que o resolvem, antes da divisória. |
| 4 | `techne/src/studios/home.rs` → `studio_dialogs` (janela "nova obra") | `ui.spacing_mut().item_spacing.y = 2.0` no bloco do formulário e `ui.add_space(12.0)` entre campo e próximo rótulo ("tipo", "o pipeline"). | "título" → campo 2 px; campo → "tipo" 14 px. |
| 5 | `techne/src/studios/home.rs` → `work_ui` (linhas 990-1000) | manter "abrir a pasta coletada" à esquerda; mandar "excluir a obra" para a direita com `Layout::right_to_left` na mesma linha (ou linha própria após 16 px). | ação destrutiva longe da benigna, não a 8 px. |
| 6 | `techne/src/studios/home.rs` → `hub_ui` (573-608) | trocar `add_space(2.0)` por `add_space(8.0)` depois de configurações (577) e depois de ateliet (590); manter 10 px entre "notas · ateliet" e entre "baixar · cofre". | escopos diferentes a 16 px; pares afins a 10 px. |
| 7 | `techne/src/settings_pages.rs` e `ateliet/src/settings_pages.rs` → `hotkeys_page` | usar `kit::setting` na forma nova, com o rótulo do atalho e os botões como controle; se a lista ficar longa demais, manter linha compacta mas com divisória e 8 px entre linhas. | nome, atalho e botões a ≤ 16 px; linhas deixam de se fundir numa coluna. |
| 8 | `crates/anima/src/main.rs` → `footer` | desenhar "rust · local-first" após a linha de atalhos à esquerda (24 px depois, medindo o galley), ou removê-lo; o canto direito fica só com "manter aberto". | a caixa deixa de ter um vizinho à mesma distância de 6,5 px do próprio rótulo. |
| 9 | `crates/anima/src/main.rs` → `recent` e `ui` (1521-1587, 1761-1766) | medir o galley de "recentes" e começar os chips em `rect.left() + largura + 12.0`; subir a linha `recent` para `vault_y + 66.0 + 22.0`. | título → chip 12 px; cofre → chips 16 px; o chip volta a pertencer a "recentes". |
| 10 | `crates/anima/src/main.rs` → `vault_panel` (1441-1455) | desenhar nome e caminho em `x + largura("vault") + 12.0` em vez de `x + 64.0`. | legenda → valor ~12 px; o bloco do cofre fecha. |
| 11 | `techne/src/studios/chrome.rs` → `tool_rail` | antes de um item cujo glifo é `icons::TRASH_2`, `ui.add_space(10.0)` (vão real ≈ 13 px) ou uma divisória curta. | "apagar" sai do ritmo de 3 px das ferramentas neutras. |
| 12 | `ateliet/src/find.rs:120-131` → `Find::bar` | mover o bloco "Nenhum resultado" para logo depois do campo de busca (antes do contador e dos botões) e pintá-lo com `p.error`. | o erro fica junto ao campo que o causou. |

## prova sugerida

1. **antes/depois por screenshot** (os três apps têm gatilho por variável de ambiente): lançador com `ANIMA_SCREENSHOT=…` (`crates/anima/src/main.rs:824-827`); ateliet com `ATELIET_OPEN=<nota> ATELIET_SETTINGS=1 ATELIET_SCREENSHOT=…` (`ateliet/src/app.rs:531-533`, `2124`); techne com `ATELIET_SETTINGS=1 ATELIET_SCREENSHOT=…` (`techne/src/app.rs:490`, `1872`). mesma janela (ex.: 1600×1000), tema claro e escuro.
2. **régua, não olhômetro.** medir na imagem 1× e anotar: no rodapé do lançador, caixa → "manter aberto" 6,5 px (manter) e etiqueta → caixa ≥ 24 px (era 6,5); em "recentes", título → primeiro chip ≤ 12 px (era ~21) e cofre → chip ≥ 16 px (era 6); em Ajustes, rótulo → controle ≤ 16 px (era 110–390), linha → próxima linha 32 px + divisória (manter); "Nenhum arquivo" a ≤ 6 px dos botões e antes da divisória (era 33–37 px depois).
3. **teste cego** em cada screenshot: cobrir os textos e pedir a alguém que diga quais itens formam par; repetir com "nova obra" aberto (título/campo vs campo/tipo hoje empatados em 6 px).
4. **teste de interação:** abrir e fechar "nova obra" e "enviar para obra" (foco e Enter continuam); alternar "Onde ficam as notas novas" para "Numa pasta escolhida" (o campo dependente continua logo abaixo); percorrer os Ajustes com o teclado; conferir que nenhum slider/combo estourou a linha de 504 px com o novo `setting`.
5. **regressão barata:** teste unitário em `kit.rs` (nos dois apps) fixando as constantes de `section` e `setting` (ex.: `SECTION_BEFORE = 10.0`, `SETTING_GAP = 12.0`) para a próxima limpeza não reintroduzir o 4/2.
