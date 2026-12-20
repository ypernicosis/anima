# 17 — conectividade uniforme

> lei 17 do vídeo «20 leis de UX»: **conecte visualmente os elementos relacionados**.
> pesquisa: Palmer & Rock (1994) e Palmer (1992); auditoria feita em 2026-12-20.

## o que é

**definição.** conectividade uniforme (*uniform connectedness*, UC) é o princípio de
organização perceptual pelo qual uma região conexa de propriedades homogêneas —
luminância, cor, textura, movimento — tende a ser percebida, de saída, como uma
única unidade. na mesma família está a *conectividade entre elementos*: coisas
distintas ligadas por uma linha ou por uma borda comum são lidas como um conjunto.
na interface a lei vira duas operações concretas: **conter** (juntar num retângulo
fechado e homogêneo: fundo + borda) e **conectar** (ligar por linha, trilho,
sublinhado ou alinhamento contínuo).

**origem.** não é de Wertheimer (1923): é uma extensão tardia da tradição
gestaltista, proposta por Stephen Palmer e Irvin Rock em «Rethinking perceptual
organization: the role of uniform connectedness» (*Psychonomic Bulletin & Review*,
1(1), 29–55, 1994; doi:10.3758/BF03200760). o mesmo Palmer já isolara a *região
comum* em 1992 (*Cognitive Psychology*, 24(3), 436–447;
doi:10.1016/0010-0285(92)90014-S): elementos dentro de um contorno fechado se
agrupam mesmo contra proximidade e semelhança.

**mecanismo.** Palmer e Rock argumentam que UC não é um agrupamento entre outros: é
o passo anterior, que recorta o campo visual em unidades de entrada; proximidade e
semelhança agiriam depois, agrupando unidades já formadas. nos experimentos, a
conexão vence proximidade e similaridade quando as três discordam. **honestidade:**
a hierarquia é disputada — Han, Humphreys e Chen (1999) acharam a proximidade tão
rápida quanto UC em certas tarefas, e Peterson (1994) e Kimchi (2000) contestam o
status de «unidade de entrada». o que segue robusto para UI: quando contorno ou
conector dizem «isto é uma coisa» e distância ou cor dizem «outra», contorno e
conector costumam ganhar. o inverso também vale: contêiner errado agrupa o que não
devia — botão destrutivo ao lado de ação banal vira «a mesma coisa».

**na prática.** contêiner é a forma mais barata e mais forte: um fundo levemente
diferente + fio de 1px já cria uma região. o conector explícito (linha, trilho,
sublinhado) entra quando os dois elementos não podem dividir a mesma caixa —
gatilho e conteúdo em pontos distantes da tela. e como a região comum é hierárquica
e dominada pela menor área de fundo (Palmer, 1992), caixa dentro de caixa diz que o
grupo interno é o grupo de verdade; por isso a mesma lei que manda agrupar manda
não agrupar demais.

## números e critérios práticos

| peça | o que fazer | medida da casa |
| --- | --- | --- |
| contêiner de grupo | 2+ controles relacionados num `Frame`/`rect` fechado | `fill` `bg_secondary` ou `bg`, `stroke` 1px `border`, raio 8–12, margem 10–14 |
| conector gatilho→conteúdo | linha/trilho contínuo encostando nas duas pontas quando não há contêiner | 1px `border` em repouso; 2px `accent_strong` em hover/ativo; faixa de estado 3px |
| alinhamento e trilho | um x para ícone, um para rótulo, ações à direita; o fio atravessa o grupo inteiro | fio começa em `rect.left()`, não depois do ícone; colunas de 20–24px |
| separar grupos | fio de cabelo de largura total entre grupos, não só espaço | 1px `border`; 12–24px de respiro de cada lado |
| label→controle→erro | label, campo e erro no mesmo contêiner vertical | label a 4–6px do campo; erro a ≤8px, na cor `error`, abaixo do campo |
| ação ligada ao objeto | botão dentro do contêiner do objeto ou colado ao título que ele afeta | nunca em rodapé, header ou faixa de abas alheia ao objeto |
| destrutiva | fora do grupo das banais | `menu_sep`/hairline ou canto oposto; nunca ao lado de «abrir…» |

