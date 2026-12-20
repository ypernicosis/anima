# 02 · lei de fitts — o tamanho do alvo

> prescrição do vídeo: "faça alvos de cliques grandes". tradução honesta: o tempo para acertar um alvo cresce com a distância e encolhe com a largura. o que conta é a área que responde ao clique, não o desenho.

## 1. o que é

- **origem.** paul fitts (1954), *the information capacity of the human motor system in controlling the amplitude of movement* (journal of experimental psychology, 47(6), 381–391). fitts mediu o tempo de acerto em função da distância (D) e da tolerância (W) e descreveu o movimento como transferência de informação:

  `MT = a + b · ID`

- **índice de dificuldade.** fitts escreveu `ID = log2(2D/W)`. a formulação de shannon, adotada por macKenzie (1992) e pela ISO 9241-9, é `ID = log2(D/W + 1)` (bits), com D = amplitude do movimento e W = largura do alvo na direção do movimento (o menor lado, num retângulo). a ISO 9241-9:2000 (substituída pela ISO 9241-411:2012) padroniza a tarefa do círculo com alvos em volta e mede *throughput*: `TP = ID_e / MT` em bits/s, com `ID_e = log2(A_e/W_e + 1)` e `W_e = 4,133 · SD_x` (a largura efetiva cobra a precisão real, ~4% de erro).
- **mecanismo.** o custo cresce com o logaritmo de D/W: cada bit a mais custa mais ou menos o mesmo tempo (o `b` da reta). com o mouse, card, english & burr (1978) acharam inclinação da ordem de 0,10 s/bit. dobrar a largura de um alvo pequeno (de 20 para 40 px a D = 300 px: 4,00 → 3,09 bits) economiza quase 1 bit; 20 → 28 px rende 0,45 bit; 20 → 44 px rende 1,03 bit. o ganho é logarítmico — e por isso alvos minúsculos são desproporcionalmente caros.
- **ordem de grandeza** (D = 300 px, `ID = log2(D/W + 1)`):

  | W (px lógicos) | ID (bits) | leitura |
  |---|---|---|
  | 15 | 4,39 | alvo de 15 px de altura (ex.: M/S do arranjo) |
  | 20 | 4,00 | abaixo do piso wcag |
  | 24 | 3,75 | chão wcag AA |
  | 28 | 3,55 | piso da casa (= `interact_size.x` atual) |
  | 32 | 3,38 | padrão proposto para ícones |
  | 44 | 2,97 | wcag AAA / apple iOS |

- **alvo é hitbox.** o desenho pode ser um glifo de 12–16 px; o alvo é o retângulo que recebe `Sense::click()`, incluindo padding e, em formulários, o rótulo. um alvo encostado na borda da janela ainda ganha na direção perpendicular à borda (o cursor não precisa parar no meio do caminho) — rail lateral e barra de transporte na base exploram isso.

## 2. números e critérios práticos

| referência | alvo | o que vale |
|---|---|---|
| wcag 2.2 sc 2.5.8 (AA) | 24×24 px css | vale para qualquer ponteiro (mouse, trackpad, toque, caneta). exceção de espaçamento: o círculo de 24 px de diâmetro centrado num alvo pequeno não pode tocar outro alvo nem o círculo de outro alvo pequeno. ex.: 20×20 px com 4 px de vão passa; 19×15 px com 2 px de vão reprova (centros a 21 px). há ainda exceções de inline, controle equivalente, agente de usuário e essencial. |
| wcag 2.2 sc 2.5.5 (AAA) | 44×44 px css | sem exceção de espaçamento. |
| apple hig (botões; acessibilidade) | 44×44 pt de hit region | "como regra geral" para botões; a tabela de acessibilidade dá macOS: padrão 28×28 pt, mínimo 20×20 pt; iOS: padrão 44×44 pt, mínimo 28×28 pt. |
| material design 3 | 48×48 dp (toque) | ≈ 9 mm; o alvo inclui o padding (ícone de 24 dp dentro de 48 dp); 44×44 dp para ponteiro; 8 dp entre alvos. |
| egui nesta suíte | `interact_size = (28, 26)` em techne e ateliet (`techne/src/theme.rs:296`, `ateliet/src/theme.rs:273`); `button_padding = (10, 5)`, `item_spacing = (8, 6)` (`techne/src/theme.rs:294`–`295`) | coordenadas do egui são pontos lógicos (≈ px css); no macOS retina o backing é 2×, mas o alvo se mede em pontos lógicos. `Button` (e `menu_button`, que embrulha um `Button`), `checkbox` e `TextEdit` do egui 0.38 herdam `interact_size.y` como altura mínima (`egui-0.38.0/src/theme/default_style.rs:101`, `:180`, `:160`). o lançador não define `interact_size` (fica o padrão do egui, 40×20) e usa `button_padding = (12, 7)` (`crates/anima/src/main.rs:543`). |

