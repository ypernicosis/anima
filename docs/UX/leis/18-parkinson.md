# 18 — lei de parkinson

> "reduza o tempo para completar uma tarefa." a prescrição do vídeo, em uma frase.
> o app não tem de ser rápido só no discurso: a tarefa tem de caber no tempo que ela merece.
> estudo + auditoria da suíte; nenhum código foi alterado nesta rodada. data: 2026-12-20.

## 1. o que é

**definição.** a lei de parkinson diz que o trabalho se expande até preencher o tempo disponível para terminá-lo. em ux, a leitura prática (laws of ux; maze) é: limite o tempo da tarefa ao que a pessoa espera que ela leve e reduza a duração real abaixo dessa expectativa. no desktop, o "tempo disponível" é o que a interface oferece: número de passos, número de teclas, espera até o primeiro quadro, espera entre a ação e a resposta.

**origem.** cyril northcote parkinson, historiador naval britânico, abriu com essa observação um ensaio satírico na *the economist* de 19 de novembro de 1955 ("it is a commonplace observation that work expands so as to fill the time available for its completion"), sobre a burocracia do almirantado crescendo enquanto a frota encolhia; virou livro em 1958. não é lei física nem resultado de laboratório: é uma observação sobre incentivos que a área de produto adotou como heurística. (não assisti ao vídeo; a prescrição da lei foi repassada pelo dono.)

**mecanismo na ui.** o mesmo mecanismo aparece de vários jeitos:
- **tempo da tarefa**: encurtar o caminho (menos passos, menos campos, menos confirmações).
- **espera artificial**: nenhuma pausa, contagem ou animação obrigatória antes de deixar trabalhar; transição longa é espera disfarçada.
- **atalhos**: uma tecla para o que se faz dez vezes por dia; a tecla certa dispara a ação, não só destaca o alvo.
- **defaults**: abrir já na última escolha, no último arquivo, no último estúdio; confirmar é mais rápido do que escolher.
- **autofocus**: o campo que apareceu para ser digitado já está focado; o que não foi pedido não rouba foco.
- **pré-aquecimento**: fontes, descoberta de binários, índice e listas começam cedo, em paralelo, e o primeiro quadro não espera por eles.
- **carregamento preguiçoso**: carregar o estúdio, a aba ou o painel que está visível e adiar o resto; custo de I/O proporcional ao que se usa, não ao que existe.
- **passos desnecessários**: wizard, tela de boas-vindas, "tem certeza?" e menu que só podia ser um atalho.

**o que a lei não pede.** não pede apressar quem escreve, desenha ou edita, nem cronômetro ansioso na cara de quem cria. pede que o app não cobre tempo em troca de nada: começar tem de ser imediato e esperar tem de ser raro.

## 2. números e critérios práticos

régua de contagem da casa (a mesma de `techne/docs/UX.md`): 1 ação = 1 clique ou 1 tecla; digitação não entra na conta, exceto no fluxo de busca, onde ela é uma ação.

| fluxo | teto | como se mede |
| --- | --- | --- |
| abrir o último trabalho | ≤ 1 tecla | `enter` no lançador ou no hub; `anima --continue` na cli; 1 clique na faixa `continuar` |
| trocar de estúdio | ≤ 1 tecla | `1`..`5` no hub, no cromo do estúdio e nas notas; `1`/`2` no lançador |
| buscar e abrir | ≤ 3 ações | abrir paleta (1) + digitar (1) + enter (1) |
| espera artificial na ui | 0 | nenhum `thread::sleep` nem atraso fixo em caminho de ui; poll lento só em thread própria |
| startup | < 400 ms até janela útil | mediana de 5 aberturas; primeiro quadro pintado mostra conteúdo real ou esqueleto + "indexando…", nunca janela em branco |
| ação local (troca de estúdio/aba, abrir nota) | < 50 ms p95 | sem varredura de cofre nem probe de disco no thread de ui |
| varredura do cofre por quadro do hub | 0 | contador de chamadas a `vault::list` durante quadros parados |

como medir sem instrumentação nova: logar uma linha por transição com `Instant` (`[anima] primeiro quadro em X ms`, `[techne] troca de estúdio em X ms`, `[techne] list N arquivos em X ms`), rodar 5 vezes num cofre sintético grande (2.000 notas, 50 projetos) e anotar mediana e p95. para contagem de ações, extrair a decisão de tecla para uma função pura e testá-la.

