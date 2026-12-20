# 06 — limiar de doherty

> regra do vídeo: faça as interações responderem até 400 ms.
> estudo + auditoria da suíte; nenhum código foi alterado. data: 2026-12-20.

## o que é

o limiar de doherty vem de **walter j. doherty** e **ahrvind j. thadhani**, da ibm, no relatório
*the economic value of rapid response time* (form ge20-0752-00, 1982): quando computador e pessoa
interagem sem esperar um pelo outro, a produtividade sobe mais que proporcionalmente à queda da resposta.

**mecanismo.** doherty & kelisky (1979, *ibm systems journal* 18(1), 143–163): a pessoa não pensa
"depois de cada resposta", mantém uma sequência curta de ações numa memória de trabalho; cada
segundo de espera atrapalha a sequência e obriga a reconstruí-la — o custo é o retrabalho de
reencaixe, não só o tempo parado.

**o que foi medido.** thadhani (1981, *ibm systems journal* 20(4), 407–423): 180 transações/h a
3,0 s contra 371 transações/h a 0,3 s (+106%); lambert (1984, 23(1), 36–44): +62% de 2,0 s para
0,85 s — terminais ibm dos anos 1970/80, não um experimento de ui moderna.

**honestidade sobre o número.** "400 ms" não aparece no relatório de 1982 (as tabelas usam 3,0 /
2,0 / 1,0 / 0,6 / 0,3 s e o texto defende resposta subsegundo); os 400 ms são a síntese moderna
(laws of ux; *halt and catch fire*, 2014), meta de projeto e não constante da percepção. o
sólido: **espera perceptível quebra o fluxo; abaixo do limiar, o usuário continua no ritmo dele.**

## números e critérios práticos

| faixa | o que a pessoa sente | exigência de projeto |
|---|---|---|
| 0–100 ms | instantâneo; age como causa e efeito | handler do clique termina aqui; zero i/o no frame |
| 100–400 ms | rápido, mas já se percebe que "respondeu" | orçamento máximo da ação síncrona; o limiar |
| 400 ms–1 s | espera consciente; o fio começa a escapar | feedback e estado de espera já no primeiro frame |
| 1–10 s | fluxo quebrado; precisa de spinner + o que faz | trabalho em thread; etapa ou barra visível |
| > 10 s | atenção perdida | progresso determinado, cancelar, nada bloqueado |

- **orçamento:** 16,7 ms por frame a 60 Hz (33 ms a 30 fps no cinema); 400 ms de frame é
  congelamento. **pressionado em ≤ 1 frame (16 ms):** o clicável muda de estado no frame em que o
  ponteiro desce (`Response::is_pointer_button_down_on()`) antes de qualquer trabalho.
- **curta (≤ 100 ms)** roda no frame; **média (100–400 ms)** fora da thread de ui, com "abrindo…/
  salvando…" no clique e resultado por canal; **longa (> 400 ms)** usa thread + `mpsc` + `try_recv`
  por frame + `request_repaint_after(50–100 ms)`, progresso (barra/spinner/etapa), cancelar se der,
  skeleton ou texto no lugar do que não chegou.
- **nunca bloquear a thread de ui:** `Command::output()`, `.status()`, `.wait()`, `sleep`, diálogo
  nativo, `read_to_string` grande, hash/assinatura, parse pesado e render vão para outra thread.
- **animação:** microtransição ≤ 120 ms (o toggle do kit já usa 0,12 s), com o estado final
  aparecendo mesmo sem animação. **medir:** `Instant::now()` no evento e no próximo frame pintado;
  p50/p95/p99 por ação (a cauda quebra o fluxo, não a média), no handler e não no render.

## regras de aplicação (egui desktop)

1. **pintar o pressionado antes de agir.** `is_pointer_button_down_on()` decide a cor; `clicked()`
   só dispara o trabalho depois que o frame já mostrou o estado.
