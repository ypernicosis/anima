# 10 · regra do pico-fim (peak-end rule)

> prescrição do vídeo: "termine os fluxos de forma memorável".
> numa linha: ninguém lembra da média de um fluxo; lembra do momento mais intenso e de como ele terminou.
> fontes: kahneman, fredrickson, schreiber & redelmeier (1993); fredrickson & kahneman (1993); redelmeier & kahneman (1996); kahneman, *thinking, fast and slow* (2011); lexie kane, "the peak–end rule: how impressions become memories", nng (2018).
> auditoria: só leitura, 20/12/2026. citações `arquivo:linha` relativas a `anima/`.

## 1. o que é

- **definição.** a avaliação retrospectiva de uma experiência é dominada por dois pontos: o **pico** (o instante de maior carga emocional, bom ou ruim) e o **fim** (os últimos instantes). o meio e a duração pesam pouco — é a *negligência da duração*.
- **origem.** Kahneman, Fredrickson, Schreiber & Redelmeier (1993), "when more pain is preferred to less: adding a better end", *psychological science* 4(6), 401–405. no experimento da água fria, quem mergulhou a mão 60 s a 14 °C e depois mais 30 s a 15 °C (90 s no total, portanto mais desconforto) preferiu repetir esse ensaio longo em vez do curto de 60 s a 14 °C — um final menos ruim mudou o veredito sobre o episódio inteiro. complementos: Fredrickson & Kahneman (1993), *duration neglect in retrospective evaluations of affective episodes*, JPSP 65(1), 45–55; Redelmeier & Kahneman (1996), memória de colonoscopias, *pain* 66(1), 3–8; Kahneman, *thinking, fast and slow* (2011); Lexie Kane, "the peak–end rule: how impressions become memories", NN/g, 2018.
- **mecanismo.** o "eu que lembra" não grava a linha do tempo; grava um retrato. na hora de contar o que aconteceu, o cérebro pondera mais o pico e o último estado. três consequências para interface:
  - um fluxo longo e bom que termina num erro seco é lembrado como ruim;
  - um fluxo com atrito no meio, mas com fechamento claro e comemorado, é lembrado como bom;
  - o fim é o único trecho que ainda dá para desenhar depois que todo o resto já roda. é o conserto mais barato com o maior peso.
- **o que não é.** não é confete em cada clique. é um pico por fluxo e um estado final explícito por fluxo; o resto do caminho deve ser calmo.

## 2. números e critérios práticos

- **estado final explícito.** todo fluxo multi-etapas (atualizar, abrir modo, salvar, exportar, renderizar, rodar, aplicar update) precisa terminar num estado terminal reconhecível: *concluído* ou *falhou com saída*. fluxo que "some" não terminou.
- **confirmação de sucesso em três partes.** (a) o que aconteceu; (b) o que mudou — caminho, contagem, versão de→para; (c) o próximo passo como botão (abrir, mostrar na pasta, reiniciar, voltar ao editor). ex.: `filme exportado · Filmes/abertura.mp4 · [abrir] [mostrar na pasta]`.
- **celebrar o pico sem bloquear.** render concluído, exportação e atualização pronta merecem um instante de destaque — check no acento, uma animação curta (150–300 ms), uma faixa ou linha persistente — nunca um modal com "ok" obrigatório. quem quiser seguir trabalhando segue.
- **o fim sobrevive ao tempo.** toast de 4 s não é estado final. conclusão mora até ser dispensada ou substituída (barra de status, painel da fila, diálogo); o toast é só o aviso.
- **nunca terminar em erro seco.** erro terminal precisa de causa legível, ação de saída (tentar de novo, abrir pasta, ver detalhes, copiar log) e o que não foi perdido ("seu trabalho pode continuar"). erro sem ação é pior que erro nenhum.
- **orçamento.** salvar nota, alternar tema, abrir arquivo: o fim é estado calmo (`salvo`, o "•" sumindo do título), não celebração. pico só para o que custou tempo.
- **como medir.**
  - inventário de fluxos: listar cada fluxo multi-etapas de cada app e responder "qual é o estado terminal?". "o toast some" ou "o status muda" = ainda não tem.
  - todo fluxo tem estado terminal? (checklist binário por fluxo; meta 100%)
  - todo fim de sucesso diz o que mudou e oferece o próximo passo? (meta 100% nos fluxos de artefato: exportar, renderizar, atualizar, abrir)
  - todo fim de erro tem uma ação de saída? (meta 100%)
  - quantos estados de conclusão somem sozinhos em menos de 10 s sem deixar rastro? (meta 0)
  - teste com 5 pessoas: depois de exportar, renderizar ou atualizar, pedir para fechar a tela e perguntar "o que aconteceu, onde está o resultado e o que você faria agora?". menos de 4 acertos em 5 = fim fraco.