**pisos da casa (proposta).** nenhum alvo clicável abaixo de **28×28 px lógicos**; ícones de barra e rail em **32×32**; botões com texto com **32–34 px de altura**; o primário único com **34–36 px**; linhas de lista com **≥ 30 px** e largura inteira; fechar e destrutivos ≥ 28 px e sempre afastados ≥ 6 px dos vizinhos. 24×24 é o chão legal (AA), não a meta.

**regra de bolso de espaçamento.** para alvo de lado s < 24 px, a wcag exige distância entre centros ≥ 24 px → vão ≥ 24 − s na mesma linha/coluna. entre 24 e 27 px, manter ≥ 6 px de vão (perto dos 8 dp do material). nunca encostar dois ícones de 20 px com 2 px de vão.

**como medir.**
1. estático: procurar os números no código — `icon_button_sized(..., side, ...)`, `allocate_exact_size(vec2(w, h), Sense::click())`, `min_size`, `ui.interact(...)`, alturas de `Row`, `menu_entry`, `toggle`. cada ocorrência é um alvo candidato; anotar o menor dos dois lados.
2. dinâmico: teste com `egui::__run_test_ui` (egui 0.38, `lib.rs:683`) medindo `response.rect.width()/height()` dos primitivos do kit. é a prova que não envelhece.
3. screenshot: `ATELIET_SCREENSHOT=...` (techne e ateliet) e `ANIMA_SCREENSHOT=...` (lançador, `crates/anima/src/main.rs:825`) geram png; recortar 1:1 e medir em pontos lógicos, não em pixels da retina.
4. por tarefa: nos 3–5 caminhos mais usados (abrir o cofre, tocar, trocar de ferramenta, fechar painel, mutar faixa), calcular `ID = log2(D/W + 1)` com D = deslocamento típico do cursor e W = menor lado da hitbox; comparar antes/depois.

## 3. regras de aplicação (egui desktop)

