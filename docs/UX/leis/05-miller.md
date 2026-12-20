# 05 — lei de miller

> "divida o conteúdo em blocos." a lei trata do que cabe na memória de trabalho; aqui, origem, números e a auditoria do lançador, do ateliet e do techne, com citações do código de hoje.

## 1. o que é

**definição.** a memória de trabalho segura poucas unidades com sentido (chunks) de uma vez. Miller (1956) resumiu o limite como "sete, mais
ou menos dois"; a pesquisa posterior puxou o número para cerca de quatro, e a faixa de trabalho da casa é 3–5 itens por bloco.

**origem.** George A. Miller, "the magical number seven, plus or minus two: some limits on our capacity for processing information",
*Psychological Review* 63(2), 1956, pp. 81–97: "my problem is that i have been persecuted by an integer" ... "i suspect that it is only a
pernicious, pythagorean coincidence". Miller separa o julgamento absoluto (limitado por bits) da memória imediata (limitada pelo número de
chunks, não de bits).

**mecanismo.** com a memória cheia, resta recodificar. nas palavras de Miller (seção *recoding*): "group the input events, apply a new name to
the group, and then remember the new name rather than the original input events". chunking é dar nome ao grupo e operar o nome (o experimento
de Smith lembra 18 dígitos binários recodificados em 6 octais). na interface, o rótulo do grupo é o que o usuário carrega; os itens ficam na
tela.

**nuances modernas.**
- Cowan (2001, *Behavioral and Brain Sciences* 24(1), 87–114) propõe cerca de 4 chunks; Cowan (2010) fala em 3 a 5 itens significativos em
  adultos jovens.
- o limite vale para recordar, não para reconhecer: uma lista visível se resolve pelo olho. por isso a NN/g (Nielsen, 2009) diz que limitar
  menus a 7 itens é equívoco — "it's fine to have longer menus (if needed), because users don't have to memorize the full list of menu items".
- a lei não prescreve "sete linhas em todo lugar": condena excesso no que se segura (números, atalhos, estado entre telas) e falta de grupo
  nomeado no que se varre (listas, paletas, menus).

## 2. números e critérios práticos

critérios da casa, derivados da literatura e calibráveis por medição.

| superfície | critério | base |
| --- | --- | --- |
| bloco / grupo | 3–5 itens; teto 7 com rótulos curtos e familiares | Cowan 3–5; Miller como teto |
| menu contextual | 2–5 por bloco, ≤7 no total; destrutivo em bloco próprio | reconhecimento |
| paleta | base grande; vazia, ≤3 blocos de ≤5 itens; filtrada, ≤20 visíveis com contagem | busca é reconhecimento |
| lista longa | plana até 5–7; 8–20 agrupar com cabeçalho e contagem; >20 filtrar e paginar de 10 em 10 | chunking por nome |
| recentes e datas | 5 visíveis (faixa 3–7) agrupados por hoje / ontem / esta semana / antes; relativa primeiro, absoluta no hover | data agrupa |
| contagens | até 4 dígitos: exato com separador (1.234); ≥10.000: abreviar (12,4 mil) no rótulo, exato no hover; ≤3 números por linha de status | dígitos soltos viram um chunk só |
| rodapé de atalhos | 1–2 blocos, ≤5 atalhos no total (alvo 3) | cada atalho é um item a segurar |

**como medir.**
- contar chunks, não itens: quantos blocos separados e nomeados existem na tela?
- itens visíveis sem rolagem = altura da área ÷ altura da linha (+ cabeçalhos): 380 ÷ 32 ≈ 11 linhas; 380 ÷ 36 ≈ 10.
- contar entradas por grupo no código (`COMMANDS` × `group()`): meta ≤7, ideal ≤5; contar algarismos sem separador (≥1.000 falha) e números
  por linha de status.
- teste dos 5 segundos: mostrar a tela por 5 s, fechar, pedir para nomear os blocos (não os itens); passa quem nomeia 3–5.
- teste de transição: uma tarefa que leve um número de uma tela a outra; se precisar decorar, o bloco está grande.

## 3. regras de aplicação (egui desktop)

1. **dê nome ao bloco na tela.** `kit::section` / `kit::eyebrow`, com a contagem no cabeçalho ("produtos · 12"); o nome é o chunk que fica.
2. **limite o primeiro quadro a 5–7 linhas por bloco.** o resto vive atrás de "ver mais · N", que expande no lugar e lembra o estado; rolagem
   não desculpa lista ilimitada.
