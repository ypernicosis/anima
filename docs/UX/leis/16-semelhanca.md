# 16 · lei da semelhança

> prescrição do vídeo: "mantenha a consistência dos padrões".
> a lei não pede mesmice: pede que o mesmo papel tenha a mesma cara, e que o papel diferente tenha cara diferente.

## 1. o que é

**definição.** elementos que compartilham aparência (cor, forma, tamanho, tipo, posição) são percebidos como um grupo; coisas do mesmo grupo são lidas como tendo a mesma função. o olho agrupa antes de ler: quem vê dois botões iguais presume duas ações de mesmo peso antes mesmo de ler o rótulo.

**origem.** a lei da semelhança vem da psicologia da Gestalt: a semelhança perceptual é uma das leis de organização do campo visual. max wertheimer a descreve em "untersuchungen zur lehre von der gestalt II" (*psychologische forschung*, 4, 301–350, 1923), traduzido como "laws of organization in perceptual forms" em w. d. ellis (org.), *a source book of gestalt psychology* (1938). gestalt = forma: o todo percebido não é a soma das partes; semelhança, proximidade, continuidade e fechamento são as regras com que a percepção monta esse todo.

**mecanismo.** duas forças opostas, ambas obrigatórias:

- **mesma aparência → mesma função.** tudo que confirma usa o mesmo botão primário; tudo que filtra usa o mesmo chip; todo excluir usa o mesmo ícone e a mesma cor.
- **aparência diferente → função diferente.** primário, secundário e perigo não podem parecer a mesma coisa; um ícone não pode significar duas ações; uma palavra não pode nomear duas ações.

quando as forças se invertem — o mesmo papel com caras diferentes, ou papéis diferentes com a mesma cara — a pessoa erra o clique ou reaprende a cada tela. numa suíte em que ela alterna anima, techne e ateliet no mesmo vault, o custo se multiplica por três.

## 2. números e critérios práticos

o contrato mínimo da suíte (o que o mesmo papel deve ter em todo app e toda tela):

| papel | forma | número |
| --- | --- | --- |
| botão primário | preenchido com `accent_strong`, texto `on_accent`, raio 7, altura 30, `medium(UI)` | 30 px / r 7 |
| botão secundário | fio 1 px, fundo transparente, ícone 14, texto `UI`, raio 7, altura 30 | 30 px / r 7 |
| botão perigo | preenchido com `error`, texto `on_error` (≥ 4,5:1), raio 7, altura 30, mesmo cursor do primário | 30 px / r 7 |
| ícone-botão | padrão 28/16; barra densa 24/14; inline (olho, x de token) 20/12 | 3 degraus |
| chip | altura 26, texto 12,5, fio 1 px | r 13 (pílula) ou r 7 sem fio, nunca os dois |
| linha de lista | altura 28, raio 8, ícone 14, texto `UI`, seleção `bg_active` | 28 px / r 8 |
| sobretítulo (eyebrow) | `medium(9.5)`, maiúsculas, `faint`, tracking 1,4 | um só token |
| rodapé de estúdio | 22 px, monoespaçada 9,5, `faint` | 22 px |
| cor de estado | um `error` e um `success` por paleta; nenhum hex local em widget | 2 tokens |

critérios de decisão:

- **um papel, um número.** raio, altura, fonte e espaçamento saem de constante do kit, não de literal na tela.
- **perigo é inconfundível.** fundo `error`, ícone `TRASH_2`, rótulo destrutivo, texto com contraste ≥ 4,5:1; não compartilha forma com o primário comum.
- **um ícone, um sentido.** o glifo de excluir é `TRASH_2` em toda parte; o de fechar é `X`; o de criar é `PLUS` ou `SQUARE_PEN` conforme o objeto, com um dono só.
- **um verbo por ação.** "excluir" = some do vault (lixeira); "remover" = sai de uma coleção sem apagar; "fechar" e "cancelar" para sair sem consequência.
- **contraste faz parte da semelhança.** o mesmo botão de perigo com 2,9:1 num tema e 4,4:1 no outro não passa a mesma segurança; contraste é critério de forma, não detalhe de cor.