## 3. regras de aplicação (desktop egui)

1. **toda tela de entrada tem um "continuar" de uma tecla**, visível como keycap; a última escolha é o default e não há wizard.
2. **atalho estrutural dispara a ação, não muda o destaque.** `1`/`2`/`1..5` abrem na hora; setas e `tab` só destacam. a tecla é mostrada no rodapé e no `--help`.
3. **foco é pedido uma vez, por id, quando o campo aparece por ação do usuário** (paleta, diálogo, busca, editor aberto pela paleta). pedir foco a cada quadro é muleta; roubar foco em restauração de sessão é bug.
4. **nada de espera artificial.** se o dado não está pronto, pinte o que já existe (cromo, faixa `continuar`, último snapshot) com um spinner discreto e um rótulo; nada de bloquear o primeiro quadro.
5. **varredura, índice, refresh e probe de disco não rodam no thread de ui.** vão para thread de fundo e voltam por canal; o desenho lê cache em memória e nunca chama `list`/`scan` por quadro.
6. **atalho de paleta não paga imposto por tecla**: listas abertas guardam títulos já normalizados; filtrar não aloca por item e por quadro.
7. **aquecer o que importa**: descoberta de binários, fontes e índice começam em paralelo ao primeiro quadro; o caminho rápido (binário irmão, último cofre) é síncrono e o lento é assíncrono.
8. **cada fluxo-chave tem teste de contagem e log de ms.** regressão de latência é bug como qualquer outro.

## 4. como a suíte está hoje

placar rápido (detalhe nos itens abaixo):

| critério | hoje | onde trava |
| --- | --- | --- |
| abrir o último trabalho ≤ 1 tecla | 1 tecla no lançador; 1 tecla no hub; 2 teclas do lançador até a obra no techne | o hub não retoma o último estúdio (`techne/src/main.rs:92`, `127`) |
| trocar de estúdio ≤ 1 tecla | cumpre no techne (hub, cromo e, após a mudança 6, notas); falha no lançador e no ateliet (4 de 5) | `crates/anima/src/main.rs:1691-1696`, `ateliet/src/commands.rs:148` |
| buscar e abrir ≤ 3 ações | cumpre (`⌘O`, digitar, `enter`) | custo por tecla cresce com o cofre |
| zero espera artificial na ui | cumpre (sem `sleep` na ui) | I/O síncrono no startup, no hub e na troca de estúdio |
| startup < 400 ms com feedback | não medido; risco no techne | `list` + `open_vault` + `Studio::new` antes do primeiro quadro |

**1. lançador: último trabalho em 1 tecla; trocar de modo custa 2.** `crates/anima/src/main.rs:805` já abre com `selected = config.last_mode`, e `main.rs:1700-1703` faz `enter` chamar `open` com esse modo, que retoma o último arquivo via `continue_file` (`main.rs:890-894`). mas `1`/`2` só trocam `self.selected` (`main.rs:1691-1696`): para ir de techne a ateliet são `1` + `enter`, embora o rodapé diga "1 ateliet 2 techne enter abrir" (`main.rs:1601`). os cofres recentes (4 chips, `main.rs:1526-1527`) só respondem a clique (`main.rs:1580-1584`).

**2. descoberta de apps no startup, síncrona e sem métrica.** `Anima::new` chama `discover` para os dois modos antes do primeiro quadro (`crates/anima/src/main.rs:811-812`); `discover` tenta env, binário irmão, três raízes (`~/Applications`, `/Applications`, `Programs`) e varre o `PATH` inteiro (`crates/anima-core/src/lib.rs:290-328`, `312-321`, `344-359`). no app único o irmão resolve barato; em dev, bundle antigo ou `PATH` longo, tudo isso é pago no arranque sem log de quanto custou. o caminho cli `--open` repete a descoberta e lança via `open -a` ou spawn (`main.rs:224-239`; `lib.rs:138-150`, `220-227`).