2. **um frame, uma ação.** callback de botão não faz i/o nem chama processo: muda estado (ex.:
   `vault_pick = Some(rx)`) e o trabalho roda em thread.
3. **diálogo do sistema não segura a janela.** `osascript`, `rfd::FileDialog` e `open -a` rodam
   fora da thread de ui; o botão vira "escolhendo…" desabilitado.
4. **resultado por canal, não por espera.** como `start_update`/`poll_update`: `mpsc::channel` +
   `try_recv` no `ui()` + `request_repaint_after` enquanto roda.
5. **mostrar antes de ter.** painel/modal abre otimista; assinatura, leitura e render vêm depois
   com estado visível; spinner/barra no primeiro frame da espera e animação de estado ≤ 120 ms.
6. **trabalho caro sai da thread de ui.** hash, assinatura, parse grande, render de frame e
   escrita de sessão vão para thread; a ui aplica o resultado.

## como a suíte está hoje

### lançador (`crates/anima`, `crates/anima-core`)
- **a1 · `pick_vault` congela a janela com `osascript`.** `crates/anima/src/main.rs:916` chama `choose_folder()`;
  `crates/anima-core/src/lib.rs:717-720` roda `Command::new("osascript") … .output()` e espera o diálogo fechar, a
  partir do clique em `vault_panel` (`main.rs:1494-1497`): segundos de ui parada, sem estado "escolhendo".
- **a2 · `start_update` faz o trabalho pesado antes da thread.** `main.rs:940` (`find_suite()`) e `main.rs:976-981`
  (`prepare_verified` → `ssh-keygen -Y verify` + `sha256_file`; `anima-core/src/update.rs:218-229`, `signed.rs:325-371`)
  rodam no clique; `thread::spawn` só em `main.rs:1008`, e o modal mostra "pronto" (`1172`) até a assinatura voltar.
  **a3 · o padrão certo já existe:** `poll_update` (`main.rs:1019-1044` drena com `try_recv`; `1072` pede repaint em
  120 ms); falta só progresso fracionário no canal.
- **a4 · partida síncrona.** `Config::load()` (`main.rs:51`) → `legacy_vault()` (`anima-core/src/lib.rs:673-702`) lê
  configs antigas e varre `Documents` (`read_dir` + teste `.obsidian`); `Anima::new` (`main.rs:811-812`) chama
  `discover` duas vezes (env, `current_exe`, `~/Applications`, `/Applications`, `Programs`, `PATH`; `lib.rs:290-328`).
- **a5 · botões sem estado pressionado.** `paint_button` (`main.rs:683-743`) só recebe `hover: bool` e escolhe a cor
  por `enabled/primary/hover` (`707-727`), sem `is_pointer_button_down_on()`: vale para "abrir" (`1410-1425`),
  "escolher…"/"revelar" (`1485-1515`) e "fechar" (`1181`); links "tema"/"atualizar" (`1235-1249`, `1257-1272`) e
  chips de recentes (`1549-1584`) também só reagem a hover.
- **a6 · config gravada no frame.** `open()` (`main.rs:894-904`), `toggle_theme` (`923-927`) e o chip de recente
  (`1580-1583`) chamam `save_config`; `Config::save_to` (`anima-core/src/lib.rs:591-603`) faz `create_dir_all`,
  `write` e `rename` síncronos.

### ateliet e techne: kit e apps
- **a7 · pressionado existe num componente só.** `icon_button_sized` usa `r.is_pointer_button_down_on()`
  (`techne/src/kit.rs:37`, `ateliet/src/kit.rs:37`), mas `Row::show` (`techne/src/kit.rs:248-254`), `tabs` (`156-158`),
  `segmented` (`368-372`), `chip` (`425`) e `menu_entry` (`450-452`) só olham `hovered()`; idem `ateliet/src/kit.rs:170-176,
  290-294, 318, 343-345`. `toggle` anima 120 ms (`techne/src/kit.rs:313`, `ateliet/src/kit.rs:235`) sem atrasar o estado.