**como medir.** duplicação divergente = quantas implementações de um mesmo papel existem com números diferentes. contar por busca no código (`rg`), antes e depois; a meta é 1 por papel. hoje: botão secundário 2, chip 4, ícone-botão 15 pares de tamanho no techne, eyebrow 5, rodapé de estúdio 2, verbos destrutivos 5.

## 3. regras de aplicação (egui desktop)

1. **número não se digita duas vezes.** raio, altura, tamanho de glifo e tracking moram em constantes no topo de `kit.rs`; a tela chama `kit::primary`, `kit::button`, `kit::chip`.
2. **papel antes de pixel.** a pergunta é "qual é o papel?" (confirmar, cancelar, destruir, filtrar, navegar); o pixel é consequência da tabela do §2.
3. **dois apps, um contrato.** `techne/src/kit.rs` e `ateliet/src/kit.rs` são cópias; qualquer mudança entra nos dois no mesmo commit, e um teste prende os constantes iguais.
4. **cor de estado passa no contraste.** `danger` e `success` usam tokens da paleta e são testados com `theme::contrast` ≥ 4,5:1 nos dois temas; `Color32::WHITE` literal em botão não é token.
5. **texto é token.** um verbo por ação, maiúscula só na primeira palavra, mesmo rótulo nos dois apps para o mesmo diálogo.
6. **ícone é glifo único.** `icons.rs` é fonte única para a suíte; não desenhar ícone de biblioteca à mão no meio de uma tela.
7. **cursor e hover são parte da forma.** todo elemento clicável dá o mesmo retorno (cursor de mão, fill de hover) — ou nenhum dá.
8. **a exceção tem nome.** a capa do lançador pode ter composição editorial própria; a gramática dos controles (botão, perigo, erro, foco) não é exceção.

## 4. como o anima, ateliet e techne estão hoje

### 4.1 o contrato escrito não bate com o contrato em uso

- `design/TOKENS.md:3` se apresenta como "valores concretos para os estúdios": altura de controle 32 (`design/TOKENS.md:128`), `raio.controle` 2 (`:136`), "nada de pílula" (`:138`, `:244`), proíbe raio 8/12/16 (`:247`) e `#FFFFFF` (`:74`).
- os kits fazem o oposto: primário com raio 7 e altura 30 (`techne/src/kit.rs:53`, `ateliet/src/kit.rs:53`), janela e menu com raio 12 e 8 (`techne/src/theme.rs:237-238`), modal com raio 14 (`techne/src/panels.rs:1779`), chip-pílula com raio 13 ou 20, `#FFFFFF` de fundo no ateliet (`ateliet/src/theme.rs:160`).
- o lançador segue a gramática do `TOKENS.md` (raio 2, sem pílula, azul com tinta escura; `crates/anima/src/main.rs:734`, `:1562`), embora com botão de 28 px em vez de 32. ou o documento é só do lançador e precisa dizer isso, ou é contrato da suíte e os dois kits estão fora dele.

### 4.2 botões

- **secundário divergente entre apps.** mesmo `kit::button`: techne usa ícone 13,5, rótulo 12,5, raio 8, altura 28 (`techne/src/kit.rs:81-84`); ateliet usa ícone 14, rótulo `UI` (13,5), raio 7, altura 30 (`ateliet/src/kit.rs:81-84`). o mesmo botão é 2 px mais baixo e com letra menor no techne.
- **perigo sem cursor e com contraste baixo.** `danger` não define `PointingHand`, ao contrário de `primary` (`techne/src/kit.rs:54-56`, `:61-63`; `ateliet/src/kit.rs:54-56`, `:61-62`), e usa `Color32::WHITE` fixo. sobre o `error` escuro `#F26D6D` (`techne/src/theme.rs:174`, `ateliet/src/theme.rs:151`) o branco dá **2,92:1**; no claro `#D93F3F` (`techne/src/theme.rs:201`, `ateliet/src/theme.rs:178`) dá **4,44:1**, abaixo de 4,5:1.
- **lançador com outra gramática de botão.** `paint_button` desenha raio 2,0 (`crates/anima/src/main.rs:734`) e `medium(12.5)` (`:739`), com padding 12×7 (`:543`); os apps usam raio 7, `medium(UI)` e padding 10×5 (`techne/src/theme.rs:295`). o botão "abrir" do card tem 28 px (`crates/anima/src/main.rs:1406-1409`) contra 30 px do primário dos apps. o primário do lançador é `skin.accent` (azul) com tinta escura; o dos apps é `accent_strong` com `on_accent`.