**como medir.** para cada par que deveria ser um grupo, três perguntas: (1) os dois
estão dentro da mesma região fechada ou ligados por linha/trilho contínuo? (2) algum
vizinho de outro grupo está dentro dessa região? (3) a ação que age sobre X está no
contêiner de X? «sim, não, sim» é o alvo; qualquer outra resposta é falha. teste do
olho: desfoque 8–10px (ou entrecerre) e confira se os blocos continuam legíveis como
blocos; teste da boca: pergunte «o que está junto com o quê?» e compare com o
agrupamento funcional. limites: no máximo 2 níveis visíveis de contêiner (painel →
cartão → controle); largura do contêiner = largura do grupo, não 100% da janela;
contêiner aninhado só quando o interno for de fato um subgrupo (o menor vence);
conectores explícitos com parcimônia — muitos viram teia e competem com o conteúdo.

## regras de aplicação (egui desktop)

1. **grupo relacionado vira contêiner antes de virar espaço.** `Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0, p.border)).corner_radius(10.0).inner_margin(Margin::same(12))`; widgets pintados à mão recebem `rect_filled` + `rect_stroke` no mesmo `rect` do grupo.
2. **contêiner não se aninha sem motivo.** no máximo 2 níveis visíveis; se tudo tem borda, nada tem. dentro de um painel já preenchido, prefira fio de cabelo a uma segunda caixa.
3. **conector explícito só quando o contêiner não serve** (gatilho num lugar, conteúdo noutro). linha de 1px `p.border`, 2px `p.accent_strong` quando ativa, desenhada no mesmo `rect` que contém as duas pontas.
4. **cabeçalho pertence ao corpo.** a aba ativa usa o mesmo `fill` do corpo (como no dock) ou o cabeçalho usa o mesmo `fill` do corpo (como no `pane_head`); o foco tem um sinal só, igual para aba e painel.
5. **ação mora com o objeto.** botão que age sobre X fica no contêiner de X; se a mesma porta aparece em duas telas (hub e estúdio), mesma ordem, mesmo lado, mesmo componente — trilho contínuo.
6. **destrutiva não divide contêiner com ação banal**, e o texto de confirmação nomeia o objeto («excluir a obra “x”», não «os arquivos»).
7. **o contêiner é a unidade do teste:** nenhum widget de outro grupo dentro; opção que altera uma ação fica junto dessa ação.

## como anima, ateliet e techne estão hoje