1. **hitbox ≠ desenho.** separe o retângulo do clique do glifo: `let (rect, r) = ui.allocate_exact_size(vec2(HIT, HIT), Sense::click());` e pinte o ícone com `icon_font(14–16)` no centro. subir o alvo não exige engrossar traço nem mudar o espaçamento visual.
2. **um piso só, num só lugar.** `pub const HIT: f32 = 32.0; pub const HIT_MIN: f32 = 28.0;` em `theme.rs`, usados por `icon_button`, `icon_button_sized` (`side.max(HIT_MIN)`), `toggle`, `chip`, `segmented`, `menu_entry`. nada de `20.0`/`22.0`/`24.0` espalhado por estúdio.
3. **expandir hitbox sem mudar o desenho.** quando o espaço é fixo (trilho, barra), `ui.interact(rect.expand2(vec2(4.0, 4.0)), id, Sense::click())` em vez de aumentar o `allocate_exact_size`. em alvos adjacentes, a expansão não pode invadir o vizinho: no egui o clique fica com o widget criado por último, então a ordem importa.
4. **linha inteira clicável.** listas, árvores, resultados e menus: `Sense::click()` no retângulo todo (como `studio_row`, `work_row`, `continue_band`). ações secundárias (tirar, X, olho) em alvos próprios ≥ 28 px, sempre visíveis ou reveladas sem deslocar a linha; nunca aninhar um alvo de 16 px no canto de uma linha clicável sem tratar a precedência.
5. **espaçamento entre alvos.** `item_spacing` ≥ 6 px na horizontal e ≥ 8 px na vertical em barras de ícones; grupos separados por 8–12 px. não compensar alvo pequeno com aperto: 19×15 com 2 px de vão reprova na wcag e é o pior caso de fitts.
6. **formulário: o rótulo é alvo.** em `kit::setting`, clicar na linha inteira alterna o controle; `toggle` desenha o trilho de 34×20 mas o `interact` tem ≥ 40×28 (ou a linha toda). `checkbox` nativo do egui é pequeno: herda `interact_size.y` (26 px hoje), mas a caixa desenhada é ~14 px — usar o `toggle` da casa com rótulo clicável.
7. **primário maior, destrutivo afastado.** o botão primário da tela com 34–36 px de altura e padding horizontal ≥ 14 px; ações destrutivas ("excluir a obra", "tirar") com ≥ 32 px de altura e separadas dos vizinhos. o alvo maior comunica hierarquia e perdoa o erro.
8. **aproveitar as bordas.** alvos frequentes encostados na borda (rail lateral, transporte na base, cantos) ganham na direção perpendicular à borda. manter o transporte colado à base e o rail colado à esquerda.

## 4. como o anima/ateliet/techne estão hoje

o que já está certo (referências a preservar): `studio_row` (72 px de altura, largura toda, `techne/src/studios/home.rs:235`), `continue_band` (58 px, `home.rs:355`), `work_row` (66 px, `home.rs:1280`), o arrasto de painel pelo cabeçalho inteiro (`ateliet/src/app.rs:2928`), o cartão de modo inteiro clicável (`crates/anima/src/main.rs:1289`–`1291`) e as abas `kit::tabs` (38 px de altura, `techne/src/kit.rs:152`).

já o restante da suíte foi desenhado no limite ou abaixo dele:

