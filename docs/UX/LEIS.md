# as 20 leis de ux — estudo e aplicação na suíte

> rodada de 2026-12-20. o dono mandou o vídeo «20 leis de ux para o claude
> melhorar suas interfaces» (43 s, pt-br) e pediu duas coisas: estudar cada
> lei a fundo e aplicar na suíte inteira — lançador `anima`, `ateliet` e
> `techne`. este documento é o mapa; os estudos completos, um por lei, estão
> em [`leis/`](leis/).

## o que foi feito

1. **vinte estudos independentes** (`leis/01-hick.md` … `leis/20-gradiente-de-meta.md`,
   2.688 linhas, 1.012 referências `arquivo:linha`): definição e origem em
   pesquisa, números e critérios mensuráveis, regras para ui desktop em egui,
   auditoria da suíte (o que já acerta e onde viola) e mudanças propostas.
2. **uma rodada de implementação** em arquivos disjuntos: o kit compartilhado
   (`techne/src/kit.rs` e `ateliet/src/kit.rs`), o lançador + `anima-core`, o
   hub/cromo do techne, os estúdios dev, cinema, visual, áudio, a paleta e os
   painéis do ateliet, o tracker, as configurações e a janela de atualização.
3. **provas**: `cargo test --workspace`, `cargo test -p techne --bin techne`
   (329 ok, 9 ignorados), `cargo test -p ateliet --bin ateliet` (133 ok, 8
   ignorados) e `cargo check -p techne/ateliet --all-targets` verdes.

prescrição de cada lei = o que o vídeo fala; «aplicado» = o que de fato está
no código nesta rodada, sem prometer o que ficou para depois.

## as vinte

