# 07 — efeito von restorff (isolamento)

> prescrição do vídeo: "destaque a ação principal". a lei não manda enfeitar: manda
> escolher **uma** coisa para ser diferente e deixar o resto igual.

## 1. o que é

- **definição.** quando vários itens parecidos aparecem juntos, o que difere dos demais
  é o mais lembrado — o *efeito de isolamento*. nas palavras do laws of ux: "when
  multiple similar objects are present, the one that differs from the rest is most
  likely to be remembered" (lawsofux.com/von-restorff-effect).
- **origem.** hedwig von restorff (1906–1962), psiquiatra e pediatra alemã, em "Über die
  Wirkung von Bereichsbildungen im Spurenfeld", *Psychologische Forschung* 18(1),
  299–342 (1933), doi:10.1007/BF02409636: numa lista de itens semelhantes, o isolado
  fica melhor na memória.
- **mecanismo.** isolamento perceptual → mais atenção na codificação → traço de memória mais forte; é lei de **memória e atenção**, não de clique.
- **honestidade.** "um botão primário por tela" é norma *derivada* (atenção + contenção),
  não resultado de 1933. o laws of ux pede contenção — "use restraint when placing emphasis
  on visual elements to avoid them competing with one another" — e lembra de não depender
  só de cor (daltonismo, baixa visão).
- **corolário.** o efeito precisa de fundo de iguais: se toda ação é preenchida com
  acento, nenhuma se isola e o destaque vira ruído.

## 2. números e critérios práticos

| critério | alvo | como medir |
| --- | --- | --- |
| ações primárias preenchidas visíveis ao mesmo tempo, por tela/diálogo | ≤ 1; com um preenchido, faixa/cartão de convite fica neutro; 0 vale em tela de leitura/ajustes | contar `kit::primary`, `kit::primary_icon`, `kit::danger` e `paint_button(..., primary: true)` na mesma tela |
| confirmação destrutiva | 1 preenchido (`danger`) + cancelar em contorno | nunca `danger` e `primary` preenchidos lado a lado |
| contraste do primário contra a superfície | ≥ 3:1 de área (WCAG 2.2, 1.4.11) e ≥ 4.5:1 no texto (1.4.3) | `theme::contrast(p.accent_strong, p.bg)` e `contrast(p.on_accent, p.accent_strong)` |
| primário contra secundário | preenchimento do primário ≥ 2× o contorno do secundário contra a página | `contrast(accent_strong, bg)` vs `contrast(border_strong, bg)` |

números de hoje (calculados das cores do repo, não estimados):

- acento padrão `#8a5cf5` no claro: `accent_strong` contra `bg` = **4.66:1** no techne e
  **4.53:1** no ateliet — passa por pouco, porque `readable()` só mistura até 4.5
  (`techne/src/theme.rs:184`); na marca (`#235A70` sobre `#fcfbf8`) = **7.33:1**.
- contorno do secundário (`border_strong` sobre `bg`) = **1.47:1** no claro do techne: primário:secundário ≈ 3.2×.
- texto do primário: 4.82:1 no claro (branco sobre `#8056e3`), 4.26:1 no escuro (`#121e24`
  sobre `#8f63f5`) — `on_accent` pega o maior contraste, sem piso de 4.5 (`techne/src/theme.rs:171`).
- `kit::danger` usa branco fixo (`techne/src/kit.rs:62`): 4.44:1 no claro (`#d93f3f`),
  **2.92:1** no escuro (`#f26d6d`) — reprova como texto normal.
- inventário: 131 botões preenchidos no techne (72 `primary`, 51 `primary_icon`, 8 `danger`)
  e 39 no ateliet (25 + 12 + 2), contra 338 ocorrências de `accent_strong` em `techne/src`.

## 3. regras de aplicação (ui desktop em egui)

1. **um primário preenchido por tela**, contando o visível ao mesmo tempo: barra + painel
   dockado, dois cartões, cabeçalho + estado vazio, grade de cartões.
2. **o primário é o verbo, não o "fechar".** modal de progresso só ganha primário quando
   termina; confirmação usa `primary`/`danger` preenchido + `button`/`quiet` para cancelar.
3. **estado não é ação.** seleção, aba, chip ativo, toggle ligado, link e metadado usam
   `bg_active`/`accent_soft`/`text`; `accent_strong` preenchido é do verbo.
4. **convite e ação não competem.** faixa "continuar" e botão "nova obra" não puxam o
   acento no mesmo quadro; um deles é neutro.
5. **primário só quando pode.** botão que vai falhar (obra sem produtos, exportar sem
   composição) vira contorno com tooltip do que falta, ou fica desabilitado.