| local (`arquivo:linha`) | alvo | tamanho (px lógicos) | veredito |
|---|---|---|---|
| `techne/src/kit.rs:29` (= `ateliet/src/kit.rs:29`) | `icon_button` padrão | 28×28 | no piso; abaixo do padrão 32 |
| `techne/src/kit.rs:53`, `:62`, `:70` | `primary`, `danger`, `primary_icon` | altura 30 | baixo para a ação principal |
| `techne/src/kit.rs:84` (ateliet `:84`) | `button` secundário | altura 28 (30 no ateliet) | no piso |
| `techne/src/kit.rs:94` (ateliet `:94`) | `quiet` ("notas", "baixar", "excluir a obra") | altura mínima 26 (`interact_size.y`), sem largura mínima | abaixo de 28 |
| `techne/src/kit.rs:308` (ateliet `:230`) | `toggle` | 34×20, só o trilho clica | abaixo de 24 na altura; rótulo não clica |
| `techne/src/kit.rs:367` / `:424` / `:448` / `:206` | `segmented` / `chip` / `menu_entry` / `Row` | 26 / 26 / 28 / 28 de altura | 26 abaixo de 28; resto no piso |
| `techne/src/studios/chrome.rs:72` (`:69`) | `tool_rail` | 26×26, vão vertical 3 | passa AA (26 ≥ 24), abaixo do piso 28 |
| `techne/src/studios/chrome.rs:112`–`120` | `eye` (olho de camada) | 20×20 | abaixo de 24 |
| `techne/src/studios/chrome.rs:23`–`26` e `:218` | `menu` do topo e `workspace_menu` | `menu_button` com `interact_size.y` 26 | abaixo de 28 |
| `techne/src/studios/home.rs:910`–`911` e `:920`–`921` | "abrir" e "usar atual" no pipeline | 42×20 e ~56×20 | abaixo de 24 na altura |
| `techne/src/studios/home.rs:972`–`973` (`:971`, `:949`, `:955`–`956`) | "tirar" produto | 56×28, só existe com `row.hovered()`; a linha é `Sense::hover` e só o título de 212×40 abre | alvo some e renasce longe; linha quase toda morta |
| `ateliet/src/app.rs:2924`–`2927` | fechar painel | 24×24 | no chão AA, abaixo de 28 |
| `ateliet/src/panels.rs:1295`–`1296` (`:1244`) | fechar aba | 20×20 dentro de aba de 32 | abaixo de 24 |
| `techne/src/studios/dock.rs:26` | `TAB_H` das abas do dock | 26 de altura | abaixo de 28 |
| `techne/src/studios/audio.rs:1974`–`1992` | ímã, marcador, undo, redo | 28×28 | no piso |
| `techne/src/studios/audio.rs:1977`, `:1981`, `:2072` | chips click, loop, seguir | 26 de altura | abaixo de 28 |
| `techne/src/studios/audio/arrange.rs:217`–`218` (`:216`) | M / S da faixa | 19×15, vão de 2 px | pior caso: reprova 2.5.8 (24 px e círculo) |
| `techne/src/studios/audio.rs:1489` | checkbox "normalizar" | nativo: caixa ~14, linha 26 | abaixo de 28 |
| `techne/src/studios/audio/beat_ui.rs:52` | passos do beat | 24×24 | no chão AA |
| `techne/src/studios/cinema.rs:3759` | `text_tab` (workspaces) | 22 de altura | abaixo de 24 |
| `techne/src/studios/cinema.rs:4300`–`4322`, `:4338`–`4346` | ferramentas, ímã, baixar vídeo | 24×24 | no chão AA |
| `techne/src/studios/cinema.rs:4372`–`4379` | "+" do projeto | 20×20 | abaixo de 24 |
| `techne/src/studios/cinema.rs:4552`–`4618` (`:4551`, `:4628`) | transporte (5 botões) e slider | 24×24 com vão 2; slider 18 de altura | no chão AA, denso |
| `techne/src/studios/cinema.rs:4658`–`4686` (`:4657`) | zoom − / + | 20×20, vão 3 | abaixo de 24 |
| `techne/src/studios/cinema.rs:4695`–`4706` | chips seguro, régua, proxy | 26 de altura | abaixo de 28 |
| `techne/src/studios/cinema.rs:2523`–`2531`, `:2553`–`2561` | cronômetro e chave | 18×18 | abaixo de 24 |
| `techne/src/studios/cinema.rs:5729`–`5731`, `:5828`–`5830` | linha de efeito / preset nomeado | 24 / 22 de altura | 22 abaixo de 24 |
| `techne/src/studios/cinema.rs:5787`–`5795`, `:5860`–`5863` | X de efeito / X de preset | 18×18 / 16×16 | abaixo de 24 |
| `techne/src/studios/cinema.rs:6307`, `:6362`–`6366` | linha de camada / olho | 22 de altura / 18×18 | abaixo de 24 |
| `techne/src/studios/cinema.rs:6073`–`6150` | subir, descer, duplicar, apagar, zoom | 22×22 | abaixo de 24 |
| `crates/anima/src/main.rs:1614`–`1618` | "manter aberto" | caixa 11×11; hit ~22 de altura | abaixo de 24; caixa minúscula |
| `crates/anima/src/main.rs:1541`–`1545` | chips de cofre recente | 28 de altura | no piso |
| `crates/anima/src/main.rs:1231`–`1234`, `:1255`–`1256` | tema / atualizar | texto + 6 px de folga → ~25–26 de altura | abaixo de 28 |
| `crates/anima/src/main.rs:1406`–`1409` | "abrir ↵" no cartão | altura 28 | no piso |

