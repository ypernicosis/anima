# lei 11 — efeito zeigarnik

> prescrição do vídeo: **"mostra o progresso de forma visível"**.
> o que fica aberto puxa a atenção de volta; a interface devolve onde o trabalho parou e quanto falta — sem usar isso para prender ninguém.

## 1. o que é

**definição.** efeito zeigarnik é o achado de que tarefas interrompidas ou inacabadas ficam mais salientes na memória do que tarefas concluídas (APA Dictionary; Zeigarnik, 1927).

**origem.** bluma zeigarnik (1901–1988), dissertação em berlim orientada por kurt lewin, publicada em 1927 em *Psychologische Forschung* 9, 1–85, "das behalten erledigter und unerledigter handlungen". o desenho: 18–22 tarefas curtas (aritmética, quebra-cabeça, caixa de papelão, argila), metade interrompida; recordação livre no fim; razão entre lembradas interrompidas e lembradas concluídas ≈ 1,9 — no resumo dela, "na média quase o dobro". a anedota do garçom que esquece o pedido depois de pago é de lewin, contada em duas versões (Boring, 1957; MacKinnon em Marrow, 1969), e ilustra a ideia; não é dado do experimento (MacLeod, 2020).

**mecanismo.** na teoria de campo de lewin, assumir uma tarefa cria uma quase-necessidade (*quasi-need*): uma tensão que só descarrega quando a tarefa fecha. enquanto não fecha, o sistema fica ativo e o conteúdo fica mais acessível. zeigarnik já anotava que o decisivo não é o "inacabado externo", e sim o *internamente inacabado*: tarefa dada por pronta sem satisfação do sujeito também é lembrada.

**nuance 1 — a evidência é fraca.** a meta-análise de ghibellini & meier (2025, 38 publicações) não achou vantagem geral de memória para tarefas inacabadas: razão 0,99 (1,0 = nenhuma diferença), ~49% das lembranças; 0,88 em clima de teste, 1,07 em clima relaxado. o que se sustenta melhor é o efeito irmão de ovsiankina (1928): as pessoas retomam tarefas interrompidas quando têm chance (~67% em 21 publicações). ou seja: a prescrição de UX não depende de "o cérebro lembra mais"; depende de que trabalho aberto e sem sinal claro vira incerteza e retrabalho.

**nuance 2 — não explorar em excesso.** transformar pendência em dívida (streak punitiva, badge vermelho, "você abandonou", fila infinita, barra que nunca enche) usa a tensão contra o usuário. o objetivo é *fechar* o laço: mostrar o que falta, deixar retomar e nomear o fim. barra falsa ou spinner para trabalho determinável é pior que silêncio — troca incerteza por desconfiança.

**o que a lei pede na interface.** trabalho que continua existindo quando o usuário troca de tela (build, render, atualização, foco, nota não salva) precisa de sinal visível fora da tela onde nasceu, de posição ("x de y", "faltam n") e de retomada a um clique. o usuário não deve precisar lembrar onde deixou nem adivinhar se ainda está rodando.

## 2. números e critérios práticos

**tempo (nngroup).** até ~1 s: resposta imediata, sem indicador. 1–10 s: indicador de progresso. ≥10 s: indicador *determinado* (percentual/passos) com texto. spinner/loop só para 2–10 s; acima de 10 s ele impacienta porque não mostra avanço.

**barra + texto, sempre juntos.**
- determinado: barra + "passo x de y · <rótulo>" ou "faltam n passos"; o texto carrega o número, a barra só reforça. para conjuntos pequenos, "3 de 7" lê melhor que "43%". percentual sozinho, nunca.
- indeterminado (total desconhecido): spinner + verbo ("conferindo assinatura…") + tempo decorrido; nunca barra fingindo precisão.
- barra fina (2–4 px), no mesmo cartão/linha do texto; atualizar o texto a cada troca de passo ou ~4% (o cinema já arredonda e grava a cada 0,04; `cinema.rs:930-935`).

**trabalho pendente visível no hub.** fila de render, atualização, foco em andamento, processo de build: tudo o que continua em segundo plano aparece no hub/barra com contagem e "retomar" — e continua avançando mesmo quando o usuário está em outra tela.