- **a8 · abrir, salvar e reler no frame.** `techne/src/app.rs:629` (`std::fs::read_to_string`) e `techne/src/app.rs:512`
  (`std::fs::write` em `save_session`, com `create_dir_all` em `508`) rodam no clique; no ateliet, leitura em
  `ateliet/src/app.rs:680` e escrita em `588`. `save_tab` é síncrono (`techne/src/app.rs:1218`, `ateliet/src/app.rs:1385`),
  o autosave cai no `ui()` 900 ms após a tecla (`techne/src/app.rs:2048-2051`, `ateliet/src/app.rs:2280-2293`),
  mudanças em disco relêem abas no frame (`techne/src/app.rs:2012-2024`) e clip/psd idem (`1378`, `1401`).

### cinema (`techne/src/studios/cinema.rs`)
- **a9 · preview renderiza na thread de ui.** `ensure_preview` (`cinema.rs:797-837`) chama `self.comp.render(root, t, scale,
  &mut self.cache)` (`811`) e converte/sobe a textura (`812-835`) no frame; em playback o relógio anda por `tick.elapsed()`
  (`6813-6815`) e pede 33 ms (`6819`). se o render passar de 33 ms, o tempo pula em vez de o preview atrasar.
- **a10 · exportação usa thread, com atrito.** `pump_queue` (`cinema.rs:896-904`) roda `export_scaled` em
  `std::thread::spawn`; `poll_export` (`907-924`) usa `try_recv`; o quadro pede repaint em 80 ms ocupado (`6806-6808`).
  mas `poll_export` regrava a fila a cada 4% de progresso (`974-976`), e `request_export` (`982-990`) salva o documento
  duas vezes (`984` e `849` via `enqueue_current`).
- **a11 · diálogo, parse e botão ocupado.** `open_native` (`cinema.rs:1016-1018`), `import_ecproj` (`1029-1033`:
  `read_to_string` + `from_ecproj` no clique), `export_ecproj` (`1063-1073`) e `open` (`613-616`) são síncronos.
  "exportar MP4" ocupado vira "renderizando…" (`4328-4333`), mas parece ativo e o clique é ignorado por `&& !self.busy()` (`4334`).

### audio (`techne/src/studios/audio.rs`)
- **a12 · `pgrep` síncrono no clique.** `start_fl_render` roda `Command::new("pgrep")…output()` em `audio.rs:977`, além
  de `remove_dir_all`/`remove_file` (`984`, `992`); o render longo já vive em thread (`996-1032`), com polling de 300 ms (`1076`).
- **a13 · `record_stop` segura a ui por até 2 s.** `audio.rs:1783-1787` manda `kill -INT` com `.status()`, dorme em laço
  de 20 ms até o processo sair e ainda faz `child.wait()` (`1796`); é chamado por `save()` (`audio.rs:386`) no meio do frame.
- **a14 · o resto do áudio já tem o padrão certo.** threads + canal em `select` (`480-486`), `open_folder` (`496-500`),
  estado (`953-958`), render (`1168-1176`), export (`1417-1422`, `1450-1455`) e corte (`1743-1747`); `poll` com `try_recv`,
  repaint de 100–300 ms e barra de progresso real (`1502-1504`). os `rfd` (`525`, `531`, `965`, `1517`, `1520`) bloqueiam.

## mudanças propostas

ordem por impacto no limiar (p0 primeiro); nada muda o formato dos arquivos do cofre.

1. **p0 · `pick_vault` assíncrono** (`anima-core/src/lib.rs`, `anima/src/main.rs`). `choose_folder_async() ->
   Receiver<Option<PathBuf>>` (script em `std::thread::spawn`); `Anima.vault_pick` guarda o canal; `pick_vault` só o
   preenche; `poll_vault_pick` no `ui()` faz `try_recv`, `remember` + `save_config`, repaint em 50 ms, botão "escolhendo…".