- **sinais de alerta.** o sucesso e o erro caem no mesmo campo e na mesma cor; a única prova do resultado é uma linha que some; o botão depois do erro não faz o que a frase manda; o texto final manda a pessoa fazer algo ("reinicie…", "abra a pasta…") em vez de oferecer o botão; o estado final é menor e mais apagado que o estado "processando".
- **inventário de partida (estado terminal hoje).**

| fluxo | onde termina hoje | estado terminal? |
|---|---|---|
| anima · atualizar (ok) | "suíte atualizada" + "fechar" (`crates/anima/src/main.rs:1169-1181`) | parcial: sem o que mudou, sem próximo passo |
| anima · atualizar (erro) | erro no rodapé + "fechar" (`crates/anima/src/main.rs:1171`, `1181`) | não: sem retry |
| anima · abrir modo | janela fecha (`crates/anima/src/main.rs:908`) | não: invisível com `stay_open` falso |
| techne · cinema exportar | "último: {path}" em 9 px (`techne/src/studios/cinema.rs:6748-6755`) | parcial: persistente, sem pico nem ação |
| techne · dev rodar | log "— fim (code) —"; status preso em "rodando" (`techne/src/studios/dev.rs:1388`, `1539-1541`) | não |
| techne/ateliet · update (ok) | toast de 4 s (`techne/src/update.rs:657-665`) | não: some sem ação |
| techne · update (erro) | "Tentar novamente" que só faz `check()` (`techne/src/panels.rs:2222-2227`) | não |
| techne · exportar livro | check + arquivo + "mostrar na pasta" + "abrir" (`techne/src/sc/export_ui.rs:130-139`) | sim — padrão da casa |

## 3. regras de aplicação (ui desktop egui)

1. **estado terminal é tipo, não string solta.** um `Option<String>` compartilhado entre "salvo", "exportado" e "não consegui exportar" (como em `techne/src/studios/dev.rs:357`) não deixa a UI escolher tom, ícone nem ação. modele `Fim::Ok { o_que, mudou, proximo }` e `Fim::Err { causa, recuperar, saida }`.
2. **conclusão é persistente e local.** ponha a linha de conclusão onde o trabalho vive (painel da fila, diálogo de update, barra de status), com check no acento, texto no tom certo e os botões de próximo passo ao lado. só sai quando a pessoa fecha ou começa outro.
3. **pico com um gesto, não com um modal.** check + acento + no máximo uma animação curta; o foco do teclado já vai para o próximo passo. nada de "ok" obrigatório.
4. **toast é aviso, não conclusão.** no máximo uma linha, 4–6 s, sem ação; pausa no hover. se precisa de ação ou de memória, vira faixa ou estado persistente.
5. **erro terminal sempre com saída.** causa + botão primário de recuperação + saída secundária (detalhes, copiar). o diálogo não fecha sozinho; o estado anterior fica intacto. e o botão faz o que o texto da mensagem promete (ver achado 10).
6. **"o que mudou" é obrigatório.** versão de→para, caminho relativo, contagem de arquivos/nós/sólidos. quem termina não deve ter que procurar o resultado.
7. **próximo passo é botão, não instrução.** "abrir", "mostrar na pasta", "reiniciar agora", "abrir o techne" — em vez de só "reinicie para usar a versão nova".
8. **silencie o fim da rotina.** salvar nota, alternar tema, digitar: estado calmo (`salvo`), sem toast. celebre só render, build, exportação e atualização. acessibilidade: o estado terminal recebe foco ou é anunciado, e o check não depende só de cor.