3. **junte variantes do mesmo comando.** quatro alinhamentos são um seletor de 4 chips (1 linha), não 4 linhas de menu.
4. **paleta:** busca por texto; resultado agrupado por seção, cabeçalho só quando o grupo muda; estado vazio com ≤3 blocos de ≤5 itens; nunca
   truncar em silêncio ("mostrando 60 de N").
5. **números:** separador de milhar, unidade ao lado, ≤3 por linha de status; um número primário, o resto em hover ou painel.
6. **rodapé:** ≤5 atalhos em 2 blocos (modos | ações), em keycaps, só o que funciona na tela; o resto vai para a paleta.
7. **semântica antes de contagem:** o corte é por bloco nomeado (texto, templater, navegar, dividir), não por fatiar a lista em pedaços
   iguais.

## 4. como o anima, o ateliet e o techne estão hoje

**o que já está certo (corrigido durante esta rodada).** o rodapé do launcher já sai em 2 blocos, `1 ateliet · 2 techne` e `enter abrir · t tema · esc sair`, com `v{} · rust · local-first` no cabeçalho (`main.rs:1774`, `:2092-2095`); o
estado vazio da paleta do ateliet mostra 7 comandos fixos (`PINNED`, `ateliet/src/commands.rs:129-137`) e `mais N — digite para filtrar` (`:814`) em vez de 56; o modal de atualização ganhou barra, resumo e
"ocultar detalhes técnicos" (`main.rs:981-1014`, `:1528-1539`); o hub do techne mantém 3 dicas (`home.rs:226-233`); o menu de arquivo do ateliet usa `menu_sep` em 3 blocos (`panels.rs:762-792`).
caminhos curtos: `main.rs` = `crates/anima/src/main.rs`, `home.rs` = `techne/src/studios/home.rs`, `panels.rs` = `ateliet/src/panels.rs`.

**snapshot.** linhas conferidas em 20/12/2026, 18h14. `main.rs`, os dois `kit.rs`, `ateliet/src/commands.rs` e `home.rs` estavam em edição concorrente durante a auditoria; se o número
andar, vale a função/constante citada ao lado.

**achados** (o que continua aberto no snapshot):

1. **recentes do launcher: guarda 5, mostra 4, esconde o resto.** `Config::remember` em `crates/anima-core/src/lib.rs:613` faz `self.vaults.truncate(5)`; `Anima::recent` (`main.rs:2002`) faz `.take(4)` (`:2009`); se o chip não cabe, `main.rs:2028-2030` dá `break`
   calado. arquivos: `RECENT_FILES_MAX = 8` (`lib.rs:440`, dedupe por caminho+e modo em `:631`), mas o cartão mostra 1 `"continuar: …"` (`main.rs:1875`, `:2309`).
2. **recentes nos editores: 30 guardados, 30 despejados na paleta de arquivos.** `ateliet/src/app.rs:716` e `techne/src/app.rs:648` fazem `self.recent.truncate(30)`; na paleta de arquivos vazia os 30 viram
   linhas cruas sem rótulo "recentes" (`ateliet/src/commands.rs:658-663`, e `show_groups` só vale para comandos em `:733`; `techne/src/commands.rs:641-645`): ~11 visíveis no ateliet (32 px, `:752`, em 380 px, `:732`), ~10
   no techne (36 px, `:708`, em 380 px, `:704`). o estado vazio do ateliet usa outro número, `take(6)` (`panels.rs:1656`).
3. **paleta do techne: 66 comandos numa lista plana.** `COMMANDS` tem 66 entradas (`techne/src/commands.rs:88-155`); `items` é `Vec` de tuplas sem grupo (`:607`), ordenada pelo título
   inteiro quando vazia (`:629-630`), e cortada em 60 (`:664`). "Scriptorium:" (15 comandos) só fica mais claro (`:723-727`), não vira seção; o rodapé fixo diz
   `"↵  abrir"` (`:772`) mesmo para executar ou inserir; `default_shortcut` (`:615`) ignora `app.hotkeys` (o ateliet consulta em `ateliet/src/commands.rs:602-607`).
4. **paleta do ateliet: na busca o cabeçalho ainda repete, e o corte em 60 é mudo.** com consulta, `sort_by` ordena por score (`ateliet/src/commands.rs:681-686`) e o cabeçalho sai
   sempre que `last_group` muda (`:741`), porque `flat_commands` só é verdadeiro com a consulta vazia (`:692`); itens do mesmo grupo voltam intercalados e o rótulo
   reaparece. `items.truncate(60)` (`:691`) corta sem avisar quantos ficaram de fora.