resumo honesto: o núcleo da casa (linhas, abas, menus) fica entre 26 e 30 px; os estúdios densos (cinema, áudio, chrome) descem para 18–24 px. um ponto reprova a wcag AA com folga — o par M/S do arranjo (19×15, vão 2 px, centros a 21 px). vários outros ficam abaixo de 24 px (18–22 px) e só passariam pela exceção de espaçamento, que exige vão ≥ 4 px em volta e que o desenho denso não garante; e a maior parte do kit fica abaixo do piso de 28 px da casa.

## 5. mudanças propostas (executável nesta rodada)

**a. base compartilhada — `techne/src/theme.rs` e `ateliet/src/theme.rs`, depois `kit.rs` dos dois (são gêmeos)**
- `theme.rs`: `interact_size` (28, 26) → (32, 30) (`techne/src/theme.rs:296`, `ateliet/src/theme.rs:273`); constantes `pub const HIT: f32 = 32.0; pub const HIT_MIN: f32 = 28.0;`.
- `kit::icon_button` (29): 28 → `HIT`; glifo 16 fica. `icon_button_sized` (33): `let side = side.max(HIT_MIN);`.
- `kit::primary` (53), `primary_icon` (70), `danger` (62): `min_size y` 30 → 34. `kit::button` (84): 28/30 → 32. `kit::quiet` (94): `.min_size(vec2(0.0, HIT_MIN))`.
- `kit::toggle` (308; ateliet 230): alocar 40×28, desenhar o trilho 34×20 centralizado — hit maior, desenho idêntico.
- `kit::segmented` (367) e `kit::chip` (424): altura 26 → 28; `kit::menu_entry` (448): 28 → 30; `Row::new` (206): 28 → 30. `segmented_width`/`chip_width` não mudam (só altura).
- `kit::search_field` (296): `inner_margin` vertical 4 → 7.

**b. `techne/src/studios/chrome.rs`** — `tool_rail` (72): `26.0, 15.0` → `32.0, 16.0`; `item_spacing.y` (69) 3 → 4. `eye` (112–120): `20.0, 12.0` → `28.0, 13.0`. `menu` e `workspace_menu` sobem para 30 px sozinhos pelo novo `interact_size`.

**c. `techne/src/studios/home.rs`** — pipeline "abrir" (910–911): 42×20 → 52×28; "usar atual" (920–921): largura ~56 → 68 e altura 28. Linha de produto (947–983): `Sense::click()` na linha toda abrindo o produto (elimina o `title_rect` de 212 px, 955–956); "tirar" 56×28 → 64×32 e sempre desenhado em `p.faint` (fora do `if row.hovered()`, 971).

**d. `ateliet`** — `app.rs` `pane_head` (2924–2927): fechar 24×24 → 28×28 (centro em `rect.right() - 20.0`). `panels.rs`: abas (1244) 32 → 34; fechar aba (1295–1296) 20×20 → 28×28 (centro em `rect.right() - 18.0`, truncamento 58/42 → 66/50 em 1288). **atenção:** o rail tem 48 px quando aberto com margens de 10 (`panels.rs:182`–`183`), sobram 28 — subir para 52 px (ou margem 8) antes de o `icon_button` virar 32.

**e. `techne/src/studios/audio.rs` + `audio/arrange.rs` + `audio/beat_ui.rs`** — `project_bar`/`transport_bar` (1929–2077) sobem junto com o kit; `ComboBox` do snap (1963) 58 → 72 de largura. `arrange.rs` M/S (216–218): 28×22, `x` em 79 e 113 (vão 6). `beat_ui.rs` passos (52): 24×24 → 28×28 com vão 4 (16 colunas = 508 px).

