# 20 — efeito gradiente de meta (goal-gradient)

> lei 20 do vídeo "20 leis de ux para o claude melhorar suas interfaces". prescrição: **faça a
> conclusão parecer mais próxima**. auditoria de 2026-12-20 de `crates/anima`, `ateliet/` e `techne/`;
> nada aqui foi medido com usuários ainda.

## 1. o que é

**definição.** o esforço cresce perto de uma meta visível: quanto menor a distância percebida até a
chegada, mais rápido se avança — e mais caro fica abandonar.

**origem.** hull (1932, *psychological review* 39(1):25–43) viu em labirintos com ratos que a reação
à meta se condiciona mais forte aos estímulos que a antecedem, num gradiente "positivamente
acelerado", logarítmico. kivetz, urminsky e zheng (2006, *journal of marketing research*
43(1):39–58) mostraram o efeito em humanos: cliente de café compra mais rápido perto do 10º
carimbo; usuário de um site de avaliação de músicas avalia mais por visita perto do prêmio.

**mecanismo.** três peças, não uma:
- *distância relativa, não absoluta:* o esforço é função da **proporção da distância original que
  ainda falta**; por isso 2 carimbos de bônus num cartão de 12 mudam a percepção com o mesmo
  trabalho restante (10 compras).
- *progresso dotado (endowed progress):* nunes e drèze (2006, *jcr* 32(4):504–512) — virar uma
  tarefa de 8 passos numa de 10 com 2 já feitos reenquadra-a como "já começada e quase terminando",
  não "nem começou".
- *fim visível:* só há gradiente se a chegada estiver à vista — meta finita, contável e com unidade
  ("4 etapas", "7 passos", "3 hábitos"). meta infinita ("escreva mais") não tem perto.

## 2. números e critérios práticos

- café (kivetz et al. 2006; 949 cartões completos, ~10 mil compras): o intervalo médio entre compras
  caiu 0,7 dia do primeiro ao último carimbo (~20% de aceleração); o cartão médio fechou em 24,6 dias
  contra 29,4 dias no ritmo inicial (~16%, quase 5 dias a menos).
- progresso ilusório (108 clientes): cartão de 12 com 2 carimbos de bônus fechou em 12,7 dias contra
  15,6 dias do cartão de 10 (20% mais rápido; medianas 10 vs 15 dias); distância restante 0,83 vs 1,00.
- lavagem de carro (nunes e drèze 2006; 300 cartões): 8 carimbos vs 10 com 2 dados → 34% vs 19% de
  resgate (χ²(1)=8,1, p<0,01); intervalo entre visitas 2,9 dias menor. o efeito depende de a tarefa
  parecer já iniciada. ressalva honesta: são estudos de consumo, não de software; em ui desktop o
  efeito é plausível, não garantido.

**critérios práticos.**
- **os dois números juntos:** "x de y" (âncora: quanto já se andou) e "faltam n" (distância: o que
  resta). "faltam 0" não existe em ui: vire "pronto"; "x de 0" vire "nenhum passo".
- **crédito ao parcial já feito:** ao abrir, contar o que já existe (produtos ligados à obra, hábitos
  marcados, passos cumpridos) e mostrar `x de y` antes de qualquer ação; nunca reiniciar em 0 no meio
  do caminho (troca de aba, reabertura, nova tentativa após erro).
- **barra com começo e fim:** trilho visível + preenchimento com `clamp(0, 1)`; até ~7 unidades,
  segmentos ou marcos; acima, barra contínua com `x/y` ao lado. barra sem trilho e sem rótulo não é
  progresso. meta longa tem um vale no meio: prefira blocos curtos ("etapa 2 de 5").
- **passos numerados:** "passo 2 de 4 · build techne" (índice, total e nome do passo atual); spinner
  só como reforço, nunca como única informação.