### 4.3 chips, abas, linhas e rodapés

- **quatro chips, quatro formas.** `kit::chip` do techne: 26 px, raio 7, sem fio (`techne/src/kit.rs:424-426`); `kit::chip` do ateliet: 26 px, raio 13, fio 1 px (`ateliet/src/kit.rs:317-319`) — os dois se dizem "outlined pill" no comentário; `tracker_ui::widgets::chip`: 24 px, raio 20, fio `accent_strong`, `medium(UI_SMALL)` (`techne/src/tracker_ui/widgets.rs:137-147`), `icon_chip` 27 px (`:150-157`); chip de "recentes" do lançador: 28 px, raio 2 (`crates/anima/src/main.rs:1545`, `:1560-1562`). `tracker_ui::widgets::tab` ainda usa 32 px e raio 7 (`:159-164`).
- **linha de lista reimplementada.** `kit::Row` é 28 px, raio 8, ícone 14, texto `UI` (`techne/src/kit.rs:206`, `:255`, `:266`, `:279`); a `row()` local do journal (idêntica nos dois apps) é 26 px, raio 5, ícone 13, texto 13,0 (`techne/src/journal_ui/chrome.rs:926-932`, `ateliet/src/journal_ui/chrome.rs:926-932`).
- **rodapé de estúdio com duas alturas.** `status_bar` tem 20 px (`techne/src/studios/chrome.rs:125`); `status_bar_hints`, o mesmo rodapé com atalhos, tem 22 px (`:154`).
- **sobretítulo em cinco versões.** `kit::eyebrow`: `medium(9.5)`, tracking 1,4 (`techne/src/kit.rs:106-110`); `panel_head`: 9,5 e 1,3 (`techne/src/studios/chrome.rs:88-95`); `dock::eyebrow`: 9,0 e 1,2 (`techne/src/studios/dock.rs:1781-1788`); `tracked` do lançador: 9,0 e 1,35 (`crates/anima/src/main.rs:655-663`); `kicker` do enredo: 10,5 e 1,0 (`techne/src/sc/enredo_more.rs:31`).

### 4.4 ícones e tamanhos

- **fonte de ícones consistente (ponto bom).** `techne/src/icons.rs` e `ateliet/src/icons.rs` são idênticos; 261 glifos, nenhum repetido. o problema não é o desenho, é o tamanho.
- **ícone-botão em 15 pares diferentes no techne.** o padrão do kit é 28/16 (`techne/src/kit.rs:29`); a rail usa 26/15 (`techne/src/studios/chrome.rs:72`); o olho usa 20/12 (`:112-119`); a lista de arquivos usa 24/14 (`techne/src/panels.rs:350-359`); o X de remover/tirar aparece como 22/12 (`techne/src/panels.rs:1909`) e 20/11 (`:2028`). numa contagem por regex, são 111 chamadas com tamanho explícito e 15 pares distintos no techne (18/11 a 32/15); no ateliet, 19 chamadas e 6 pares (24/14, 22/12, 22/13, 26/14, 22/11, 18/12).

### 4.5 cores de estado

- **três `error` na suíte.** techne e ateliet usam `#F26D6D` (escuro) e `#D93F3F` (claro) (`techne/src/theme.rs:174`, `:201`; `ateliet/src/theme.rs:151`, `:178`); o lançador usa `#D07A6A` e `#A84A3A` (`crates/anima/src/main.rs:424`, `:440`).
- **não existe token `success`.** `Palette` só tem `error` (`techne/src/theme.rs:34`, `ateliet/src/theme.rs:34`). sucesso hoje é: azul do acento no ponto "instalado" (`crates/anima/src/main.rs:1330-1334`), texto `muted` em "O Techne está atualizado." (`techne/src/panels.rs:2189`) e verde fixo `#08B94E` nos callouts (`techne/src/markdown.rs:934`, `ateliet/src/markdown.rs:929`) — que dá 2,61:1 sobre branco.
- **paletas-base diferentes entre techne e ateliet.** fundo claro `#FCFBF8` vs `#FFFFFF` (`techne/src/theme.rs:183`, `ateliet/src/theme.rs:160`), fundo escuro `#161619` vs `#191919` (`techne/src/theme.rs:156`, `ateliet/src/theme.rs:133`), `highlight` azul vs amarelo (`techne/src/theme.rs:200`, `ateliet/src/theme.rs:177`), `accent_soft` 0,22 vs 0,16 no claro (`techne/src/theme.rs:197`, `ateliet/src/theme.rs:174`). pode ser identidade de app; se for, precisa estar escrito.