## 4. como o anima, o ateliet e o techne estão hoje

**o que já está certo.** a exportação de livro é o melhor fechamento da suíte: check, nome do arquivo e os botões "mostrar na pasta" e "abrir" (`techne/src/sc/export_ui.rs:130-139`). a janela de update do ateliet oferece "Tentar novamente" no erro (`ateliet/src/panels.rs:2115-2121`) e "Reiniciar agora" na pronta (`ateliet/src/panels.rs:2106`). o cinema tem formulário decente no vazio (`techne/src/studios/cinema.rs:5008-5105`) e erro recuperável na fila (`techne/src/studios/cinema.rs:6707-6714`, `6731-6736`). o ateliet fecha a rotina de salvar com o "•" sumindo do título da aba (`ateliet/src/panels.rs:1284`, `1395`) — calmo e adequado.

**achados.**

1. **anima · atualizar, sucesso sem fecho.** `crates/anima/src/main.rs:1169-1174` termina com "suíte atualizada" na cor de acento; o log ganha "✓ concluído" (`crates/anima/src/main.rs:1065-1069`); a versão assinada só vive no log (`crates/anima/src/main.rs:992-1001`). não há o que mudou (versão anterior→nova, passos que rodaram — `crates/anima-core/src/update.rs:169-202` constrói anima, ateliet e techne) nem próximo passo: o único botão é "fechar" (`crates/anima/src/main.rs:1181`). depois de reinstalar a suíte, o anima não avisa que os apps abertos ainda são os antigos nem oferece abri-los.
2. **anima · atualizar, erro sem saída.** `crates/anima/src/main.rs:983-989` e `940-954` põem o erro no rodapé (`crates/anima/src/main.rs:1171`) e só oferecem "fechar" (`crates/anima/src/main.rs:1181`); não existe "tentar de novo". se a thread cai, `crates/anima/src/main.rs:1031-1041` escreve "a atualização parou inesperadamente" — mesmo beco.
3. **anima · abrir modo termina no nada.** `crates/anima/src/main.rs:894-909`: com `stay_open` falso (o padrão, `crates/anima-core/src/lib.rs:480`), o sucesso é a janela fechar (`crates/anima/src/main.rs:908`); o "{} aberto" é toast condicional a `stay_open` (`crates/anima/src/main.rs:905-906`). o fluxo principal do lançador não tem estado final visível.
4. **anima · toast.** `crates/anima/src/main.rs:795` guarda `(String, Instant, bool)`; desenha uma linha sem ícone nem ação (`crates/anima/src/main.rs:1770-1803`) e some em 6 s (`1771`), apagando em silêncio (`1801`). é o mesmo canal para "não gravei a config" (`crates/anima/src/main.rs:869-871`) e "não consegui abrir" (`911`).
5. **techne · cinema, render/exportação sem pico.** `techne/src/studios/cinema.rs:942-948` marca o job como done, guarda `last_export` e escreve "filme exportado: {path}" em `status`. na tela isso vira "último: {path}" em `faint` 9.0 px (`techne/src/studios/cinema.rs:6748-6755`) e o status em 9.5 px (`6756-6759`) no fundo do painel da fila; na barra de status, 22 px (`techne/src/studios/cinema.rs:6825-6841`). sem check, sem contagem, sem "abrir"/"mostrar na pasta" — que o export de livro já tem. o pico é mais fraco que o "entrou na fila" (`techne/src/studios/cinema.rs:856`).
6. **techne · cinema, salvar e erro.** `techne/src/studios/cinema.rs:1004-1012` põe "salvo em {rel}" no mesmo `status`; `export_ecproj` (`1070`) escreve "EffectCraft: {rel}". o erro de exportação (`techne/src/studios/cinema.rs:949-953`) aparece como "erro · {e}" (`6825-6827`) e some quando o próximo job começa (`889`). o diálogo de saída (`techne/src/studios/cinema.rs:552-606`) salva e fecha sem fechamento visível.
7. **techne · dev, "rodando" que nunca termina.** `techne/src/studios/dev.rs:1388` põe "rodando · {cmd}" em `status`; quando o processo acaba, `poll_run` (`techne/src/studios/dev.rs:1526-1545`) zera `running` e `child` e não toca em `status` — a barra continua dizendo "rodando · …". o único fim é "— fim ({code}) —" no log (`techne/src/studios/dev.rs:1375-1378`), sem distinguir código zero de erro nem oferecer "rodar de novo".
8. **techne · dev, um status para tudo.** `techne/src/studios/dev.rs:357` tem um só `status: Option<String>` para sucesso e erro; `export_board` (`1567-1590`), `jogo` (`1745-1759`), `save_active` (`1188-1195`) e `drc` (`1564`) escrevem todos nele, sempre em `faint` 9.5 px (`2543`, `3541`, `4871-4873`, `5692`). "exportado: …" e "não consegui exportar: …" têm o mesmo peso. a exportação de jogo conta o que saiu (`1746-1757`), mas não tem próximo passo.
9. **techne e ateliet · update pronto vira toast de 4 s.** `techne/src/update.rs:657-665` e `ateliet/src/update.rs:668-676` mandam o aviso para `notice` → toast de 4 s (`techne/src/app.rs:516-517`, `ateliet/src/app.rs:592-596`; desenho em `techne/src/panels.rs:1744-1761`, `ateliet/src/panels.rs:1734-1751`), sem ação. o botão "Reiniciar agora" existe (`techne/src/panels.rs:2213`, `ateliet/src/panels.rs:2106`), e o que mudou (`u.status.commits`) fica escondido no "Detalhes da atualização" fechado por padrão (`techne/src/panels.rs:2195`, `2200-2203`; `ateliet/src/panels.rs:2088`, `2093-2096`).
10. **techne · update falhou: a mensagem promete o que o botão não faz.** `techne/src/panels.rs:2184-2186` diz "Tente novamente", mas `2222-2227` só oferece "Procurar de novo" (`u.check()`, não `u.update()`). o ateliet já tem o primário "Tentar novamente" (`ateliet/src/panels.rs:2115-2121`).
11. **toasts e kit.** `techne/src/kit.rs:3` e `ateliet/src/kit.rs:3` dizem que o kit fornece "toasts", mas não há helper de toast, faixa ou estado final (o kit vai de `primary`/`button`/`quiet` a `cmd_enter`, `techne/src/kit.rs:484`, `ateliet/src/kit.rs:377`). os toasts moram em `panels.rs`, com struct só de texto e prazo (`techne/src/app.rs:175-178`, `ateliet/src/app.rs:180-183`): sem tom, ícone, ação nem pausa.
12. **estados vazios.** o cinema lista o vazio com saída ("nenhuma composição ainda. / crie uma nova ou importe um .ecproj.", `techne/src/studios/cinema.rs:4507-4520`). no dev são secos: "nenhum arquivo. abra uma pasta." (`techne/src/studios/dev.rs:3036-3043`), "nenhum nó tem script. no inspetor, use novo script." (`2337`), "nenhum aviso. a cena está consistente." (`2696`). nenhum oferece o botão que resolve.