**persistência.** progresso e pendências sobrevivem a fechar/reabrir: gravar em disco a cada mudança de estado; ao abrir, o que estava rodando volta para a fila (como `requeue_interrupted`), nunca some nem mente "rodando".

**fim explícito.** ao terminar, estado concluído nomeado ("✓ concluído", "pronto", "tudo feito por hoje") e limpeza do pendente. o laço fecha.

**como medir.**
- retomada: sair da tela no meio, voltar e achar "o que falta" em ≤5 s (teste com 5 pessoas).
- cobertura: operações >1 s com progresso determinável que mostram barra + texto / total (meta: 100%; spinner determinado = 0).
- recordação assistida: após 5 min de uso, perguntar "o que ficou pendente?"; comparar com as pendências reais (mede visibilidade, não "tensão").
- desfecho: % de operações longas concluídas vs abandonadas; % de retomadas após sair do estúdio; cliques até retomar.

**sinais de alerta.** spinner sozinho depois de 10 s; porcentagem que volta a zero sem explicação ao reabrir; pendência que só aparece na aba onde foi criada; contador ou "renderizando…" que fica depois de terminar; badge vermelho ou streak para trabalho comum. cada um destes é a lei aplicada ao contrário.

## 3. regras de aplicação (egui desktop)

1. **determinável > 1 s → barra + "passo x de y · rótulo"** (ou "faltam n"); spinner só quando o total é desconhecido, com verbo e tempo decorrido.
2. **o texto manda o número; a barra acompanha.** nada de "%" solto nem barra sem rótulo.
3. **pendência vive no hub, não na tela onde nasceu.** em egui, drenar canais e avançar filas num tick global (`studio_ui`/`update`), não só no `ui` do estúdio; o hub mostra contagem + "retomar".
4. **persistir antes de prometer.** fila/estado em arquivo atômico no cofre; retomar o interrompido ao abrir; nada de progresso só em `Instant` na memória.
5. **fechar o laço.** ao terminar, trocar para "concluído" nomeado e sumir com o pendente; não deixar botão "renderizando…" nem contador velho.
6. **não cobrar.** pendência é informação e atalho, não dívida: sem badge vermelho, sem streak punitiva, sem modal de culpa; no máximo 1–3 itens no hub (o "continuar" único do techne é o padrão).
7. **saída visível.** trabalho longo tem pausar/cancelar/retomar; se o usuário sair da tela, dizer o que continua rodando e onde.
8. **repintar sem queimar.** `ctx.request_repaint_after(80–500 ms)` enquanto ativo; parar quando termina.

## 4. como anima, ateliet e techne estão hoje

**o que já está certo**
- **ateliet · hoje** é o melhor exemplo da lei: `done/total` em `ateliet/src/tracker_ui/hoje.rs:17-18`; anel com "%", título "faltam n" / "tudo feito por hoje" e legenda "x de y concluídos" em `hoje.rs:53-75`; grupos com `group_done/group_total` em `hoje.rs:132-140`.
- **techne · obras** mostram pendência no hub: "continuar «…» · {done}/{roles} · falta …" em `techne/src/studios/home.rs:619-623`, placar "n em montagem · n prontas" em `home.rs:664-666`, linha com `done/roles` + "falta …" e barra 96×3 em `home.rs:1314-1356` e `home.rs:1373-1385`.
- **techne · fila persiste**: `RenderQueue` em `.obsidian/techne/cinema-queue.json` (`techne/core/src/cinema.rs:145-174`), `requeue_interrupted` (`cinema.rs:251-272`).
- **techne · dev** mostra pendência numérica de DRC ("n erros · n avisos", `techne/src/studios/dev.rs:3856-3860`, `5565-5570`).
- **ateliet · auto-save** existe e é discreto (900 ms após a última tecla, `ateliet/src/app.rs:2275-2296`), com "•" na aba suja (`app.rs:2959`, `panels.rs:1284`, `1395`).