**3. techne sempre reabre o hub, e abrir o cofre é síncrono.** `techne/src/main.rs:92` fixa `let studio = true;` e `main.rs:127` chama `app.enter_studio()`, então o app não volta sozinho ao último estúdio: mostra o hub e exige `enter` (1 tecla, mas a mais depois do lançador). `App::new` chama `open_vault` no construtor (`techne/src/app.rs:376-378`), que lista o cofre (`app.rs:424`), reabre as abas da sessão (`app.rs:429-444`) e grava a sessão (`app.rs:481`) antes do primeiro quadro. `Studio::new` faz `st.refresh(root)` (`studios/mod.rs:266`), que dispara cinco refreshes (`mod.rs:324-330`): `vault::list` completo em visual (`studios/visual.rs:78-84`) e em audio (`studios/audio.rs:323-325`) e até 400 `probe`s de projeto em cinema (`studios/cinema.rs:318-326`). com `--studio`, `enter_studio_kind` repete `st.refresh` (`app.rs:2197`).

**4. o hub varre o cofre a cada quadro.** `techne/src/studios/home.rs:695-696` chama `vault_layout::scan(&root)` no meio do desenho, e `scan` é `for e in vault::list(root)` (`techne/core/src/vault_layout.rs:62-65`): varredura recursiva de disco por repaint (hover, tecla, spinner), além de `counts` e `last_files` percorrerem `v.files` a cada quadro (`home.rs:517-522`).

**5. trocar de estúdio é 1 tecla, mas o I/O é pago na hora.** os dígitos funcionam no hub (`home.rs:716-741`; "1–5 abrem direto" em `home.rs:650`) e no cromo de qualquer estúdio (`studios/mod.rs:658-699`), exceto no editor de modelo e com texto ou diálogo aberto. mas a troca chama `st.refresh(&root)` síncrono (`mod.rs:695`; `home.rs:759-761`), com as duas varreduras e os probes do item 3; e `st.recent.touch_studio(st.kind)` roda a cada quadro no cromo (`mod.rs:665`), não só na troca.

**6. ateliet → techne: só um dos cinco estúdios tem tecla direta.** `ateliet/src/commands.rs:148` dá `⌘⌥T` apenas a `Techne(Studio::Visual)`; o teste logo abaixo afirma isso (`commands.rs:830-831`: "only the visual has a direct key; the rest live in the palette"). os outros quatro custam `⌘P` + digitar + `enter` (`commands.rs:465-468`, `787`). no techne, `Cmd::Studio` é o toggle `⌘⇧E` (`techne/src/commands.rs:172`, `438-447`); em modo notas (`studio.is_none()`) os dígitos `1..5` não fazem nada, porque só o cromo do estúdio os consome (`studios/mod.rs:663`).

**7. paleta: foco ok, custo por tecla cresce com o cofre.** a paleta foca o campo (`ateliet/src/commands.rs:671`, `techne/src/commands.rs:696`), mas com `r.request_focus()` incondicional a cada quadro; o formulário do techne já usa a flag certa (`techne/src/form.rs:97-99`). em `Kind::Files`, cada quadro/tecla percorre `v.markdown_files()` inteiro e chama `fuzzy`, que recria `text.to_lowercase().chars().collect()` por item (`ateliet/src/commands.rs:608-615` e `525-545`; `techne/src/commands.rs:633-640` e `575-596`). o fluxo cabe no teto (3 ações); o que escapa é o tempo por tecla em cofre grande.

**8. foco automático: diálogos e paleta focam; o editor não.** `ateliet/src/panels.rs:1676` (diálogo), `panels.rs:795-798` (busca) e `techne/src/form.rs:97-99` pedem foco. mas o editor de notas só recebe foco quando há `PENDING_CURSOR` de template (`ateliet/src/app.rs:3265-3272`) ou `scroll_to` (`app.rs:3275-3281`; equivalente em `techne/src/app.rs:3170-3186`). abrir uma nota pela paleta, por link ou pelo arquivo do sistema deixa o editor sem foco: a primeira tecla digitada só vale depois de um clique.

**9. carregamento: índice tem feedback, lista não.** `Vault::open` chama `corevault::list(root)` de forma síncrona (`ateliet/src/vault.rs:52-54`, `techne/src/vault.rs:52-54`) antes de devolver; o índice é construído em thread com log de ms (`vault.rs:75-83`) e a barra de status mostra spinner "Indexando…" (`ateliet/src/panels.rs:1586-1588`, `techne/src/panels.rs:1532-1534`). entre o clique e o primeiro quadro não há estado nenhum: a janela espera o `list` + `open_vault`.