6. **destaque não é só cor.** o primário difere por preenchimento + peso `medium` + altura
   ≥ 30px (`techne/src/kit.rs:53`); o secundário é contorno + `proportional`.
7. **grade repetida não tem primário fixo.** catálogo de temas, linhas de estúdio,
   etapas: todos iguais em contorno, ou o primário segue a seleção.
8. **escada do kit:** `primary`/`primary_icon` > `button` > `quiet` > `icon_button`; não
   crie um quarto botão preenchido com `egui::Button::fill(...)` fora do kit.

## 4. como o anima / ateliet / techne estão hoje

auditoria por leitura (sem build; nenhum código alterado). achados verificados:

1. **anima — dois "abrir" preenchidos no hover.** `crates/anima/src/main.rs:1418` passa
   `selected || hover` como `primary`: o cartão selecionado já é preenchido e o hover
   promove o outro (`:1414`). no modal de atualização o único botão ("fechar") é o
   preenchido (`:1181`); "atualizar" é texto mudo de 11px no cabeçalho (`:1252-1264`).
2. **techne — o hub acende sete ações.** "continuar" é `accent_soft` + barra
   `accent_strong` (`techne/src/studios/home.rs:361`, `:376`) com "abrir" em
   `accent_strong` (`:420-422`); as cinco linhas de estúdio pintam "começar/abrir" em
   `accent_strong` (`:316`, `:325`); e "nova obra" é `primary_icon` preenchido (`:668`).
3. **techne — "coletar obra" é primário mesmo com a obra vazia.** `home.rs:835` usa
   `primary_icon` sem olhar `work.missing()` nem `work.assets`; o hub só chama a obra de
   "pronta para coletar" quando `missing().is_empty()` (`:622`).
4. **techne — dois "exportar MP4" preenchidos na mesma janela.** barra superior em
   `techne/src/studios/cinema.rs:4333` e fila de renderização em `:6567`, mesmo rótulo,
   mesma ação, visíveis juntos com a aba Fila aberta (`:5969-5975`).
5. **techne e ateliet — "Focar" e "Focar nesta etapa" disputam.** `project_header` em
   `techne/src/tracker_ui/obra.rs:797` e o cartão AGORA logo abaixo em `:874` (idêntico
   em `ateliet/src/tracker_ui/obra.rs:797` e `:874`): dois preenchidos.
6. **techne e ateliet — catálogo de temas é grade de primários.** cada tema não instalado
   ganha `kit::primary("Instalar")` (`techne/src/settings_pages.rs:632`;
   `ateliet/src/settings_pages.rs:525`), dois por linha, dezenas preenchidos.
7. **techne — biblioteca literária duplica o primário.** `techne/src/sc/library.rs:96`
   ("Novo livro") convive com `:111` ("Criar o primeiro livro", mesma ação) na estante
   vazia, e com `:173` ("Continuar escrevendo", outra ação) com livros.
8. **techne — "Concluir" e "Remover" preenchidos na mesma linha.** na seleção de faixas,
   `kit::primary("Concluir")` em `techne/src/sc/trilha_ui.rs:401` ao lado de
   `kit::danger("Remover")` em `:404`.
9. **ateliet — estado vazio sem ação primária.** `ateliet/src/panels.rs:1635-1637`:
   "Nova nota", "Ir para arquivo" e "Nota de hoje" são três `Row` iguais, nenhum
   preenchido; o `app.rs` só delega (`ateliet/src/app.rs:2777-2779`).
10. **destaque igual para tudo.** `accent_strong` é link (`techne/src/theme.rs:213-214`),
    série (`techne/src/sc/library.rs:136`), prioridade média (`techne/src/tracker_ui/mod.rs:1737`),
    cartão selecionado (`techne/src/tracker_ui/projetos.rs:1000`), keyframe
    (`techne/src/studios/cinema.rs:2952`), chip ativo (`techne/src/kit.rs:415`) e toggle (`:314`).
11. **o kit promete o que não cobra.** `/// The one strong button of a screen.` em
    `techne/src/kit.rs:51` (e `ateliet/src/kit.rs:51`), mas `primary`, `primary_icon` e
    `danger` são todos preenchidos (`:53`, `:62`, `:70`), nada limita a um por tela, e
    `danger` fixa texto branco (`:62`).