## 5. mudanças propostas (executáveis nesta rodada)

1. **`techne/src/kit.rs` e `ateliet/src/kit.rs` — helpers de fecho.** adicionar `pub fn done_row(ui, glyph, title, detail, p) -> Response` (check em `p.accent_strong`, título `medium(UI)`, detalhe `faint`, fundo `p.accent_soft`, borda `p.accent_strong`) e `pub fn done_actions(ui, p, acoes: &[(&str, &str)]) -> Option<usize>` (ícones `FOLDER_OPEN` / `EXTERNAL_LINK` no padrão de `techne/src/sc/export_ui.rs:134-139`). é o que os itens 5, 6 e 8 do cinema/dev passam a usar.
2. **`techne/src/app.rs:175-178`, `ateliet/src/app.rs:180-183`, `toast()` (`techne/src/app.rs:516-517`, `ateliet/src/app.rs:592-596`) e `panels::toasts`.** `Toast` ganha `tone: Tone` (`Info | Done | Fail`) e `action: Option<ToastAct>` (`Restart`, `Open(PathBuf)`); `toast(text)` continua existindo com `Tone::Info` para não mexer nos chamadores atuais. `panels::toasts` desenha ícone e tom, pausa o relógio no hover e, quando há ação, não expira enquanto o ponteiro estiver sobre ele (`techne/src/panels.rs:1744-1761`, `ateliet/src/panels.rs:1734-1751`).
3. **`techne/src/update.rs:657-665` e `ateliet/src/update.rs:668-676`.** no `Done(Ok)`, `notice` vira toast `Tone::Done` com ação "Reiniciar agora" (mesmo caminho de `save_and_restart`: `app.save_all(); app.updater.restart()`) e o texto ganha a versão nova (os 8 primeiros caracteres de `latest`, já expostos em `techne/src/panels.rs:2201`). no `Done(Err)` (`666-670` / `677-681`), `Tone::Fail` com ação "Tentar novamente" → `u.update()`.
4. **`techne/src/panels.rs:2178-2183` e `ateliet/src/panels.rs:2071-2076`.** no `State::Ready`, mostrar acima do botão o que mudou: as 3 primeiras linhas de `u.status.commits` (`techne/src/panels.rs:2202`) em texto normal, fora do "Detalhes" fechado. em `techne/src/panels.rs:2222-2227`, separar `State::Failed` com primário "Tentar novamente" chamando `u.update()` — espelho de `ateliet/src/panels.rs:2115-2121`.
5. **`crates/anima/src/main.rs` · `update_modal` (1078-1193) e `start_update` (931-1016).** guardar no `UpdateState` o `Report.steps` e a `version` do manifesto; no sucesso, trocar o rodapé por um bloco de conclusão: check, "suíte atualizada · versão {v}", "reinstalados: anima, ateliet, techne" e os botões "abrir ateliet" / "abrir techne" (chamando `self.open(mode, ctx)`, que já existe em `crates/anima/src/main.rs:874`) + "fechar". no erro, primário "tentar de novo" chamando `self.start_update(ctx)` depois de zerar `running`/`status`, e "copiar log" via `ctx.copy_text(self.update.log.join("\n"))`.
6. **`crates/anima/src/main.rs` · `open` (874-913) e toast (1770-1803).** no sucesso com `stay_open` falso, não fechar na mesma batida: mostrar "ateliet aberto · {arquivo}" com check e fechar depois de ~1,4 s (`ctx.request_repaint_after`), em vez de `ViewportCommand::Close` imediato (`crates/anima/src/main.rs:908`). no toast, 10 s e ícone para erro; 6 s com check para sucesso.
7. **`techne/src/studios/cinema.rs` · `poll_export` (942-948) e `render_queue` (6748-6759).** trocar o rótulo `faint` por `kit::done_row` com o nome do arquivo, tamanho em `human_size` (já existe em `techne/src/update.rs:46`) e dois `icon_button_sized`: `FOLDER_OPEN` "mostrar na pasta" (`open::that(path.parent())`) e `EXTERNAL_LINK` "abrir" (`open::that(path)`), cópia de `techne/src/sc/export_ui.rs:134-139`. o mesmo bloco cobre `enqueue_current`/`pump_queue` (856, 882-888) enquanto `busy()`: o lugar do status de render é a fila, não a barra de 22 px.
8. **`techne/src/studios/dev.rs` · `poll_run` (1526-1545) e `status` (357).** no `done`, ler o código que a thread já manda em "— fim ({code}) —" (`1375-1378`) e fechar: `Fim::Ok { o_que: format!("{cmd} terminou · código {code}") }` ou `Fim::Err { causa, recuperar: "rodar de novo" }`. trocar `status: Option<String>` por `Option<Fim>` com `tone()` e renderizar com `p.error` no erro e `p.accent_strong` no sucesso (`techne/src/theme.rs:27-30`; hoje tudo em `p.faint` — `2543`, `3541`, `4871-4873`, `5692`). em `jogo` (`1745-1757`), acrescentar botão "abrir pasta" ao lado do status; em `export_board` (`1587`), idem.
9. **estados vazios do dev.** em `techne/src/studios/dev.rs:3036-3043`, botão "abrir pasta" ao lado do texto; em `2337`, botão "novo script" que chama o mesmo caminho do inspetor; em `2696`, deixar o "nenhum aviso" como está (é um bom fim).