**10. não há sleep artificial na ui; os polls de fundo é que são lentos.** `thread::sleep` não aparece em caminho de ui; os casos estão em threads próprias: render do FL a cada 700 ms (`techne/src/studios/audio.rs:1027`), download do pinterest a cada 700 ms (`techne/core/src/pinterest.rs:231`); o `sleep` de 15 ms em `techne/src/studios/dev/code_terminal.rs:407` é helper de teste. o updater pede repaint a cada 300 ms enquanto verifica (`techne/src/update.rs:674-676`). resumo honesto: o problema do techne hoje não é espera artificial, é trabalho síncrono e repetido no thread de ui.

## 5. mudanças propostas (esta rodada)

1. **lançador: `1`/`2` abrem direto e `⌥1..4` troca de cofre.** em `crates/anima/src/main.rs::ui` (`1681-1707`), `n1`/`n2` passam a chamar `self.open(Mode::Ateliet, ctx)` / `self.open(Mode::Techne, ctx)` (como o hub em `home.rs:741`); `tab` e setas só destacam, `enter` abre o destacado. em `Anima::recent` (`1519-1587`), `⌥1..4` ativam o cofre da posição i. atualizar o rodapé (`main.rs:1601`) e o `print_help` (`main.rs:305`).
2. **descoberta fora do primeiro quadro.** em `Anima::new` (`crates/anima/src/main.rs:802-820`), resolver só o caminho barato (`bundled_binary`/env) e disparar `discover` dos dois modos numa `thread::spawn` com canal, no mesmo padrão de `start_update`/`poll_update` (`main.rs:931`, `1019-1024`); `Anima::ui` drena com `try_recv` e pede repaint curto enquanto falta resposta; `open()` mostra "procurando…" no toast se a tecla vier antes. logar `descoberta em X ms`.
3. **tirar a varredura do quadro do hub.** em `techne/src/studios/home.rs::hub_ui` (`695-698`), apagar `vault_layout::scan(&root)`; criar `vault_layout::summarize(files: &[Entry])` em `techne/core/src/vault_layout.rs` (deriva de `v.files` em memória; `scan` continua para cli e testes). `counts` e `last_files` (`home.rs:517-522`) saem do quadro e viram cache de `Studio`, invalidado quando `v.files` muda (`refresh`/`poll_changes`).
4. **troca de estúdio sem bloquear.** em `techne/src/studios/mod.rs`, trocar `refresh` (`324-330`) por `refresh_kind(kind, root)` que recarrega só o estúdio destino; chamá-lo em thread com canal (`mod.rs:695`, `home.rs:759-761`, `app.rs:2197`) e drenar no início do quadro, pintando o estúdio na hora com a lista anterior até chegar a nova. `touch_studio` (`mod.rs:665`) só quando `kind` muda. `cinema::refresh` (`studios/cinema.rs:318-326`) deixa os `probe`s fora do caminho da troca (sob demanda na lista). em `app.rs:2190-2227` e `techne/src/main.rs:126-139`, criar o `Studio` uma vez e não repetir refresh no boot; `--studio k` não refresca o home. adicionar `--continue` no `techne` (`main.rs:88-94`): `Recent::load(root)` + `last()`/`work` abre direto o último trabalho ou estúdio, e o lançador passa `--continue` quando abre o techne sem arquivo.
5. **foco no editor e foco pedido uma vez.** em `ateliet/src/app.rs::open` (`626`) e `techne/src/app.rs::open` (`532`), marcar `tab.focus_pending = true` quando a nota foi aberta por paleta, link, `⌘O`, `--continue` ou arquivo do sistema; no bloco `Mode::Edit` (`ateliet/src/app.rs:3262-3274`, `techne/src/app.rs:3167-3179`), consumir a flag chamando `m.request_focus(id)` uma vez. restauração de sessão (`open_vault`, `429-444`) e split não marcam a flag. na paleta, criar `focused: bool` em `Palette` (`ateliet/src/commands.rs:506-522`, `techne/src/commands.rs:556-572`) e pedir `request_focus` só quando `!pal.focused`, como em `techne/src/form.rs:97-99`.
6. **uma tecla por estúdio em todo lugar.** em `ateliet/src/commands.rs::default_shortcut` (`126-151`), dar teclas diretas aos quatro estúdios que faltam (`⌘⌥L`, `⌘⌥C`, `⌘⌥A`, `⌘⌥D`; `⌘⌥T` fica) e ajustar o teste `830-831`; `ateliet/src/techne.rs::launch` já passa `--studio=<key>`. em `techne/src/commands.rs::shortcuts` (`489-545`), com `app.studio.is_none()`, sem texto e sem popup, `1..5` chamam `enter_studio_kind(studio_for_digit(k))`.
7. **paleta com custo estável.** em `ateliet/src/commands.rs:608-615` e `techne/src/commands.rs:633-640`, montar `Palette::files` com uma lista de `(name_lower: Vec<char>, title, parent)` (idealmente mantida em `Vault` e reusada entre aberturas) e fazer `fuzzy` (`ateliet:525-545`, `techne:575-596`) consumir os chars prontos, sem `to_lowercase().collect()` por item e por quadro. `items.truncate(60)` já limita o desenho; o gasto está no match.
8. **primeiro quadro sem esperar o cofre.** em `ateliet/src/vault.rs:52-54` e `techne/src/vault.rs:52-54`, mover `corevault::list` e `build_tree` para a mesma thread de `vault.rs:75-83`, publicando `files`/`tree` num `Arc<RwLock<…>>` junto com o índice; `poll_changes` e `rescan` atualizam o snapshot. a ui já desenha "Indexando…" (`ateliet/src/panels.rs:1586-1588`, `techne/src/panels.rs:1532-1534`). se o refactor não couber na rodada: manter o `list` síncrono, logar `[techne] list N arquivos em X ms` e adiar `Studio::new`/`refresh` para o quadro seguinte com `ctx.request_repaint()`.