12. **onde já está certo.** `techne/src/studios/cinema.rs:584-592` (salvar preenchido;
    descartar e cancelar `quiet`), `ateliet/src/panels.rs:1680-1686` (`danger`/`primary`
    + "Cancelar" em contorno), `home.rs:1142-1148` e `:1219-1224` e o chrome mudo de
    `techne/src/studios/chrome.rs:24`, `:52`, `:57`. `ateliet/src/app.rs` não tem nenhum
    `kit::primary`/`primary_icon`; o único `accent_strong` é o alvo transitório de
    arraste (`:3046-3047`), que não compete com ação.

## 5. mudanças propostas (executáveis nesta rodada)

1. `crates/anima/src/main.rs` — `Anima::card`: `selected || hover` → `selected` (`:1418`);
   o hover continua no cartão (`:1298-1308`), sem segundo botão preenchido.
   `Anima::update_modal` (`:1181`): `primary` vira `matches!(self.update.status,
   Some(Ok(())) | Some(Err(_)))`.
2. `techne/src/kit.rs` e `ateliet/src/kit.rs` — `danger`: texto por contraste (branco só
   se `contrast(p.error, branco) >= 4.5`, senão `p.bg`); criar `danger_quiet` (contorno,
   texto `p.error`) para usos fora de confirmação; `chip`: texto ativo `p.accent_strong`
   → `p.text` (`:415`).
3. `techne/src/studios/home.rs` — `hub_ui`: com `cont.is_some()`, "nova obra" vira
   `kit::button(ui, Some(PLUS), "nova obra", p)`; `primary_icon` só com `cont.is_none()`.
   `studio_row` (`:317-327`): "começar/abrir" em `p.muted`, `p.accent_strong` só no hover.
   `work_ui` (`:835`): `let pronta = work.missing().is_empty() && !work.assets.is_empty();`
   — `primary_icon` só se `pronta`; senão `kit::button(ui, Some(crate::icons::ARCHIVE),
   "coletar obra", p)` com tooltip do que falta.
4. `techne/src/studios/cinema.rs` — `top_bar` (`:4327-4337`): com
   `self.bottom_tab == BottomTab::Queue`, o botão superior vira `kit::button` e o primário
   é o da fila (`:6567`); fora da fila, superior `primary_icon` e fila `kit::quiet`.
5. `techne/src/tracker_ui/obra.rs` e `ateliet/src/tracker_ui/obra.rs` — `project_header`
   (`:797`): `primary_icon("Focar")` → `kit::button(ui, Some(icons::FOCUS), "Focar", p)`;
   o primário único da obra é "Focar nesta etapa" no cartão AGORA (`:874`).
6. `techne/src/settings_pages.rs:632` e `ateliet/src/settings_pages.rs:525`
   (`ThemeBrowser::ui`): `kit::primary("Instalar")` → `kit::button(ui, None, "Instalar", p)`.
7. `techne/src/sc/library.rs` — `Library::ui` (`:69`), cabeçalho (`:96`): `primary_icon("Novo livro")` só com
   `books.is_empty()`; com estante cheia, `kit::button` e o primário é "Continuar
   escrevendo" (`:173`); no vazio, `:111` deixa de ser `kit::primary`.
8. `techne/src/sc/trilha_ui.rs:404` — `kit::danger("Remover")` → `danger_quiet`;
   "Concluir" (`:401`) fica como único preenchido.
9. `ateliet/src/panels.rs` — `empty_state` (`:1635-1637`): antes do laço,
   `kit::primary_icon(ui, icons::SQUARE_PEN, "Nova nota", p)`; "Ir para arquivo" e "Nota
   de hoje" continuam `Row`.

## 6. prova sugerida

- **contagem por captura:** `anima` com hover no cartão não selecionado, hub do techne com
  "continuar", cinema com a aba Fila, ateliet vazio e catálogo de temas — no máximo 1 botão
  preenchido em cada captura.
- **contraste sem ui:** para `Appearance::default()` claro e escuro,
  `theme::contrast(p.accent_strong, p.bg) >= 4.5` e `contrast(texto, p.error) >= 4.5`.
- **teste de frame:** contador em `ctx.data_mut` dentro de `kit::primary`/`primary_icon`/
  `danger` e teste com `testutil::run_ui` (`techne/src/testutil.rs`) desenhando `hub_ui`,
  `ThemeBrowser::ui`, `render_queue` e `project_header`: `contador <= 1`.
- **regressão por grep:** `grep -rn "kit::primary(\|kit::primary_icon(\|kit::danger("
  techne/src ateliet/src --include=*.rs | grep -v kit.rs`, revisando funções com 2+.
- **aceite:** nenhuma tela visível com mais de um primário; não é zerar as 170 chamadas
  preenchidas, que estão espalhadas entre telas.