| # | lei | prescrição do vídeo | aplicado na suíte | estudo |
| --- | --- | --- | --- | --- |
| 1 | hick | reduz as opções por tela | paleta do ateliet e paleta do dev com consulta vazia mostram ≤7 comandos fixados + «mais N — digite para filtrar»; hub sem ensino duplicado de atalhos; visual sem a segunda porta para a biblioteca; cinema com «baixar vídeo…» no menu arquivo; temas sem grade de botões preenchidos | [01](leis/01-hick.md) |
| 2 | fitts (alvo) | faça alvos de cliques grandes | `kit`: `HIT = 32`, `HIT_MIN = 28`, `ROW_H/BTN_H/MENU_H = 32`, `CHIP_H/SEG_H = 30`, `TAB_H = 40`, `icon_button` 28→32, `icon_button_sized` com piso 28, `toggle` com hit 40×28; `interact_size` 32×30 nos dois temas; lançador com alvos ≥32; trilho do techne 32, olho 28; transporte do cinema 32/28, timeline 28; M/S do áudio com vão 6, passos do beat 28; atalhos em configurações 28 | [02](leis/02-fitts-alvo.md) |
| 3 | jakob | siga padrões familiares | lançador: `←`/`→` selecionam como `1`/`2`; paleta do dev com `↑/↓` e `enter` sobre o item selecionado; `exit_dialog` salva com `enter`; `esc` sai da ferramenta e depois limpa a seleção; diálogos do hub cancelam com `esc` e enviam com `enter` | [03](leis/03-jakob.md) |
| 4 | proximidade | agrupe informações relacionadas | `kit::setting` com rótulo e controle na mesma linha (12 px) e descrição logo abaixo; rótulo «continuar» colado ao botão no cartão; cofre + recentes no mesmo painel; atalhos do rodapé em dois blocos; erro/arquivo do fundo de tela junto aos botões | [04](leis/04-proximidade.md) |
| 5 | miller | divida conteúdo em blocos | atalhos do lançador em 2 blocos; paletas em blocos fixados + «mais N»; visual sem a fileira de micro-ações; hub com uma frase por tela; `kit::group` para a lista de obras | [05](leis/05-miller.md) |
| 6 | doherty | faça as interações responderem até 400 ms | escolha de pasta do lançador roda em thread (`vault_pick` + `poll_vault_pick`, botão «escolhendo…»); estado pressionado imediato (`is_pointer_button_down_on`) nos botões do lançador e nos widgets do kit (linha, aba, segmentado, chip, menu); `press_mix` testado | [06](leis/06-doherty.md) |
| 7 | von restorff | destaque a ação principal | lançador: botão do cartão preenchido só no cartão selecionado, nunca por hover; modal de atualização com uma ação preenchida por estado; hub: «nova obra» só é primário sem faixa `continuar`, «coletar obra» só quando pronta, ação de estúdio muda no hover; cinema: só um «exportar» preenchido (barra × fila); visual com um primário; áudio com «tocar beat» secundário; temas com «instalar» secundário | [07](leis/07-von-restorff.md) |
| 8 | fitts (distância) | coloque as ações importantes por perto | «apagar» sai de perto de duplicar/criar e vai para o menu de contexto; «excluir a obra» e «remover o fundo» afastados dos botões benignos e com dois cliques; `ask_dialog` com «cancelar» à direita e perigo à esquerda; transporte do áudio agrupado; vão maior entre M/S; botões de diálogo junto ao conteúdo | [08](leis/08-fitts-distancia.md) |
| 9 | posição serial | coloque o essencial primeiro | hub: `↵ continuar` é a primeira dica; tracker com `hoje` no primeiro slot e `panorama` no último; paletas começam pelos comandos fixados (nova nota, salvar, buscar…); «enviar para obra» ordenado por `updated` | [09](leis/09-posicao-serial.md) |
| 10 | pico-fim | termine os fluxos de forma memorável | lançador: bloco de conclusão com `✓`, versão, «reinstalados: anima, ateliet, techne», «abrir ateliet/techne» e «fechar»; erro com «tentar de novo» e «copiar log»; cinema com faixa `kit::done_row` «filme exportado» + «abrir»/«mostrar na pasta»; áudio com `done_row` «exportado»; techne: retry real em «tentar novamente» e commits visíveis no estado pronto | [10](leis/10-pico-fim.md) |
| 11 | zeigarnik | mostre o progresso de forma visível | lançador: barra de 4 px + «passo N de M · faltam K» durante a atualização e «concluída» no fim; obra do techne com `kit::progress` «etapa X de Y · falta(m) N»; hoje do ateliet com «faltam N» e chip «Tarefas · n em aberto» | [11](leis/11-zeigarnik.md) |
| 12 | navalha de occam | simplifique interfaces complexas | lançador sem o sobretítulo, o parágrafo e o «a suíte»; hub com uma explicação de «obra» por tela e rodapé só «esc obras»; visual sem subtítulos, sem título repetido e sem micro-ações; cinema com rodapé de 3 dicas; ateliet sem o modo duplicado na barra de status | [12](leis/12-occam.md) |
| 13 | tesler | use padrões sensatos | o lançador absorve a complexidade: normaliza o caminho digitado, aceita `--flag=valor`, valida `--studio` com a lista certa e mantém o comportamento padrão de `enter` = continuar; paletas e tracker com padrões fixados (primeiro item previsível, `hoje` primeiro) | [13](leis/13-tesler.md) |
| 14 | postel | previna erros de forma proativa | `crates/anima-core/src/input.rs`: `split_input` (trim, aspas externas, `\ `, `~`, relativo), `normalize_vault_input`, `normalize_file_input`, `parse_theme_input` (caixa/alias) com erros tipados; CLI usa os normalizadores e mensagens com causa + dica; testes de tabela | [14](leis/14-postel.md) |
| 15 | murphy | torne os erros recuperáveis | lançador: erro de atualização mantém o modal, oferece retry e copiar log; cinema: `unsaved()` cobre composição nova, `save` guarda o erro e mantém `dirty`, nova composição pede confirmação; hub/dev/configurações: ações destrutivas com dois cliques; `ask_dialog` não confirma exclusão com `enter` | [15](leis/15-murphy.md) |
| 16 | lei da semelhança | mantenha a consistência dos padrões | os dois `kit.rs` têm o mesmo bloco de constantes (`HIT`, `HIT_MIN`, `ROW_H`, `BTN_H`, `CHIP_H`, `SEG_H`, `MENU_H`, `TAB_H`) e os mesmos helpers novos (`group`, `done_row`, `progress`, `clamp_fraction`, `danger_quiet`, `contrast_text`); `danger` escolhe texto por contraste; `interact_size` igual nos dois temas | [16](leis/16-semelhanca.md) |
| 17 | conectividade uniforme | conecte visualmente os elementos relacionados | lançador: cofre e chips de recentes num único contêiner com fio interno, rótulo «continuar» colado ao botão; hub: lista de obras em `kit::group`; ribbon do ateliet com fios verticais entre grupos; transporte do áudio em `Frame` próprio; painéis do dev e do cinema seguem o mesmo padrão | [17](leis/17-conectividade-uniforme.md) |
| 18 | parkinson | reduza o tempo para completar uma tarefa | escolha de pasta assíncrona; paleta do dev executa o item selecionado e abre com `⌘P`/`⇧⌘P`; `enter` no hub abre «continuar», `1`/`2` selecionam e `enter` abre; botões de concluir etapa com hit ampliado no tracker | [18](leis/18-parkinson.md) |
| 19 | carga cognitiva | revele a complexidade aos poucos | modal de atualização com status curto e log técnico fechado em «detalhes técnicos»; hub e visual sem textos repetidos; cinema com «baixar vídeo» no menu e só 3 atalhos no rodapé; techne: «escolher pasta…» dentro dos detalhes da atualização; lançador sem parágrafo explicativo | [19](leis/19-carga-cognitiva.md) |
| 20 | gradiente de meta | faça a conclusão parecer mais próxima | lançador com «passo N de M · faltam K» e barra proporcional; hub com «etapa X de Y · falta(m) N»; tracker com onboarding «passo 1 de 2» / «passo 2 de 2 · 1 de 2 hábitos» e etapas nomeadas («etapa x de y») no próximo passo e no aviso de conclusão | [20](leis/20-gradiente-de-meta.md) |