1. **lançador — «recentes» sem contêiner, fora do cartão do cofre que ele muda.** `crates/anima/src/main.rs:1521-1525` desenha o rótulo solto; `:1545` põe chips de 28px começando 6px acima de uma faixa de 24px (a mesma altura do rótulo); `:1761-1766` separa o cartão do cofre (66px, com borda em `:1434-1440`) dos recentes (24px, a +78px). clicar num chip troca o cofre mostrado no cartão (`:1580-1584`) sem nenhum traço que os ligue.
2. **lançador — «continuar: nota.md» e «abrir ↵» não se conhecem.** `crates/anima/src/main.rs:1376-1384` pinta o continuar como texto solto em `accent_text`; `:1386-1404` mete o caminho do app no meio; `:1406-1424` rotula o botão só de «abrir  ↵». mas `open()` usa `continue_file` (`:890-894`): quem quer continuar lê «abrir» e não sabe que aquilo abre o arquivo de cima.
3. **lançador — «manter aberto» mora no rodapé, longe do «abrir» que ele modifica.** `crates/anima/src/main.rs:1606-1614` fica depois da hairline do rodapé (`:1592-1597`), ao lado de «rust · local-first»; o flag decide se a janela fecha depois de abrir (`:905-909`). a opção altera todos os botões «abrir» e está do outro lado da linha.
4. **techne hub — «os estúdios» e «obras em montagem» separados só por 24px.** `techne/src/studios/home.rs:654-660` (`ui.add_space(24.0)`) e `:663-672`; as duas listas usam o mesmo hover (`:240-243`, `:1285-1288`), a mesma hairline interna (`:335-339`, `:1386-1390`) e o mesmo `eyebrow`. sem contêiner nem fio entre as seções, as duas listas leem como uma lista só.
5. **techne hub→estúdio — as portas trocam de lado e de grupo.** no hub, a ordem visual esquerda→direita é cofre, baixar, ateliet, notas, configurações (`techne/src/studios/home.rs:573-607`, `right_to_left` em `:573`); no estúdio, cofre vai para a esquerda (`techne/src/studios/mod.rs:585-603`) e o bloco direito vira workspace, histórico, notas, ateliet, enviar para obra (`:604-653`). «ateliet» e «notas» invertem de lado; «baixar», ação de cinema (`home.rs:591-595`), some. não há trilho comum entre hub e estúdio.
6. **techne obra — «excluir a obra» na mesma linha e no mesmo peso de «abrir a pasta coletada».** `techne/src/studios/home.rs:990-1000`: duas `kit::quiet` lado a lado; a destrutiva divide o agrupamento da banal e ainda fica longe do título e de «coletar obra» (`:834-837`).
7. **techne dock — o menu que abre e fecha painéis mora no cabeçalho do estúdio, sem rótulo.** `techne/src/studios/chrome.rs:218-220` e `:256-259`, chamado em `techne/src/studios/mod.rs:650-653`; o dock só mostra a barra «painéis» quando está vazio (`techne/src/studios/dock.rs:1220-1222`, `:1248-1258`). com painéis abertos (`:1491-1500`, `render_panel` em `:2096-2106`), o gatilho do workspace fica a uma tela de distância, ligado só por tooltip.
8. **ateliet ribbon — mais de dez botões, três grupos, zero contêiner.** `ateliet/src/panels.rs:190-191` (espaço de 4px), `:193-228` (arquivos/buscar/favoritos → journal/tracker/leitor/vídeo/hoje/modelo/comandos), `:202` (único separador: `ui.add_space(10.0)`), `:229-231` (`bottom_up` para configurações/atualizar/trocar de cofre). todos com o mesmo hover circular (`ateliet/src/kit.rs:32-49`).
9. **ateliet faixa de abas — alinhamento e modo leitura/edição da nota no bloco direito da barra, junto do menu de abas e dos botões de painel e split.** `ateliet/src/panels.rs:1472-1484` e `:1485-1488` dividem o mesmo `tools` (layout `right_to_left`) com `:1423-1430` e `:1442-1471`, com `tools_w = 214.0` (`:1231`) reservado; no modo compacto somem nas reticências (`:1492-1495`). a ação é da nota; o lugar é da barra de abas.
10. **ateliet painéis divididos — o painel focado só se distingue pela tinta do título.** `ateliet/src/app.rs:2918-2923` (cabeçalho sem fundo nem borda própria), `:2941` e `:2961-2969` (peso/cor); no topo, a aba ativa ganha pílula com borda (`ateliet/src/panels.rs:1270-1271`) e todas as abas visíveis nos painéis usam `p.text` (`:1285-1287`). o sinal de foco não é o mesmo para aba e painel, e nada liga os dois.
11. **ateliet diálogo de exclusão — «Excluir» e «Cancelar» colados, e o aviso não nomeia o alvo.** `ateliet/src/panels.rs:1679-1687` põe os dois no mesmo `right_to_left`; `:1672-1673` diz só «Os arquivos vão para a lixeira.», enquanto para pastas os filhos vão junto (`:1711-1715`). o contêiner do diálogo não conecta a mensagem ao objeto que some.
12. **ateliet busca na nota — barra injetada acima da rolagem da nota, com widgets padrão do egui.** chamada em `ateliet/src/app.rs:3160`, desenhada em `ateliet/src/find.rs:97-100`, `:122-128` e `:143-147` (`ui.button`, `ui.toggle_value`), fechada com `ui.separator()` (`:156`). sem `Frame`, sem raio, sem a tipografia da casa, ocupando a largura toda; quebra a página contínua que o `pane_head` defende.
13. **kit entre apps — o mesmo `chip` tem duas formas.** no ateliet é pílula com raio 13 e borda sempre (`ateliet/src/kit.rs:318-319`); no techne tem raio 7 e borda só quando ativo (`techne/src/kit.rs:425-426`). o mesmo controle (filtro/seletor) muda de região entre os dois apps.