**f. `techne/src/studios/cinema.rs`** — `text_tab` (3759): 22 → 28 (padding 16 → 20 em 3758). Ferramentas (4300–4313), ímã (4314–4322) e baixar (4338–4346): 24 → 32; "+" do projeto (4372–4379): 20 → 28; barra do visualizador (`exact_size(28.0)`, 4538) → 32. Transporte (4552–4618): 24 → 30, vão 2 → 4 (4551); slider (4628) 18 → 22. `viewer_bar` (4658–4686): 20 → 28, vão 3 → 6 (4657). `stopwatch` (2523–2531) e `key_toggle` (2553–2561): 18 → 24 (28 se a coluna permitir). Efeitos: linha (5729–5731) 24 → 28, X (5787–5795) 18 → 24, preset (5828–5830) 22 → 28, X (5860–5863) 16 → 24 (contador recua de 24 para 32 em 5844). Timeline: barra (6073–6150) 22 → 28; `row_h` (6307) 22 → 28; olho (6362–6366) 18 → 24 (ou 28×28 criado depois do `row_resp`).

**g. lançador — `crates/anima/src/main.rs`** — `apply_style` (543): acrescentar `style.spacing.interact_size = Vec2::new(36.0, 30.0)`. `header`: hit do tema (1231–1236) e do "atualizar" (1255–1258) → `expand2(Vec2::new(10.0, 9.0))` (~30 px de altura). `footer` "manter aberto" (1615–1618): hit com altura 32 (`y - 12.0` a `y + 20.0`) e largura da caixa ao fim do rótulo + 4. `recent` (1545): chips 28 → 32 de altura. `vault_panel`: "escolher…" (1481–1484) 90×30 → 96×32 e "revelar" (1499–1502) 74×30 → 80×32. `card` (1406–1409): botão "abrir ↵" 28 → 32 de altura.

**ordem.** 1) `theme.rs` + `kit.rs` + rail do ateliet (mexe em centenas de chamadas de uma vez); 2) M/S do arranjo, fechar painel/aba, "manter aberto"; 3) cinema e áudio densos; 4) lançador e home. não fazer tudo sem olhar: `icon_button` 28 → 32 alarga trilhos e barras e pode estourar larguras fixas (o rail de 48 do ateliet é o caso conhecido; `TAB_H` do dock, 26, também precisa subir para 30).

## 6. prova sugerida

1. **constantes + teste em `theme.rs`** (techne e ateliet): `pub const HIT: f32 = 32.0; pub const HIT_MIN: f32 = 28.0;` com `#[test] fn alvos_respeitam_o_piso() { assert!(HIT_MIN >= 28.0 && HIT >= HIT_MIN); }`.
2. **teste de layout dos primitivos** em `techne/src/kit.rs` (`#[cfg(test)]`), com `egui::__run_test_ui` (egui 0.38, `lib.rs:683`; usa fontes vazias, então mede retângulo, não texto):
   ```rust
   #[test]
   fn primitivos_tem_alvo_minimo() {
       let p = crate::theme::Palette::new(&crate::config::Appearance::default());
       egui::__run_test_ui(|ui| {
           let r = icon_button(ui, crate::icons::X, "fechar", false, p);
           assert!(r.rect.width() >= 28.0 && r.rect.height() >= 28.0);
           let mut on = false;
           let t = toggle(ui, &mut on, p);
           assert!(t.rect.height() >= 28.0);
           let c = chip(ui, Some(crate::icons::CIRCLE_DOT), "loop", false, p);
           assert!(c.rect.height() >= 28.0);
       });
   }
   ```
3. **varredura estática**: `rg -n "icon_button_sized\(|Sense::click" techne/src ateliet/src crates/anima/src` e conferir que nenhum literal de lado é < 28 fora das exceções documentadas (alvos inline, sliders, diagramas).
4. **screenshots antes/depois** com `ATELIET_SCREENSHOT` (techne/ateliet) e `ANIMA_SCREENSHOT` (lançador): hub do techne, cinema (transporte + timeline), arranjo do áudio (M/S), rail do ateliet, rodapé "manter aberto" do lançador. recortar 1:1 e medir em pontos lógicos.
5. **conta de fitts no antes/depois**: M/S com W 15 → 22 px e D = 300 px: ID 4,39 → 3,87 bits (−0,52 bit); olho da timeline com W 18 → 24 px e D = 400 px: ID 4,54 → 4,14 bits (−0,39 bit). conferir com `log2(D/W + 1)` numa linha de planilha ou num teste.