## segunda onda (continuação, mesmo dia)

- **doherty / parkinson**: atualização do `anima` otimista (assinatura e hash na
  thread, `UpdateMsg::Plano`); preview do cinema renderiza em thread e só troca
  a textura quando o quadro chega; render FL e parada de gravação do áudio não
  bloqueiam mais o clique; hub do techne sem `scan` no quadro
  (`vault_layout::summarize(&v.files)`); `leave_studio()` salva o estúdio antes
  de abrir nota; `focus_pending` no editor do ateliet; paleta com foco pedido
  uma vez; `⌘⌥L/C/A/D` para os estúdios na paleta do ateliet; o lançador passa
  `--continue` ao techne quando não há arquivo recente (que abre direto o
  último estúdio/obra pelo `hub.json`).
- **postel / tesler / murphy**: `Config::load_checked()` preserva o original em
  `config.json.bak` e avisa; `theme` em qualquer caixa sobrevive à migração;
  `Config::save_to` atômico com `sync_all` e sync da pasta; `continue_file`
  percorre os recentes e pula arquivos apagados; `vault_of` deriva o cofre do
  arquivo (`--file` fora do último vault); `--studio <nome>` sem `--open` já
  implica techne; `write_atomic` dos dois cores ganha `file.as_file().sync_all()`
  + `sync_dir` best-effort; `save_session` do ateliet atômico com toast em
  falha; `delete`/`rename` avisam quando o save falha; `unsaved()` do cinema já
  cobre composição nova, `save` guarda erro e mantém `dirty`, nova composição
  pede confirmação; `--continue` no techne com fallback para o hub.
- **hick / miller / posição serial / carga**: paleta principal do techne com
  `PINNED` (≤7: nova nota, alternar, buscar, salvar, modo leitura, journal,
  tracker) + grupos + «mais N — digite para filtrar»; `⌘P`/`⇧⌘P`; `⇧⌘J`/`⇧⌘T`
  para journal/tracker; esquema do dev com 6 chips + «mais símbolos…» (12 no
  total) e contadores só no tooltip; shader GLSL e «como usar» recolhidos em
  «detalhes técnicos (GLSL)»; aba «assetlib» → «luz»; fila de render do cinema
  com «faltam n quadros» (`queue_frames_left`, `queue_running_label`).
- **zeigarnik / gradiente de meta / pico-fim**: «faltam n quadros» na fila;
  `kit::done_row` no aviso de render FL pronto; fila com barra com trilho +
  preenchimento via `kit::clamp_fraction`.