**fora desta rodada (anotado).** `techne/src/studios/cinema.rs:552-606` (diálogo de saída) e a exportação de vídeo de `work_video.rs` seguem o mesmo padrão e podem receber o `done_row` depois.

## 6. prova sugerida

- **testes de unidade onde já há teste:** em `techne/src/panels.rs` e `ateliet/src/panels.rs`, teste de que `State::Failed` renderiza um botão primário que chama `update()` (hoje o do techne chama `check()`); em `techne/src/studios/cinema.rs`, teste de que `poll_export` com `JobEvent::Done(Ok(path))` deixa `last_export` e um status de conclusão com caminho e ação; em `techne/src/studios/dev.rs`, teste de que `poll_run` após `Disconnected` troca `status` de "rodando" para "terminou". no anima, teste de que `start_update` com falha deixa `status = Some(Err)`, `running = false` e o retry disponível; teste de que o `Report` guarda `steps` para o resumo.
- **teste de bancada (egui):** renderizar `update_window` no estado `Ready` das duas cópias e conferir que a primeira linha de commit aparece sem abrir "Detalhes"; renderizar `render_queue` com `last_export = Some(...)` e procurar os dois ícones de ação; idem `toasts` com `Tone::Done` e ação.
- **prova visual:** `TECHNE_CINEMA_DEMO=1` (já existe, `techne/src/studios/cinema.rs:305-307`), exportar um clipe curto e capturar a tela com a linha de conclusão e os botões; `ANIMA_SCREENSHOT` (`crates/anima/src/main.rs:822-825`) no modal de update após sucesso e após erro.
- **prova com pessoa (5 pessoas, 10 min):** pedir para exportar um MP4 no cinema e atualizar o app; ao terminar, fechar a tela e responder "o que aconteceu, onde está o resultado, o que você faria agora?". registrar acertos de 0 a 3 por pessoa. antes da mudança o esperado é falhar em "onde está o resultado" (só há "último: {path}" em 9 px) e em "o que fazer agora" (só há "fechar"); depois, 4–5 de 5.
- **critério de aceite (checklist):**
  - [ ] todo fluxo de artefato (exportar vídeo, exportar jogo, exportar placa, exportar livro, atualizar anima/ateliet/techne) tem estado terminal persistente com o que mudou e um botão de próximo passo;
  - [ ] nenhuma conclusão some sozinha em menos de 10 s;
  - [ ] todo erro terminal tem botão de recuperação que executa o que o texto promete;
  - [ ] "rodando · {cmd}" nunca fica na barra depois que o processo terminou;
  - [ ] abrir modo no anima deixa rastro visível mesmo com `stay_open` falso.

## fontes

- kahneman, d., fredrickson, b. l., schreiber, c. a., & redelmeier, d. a. (1993). *when more pain is preferred to less: adding a better end*. psychological science, 4(6), 401–405. https://doi.org/10.1111/j.1467-9280.1993.tb00589.x
- fredrickson, b. l., & kahneman, d. (1993). *duration neglect in retrospective evaluations of affective episodes*. journal of personality and social psychology, 65(1), 45–55. https://doi.org/10.1037/0022-3514.65.1.45
- redelmeier, d. a., & kahneman, d. (1996). *patients' memories of painful medical treatments: real-time and retrospective evaluations of two minimally invasive procedures*. pain, 66(1), 3–8. https://pubmed.ncbi.nlm.nih.gov/8857625/
- kahneman, d. (2011). *thinking, fast and slow*. farrar, straus and giroux (o "eu que lembra" e o "eu que vive").
- kane, lexie (2018). *the peak–end rule: how impressions become memories*. nielsen norman group. https://www.nngroup.com/articles/peak-end-rule/
- o vídeo citado pelo dono («20 leis de ux»), prescrição da lei 10: "termine os fluxos de forma memorável".