**placar.** 13 achados: 3 no lançador, 4 no techne (hub, transição hub→estúdio, obra, dock), 5 no ateliet (ribbon, abas, painéis divididos, diálogo, busca) e 1 no par de kits. os contêineres e conectores que já funcionam (cofre no lançador, `continue_band`, linha do pipeline, sidebar de configurações) mostram que a linguagem existe; falta aplicá-la onde hoje só há espaço.

**o que já está certo:** a `continue_band` (faixa de acento 3px + fundo + borda, `techne/src/studios/home.rs:360-377`), o pipeline com linha e divisores (`:881-883`, `:931-934`), as `tabs` com sublinhado (`techne/src/kit.rs:161-164`), a aba ativa do dock fundida no corpo (`techne/src/studios/dock.rs:1394-1409`) e o `settings_window` com lateral preenchida e `vline` (`ateliet/src/panels.rs:1772-1775`).

## mudanças propostas

1. `crates/anima/src/main.rs` → `recent()`/`vault_panel()`/`ui()`: embutir os chips de recentes na parte de baixo do próprio cartão do cofre (cartão de ~102px com uma hairline interna separando nome/caminho dos chips) e apagar a chamada separada em `:1764-1766`; o chip ativo passa a ser o cofre atual, dentro do mesmo contorno.
2. `crates/anima/src/main.rs` → `card()`: quando `continue_label` existir, o botão vira «continuar ↵» (a ação já usa `continue_file` via `open()`) e o rótulo sobe para a mesma coluna, 8px acima do botão; o caminho do app desce para o rodapé do cartão em `faint`. sem continuar, segue «abrir ↵».
3. `crates/anima/src/main.rs` → `footer()`/`card()`: tirar o toggle «manter aberto» do rodapé e desenhá-lo pequeno ao lado do botão de cada cartão (um único estado `config.stay_open`, os dois cartões leem o mesmo flag), com o rótulo «manter aberto»; a hairline do rodapé fica só com atalhos e crédito.
4. `techne/src/studios/home.rs` → `hub_ui()`: trocar o `ui.add_space(24.0)` de `:660` por `kit::rule(ui, p)` com respiro, e/ou envolver a lista de obras num `Frame` `bg_secondary` + borda `border` + raio 10 + margem 12; em `studio_row` (`:335-339`) e `work_row` (`:1386-1390`), começar a hairline em `rect.left()`.
5. `techne/src/studios/home.rs` → `hub_ui()` (frontispício) e `techne/src/studios/mod.rs` → `header()`: extrair as portas para `chrome::doors(...)` com ordem fixa `[cofre] … [notas, ateliet, …]` nas duas telas; tirar «baixar» do frontispício (vira ação dentro de cinema, onde o efeito acontece).
6. `techne/src/studios/home.rs` → `work_ui()`: separar «excluir a obra» de «abrir a pasta coletada» (`:990-1000`): `kit::rule` ou `with_layout(right_to_left)` com 24px de folga; pedir confirmação nomeando a obra.
7. `techne/src/studios/chrome.rs` → `workspace_menu()` e `techne/src/studios/mod.rs:650-653`: enquanto o menu ficar no cabeçalho, usar `kit::button(ui, Some(icons::LAYOUT_GRID), "painéis", p)` (ícone + rótulo); o alvo é levá-lo para o canto direito da faixa de abas do dock (`dock.rs:1330-1348`), onde o efeito acontece.
8. `ateliet/src/panels.rs` → `ribbon()`: inserir dois fios de cabelo de 20px entre os grupos (depois de favoritos, antes de journal; e antes do bloco `bottom_up`), com 6px de respiro de cada lado; o `item_spacing.y = 4.0` continua dentro de cada grupo.
9. `ateliet/src/panels.rs` → `tab_bar()`/`note_ui()`: tirar alinhamento e modo leitura/edição de `tools` (`:1472-1488`) e levá-los para uma linha de ferramentas da nota, dentro de `note_ui()`, alinhada à coluna de texto; se ficarem na faixa, ao menos `vline` de 16px `p.border` entre o menu de abas e o bloco de ferramentas, e ordem fixa `[painéis/split | nota]`.
10. `ateliet/src/app.rs` → `pane_head()`: com `panes.is_some()`, dar ao painel focado o mesmo sinal da aba ativa — cabeçalho `p.bg_secondary` + `hline` inferior 1px `p.border` (ou barra de 2px `p.accent_strong` no topo do foco); no `tab_bar`, a aba do painel focado usa o mesmo destaque.
11. `ateliet/src/panels.rs` → `ask_dialog()`: afastar «Cancelar» da ação destrutiva (12px ou canto oposto) e pôr o alvo no corpo: para `ConfirmDeleteMany`, «N arquivos, incluindo “x”» (`:1672-1673`, `:1711-1715`).
12. `ateliet/src/find.rs` → `Find::bar()` (chamado em `app.rs:3160`): envolver a barra num `Frame` `bg_secondary` + borda `border` + raio 8 + margem 8, usar `kit::search_field` e `kit::icon_button_sized` para ↑ ↓ ×, e trocar `ui.separator()` (`:156`) por `ui.add_space(8.0)`.
13. `ateliet/src/kit.rs` e `techne/src/kit.rs` → `chip()`: unificar a forma (raio 7, borda 1px `border_strong` em repouso e `accent_soft` quando ativo) e depois extrair para um kit comum quando a dedup permitir.