- **semelhança / von restorff**: constantes de forma iguais nos dois kits
  (`BTN_RADIUS`, `BTN_ICON`, `BTN_FONT`, `CHIP_RADIUS`, `ICON_BTN`,
  `EYEBROW`, `EYEBROW_TRACK`), `button` com os mesmos números, `chip` do
  ateliet vira retângulo arredondado como o do techne (nunca pílula);
  biblioteca do scriptorium e tracker (techne e ateliet) com um só primário
  por tela; `entrar no estúdio` deixa de refrescar duas vezes no boot.

## provas

```text
cargo test --workspace                                  ok (anima 12+25, anima-core 25+66, anima-clean 25+7)
cd techne && cargo test -p techne --bin techne          340 passed, 0 failed, 9 ignored
cd techne && cargo test -p techne_core --lib            499 passed, 0 failed, 1 ignored
cd ateliet && cargo test -p ateliet_core --lib          260 passed, 0 failed, 1 ignored
cd ateliet && cargo test -p ateliet --bin ateliet       134 passed, 0 failed, 8 ignored
cargo check -p techne --all-targets                     ok, sem warnings
cargo check -p ateliet --all-targets                    ok, sem warnings
cargo fmt --all --check (workspace raiz)                ok
```

- `kit::tests` (4 em cada app): constantes no piso, `clamp_fraction`,
  `contrast_text`, alocação mínima dos primitivos.
- `anima-core::input::tests`: tabela de entradas sujas (aspas, `~`, `\ `,
  relativo, vazio, não existe, não é pasta, tema em maiúsculas).
- `anima::tests`: `press_mix`, `step_progress` (vazio, meio, fim ok, erro).
- `techne`: `hub_hints` (continuar primeiro), `obra_progresso`, paleta do dev
  (seleção/`enter`), cinema (nova composição suja, exportação), áudio, etc.
- `ateliet`: paleta fixada, `confirm_list`, abas do tracker, `step_notice`,
  onboarding com 1 hábito.
- dois testes de layout que quebraram com os alvos maiores foram corrigidos
  na causa: `work_video.rs` (nos dois apps) reservava 72 px para dois botões
  de 28; agora reserva 80 px (dois de 32) e o campo de url usa `kit::HIT`; o
  teste de arrastar imagem no painel lateral passou a usar a chave da imagem
  que o clique de fato abriu.

## o que ficou de fora (honesto)

- **threads e io pesado** (doherty/parkinson): trocar de estúdio ainda faz
  `refresh` síncrono no techne; o hub ainda faz um `stat` por quadro para
  `Bridge::found()` (binário do ateliet); a gravação de sessão do techne e o
  estado dos estúdios ainda não têm debounce; o `--continue` do techne só
  retoma o que está em `.obsidian/techne/hub.json`.
- **tokens e raios** (semelhança): `design/TOKENS.md` pede raio 2 em
  controles; os kits usam raio 7 (`BTN_RADIUS`/`CHIP_RADIUS`) e raio 8 em
  poucos contêineres. unificar raios/cores ao `TOKENS.md` fica para uma
  rodada visual dedicada; a lei da semelhança foi aplicada como paridade
  entre os dois kits.
- **telas densas** (hick/carga): ribbon do ateliet (13 ícones), gaveta de
  efeitos do cinema, biblioteca de temas e a barra de projeto do áudio ainda
  têm mais ações do que o teto proposto; só o essencial foi cortado.
- **o que mais ficou anotado nos estudos**: frequência de uso persistida nas
  paletas (`commandUsage`), agrupamento de recentes na paleta de arquivos,
  aviso de corte dos 60 resultados, persistência do foco de projeto no
  tracker, backup de versão anterior de notas (`.ateliet/backups`), `parse_hex`
  tolerante nos configs, e a verificação de update com `done`/`failed_step`
  por passo.
- **sem screenshot novo**: o app gráfico não foi aberto nesta rodada; a
  prova é teste + `cargo check` (e `ANIMA_SCREENSHOT` continua disponível).
- o agente de limpeza `anima-clean --targets` (a cada 5 min) foi instalado
  nesta mesma rodada; detalhes em `docs/LIMPEZA.md`.