**o que falta**
- **anima · atualização só tem spinner.** `passos` já é conhecido antes de rodar (`crates/anima/src/main.rs:1002`), mas a thread só manda `Linha` e `Fim` (`main.rs:1009-1013`) e `update::run_with` só entrega texto (`crates/anima-core/src/update.rs:274-292`); o modal mostra `ui.spinner()` + "atualizando…" (`main.rs:1161-1167`), mesmo com `cargo build` passando de 10 s. `Report.steps` só chega no fim (`update.rs:234-241`).
- **anima · assinatura síncrona.** `update::prepare_verified` roda na thread da UI dentro de `start_update` (`main.rs:976`); o log "conferindo assinatura" (`main.rs:972-975`) não aparece enquanto verifica. `--verify-update` (`main.rs:155-179`) é CLI e imprime um veredito único — ok para terminal, mas confirma que a etapa é discreta.
- **anima · pendência não sobrevive ao fechar.** `UpdateState` é só memória (`main.rs:754-762`); "atualizar" é rótulo fixo (`main.rs:1252-1269`); reiniciar esquece o resultado e não avisa que há atualização. o cartão mostra "continuar: arquivo" (`main.rs:1376-1384`, `continue_label` em `main.rs:1822-1826`) — boa retomada, sem contagem do que falta.
- **techne · fila para fora da tela.** `poll_export`/`pump_queue` só rodam no `ui` do cinema (`techne/src/studios/cinema.rs:6804-6811`), e `cinema_ui` só é chamado quando `st.kind == Kind::Cinema` (`techne/src/app.rs:2258-2265`); no hub ou em outro estúdio o próximo job não começa e o término do atual não é processado. `home.rs` não menciona a fila; o job some de vista justamente enquanto está pendente. a fila só é carregada ao abrir o cinema (`cinema.rs:332-337`, `6803`).
- **techne · fila subconta e some no botão.** o resumo "n na fila · d prontos · f falharam" (`cinema.rs:6577-6596`) usa `pending()`, que conta só `Queued` (`techne/core/src/cinema.rs:281-286`): job rodando não entra. o botão primário vira "renderizando…" e bloqueia novo export (`cinema.rs:4328-4336`, `6562-6567`), sem barra nem %. por job, o rodando tem "n%" + barra de 1,5 px (`cinema.rs:6630-6635`, `6676-6682`); "na fila" e "falhou" não têm posição nem próximo passo.
- **techne · exportações irregulares.** `.ecproj` é síncrono e só deixa `status`/`error` (`cinema.rs:1063-1073`); só o MP4 grava `last_export` (`cinema.rs:944`, mostrado em `6748-6755`). "salvo/não salvo" aparece na barra (`cinema.rs:6829-6838`), bom.
- **techne · hub sem barra na continuação e obra sem placar no topo.** a banda "continuar" (`techne/src/studios/home.rs:347-456`) leva só texto; a tela da obra marca "falta" por estúdio (`home.rs:908`) e mantém "coletar obra" sempre ativo (`home.rs:835`), sem "x de y" no topo.
- **ateliet · tarefas abertas somem fora da aba.** o hoje descarta `open` (`let (today_n, overdue, _) = …`, `hoje.rs:77`) e só mostra chip se houver tarefa de hoje ou atrasada (`hoje.rs:78-88`); a aba "Tarefas" (`tracker_ui/mod.rs:1256-1258`) não tem contagem na barra; ela só aparece dentro da aba ("n em aberto · n atrasadas", `tarefas.rs:19-26`) e nos filtros (`tarefas.rs:52-54`), embora `task_counts` já devolva `open` (`tracker_ui/mod.rs:947-953`).
- **ateliet · foco em projeto não persiste nem sai do tracker.** `ProjectTimer` guarda `started: Instant` em memória (`tracker_ui/mod.rs:166-172`, `656-670`) e só vira sessão ao parar (`680-690`); o chip do topo aparece (`mod.rs:1283-1299`), mas `timer_active()` só olha o timer de hábito (`mod.rs:886-888`) e `app.rs:2199-2206` só para esse ao sair do modo. fechar o app perde o foco; sair para notas o deixa rodando invisível.
- **ateliet · salvo sem confirmação.** o "•" da aba some quando o auto-save termina (`app.rs:2959`; `panels.rs:1284`, `1395`), mas a barra de status (`panels.rs:1577-1620`) não diz "salvando…" nem "salvo há n s"; "indexando…" é spinner sem contagem (`panels.rs:1586-1589`).
- **techne · dev rodando sem tempo.** `run_in` transmite stdout/stderr (`techne/src/studios/dev.rs:1312-1390`) e a barra mostra só "processo · rodando" ou "play · rodando" (`dev.rs:2589-2608`); `poll_run` só drena o canal (`dev.rs:1526-1545`). sem tempo decorrido; ao trocar de estúdio o processo continua no `Dev`, mas o hub não o menciona.