### 4.6 vocabulário e rótulos

- **cinco verbos para a mesma ação.** "Excluir" (`techne/src/panels.rs:1690`), "Remover" (`techne/src/sc/trilha_ui.rs:404`), "Apagar" (`techne/src/journal_ui/shelf.rs:144`), "Excluir de vez" (`techne/src/sc/enredo_more.rs:216`), "Mover para a lixeira" (`techne/src/sc/binder.rs:179`), mais "Apagar estrutura (vai para a lixeira)" (`techne/src/sc/enredo_st.rs:610`). minúsculas soltas em "excluir" (`techne/src/studios/model.rs:3346`) e "parar a gravação" (`techne/src/studios/audio/record_ui.rs:26`).
- **mesmo diálogo de atualização, ações diferentes.** em `State::Failed`, o ateliet oferece primário "Tentar novamente" (`ateliet/src/panels.rs:2115-2120`); o techne cai em `State::Idle | State::Failed` e só oferece "Procurar de novo" (`techne/src/panels.rs:2222-2225`).
- **título de painel divergente.** o ateliet abre a lista com "arquivos" em `kit::medium(11.0)` minúsculo (`ateliet/src/panels.rs:311`); o techne não tem esse rótulo e usa sobretítulo em caixa alta nos estúdios (`techne/src/kit.rs:106-110`). até a tooltip muda de caixa: "filtrar por nome" (`ateliet/src/panels.rs:315`) vs "Nova pasta" (`techne/src/panels.rs:350`).

### 4.7 widgets reimplementados localmente

- **"Hoje" do calendário** é `egui::Button::new(...).frame(false)` com 12,0 px nos dois apps (`techne/src/panels.rs:1103`, `ateliet/src/panels.rs:1134`), em vez de `kit::quiet` (`techne/src/kit.rs:88-94`, que usa `UI` 13,5 e `muted`).
- **toast** é um `Frame` copiado dentro de `panels.rs` nos dois apps, com hex locais e raio 9 (`techne/src/panels.rs:1744-1755`, `ateliet/src/panels.rs:1734-1745`); o cabeçalho do kit promete "toasts" (`techne/src/kit.rs:1-3`), mas o kit não tem `toast`.
- **lançador** tem `paint_button`, `tracked` e os cards/chips desenhados à mão (`crates/anima/src/main.rs:683-743`, `:1284-1316`), com card de raio 4 (`:1310-1312`) contra 12–14 dos painéis dos apps (`techne/src/panels.rs:2111`, `:1779`).

## 5. mudanças propostas (executáveis nesta rodada)

1. **bloco de constantes idêntico no topo de `techne/src/kit.rs` e `ateliet/src/kit.rs`**, consumido pelas funções do próprio kit:

   ```rust
   pub const BTN_H: f32 = 30.0;
   pub const BTN_RADIUS: f32 = 7.0;
   pub const BTN_ICON: f32 = 14.0;
   pub const BTN_FONT: f32 = 13.5; // UI
   pub const CHIP_H: f32 = 26.0;
   pub const CHIP_RADIUS: f32 = 13.0;
   pub const ROW_H: f32 = 28.0;
   pub const ICON_BTN: f32 = 28.0;
   pub const ICON_BTN_SM: f32 = 24.0;
   pub const ICON_BTN_XS: f32 = 20.0;
   pub const EYEBROW: f32 = 9.5;
   pub const EYEBROW_TRACK: f32 = 1.4;
   ```