5. **hub do techne: obras sem corte, sem data e misturadas.** `home.rs:665-666` ordena todas por `updated`, e `:687-701` desenha todas dentro de `kit::group` com o título "obras em
   montagem" (`:689`), inclusive as prontas; data nenhuma aparece. a barra de status (`:553-558`) e o resumo (`:711`) mostram contagens cruas, sem separador
   de milhar.
6. **obra aberta e "enviar para obra": listas sem teto.** os produtos são uma linha de 40 px por asset, todas desenhadas (`home.rs:966-1004`); "enviar para
   obra" já ordena por `updated` (`:1218-1219`), mas oferece todas as obras como rádios (`:1245-1253`), sem busca nem teto.
7. **contagens sem o mesmo padrão.** o techne mostra cru `"5 estúdios · {products} produtos · {} obras"` (`home.rs:549`) e `"{} notas do ateliet · {} produtos techne · {} mídias"` (`:711`); no ateliet, caracteres e palavras usam `fmt_n` com ponto de milhar
   (`panels.rs:1561`, `:1620-1621`), mas `backlinks` sai cru (`:1619`).
8. **kits: separador sem rótulo, nenhum "ver mais" pronto.** os dois `kit.rs` têm `menu_sep` (`ateliet/src/kit.rs:498`, `techne/src/kit.rs:610`) e ganharam `group`/`progress`/`done_row`, mas não têm rótulo de bloco
   de menu nem lista com teto; o menu de arquivo do ateliet chega a 8–10 ações separadas só por fios (`panels.rs:762-792`); `Row::trailing` corta em 50% da largura (`ateliet/src/kit.rs:290`,
   `techne/src/kit.rs:373`).
9. **detalhe do log de atualização e `--history` ainda sem blocos.** o resumo por passo já existe (`progress_label` `main.rs:917`, `short_status` `:939`) e o detalhe fica atrás de "ocultar
   detalhes técnicos" (`:1018`), mas quando aberto ainda é `log.join("\n")` (`:1002`) com até 2000 linhas (`UPDATE_LOG_MAX`, `:862`), sem separação por passo; `anima --history` imprime as pilhas
   inteiras em `describe` (`crates/anima-core/src/history.rs:151-157`).

## 5. mudanças propostas (executáveis nesta rodada)

1. **`crates/anima-core/src/lib.rs` (`Config::remember`, `RECENT_FILES_MAX`) + `Anima::recent` (`main.rs`).** `RECENT_VAULTS_MAX = 4` e `RECENT_FILES_MAX = 6`; `remember` usa `self.vaults.truncate(RECENT_VAULTS_MAX)`; `Anima::recent` usa `.take(RECENT_VAULTS_MAX)` (some o 5º invisível); se o chip não couber, chip `+N` com os nomes no
   hover em vez do `break`; no cartão, `+N recentes` com os até 5 outros arquivos do par (modo, vault) no hover (`Config::recent_files`, `lib.rs:644`).
2. **paleta de arquivos (`ateliet/src/commands.rs:658-663`, `techne/src/commands.rs:641-645`) e busca do ateliet (`:679-692`, `:741`).** nos dois: `app.recent.iter().take(5)` sob um rótulo "recentes" + "digite para buscar em todas as
   notas"; a lista de 30 (`ateliet/src/app.rs:716`, `techne/src/app.rs:648`) vira só armazenamento (ou 12). no ateliet, com consulta: ou ordenar por seção (todas as entradas de um grupo
   juntas, melhor score primeiro) ou trocar o cabeçalho por `"{n} resultados"`; se `items.len() == 60`, linha "mostrando 60 · refine a busca" acima do rodapé.
3. **`techne/src/commands.rs` — `show_palette` (`:605-801`).** portar o que o ateliet já ganhou: `PINNED` com 7 comandos (`ateliet/src/commands.rs:129-137`) e `"mais N — digite para filtrar"` no estado vazio; `Group`, `group()` e `command_title()` (`ateliet/src/commands.rs:169-208`, `:580-584`) com
   cabeçalho de seção na navegação. trocar a lista fixa de `:772` por hints por `pal.kind` como `ateliet/src/commands.rs:822-835`; consultar `app.hotkeys` antes do `default_shortcut` (`:615`).