## 5. mudanças propostas

1. **`crates/anima-core/src/update.rs`** — adicionar `pub fn run_with_steps<R, F, S>(plan, runner, line, ao_comecar_passo: S)` com `S: FnMut(usize, usize, &Step)` e fazer `run`/`run_with` delegarem com closure vazia (testes atuais ficam iguais). o callback dispara antes de cada passo, com `indice` 1-based, `total = plan.len()` e o `Step`.
2. **`crates/anima/src/main.rs`** — em `UpdateState` (754-762) guardar `total: usize`, `feito: usize`, `rotulo: String`, `fase: Fase` (`Conferindo`, `Passos`, `Fim`); `UpdateMsg` ganha `Passo { indice, total, rotulo }`. `start_update` (931-1016) calcula `total = passos.len()`, move a verificação de assinatura para dentro da thread e manda `Fase::Conferindo` antes; a thread chama `run_with_steps`. no modal (1078-1193): em `Conferindo`, spinner + "conferindo assinatura…"; em `Passos`, barra determinada (3 px, `skin.accent`) + "passo {feito} de {total} · {rotulo}" e "faltam {total - feito}"; no fim, "✓ concluído em {total} passos" ou "✗ parou no passo {feito} de {total}". na recusa de assinatura, dizer "0 de {total} passos rodaram" (já diz em 985-987; só falta o número).
3. **`techne/src/studios/cinema.rs` + `techne/src/app.rs` + `techne/src/studios/home.rs`** — tornar `ensure_state_loaded`, `poll_export` e `pump_queue` `pub(crate)`; em `App::studio_ui` (`techne/src/app.rs:2250-2266`) chamar `st.cinema.ensure_state_loaded(&root)`, `st.cinema.poll_export(&root)` e `st.cinema.pump_queue(&root)` antes do `match st.kind` (com `request_repaint_after(80 ms)` se `busy`), independentemente do estúdio aberto. em `hub_ui` (`home.rs:515`), quando `queue.running().is_some() || queue.pending() > 0`, desenhar uma banda "renderizando «nome» · n% · faltam k" ou "k na fila · retomar" que abre `Kind::Cinema` com `bottom_tab = BottomTab::Queue`. no resumo da fila (`cinema.rs:6589-6596`) usar "1 rodando · {pending} na fila · {done} prontos · {failed} falharam"; nas linhas `Queued`, "na fila · posição i de n" (`cinema.rs:6630-6635`).
4. **`techne/src/studios/home.rs`** — `continue_band` (347-456) ganha parâmetro `progresso: Option<(usize, usize)>` e desenha uma barra de 3 px no rodapé da banda, preenchida `done/roles`; a chamada em 634 passa `(done, roles)` para `Continue::Work`. em `work_ui` (772-839), ao lado de "coletar obra", rótulo "{done} de {roles} · falta {lista}" (ou "pronta para coletar").
5. **`ateliet/src/tracker_ui/mod.rs` + `hoje.rs` + `tarefas.rs`** — na barra de abas (1256-1258), "Tarefas" vira `format!("Tarefas · {open}")` quando `open > 0` (usar `task_counts(vault, today).2`); em `hoje.rs:77`, trocar `_` por `open` e mostrar chip "n em aberto" quando `open > today_n + overdue`, clicando para `Tab::Tasks` com `Smart::Open`.
6. **`ateliet/src/tracker_ui/mod.rs` + `tracker_mode.rs`/`app.rs`** — persistir o foco: `ProjectTimer` ganha `iniciado_em: SystemTime` além do `Instant`; `start_project_timer`/`stop_project_timer` gravam/apagam `ateliet/tracker-foco.json` via `cfg.merge` (padrão de `config.rs:115` e `app.rs:418`); `Tracker::open`/`reload` (277-283) restaura o foco se o arquivo existir, calculando o decorrido; `timer_active()` (886-888) passa a incluir `project_timer.is_some()` e o chip do timer entra também na `status_bar` (`panels.rs:1577`) fora do modo tracker, clicável para parar e gravar a sessão.
7. **`ateliet/src/panels.rs` + `app.rs`** — `App` guarda `ultimo_salvo: Option<Instant>` atualizado em `save_tab` (`app.rs:1357-1390`); a `status_bar` (1599-1617) mostra "salvando…" quando a aba ativa está `dirty()` e "salvo há n s" (ou "salvo às hh:mm") quando não está, ao lado de palavras/backlinks.
8. **`techne/src/studios/dev.rs`** — `Dev` ganha `rodando_desde: Option<Instant>` setado em `run_in` (1385-1388) e limpo em `poll_run`/`stop`; o rótulo em 2589-2608 vira "processo · rodando · 0:42". opcional: linha no hub quando `st.dev.running.is_some()` ("processo rodando em dev · retomar").