2. **p0 · `start_update` otimista** (`main.rs:931-1016`). `find_suite()` e `prepare_verified` (assinatura + sha256) vão
   para dentro de `thread::spawn`; `running = true`, `rx` e "conferindo assinatura…" antes de retornar; erro de preparo
   vira `UpdateMsg::Fim(Report { ok: false, error: Some(e), .. })`; o modal abre no mesmo frame do clique.
3. **p0 · pressionado no launcher** (`main.rs:683-743`, `1284-1430`, `1195-1282`). usar `resp.is_pointer_button_down_on()`
   em vez do `hover` calculado à mão (`1179-1180`, `1492`): primário mistura 0,22 com preto/branco, fantasma usa
   `skin.accent_soft`, card e links ganham o mesmo ramo; extrair as cores para função pura testável.
4. **p1 · pressionado nos kits** (`techne/src/kit.rs`, `ateliet/src/kit.rs`). em `Row::show`, `tabs`, `segmented`,
   `chip` e `menu_entry`, testar `r.is_pointer_button_down_on()` antes de `hovered()`, com `p.bg_active`/`p.accent_soft`.
5. **p1 · preview do cinema fora da ui** (`cinema.rs:797-837`, `6803-6823`). novo `preview_job: Option<PreviewJob { key, rx }>`;
   `ensure_preview` nunca chama `comp.render`: se a chave mudou e não há job, clona `comp`, cria `RenderCache::default()`,
   roda `render` + rgba numa thread e manda `ColorImage`; `poll_preview` troca a textura e pede repaint; mantém a anterior
   e descarta pedidos com job em voo. junto: `save_document` duplicado (`984`), fila só no fim (`974-976`), botão ocupado (`4333`).
6. **p1 · áudio sem bloqueio no clique** (`audio.rs:969-1033`, `1779-1799`). mover o `pgrep` e a preparação de pastas para
   dentro da thread de `start_fl_render` (erro volta pelo canal); `record_stop` só manda o sinal e guarda `StopJob { child,
   path, deadline }`, terminado em `poll` com `try_wait` + `request_repaint_after(20 ms)`.
7. **p2 · escrita e leitura fora do frame** (`techne/src/app.rs`, `ateliet/src/app.rs`). `save_session` com debounce
   (máx. a cada 250 ms no `ui()`); `save_tab` delega `v.write` a um escritor em thread com canal de volta; `open()` de
   notas > 128 KB cria a aba com "carregando…" e preenche por canal; `rfd` só abre com o estado já pintado.

## prova sugerida

- **testes puros:** `button_colors(pressed=true)` difere de `hovered=true` e de `inactive`; `fill_do_row(pressed=true)`
  difere de `hovered=true`; `choose_folder_async` devolve `None` ou caminho num teste com script falso.
- **medida:** `ANIMA_LATENCIA=1` (e `ATELIET_LATENCIA=1`) imprimindo `ação · espera_ms · frame_ms` no stderr; p95 de
  "clique → estado pintado" ≤ 100 ms e "clique → conclusão" fora da ui. crítico: "escolher…" com o launcher repintando.
- **render:** no cinema, play com 5+ efeitos; relógio avança ~33 ms por quadro, preview atrasa no máximo um quadro,
  `ensure_preview` na ui < 2 ms. **não-bloqueio:** `start_update` inválido mostra "conferindo…" no 1º frame; `record_stop` < 20 ms.

## fontes

- doherty, w. j. & thadhani, a. j. (1982). *the economic value of rapid response time*. ibm, form ge20-0752-00
  (computer history museum, item 102751398); thadhani (1981), *ibm systems journal* 20(4), 407–423; doherty & kelisky
  (1979), 18(1), 143–163; lambert (1984), 23(1), 36–44; nielsen (1993), 0,1/1/10 s; laws of ux, "doherty threshold".