4. **`techne/src/studios/home.rs` — `hub_ui` (`:532-780`), `work_ui` (`:784-1108`), `studio_dialogs` (`:1110-1320`).** separar as obras em "em montagem" (com `missing` não vazio) e "prontas", cada bloco com cabeçalho e
   contagem; "prontas" mostra 3 e "em montagem" 7, com `quiet("ver todas · N")` alternando um `show_all_works` em `ui.memory`; `work_row` ganha data relativa (`hoje`, `ontem`, `há N dias`) a partir de
   `updated` em ms (`techne/core/src/techne.rs:232`). produtos (`:966`): `take(7)` + "ver todos · N"; "enviar para obra" (`:1245`): `take(5)` + campo de filtro quando `ordered.len() > 5`. contagens (`:549`,
   `:711`) via `kit::n(usize)`.
5. **`techne/src/kit.rs` + `ateliet/src/kit.rs` + `panels.rs:762-792`.** `menu_sep` ganha companheiro `menu_label(ui, "abrir", p)` (eyebrow de 10 px) e o menu de arquivo vira três blocos rotulados: "abrir" (3), "copiar e
   mostrar" (2–4), "organizar" (2). criar `show_more(ui, ocultos, aberto, p)` ("ver mais · N") para os itens 2, 3 e 4; criar `pub fn n(v: usize) -> String` nos dois kits com a regra de `fmt_n` (`ateliet/src/panels.rs:1561`) e usá-lo
   também em `backlinks` (`:1619`).
6. **`Anima::update_modal` (`main.rs`) + `describe` (`crates/anima-core/src/history.rs:142-160`).** o resumo já existe; agrupar o detalhe aberto por passo (cabeçalho de passo + `CollapsingHeader`, ≤7 linhas visíveis por passo,
   teto de 200 linhas + "copiar log") e `UPDATE_LOG_MAX` em 200. `describe`: totais no topo, 5 entradas do topo de cada pilha e `… +N anteriores`.

## 6. prova sugerida

- **testes puros (sem janela):**
  - `anima-core`: após 7 `remember`, `vaults.len() == RECENT_VAULTS_MAX` (4); após 10 `remember_file`, `recent_files.len() == RECENT_FILES_MAX` (6); `n(999) == "999"`, `n(1_234) == "1.234"`.
  - `ateliet/src/commands.rs`: `estado_vazio_mostra_no_maximo_sete` (`PINNED.len() <= 7`, `more_hidden == 49` sem templates); `busca_nao_repete_cabecalho` monta itens com score e confere grupos contíguos ou `"{n} resultados"`; `recentes_da_paleta_no_maximo_cinco`.
  - `techne/src/commands.rs`: `todo_comando_tem_grupo`, `grupo_tem_no_maximo_sete`, `estado_vazio_mostra_no_maximo_sete`.
  - `techne/src/studios/home.rs`: `split_works(&[Work])` com 12 obras (9 em montagem, 3 prontas): tetos 7 e 3 e ordem por `updated`; `relative_day(now_ms, then_ms)` para hoje, ontem e há 3 dias; `obras_visiveis_no_envio` (5 + filtro).
  - `techne/src/kit.rs`: `n(999) == "999"`, `n(1_234) == "1.234"` e ≥10.000 conforme a regra (abreviar no rótulo, exato no hover).
- **capturas antes/depois:** `ANIMA_SCREENSHOT` no launcher; `ATELIET_SCREENSHOT` (+ `_DELAY`) no ateliet e no techne, com a paleta de arquivos vazia e o hub com ≥12 obras, em `docs/UX/leis/evidencia/`.
- **teste dos 5 segundos** com 3–5 pessoas: abrir a paleta vazia, esperar 5 s, fechar e pedir para nomear os blocos vistos (não os itens);
  aceite: ≥3 de 5 nomeiam os mesmos blocos do código, com ≤5 itens cada.
- **tabela objetiva antes/depois:** itens por bloco na paleta (7 fixos no ateliet; 66 → 7 no techne), linhas visíveis no primeiro quadro da
  paleta de arquivos (30 → 5), itens no rodapé do launcher (7 → 5 atalhos em 2 blocos + 1 toggle), números crus na barra de status (2 no techne →
  0).
- **o que a prova não cobre:** memória de uso diário nem aprendizado dos atalhos; isso pede observação longitudinal, que a casa ainda não tem.