- **celebrar a chegada:** estado distinto e persistente ("suíte atualizada · 7 de 7", "pronta para
  coletar", "tudo feito por hoje"); falha também diz onde parou ("parou no passo 3 de 7 · faltam 5").
- **como medir:** a casa é local-first, sem telemetria por padrão. (a) teste de tarefa com 5–8
  pessoas: concluiu? em quanto tempo? onde parou? (b) taxa de conclusão antes vs depois; (c) log
  local opcional (`inicio`, `avanco`, `fim`, `abandono` + tempo) para ver se os intervalos entre os
  últimos passos são menores que os iniciais (aceleração); (d) pergunta direta: "quantos passos faltam?".

## 3. regras para ui desktop egui

1. **número primeiro, pixel depois:** a conta mora no core, em função pura
   `(feitos, total) -> { fracao, faltam, rotulo }` testada; a ui só pinta.
2. **sempre "x de y" + "faltam n", com unidade:** "passo 2 de 7 · faltam 5", "3 de 4 etapas · falta
   cinema"; `total == 0` → "nenhum passo"; `faltam == 0` → "concluído"/"pronta para coletar".
3. **barra = trilho + preenchimento + rótulo:** trilho sempre desenhado (mostra começo e fim),
   `fracao.clamp(0.0, 1.0)`, segmentos quando o total é pequeno, texto ao lado — não só cor.
4. **crédito na entrada:** ao abrir ou retomar um fluxo, conte o que já está feito e mostre `x de y`;
   não volte a barra para 0.
5. **nomeie o atual e o próximo:** "passo 3 de 7 · build techne · depois build ateliet"; se o próximo
   não é conhecido, não invente.
6. **a chegada é um estado, não um piscar:** ✓, cor de destaque e uma frase com o total, mantidos até
   fechar o painel; nada de toast que evapora.
7. **não invente progresso:** só credite o que aconteceu; no anima, `Report.steps` inclui o passo que
   falhou — falha não conta como feito.
8. **não use onde não há meta do usuário:** render que a pessoa só quer deixar rodando merece etapa e
   tempo, não celebração; nem gradiente para empurrar ação de interesse do app.

## 4. como anima, ateliet e techne estão hoje

**anima — atualização da suíte (a maior lacuna).**
- `UpdateState` guarda `open`, `running`, `log`, `status`, `suite`, `rx` (`crates/anima/src/main.rs:755-762`): não existe "feitos", "total" nem passo atual; o canal só carrega linha de log ou fim (`main.rs:749-752`, `1008-1015`).
- o plano é uma `Vec<Step>` de `update::plan` (`crates/anima-core/src/update.rs:134-204`); `run_with` ecoa `$ comando` e empurra o rótulo do passo para `Report.steps` antes de rodá-lo (`update.rs:274-278`): o total existe, mas nunca chega à ui.
- o modal mostra spinner com "atualizando…" (`main.rs:1161-1167`), o log cru (`main.rs:1143-1155`) e, no fim, "✓ concluído" (`main.rs:1065-1069`) ou "suíte atualizada" (`main.rs:1169-1174`): o fim é comemorado, o meio é cego — a pessoa vê `$ cargo build --release` rolando sem saber se faltam 1 ou 5 passos. a assinatura é conferida na thread da ui antes de qualquer contagem (`main.rs:976-981`) e a recusa é exemplar ("nenhum passo rodou", `main.rs:985-987`), só não diz "0 de 7"; `--verify-update` dá uma linha só (`main.rs:160-174`).

**techne — hub, obras, fila e exportação.**
- hub: "continuar" mostra `{done}/{roles}` + "falta visual · audio" ou "pronta para coletar" (`techne/src/studios/home.rs:619-623`); `work_row` repete barra + `{done}/{roles}` + "falta …" (`home.rs:1314-1356`, `1373-1385`); cabeçalho "N em montagem · M prontas" (`home.rs:666`). bom. a conta `roles - missing.len()` está duplicada na ui (`home.rs:620`, `1316`, `1377`) em vez de morar no core (`techne/core/src/techne.rs:135-146`, `194-196`).
- vista da obra: o pipeline numera os nós pela posição `{:02}` (`home.rs:895`) e o nó vazio diz só "falta" (`home.rs:908`); perto do título há apenas "coletar obra" (`home.rs:835`). sem "1 de 3 · faltam 2" e sem dizer qual é o próximo papel (ao coletar, a nota lista `## Faltando`, `techne/core/src/techne.rs:362`).
- onboarding: `onboarding_band` ("primeiro uso") explica em prosa dois passos (`home.rs:460-476`), sem "passo 1 de 2", e some quando o 1º produto existe — condição `products == 0 && works.is_empty()` (`home.rs:641-643`): a linha de chegada some antes de ser cruzada.
- melhor precedente da casa: meta de escrita com barra + "% de N palavras · faltam {dias} dias, {palavras} palavras por dia" (`techne/src/sc/library.rs:154-168`, barra com `clamp` em `library.rs:60-66`); falta só o "x de y palavras".
- fila de render: cabeçalho "N na fila · D prontos · F falharam" (`techne/src/studios/cinema.rs:6577-6596`); linha com "na fila" / "{:.0}%" / "pronto" / "falhou" (`cinema.rs:6630-6635`); a barra do job em execução é um traço de 1,5 px no rodapé, sem trilho e sem "faltam n quadros" (`cinema.rs:6676-6682`), com progresso arredondado em passos de 0,04 (`cinema.rs:929-937`). o total de quadros existe (`techne/core/src/compositor.rs:1325`), mas o callback só entrega a fração (`compositor.rs:1349`).
- exportação: o botão do topo vira "renderizando…" sem porcentagem (`cinema.rs:4328-4337`); no fim, status "filme exportado: {path}" (`cinema.rs:943-946`). quem exporta o mp4 aberto não vê gradiente nenhum, só o spinner da fila.

**ateliet — tracker (hábitos, tarefas, projetos).**
- hoje: anel com "%" (`ateliet/src/tracker_ui/hoje.rs:56`), título "dia livre" / "um passo de cada vez" / "faltam N" / "tudo feito por hoje" (`hoje.rs:59-67`) e legenda "{done} de {total} concluídos" (`hoje.rs:73`): o fluxo mais alinhado à lei. a semana só aparece em cartão largo (`hoje.rs:90-99`); o grupo mostra `{done}/{total}` sem unidade (`hoje.rs:140`); a chegada é só texto (sem ✓ nem destaque no anel) e não nomeia o próximo hábito pendente.
- projetos: cartão com barra + "%" (`ateliet/src/tracker_ui/projetos.rs:330-336`) e `done/total` só quando há etapas (`projetos.rs:357-359`); anel com "%" e legenda "manual"/"etapas" (`projetos.rs:687-690`); a caixa "próximo passo" descarta o índice da etapa com `let _ = index;` (`projetos.rs:699-722`) — "etapa 2 de 5" está a um caractere de distância. a conta já é do core (`ateliet/core/src/tracker/projects.rs:389-399`); a lente "quase lá" usa `progress() >= 0.7` (`projetos.rs:147`).
- avisos: fim de etapa diz "agora, {next}" ou "cumpriu todas as etapas", sem "etapa x de y" (`ateliet/src/tracker_ui/mod.rs:568-580`); concluir projeto diz "{name} está no mundo" (`mod.rs:549-550`).
- onboarding: "comece com dois hábitos" (`hoje.rs:165`) sem "1 de 2", e some com um hábito ativo (`hoje.rs:109-112`); tarefas não têm barra própria, delegam a "hoje" via chips (`hoje.rs:77-88`).

## 5. mudanças propostas (executáveis nesta rodada)

**anima**
- `crates/anima-core/src/update.rs`: `pub struct Progresso { feitos: usize, total: usize }` com `fraction()` (`clamp(0.0, 1.0)`, `total == 0` → 0), `faltam()` (`saturating_sub`) e `rotulo()` ("passo 2 de 7 · faltam 5", "7 de 7 · concluído", "nenhum passo"); `pub fn progress_fraction(feitos, total) -> f32`; `run_with_progress(plan, runner, line, passo)` chamando `passo(indice_1based, total, &Step)` antes de cada passo — `run_with` delega com closure vazia e `run_tracked` usa `ProcessRunner`.
- `crates/anima/src/main.rs`: `UpdateMsg::Passo { indice, total, rotulo }`; `UpdateState` ganha `progresso: Progresso` e `passo_atual: Option<String>`; `start_update` fixa `total = update::plan(&suite.root).len()` (pura) antes de `prepare_verified`, mostra "0 de N · conferindo assinatura" e, na recusa, "0 de N · nenhum passo rodou"; `poll_update` atualiza `feitos = indice - 1`; `update_modal` troca o spinner sozinho por trilho de 4 px (`p.rect_filled`, `skin.border` + `skin.accent`) com `Progresso::rotulo()` + nome do passo; no fim, "suíte atualizada · N de N".

**techne**
- `techne/core/src/techne.rs`: `Work::progress(&self) -> (usize, usize)` (feitos = `total - missing().len()`, total = `roles().len()`) e `progress_fraction` reutilizável; `home.rs` usa `w.progress()` em `619-623` e `1314-1319` e ganha `fn obra_progresso(w: &Work) -> String` ("1 de 3 etapas · faltam 2: visual · audio" / "3 de 3 · pronta para coletar"), testável sem egui.
- `techne/src/studios/home.rs` (`work_ui`): `obra_progresso` sob o título (perto de `835`); cabeçalho do pipeline (`864-871`) vira "o pipeline · 1 de 3 prontos · próximo: visual", destacando o nó do próximo papel e nomeando o papel no nó vazio (`908`).
- `techne/src/studios/cinema.rs` + `compositor.rs`: `export_scaled` emite `(feito, total)` de quadros (`compositor.rs:1349` já tem `i + 1` e `total`); `JobEvent::Progress { feito, total }`; a linha do job mostra "{:.0}% · faltam {n} quadros" com trilho + preenchimento (`job.progress.clamp(0.0, 1.0)`); cabeçalho "N na fila · R renderizando · D prontos · F falharam"; botão do topo com "renderizando… {:.0}%" do job ativo (`cinema.rs:4328-4337`).
- `home.rs` (`onboarding_band`): dois segmentos + "passo 1 de 2 · faça o primeiro produto", "passo 2 de 2 · faça o segundo produto", "falta 1: crie a obra"; condição em `641` vira `products < 2 && works.is_empty()`.

**ateliet**
- `ateliet/src/tracker_ui/projetos.rs`: usar o `index` de `699-722` para "próximo passo · etapa {index+1} de {total}"; sem etapas e com `explicit_progress`, rotular "meta manual" (não há "faltam n" honesto).
- `ateliet/src/tracker_ui/mod.rs`: `finish_step` (`568-580`) avisa "etapa {done} de {total} · agora, {next}" e "{name}: {total} de {total} etapas cumpridas", via função pura `step_notice(nome, done, total, next)`.
- `ateliet/src/tracker_ui/hoje.rs`: onboarding "passo 1 de 2 · escolha o primeiro hábito", visível enquanto houver menos de 2 hábitos ativos (hoje some com 1, `109-112`); no cartão, nomear o primeiro hábito pendente em "faltam N"; na chegada, ✓ e anel em `accent_strong`; grupo como "{done} de {total}".

## 6. prova sugerida

- **unitários (sem tela):** em `update.rs`, `progress_fraction(0, 0) == 0.0`, `(3, 7)` ≈ 0.4286, `(7, 7) == 1.0`, `(9, 7) == 1.0`; `faltam(7, 9) == 0`; `rotulo` nunca diz "passo 0" nem "faltam 0"; `run_tracked` num plano de 3 passos com runner falso emite `(1,3)`, `(2,3)`, `(3,3)`; com falha no 2º, o `Report` tem 2 rótulos mas só 1 passo concluído. em `techne.rs`, `Work::progress()` de livro vazio `(0, 3)`, com 1 produto `(1, 3)`, cheio `(3, 3)`, `WorkKind::Other` `(0, 5)`. em `home.rs`, `obra_progresso` nos três estados; no ateliet, `step_notice` com e sem próximo passo. comandos: `cargo test -p anima-core update`, `cargo test -p techne-core`, `cargo test -p techne`, `cargo test -p ateliet` (conferir os nomes dos pacotes no workspace antes).
- **visual:** `ANIMA_SCREENSHOT` (já existe, `main.rs:822`) com o modal em três momentos (0 de N, meio, concluído); no techne, hub com obra em 1/3, 2/3 e 3/3, vista da obra com "próximo: …" e fila com um job rodando mostrando "faltam n quadros"; no ateliet, "hoje" com 0/3, 2/3 e 3/3.
- **teste de tarefa (n=5):** "quantos passos faltam para a atualização terminar?" e "quanto falta para a obra ficar pronta?"; sucesso = responder o número certo sem abrir o log nem contar à mão.
- **métrica:** em log local opcional, comparar o intervalo entre os últimos e os primeiros passos (aceleração) e a taxa de conclusão antes/depois; se não houver diferença em n pequeno, dizer isso — não alegar ganho.

**fontes:** hull (1932) doi:10.1037/h0072640; kivetz, urminsky & zheng (2006) doi:10.1509/jmkr.43.1.39; nunes & drèze (2006) doi:10.1086/500480.