ordem sugerida: 1, 3, 6, 5 (pequenas e isoladas) → 2, 4, 7 → 8 (maior, com plano b).

## 6. prova sugerida

- **contagem de ações**: extrair `fn launcher_action(key: Key, selected: Mode, dialog_open: bool) -> Option<Action>` do bloco `crates/anima/src/main.rs:1681-1707` e testar `Num1 → Open(Ateliet)`, `Num2 → Open(Techne)`, `Enter → Open(selected)`; no techne, teste de `shortcuts` com `studio.is_none()` + `Num2` → `enter_studio_kind(Visual)`, no molde de `home.rs:1414-1434`; no ateliet, o teste de `default_shortcut` (`commands.rs:813-833`) passa a exigir os cinco.
- **latência de abertura**: logar `[anima] launcher first frame em X ms` e `[techne] first frame em X ms` (`Instant` no início de `main` até o primeiro `update`), 5 aberturas num cofre sintético com 2.000 notas e 50 `.tcinema`; critério: mediana < 400 ms, p95 < 700 ms e primeiro quadro com hub ou esqueleto + "indexando…".
- **zero I/O no quadro**: contador atômico em `techne/core/src/vault.rs::list` (e em `cinema::probe`); teste com `egui_kittest` (padrão de `workflow_tests.rs`) desenha 30 quadros do hub e afirma delta 0 depois do primeiro, e 30 quadros após a tecla `2` com 0 chamadas no thread de teste.
- **foco**: teste `abrir_pela_paleta_foca_o_editor` chama `app.open("Nota.md", true)` com a flag e afirma `ctx.memory(|m| m.has_focus(tab.editor_id()))` no quadro seguinte; teste inverso garante que `open_vault` restaurando sessão não foca; teste do editor de modelo garante que `1`/`2`/`3` continuam sendo vértice/aresta/face.
- **prova visual**: `ANIMA_SCREENSHOT=<png>` no lançador (`crates/anima/src/main.rs:824-855`) e `ATELIET_WINDOW=1280x820` no techne antes e depois; registrar no doc só o que foi medido, com data e tamanho do cofre — o que ficou proposto fica marcado como proposto.

## fontes

- laws of ux, "parkinson's law" (lawsofux.com/parkinsons-law): limitar o tempo ao que se espera; reduzir a duração real melhora a experiência; defaults e autofill.
- maze, "the 21 main ux laws every designer must follow" (maze.co/collections/ux-ui-design/ux-laws).
- c. northcote parkinson, ensaio na *the economist* (19/11/1955) e livro *parkinson's law* (1958); consulta por fontes secundárias, sem acesso ao texto original da revista.