2. **`kit::button` (secundário):** adotar os números do ateliet (ícone 14, texto `UI`, raio 7, altura 30) nos dois kits; em `kit::danger`, usar o novo token `on_error` e o mesmo `PointingHand` de `primary`.
3. **`theme.rs` dos dois apps (e `Skin` do lançador):** adicionar `pub on_error: Color32` e `pub success: Color32`; no claro, escurecer `error` de `#D93F3F` para `#C23232` (branco sobre ele = 5,53:1; como texto sobre o fundo `#FCFBF8`, 5,35:1); no escuro, `on_error` `#121E24` (5,81:1 sobre `#F26D6D`); `success` = `#1F7A4D` (claro, 5,14:1 sobre `#FCFBF8`) e `#5FBF8A` (escuro, 8,00:1 sobre `#161619`). usar `success` no ponto "instalado" (`crates/anima/src/main.rs:1331`) e nos callouts (`markdown.rs`); alinhar `Skin::error` do lançador aos mesmos dois hex.
4. **`kit::chip`:** ficar com a forma do ateliet (pílula, raio 13, fio 1 px, `accent_soft` quando ativo) nos dois kits; em `tracker_ui/widgets.rs`, `chip`/`icon_chip` passam a chamar `kit::chip` (ou caem para 26/13); `tab` fica 32/7 documentado como aba, não chip.
5. **ícones:** reduzir a três degraus (`ICON_BTN`, `ICON_BTN_SM`, `ICON_BTN_XS`); trocar as chamadas de `techne/src/panels.rs` e `techne/src/studios/chrome.rs` (`tool_rail` 26/15 → 24/14; `eye` 20/12 fica como `XS`; `files` 24/14 fica como `SM`) e varrer o resto com o mesmo critério.
6. **tipografia:** `panel_head` (`techne/src/studios/chrome.rs:82-101`) passa a chamar `kit::eyebrow`; `dock::eyebrow` (`techne/src/studios/dock.rs:1781`) é apagado em favor de `kit::eyebrow`; `tracked` do lançador vai a 9,5/1,4; `status_bar` e `status_bar_hints` ambos a 22 px.
7. **rótulos:** `excluir` para o que vai para a lixeira (trocar "Apagar", "Excluir de vez", "Mover para a lixeira"); `remover` só para sair de uma coleção; capitalizar "Excluir" e "Parar a gravação"; no techne, `State::Failed` ganha o primário "Tentar novamente" igual ao ateliet (`techne/src/panels.rs:2222`).
8. **reimplementações:** "Hoje" vira `kit::quiet(ui, None, "Hoje", p)` nos dois `panels.rs`; o corpo de `toasts` vira `kit::toast(ui, text, p)` e os dois apps chamam; `journal_ui/chrome.rs::row` passa a usar `kit::Row` (ou, no mínimo, 28/8/14/`UI`).
9. **lançador e contrato:** `paint_button` com raio 7 e `medium(UI)` (`crates/anima/src/main.rs:734`, `:739`), chips com raio 7/13; e `design/TOKENS.md` atualizado (ou marcado como "referência do lançador") para não contradizer os kits.

## 6. prova sugerida

- **paridade dos kits:** teste em cada kit (`#[test] fn tokens_do_kit_batem_com_o_contrato()`) afirmando os 12 constantes; e um `diff` do bloco de tokens entre `techne/src/kit.rs` e `ateliet/src/kit.rs` vazio no CI.
- **contraste:** teste em `theme.rs` dos dois apps com `contrast(p.on_accent, p.accent_strong) >= 4.5`, `contrast(p.on_error, p.error) >= 4.5` e `contrast(p.success, p.bg) >= 4.5` nos temas claro e escuro (a função `contrast` já existe em `techne/src/theme.rs:56`).
- **inventário por `rg`:** `rg -o "icon_button_sized\([^)]*\)"` e contar pares (side, glyph) distintos antes/depois — meta: ≤ 3 no total; `rg "corner_radius\((2|8|12|13|14)\.0\)"` nos widgets de controle deve bater só com os tokens; `rg "\"(Excluir|Remover|Apagar|excluir)"` deve mostrar um verbo por consequência.
- **revisão visual:** abrir o lançador, as configurações do techne e as do ateliet lado a lado nos temas claro e escuro (ou `render_preview`/contact sheet); conferir que primário, secundário e perigo têm a mesma altura e raio, que o chip é o mesmo nos dois apps e que "Hoje" tem o mesmo peso de `quiet`.
- **teste de toque:** apagar um arquivo no techne e no ateliet e comparar diálogo, rótulo, cor e cursor; repetir com uma pasta e com um item de trilha ("remover").