## 6. prova sugerida

- **anima**: teste unitário em `update.rs` com runner falso de 3 passos conferindo a sequência `(1,3,"um"), (2,3,"dois"), (3,3,"três")`; screenshot com `ANIMA_SCREENSHOT` durante build real mostrando "passo 2 de 5 · build ateliet" e "faltam 3"; teste de recusa com manifesto inválido mostrando "0 de 5 passos rodaram".
- **techne**: teste em `cinema.rs` que enfileira 2 jobs, chama o pump global com `st.kind = Kind::Home` e afirma que o job 1 termina e o 2 começa sem abrir o cinema; teste de função pura `resumo_fila(&queue) -> Option<String>` cobrindo "1 rodando · 1 na fila · 0 prontos".
- **techne/home**: teste de `progresso_obra(&work) -> (done, roles, missing)` usado por `work_row`, `continue_band` e `work_ui` (um só cálculo, três lugares); screenshot do hub com obra 2/4.
- **ateliet**: teste de `task_counts` + chip (open > today + overdue aparece); teste de persistência do foco: iniciar, gravar json, recriar `Tracker`, `open`, conferir `project_timer_running` e tempo ≥ decorrido; teste de `save_tab` atualizando `ultimo_salvo` e da barra passando de "salvando…" a "salvo há 1 s".
- **medida com gente**: 5 pessoas, roteiro de 5 min: iniciar render, ir ao hub, voltar; ao final pedir para nomear o que ficou pendente. registrar tempo até achar o que falta e quantos itens pendentes são lembrados antes de olhar a tela.
- **prova de ausência**: em `crates/anima/src/main.rs`, o ramo `if self.update.running` (1161-1167) não pode mais conter só `ui.spinner()` + "atualizando…": tem de mostrar "passo {feito} de {total}" e a barra; `rg -n "poll_export|pump_queue" techne/src` não deve deixar as duas chamadas restritas ao `ui` do cinema.

## fontes

- APA Dictionary of Psychology, "Zeigarnik effect" — https://dictionary.apa.org/zeigarnik-effect
- Zeigarnik, B. (1927). *Das Behalten erledigter und unerledigter Handlungen*. Psychologische Forschung, 9, 1–85.
- Lindorfer, B. (2012). "Zeigarniks Pionierstudie…" (resumo da própria Zeigarnik, 1927, p. 84–85) — https://www.oeagp.at/wp-content/uploads/Lindorfer2012ZeigarniksPionierstudie.pdf
- MacLeod, C. M. (2020). *Zeigarnik and von Restorff: The memory effects and the stories behind them*. Memory & Cognition, 48, 1073–1088 — https://doi.org/10.3758/s13421-020-01033-5
- Ghibellini, R. & Meier, B. (2025). *Interruption, recall and resumption: a meta-analysis of the Zeigarnik and Ovsiankina effects*. Humanities and Social Sciences Communications, 12, 962 — https://doi.org/10.1057/s41599-025-05000-w
- Nielsen Norman Group, "Progress Indicators Make a Slow System Less Insufferable" (2014) — https://www.nngroup.com/articles/progress-indicators
- Nielsen Norman Group, "Powers of 10: Time Scales in User Experience" (2009) — https://www.nngroup.com/articles/powers-of-10-time-scales-in-ux