## prova sugerida

1. **screenshots antes/depois** em 1080×700, claro e escuro: lançador (`ANIMA_SCREENSHOT`, `crates/anima/src/main.rs:825`), hub e obra do techne, ateliet com ribbon + abas + dois painéis divididos e o diálogo de exclusão (`ATELIET_SCREENSHOT`, `ateliet/src/app.rs:2124`; `techne/src/app.rs:1872`).
2. **teste do desfoque**: as mesmas capturas com blur de 8px; critério: «recentes» e cofre viram um bloco só; «os estúdios» e «obras» viram dois; ribbon mostra três blocos; o painel focado se distingue do outro.
3. **teste do contêiner** (checklist das três perguntas acima) aplicado aos 13 achados; cada achado só fecha quando a resposta vira «sim, não, sim».
4. **teste da boca**: 5 segundos de captura, perguntar a 3–5 pessoas «o que está junto com o quê?» e comparar com o agrupamento funcional (ex.: «manter aberto» deve ser citado junto de «abrir»).
5. **prova mecânica** (headless, sem abrir janela): no ateliet, o harness `window()`/`frame()` de `ateliet/src/panels.rs` (`:2263-2290`) permite afirmar que «Cancelar» e «Excluir» não dividem o mesmo agrupamento (folga ≥ 12px entre os `Rect`) e que o foco do painel tem o mesmo sinal da aba ativa; no techne, `headless_frame` em `techne/src/studios/dock.rs` (`:2611`) permite afirmar que o controle «painéis» cai dentro do `Rect` do dock depois da mudança de lugar; no lançador, expor `card_rect`/`vault_rect` como helpers testáveis e afirmar que o rótulo «continuar» e o botão ficam no mesmo cartão e que os chips de recentes caem dentro de `vault_rect`.
6. **regressão**: rodar `cargo test -p anima -p ateliet -p techne` (os testes de layout existentes) e comparar as capturas novas com as antigas; nenhum texto cortado pelo padding novo, nenhum contêiner com mais de 2 níveis visíveis.
