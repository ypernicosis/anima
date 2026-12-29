# Techne EDA — estudo de UI/UX da área PCB

> **estudo apenas.** nada de código de produção foi alterado nesta rodada. este
> documento mede o estado atual da área PCB (`mode: "pcb"`), confronta com as
> quatro referências obrigatórias, aplica as leis/skills de design da casa e
> propõe uma arquitetura de informação + plano de fatias pequenas para a onda
> de implementação seguinte.
>
> data: 2026-12-29 · base: `techne` HEAD `bd7fbb4` (o estudo leu o código
> desse HEAD; alterações concorrentes de outros agentes ficam fora do escopo) · escopo:
> `techne/src/studios/dev.rs`, `techne/src/studios/dev/pcb_ui.rs` (9.675
> linhas), `board_lib.rs`, `board_drc.rs`, `board_spice.rs`,
> `pcb_preview.rs`, `techne/core/src/eda.rs` + `eda/*`, testes e docs
> (`PCB.md`, `PARIDADE_TECHNE_EDA.md`, `UX.md`, `design/TOKENS.md`,
> `docs/UX/LEIS.md`).

## 0. Sumário executivo

**o que já está bom (preservar).** o Techne EDA é um editor de 2 camadas
funcional de ponta a ponta: três palcos (`esquema · placa · montagem`), inspetor
de quatro abas (`objeto · redes · camadas · verificação`), drawers de biblioteca
e simulação, folhas de revisão/sincronização/importação/fabricação/histórico,
undo unificado com autosave atômico, backup antes de substituir, cross-probe,
`⌘K` com prefixos, 27 regras de DRC/ERC/paridade com âncora e `ir para o
problema`, simulação derivada do esquema, pacote Gerber/Excellon/BOM/posição,
visualizador Gerber com conferência geométrica, montagem 2D/3D e uma prévia
2D/3D GPU/CPU (`techne_render`/`techne_eda_3d`) já assíncrona. o cromo
papel/nanquim/azul, os alvos de 28–32 px, os cartões da biblioteca, a barra de
status e o canvas verde com cobre dourado/azul são identidade forte e estão
corretos.

**os maiores problemas (por impacto).**

1. **teclado quebrado no gesto mais importante.** `handle_pcb_keys` consome
   `Esc` incondicionalmente antes do palco (`pcb_ui.rs:485-492`), e
   `schematic_stage`/`board_stage` esperam consumir o mesmo `Esc`
   (`pcb_ui.rs:2799`, `3548`). `consume_key` remove o evento do frame (egui
   0.38, `input_state/mod.rs:712-732`): **`Esc` não cancela rota, fio,
   ferramenta nem limpa seleção**; só fecha a biblioteca. isso contradiz a lei
   central da área e o próprio `PCB.md`.
2. **desenhar fios no esquema é impossível para pinos fora da grade de 2,5 mm.**
   `fonte` e `transistor` têm pinos em `y = ±6 mm` (`core/src/eda.rs:65-74`),
   enquanto fio/rótulo/colocação usam `snap(..., 2.5)` (`pcb_ui.rs:3185`,
   `3269`, `3382-3407`) e o arrasto de componente usa `1.25`
   (`pcb_ui.rs:3308`). `6` não é múltiplo de 2,5 nem de 1,25, e a netlist só
   une com tolerância de 0,15 mm (`eda.rs:294`). não há ímã de pino. mover um
   componente para fora da grade de 2,5 mm quebra a ligação de todos os pinos.
3. **arrastar na placa faz a coisa errada.** com uma pegada selecionada,
   `drag_started` usa `fp_at(...).or(self.sel_fp)` **antes** de testar via
   (`pcb_ui.rs:4295` vs `4304`): arrastar o vazio ou uma via move a pegada
   selecionada. arrastar um pad move o pad dentro da pegada (não a pegada), e
   `Del` sobre um pad **remove o pad da pegada** (`pcb_ui.rs:4279-4286`,
   `4547-4557`).
4. **erros e conclusões invisíveis atrás do scrim.** dezenas de operações de
   folha escrevem só em `self.status` (barra no cabeçalho, atrás do scrim
   escurecido). exemplos: erro de exportação/iBOM em `sheet_fab`
   (`pcb_ui.rs:2321-2347`), falha de backup em `apply_import` que fecha a folha
   (`1007-1033`), `novo projeto` (`1944-1984`), `histórico` (`1384-1391`). o
   `sheet_fab` ainda lista uma saída sem as camadas de seda (`2248-2251`) que
   o pacote realmente gera (`fab.rs:641-652`).
5. **dois fluxos de fabricação e três “3D”.** a folha `fabricar…` grava
   `Dev/fabricacao/<slug>/` com pré-voo (`pcb_ui.rs:2184-2355`) e a prévia
   real tem outro botão `fabricar ZIP…` que usa `techne_eda_fab` sem pré-voo
   (`pcb_preview.rs:367-410`, `1032-1034`). convivem o 3D isométrico da
   montagem (`desenho 3D` em egui), o 3D raytracing da prévia e o `visualizador
   Gerber`, com controles e promessas diferentes.
6. **verificação cara e desonesta na borda.** `drc` é O(n²) e síncrono
   (`checks.rs:334+`; benchmark existente em `core/tests/eda_bench.rs`:
   1.000 trilhas = 6,36 ms, 2.000 = 25,10 ms — ~600 ms projetados para 10k),
   chamado em 51 pontos da UI; `ratsnest()` roda **por quadro** no palco placa
   (`pcb_ui.rs:3835-3839`), e `net_island_count`/`net_length` rodam por rede a
   cada quadro no inspetor (`pcb_ui.rs:6712-6713`). o pré-voo usa
   `ratsnest()` cru e ignora severidade/exclusões das regras
   (`fab.rs:798-808`; `pcb_ui.rs:2191-2198`), então o chip do topo pode dizer
   “sem problemas” enquanto o pré-voo acusa conexões abertas (ou vice-versa).
7. **estado de UI duplicado/errado.** a placa desenha grade de 2,5 mm
   (`pcb_ui.rs:3818-3831`) mas o snap é 1,25 mm e a barra diz “grade 1,25 mm”
   (`4038`, `4485`); `F.SilkS` e “referências” compartilham `show_refs`
   (`6825-6828`, `6856`, `6862-6866`); o inspetor tem largura fixa de 328 px
   (`2938`, `3677`); as 10 folhas têm tamanhos fixos (ex.: Gerber 820×650 em
   `2407`) numa janela mínima de 640×400 (`main.rs:114`); a barra de status
   pinta dois textos sem clip/colisão (`chrome.rs:124-150`).
8. **acessibilidade incompleta apesar do AccessKit ligado.** `eframe` tem
   `accesskit` (`Cargo.toml:132`), mas os widgets do `kit` (chips, abas,
   `icon_button`, `Row`, segmented) são pintados à mão com `Sense::click`,
   sem nome acessível e sem anel de foco visível (`kit.rs:50-67`, `187-244`,
   `555-583`; cartões da biblioteca em `pcb_ui.rs:8123-8168`, `8187-8238`);
   o canvas só responde a ponteiro; textos de 8,5–10 px são comuns; há
   contrastes quebrados (`p.text` sobre `canvas_dark()` no editor de peça,
   `1582`; `canvas_selected()` como texto sobre papel em `3646`).
9. **persistência/undo com furos.** `PcbSnap` não guarda a biblioteca
   (`dev.rs:265-270`), então importar `.kicad_mod/.kicad_sym` ou criar peça
   não é desfazível apesar do doc dizer que é; `has_unsaved_work` ignora
   `pcb_dirty`/`sch_dirty` (`dev.rs:1848-1850`), então fechar a janela nos
   ~300 ms antes do autosave pode perder a última edição; arrastar os campos
   de largura/via grava `preferencias-pcb.json` a cada tique (`pcb_ui.rs:
   3663-3665`).
10. **paleta com ranking prometido e não entregue.** `palette_items` só faz
    `contains` na ordem de inserção e trunca em 40 (`pcb_ui.rs:7440-7760`);
    comandos vêm primeiro, então buscar `R1` sem `@` pode ser engolido por
    comandos; a paleta é calculada duas vezes por quadro (`7904`, `7950`).

**proposta em uma frase.** preservar os três palcos, o inspetor de quatro abas,
os drawers, as folhas e a paleta, mas **consertar o teclado e a seleção**,
**unificar o feedback numa superfície inline**, **reduzir o cromo a um primário
por tela**, **tratar verificação como estado com cache/índice**, **unificar
fabricação/visualização** e **passar a usar a base `techne_ui` que já existe no
workspace** (`techne/eda_ui`: keymap, paleta fuzzy, foco/a11y, dock, tema —
hoje não referenciada pelo app).

| prioridade | fatia | ganho principal | risco |
| --- | --- | --- | --- |
| P0.1 | teclado/Esc + roteamento de teclas testável | devolve `Esc`, evita regressões | baixo |
| P0.2 | seleção e arrasto da placa + grade 1,25 + camadas | corrige ações destrutivas/erradas | médio |
| P0.3 | ímã de pino e grade do esquema | desbloqueia o fluxo esquema→placa | médio |
| P0.4 | feedback inline nas folhas + folhas responsivas + textos de fabricação | erros deixam de sumir; 640×400 usável | baixo |
| P0.5 | undo/salvar: biblioteca no snapshot, dirty no fechamento, prefs sem spam | confiança nos dados | baixo |
| P0.6 | paleta ranqueada e sem trabalho duplicado + remover `rule_label` duplicado | navegação e clareza | baixo |
| P0.7 | pré-voo e estado de verificação coerentes (regras + conexões) | acaba o “sem problemas” mentiroso | médio |

## 0.1 status da implementação (2026-12-29)

as fatias **P0.1–P0.7** foram implementadas (e itens P1 de baixo risco), com
testes novos em `pcb_ui.rs`, `board_drc.rs`, `fab.rs` e `pcb_preview.rs`; o
detalhamento fica em [PCB.md §7.12](PCB.md#712-uiux--rodada-pcb_ux-2026-12-29).
em resumo:

- **P0.1** dispatcher puro de teclas + `Esc` em dois estágios; biblioteca só
  fecha quando o palco não tem mais nada a cancelar; texto/popup/IME bloqueiam
  atalhos; `E`/`⌘\`/`⌥C` tratados.
- **P0.2** arrasto não usa mais `sel_fp` como fallback; pad arrasta a pegada
  (Alt edita o pad); `Del` recusa apagar pad; candidato alterna no mesmo
  ponto; marquee básico seleciona pegadas (esq→dir contém, dir→esq toca) e
  `Del` apaga a seleção múltipla; grade 1,25 mm desenhada/snapada/status (Shift 0,25); `show_silk` +
  `show_silk_bottom` separados de `show_refs`, respeitados em placa/montagem/
  bancada/3D; hit-test em pixels com retângulo girado.
- **P0.3** ímã de pino de 8 px no esquema com anel/nome, prioridade sobre a
  grade 2,5 mm, Shift desliga; fios alcançam pinos ±6 mm e a netlist une.
- **P0.4** `sheet_rect` responsivo + `vscroll` nas folhas (640×400 cabe);
  `sheet_msg` inline em fabricação/importação/novo projeto/histórico;
  `apply_import` mantém a folha em falha de backup; saída de fabricação e
  Gerber lista F.SilkS/B.SilkS e 14 arquivos; ZIP `techne_eda_fab` foi para a
  mesma folha de fabricação.
- **P0.5** `PcbSnap`/`HistoryDoc` guardam `user_library`; import/editor de
  biblioteca entram no undo; `has_unsaved_work` inclui PCB/edit; descartar
  recarrega do disco; preferências com debounce; `pcb_save_now` pula arquivos
  iguais; montagem entra no undo.
- **P0.6** paleta ranqueada (`exato > prefixo > substring > subsequência`,
  normalizada), calculada uma vez por quadro, fecha com clique fora;
  `board_drc::rule_label` removido (fonte única `checks::rule_label`).
- **P0.7** `board_drc::board_health` fonte única (topo/resumo/pré-voo);
  pré-voo usa a regra `conexoes_abertas`, contorno poligonal e avisa relatório
  desatualizado; `fab::preflight_with`/`write_fab_package_with_preflight`.
- **P1 parcial** inspetor redimensionável/recolhível, acessibilidade dos
  cartões da biblioteca (nome/foco/Enter/selo `minha`), importação inline,
  cache de `derive_circuit`, legenda do gráfico, camadas na montagem/bancada,
  aviso de pacote Gerber desatualizado e CTA no estado vazio.

**não feito (honesto):** índice espacial/incremental para DRC (continua O(n²)
no debounce), Shift+clique/nudge/arrasto-e-rotação em grupo (P1.3), agrupamento 3+N e
filtros de severidade na verificação (P1.2), worker/cancelar em
simulação/fabricação, caches de paleta/simulação além do `derive_circuit`,
watcher de biblioteca/montagem/preferências, manifesto determinístico sem
timestamp, acessibilidade completa do `kit`/canvas (sem editar `kit.rs`).

## 1. Escopo e método

**o que foi lido diretamente.**

- Código atual (HEAD `bd7fbb4`): `techne/src/studios/dev.rs` (4.508 linhas;
  estado `Dev`, `PlacaView`, `PcbSnap`, undo/autosave/histórico, watcher,
  `placa()` chamado em `dev_ui`), `techne/src/studios/dev/pcb_ui.rs` (9.675
  linhas; todos os palcos, inspetor, folhas, paleta, biblioteca, simulação,
  testes), `board_lib.rs` (1.134), `board_drc.rs` (131), `board_spice.rs`
  (315), `pcb_preview.rs` (1.430), `kit.rs`, `theme.rs`/`chrome.rs` (trechos),
  `core/src/eda.rs` e `core/src/eda/{checks,connect,fab,gerber,kicad,sim,
  sync}.rs` (trechos), `core/tests/eda_bench.rs`, `core/tests/pcb_fluxo.rs`,
  `Cargo.toml`, `main.rs`.
- Docs da casa: `techne/docs/PCB.md`, `PARIDADE_TECHNE_EDA.md`, `UX.md`,
  `design/TOKENS.md`, `docs/UX/LEIS.md`, `docs/pesquisa/eda/{kelvin,
  backplane,openpe,techne-atual}.md` (usados como contexto; as afirmações
  abaixo foram reconferidas no código/HEAD quando possível).
- Skills de design em `~/.config/opencode/skills/`: `better-interface`,
  `better-layout`, `better-typography`, `ui-ux-pro-max`, `taste-skill`,
  `interfaces-that-feel` (SKILL.md lidos).

**referências (clones rasos/workspaces em
`/private/var/.../T/opencode/refs-techne/`, sem modificar os originais).**

| ref | commit consultado | arquivos-chave lidos |
| --- | --- | --- |
| [Backplane](https://github.com/BackplaneWorks/Backplane) | `d7a629f` (2026-12-25) | `docs/MANAGEMENT.md`, `docs/design-review.md`, `docs/DESKTOP-INTERACTIONS.md`, `native/host/src/kicad/findings.rs`, `native/gpui/src/screens/mgmt_checks.rs` |
| [OpenPE](https://github.com/Open-Power-Electronics/OpenPE) | `a4dd6b6` (2026-12-25) | `DESIGN.md` (shell, copy/foco, modos, status, toolbars, properties, seleção, regras), `docs/DESIGN-RULES.md`, `docs/CORE.md`, `docs/LAYOUT.md`, `core/project-core.ts` |
| [Kelvin](https://github.com/hridaya423/kelvin) | `7310b4b` (2026-12-25) | `docs/manual/{window,board,checks,keyboard-shortcuts,fabrication}.md`, `docs/design-bar.md`, `docs/polish/{principles,audit,ranked}.md` |
| [KiCad](https://github.com/KiCad/kicad-source-mirror) | `83f0f2a` (2026-12-28, espelho master) | `pcbnew/tools/pcb_actions.cpp`, `pcbnew/dialogs/dialog_drc{,_base}.cpp`, `pcbnew/drc/drc_item.h`, `pcbnew/widgets/{pcb_net_inspector_panel,appearance_controls,panel_selection_filter}.cpp`, `eeschema/dialogs/dialog_erc*`, `pcbnew/tools/board_inspection_tool.cpp`, `pcbnew/dialogs/dialog_board_setup.cpp` |

**limites do método.** não rodei o app nem `cargo` (instrução explícita; sem
build/testes). a avaliação visual é por código/estilos, não por screenshot
novo; “não verificado em runtime” está marcado quando aplicável. os números de
linha são a foto do HEAD `bd7fbb4`.

## 2. Mapa do fluxo atual (arquivos, funções, atritos)

### 2.1 Entrada, cromo e navegação

- Entrada em `Dev::placa` (`pcb_ui.rs:414-477`): normaliza chaves legadas
  `Biblioteca`/`Sim` para drawers, calcula `modal`, chama
  `handle_pcb_keys` se `!modal`, desenha `top_bar`, depois um palco (`stage()`
  ou `bancada`), drawers e por fim `draw_sheets`, `palette_window` e
  `pcb_preview`.
- `top_bar` (`574-961`): menu `arquivo` (≈20 itens lineares: novo, abrir
  `.tpcb`, importar `.kicad_pcb`, importar biblioteca, salvar `.tsch`/`.tpcb`,
  netlist CSV/SPICE, limpar fios/trilhas, salvar agora, histórico,
  fabricação, visualizador Gerber, pré-visualização, exportar KiCad/SVG/Gerber
  F.Cu/B.Cu, bom.csv, iBOM); nome da placa e tamanho não editáveis ali; estado
  `salvando…/salvo · hh:mm/não salvou`; abas `esquema|placa|montagem`; chip
  `bancada`; à direita `fabricar…` (primário só se `clean && !sch_dirty`),
  chip de verificação (`sem problemas`/`N erros · M avisos`/`verificando…`/
  `verificação desatualizada`), `biblioteca`, `simular` (só no esquema) e
  `atualizar placa` (primário se `sch_dirty`).
- Palco (`schematic_stage` `2766-3500`; `board_stage` `3503-4506`;
  `montage_stage` `5216-5687`; `split_stage` `4713-5184`): faixa de ferramentas
  no topo, corpo = rail 40 px + canvas + inspetor fixo 328 px (310 px na
  montagem), status de 20 px. `split_stage` mostra 3D+placa+esquema em
  proporções fixas, sem edição.
- **atritos:** três barras horizontais (projeto + palco + status) comendo
  altura; `top_bar` é um `ui.horizontal` sem quebra (estoura em janela
  estreita); menu `arquivo` com 20 itens sem subgrupos; título/nome/tamanho só
  editáveis no inspetor aba `objeto` (duplicado em `camadas`); `E` apenas troca
  a aba para `objeto`, não foca o inspetor; `Tab` entre rail/canvas/inspetor
  não existe; inspetor não é redimensionável nem recolhível; a barra de status
  desenha `left` e `right` sem clip e eles se sobrepõem no mínimo 640 px
  (`chrome.rs:124-150`; strings longas em `4489-4497`).

### 2.2 Biblioteca (`library_drawer`, `board_lib.rs`)

- `library_drawer` (`8058-8323`): janela flutuante à esquerda (334 px de
  largura, altura da janela − 156), busca com foco automático, recentes (≤6,
  `Dev/preferencias-pcb.json`), cartões de símbolos/pegadas, “minha
  biblioteca” (`nova pegada`/`novo símbolo` → `sheet_part_editor`), importar
  `.kicad_mod/.kicad_sym`. clicar num cartão **fecha o drawer** e arma a
  colocação (`SchTool::Place` ou `arm_fp`) com fantasma no canvas.
- `board_lib.rs`: 12 símbolos e 10 pegadas embutidos; `UserLibrary` em
  `Dev/biblioteca.json` (`add_*` valida nome único, ≥1 pad, dimensões >0;
  `remove_*` existe mas é `#[allow(dead_code)]` e não há UI); `template_map`
  para o sync (pads numerados 1..n, sempre SMD a partir de `PadSpec`).
- **atritos:** cartões são `allocate_exact_size(..., Sense::click())` com
  pintura manual (`8123-8168`, `8187-8238`): sem foco visível/nome acessível,
  sem navegação por setas/Enter; recentes misturam símbolo/pegada e resolvem
  símbolo primeiro (`8100-8104`); entradas custom não têm selo visual nem
  remoção; importação bem-sucedida só aparece na barra de status atrás do
  drawer; `sheet_part_editor` (`1473-1719`) usa `p.text` sobre
  `canvas_dark()` no preview do símbolo (`1582`) — no tema claro fica
  praticamente ilegível; o editor não tem número/rotação/tipo/furo de pad
  (`PadSpec` em `board_lib.rs:101-108`); alterações de biblioteca não entram
  no undo (`PcbSnap` em `dev.rs:265-270`).

### 2.3 Esquema (`schematic_stage`, `2766-3500`)

- Ferramentas: rail (selecionar/fio/girar/apagar), 6 chips de símbolo rápidos +
  `⋯ mais símbolos…` (12 no total), campo `rótulo` + botão `colocar`.
- Gesto: `W` fio (cliques em grade 2,5 mm, `route45`), `L` rótulo, `A`
  biblioteca, `R` girar seleção, `F` fit, `E` aba objeto, `Del/Backspace`
  apagar, `Esc` cancelar; seleção por clique (componente raio 9 mm; rótulo raio
  5 mm, ambos em espaço mundo — dependem do zoom, `171`, `182`); arrasto move
  componente/rótulo com snap 1,25 mm; sem caixa de seleção/múltipla; fios só
  são apagados pela ferramenta `apagar` (clique a 1,5 mm do segmento), não
  selecionáveis/editáveis; rótulos não têm inspetor (`5733-5736` retorna o
  resumo quando `sel_comp` é `None`).
- Inspetor (`inspector_object`, `5727-6396`): para componente selecionado
  edita ref, valor, pegada via `ComboBox` egui padrão sem busca/filtro por
  pinos (`5794-5841`), x/y, botão 90°, “ir à placa”, apagar, lista de pinos e
  redes. `inspector_schematic_summary` (`6416-6448`) mostra contagens, texto
  de ajuda, status ERC e `atualizar placa` se `sch_dirty`.
- **atritos/bugs:** (1) grade/ímã: sem ímã de pino, pinos ±6 mm inalcançáveis
  e arrasto 1,25 mm desalinha pinos de 2,5 mm (ver §0 e `eda.rs:65-74`,
  `pcb_ui.rs:3185`, `3308`, `3382-3407`); (2) `Esc` engolido em
  `handle_pcb_keys`; (3) ref/value editam o modelo a cada tecla, sem validação
  de ref duplicada/vazia inline e sem `Esc` restaurar explicitamente; (4) sem
  seleção múltipla/marquee, sem copiar/colar/duplicar, sem mover com setas;
  (5) o rail marca `selecionar` como ativo também ao colocar símbolo/rótulo
  (`2956-2962`); (6) `Place`/`Label` não têm chip de “cancelar” explícito (só
  `Esc`, que está quebrado); (7) canvas fixo em mundo 120×80 mm, sem fit ao
  conteúdo; (8) editar fio/rótulo inexistente no inspetor; (9) a lista de
  símbolos rápidos + menu `⋯` é aceitável (Hick), mantém o teste existente.

### 2.4 Sincronização esquema → placa (`open_sync`, `apply_sync`, `sheet_sync`)

- `F8`/primário `atualizar placa` chama `open_sync` (`976-990`): computa
  `plan_sync` com a biblioteca; se vazio só status; senão abre `sheet_sync`
  (`1989-2090`) com resumo/lista de mudanças (`+ ~ − ·`), avisos e
  “componentes sem pegada”; `Enter`/`aplicar` chama `apply_sync` (`992-1005`):
  empilha undo “atualizar placa”, substitui a placa, limpa seleções, recalcula
  e salva; `Esc` cancela. `sync.rs:172-300` preserva pegadas fora do esquema
  (`origem: "placa"`), mapeia pads por número de pino e atualiza valor/rotação.
- **atritos:** a folha não permite escolher pegada por linha na própria
  revisão (precisa cancelar e ir ao inspetor do esquema); a lista de mudanças
  é texto corrido sem agrupamento/filtro; a folha `360 px` fixa; o resumo
  diz `0 componentes sem pegada usam a genérica` mesmo quando não há nenhum
  (frase estranha). O caminho em si (revisar antes de aplicar, preservar
  pegadas, undo) é um ponto forte a manter.

### 2.5 Placa e roteamento (`board_stage`, `3503-4506`)

- Barra: chips `F.Cu`/`B.Cu` (camada ativa), `trilha` (largura 0,1–4 mm),
  `via` (diâmetro 0,4–2 mm, furo 0,2–1,5 mm), `adicionar pegada`, `prévia
  real`; armazenamento imediato de prefs a cada mudança (`3663-3665`). Rail:
  selecionar, trilha (`X`), via (`V`), apagar. Canvas: grade visual 2,5 mm,
  snap 1,25 mm (`4038`), zoom no ponteiro 0,3–20×, pan botão do meio ou
  `Espaço`+arrasto; contorno, ratsnest, pegadas (corpo = bbox dos pads),
  pads, trilhas, vias, refs (só se `show_refs`), fantasma de pegada, prévia de
  rota com HUD (rede, camada, largura, comprimento, ok/conflito), marcador de
  achado.
- Seleção/arrasto (`4239-4356`): prioridade pad → via → trilha → pegada →
  vazio; clique em pad seleciona pad + pegada + rede; clique em via/trilha
  seleciona e destaca a rede; sem `Shift`+clique, sem caixa, sem alternância
  de candidato no mesmo ponto. Arrasto: pad move o pad (0,1 mm); trilha move
  os dois extremos juntos (não um vértice); pegada (via `fp_at` ou
  `self.sel_fp`!) move a pegada; via move a via. Soltar salva/recalcula.
- Rota (`4357-4430`): clique inicial num pad define rede/camada (ou sem
  rede); cada clique firma um segmento 45° (`route45`) imediatamente;
  `segment_conflict` bloqueia segmento em conflito e mostra motivo; `V` no
  meio põe via e troca de camada; clicar noutro pad da mesma rede encerra;
  outro pad de rede diferente avisa e não conecta; duplo clique/`Enter`/botão
  direito encerra; `Esc` cancelaria (quebrado). Rota inteira = 1 undo
  (`remember_pcb_label("rotear trilha")` no início, restaura no cancelar).
  Via fora de rota usa `sel_net` (`4431-4449`). Ferramenta apagar remove
  via/trilha/pegada (`4450-4473`); `Del` remove via/trilha/pad/pegada
  (`4531-4574`).
- **atritos/bugs:** ver §0 (arrasto `.or(self.sel_fp)`, pad move pad, `Del`
  apaga pad, grade 2,5 vs 1,25, `Esc`); além disso: sem snap em pad/trilha
  durante arrasto de pegada (só grade 1,25; `Shift` fino prometido não existe);
  sem seleção múltipla/marquee/nudge; sem editar extremidade de trilha
  individualmente pelo canvas; hit-test de pad é círculo pelo centro, não a
  forma girada (`4604-4616`); `fp_at` usa bbox alinhada dos centros
  (`4640-4667`) — em pegada girada/espalhada o hit é generoso/errado;
  `track_at` ignora camada visível; sem `F` para enquadrar seleção; zoom por
  slider no inspetor limitado a 8× enquanto o canvas vai a 20×
  (`6910` vs `127`); camadas (`show_top/bottom/refs/edge`) só afetam de fato
  o palco placa e `F.SilkS` compartilha `show_refs`; na montagem 2D os olhos
  não fazem nada (`5426-5493`); salvar prefs por tique de arrasto;
  `recompute_checks` síncrono a cada soltar/clique.
- **pontos fortes:** leitura viva de rota com conflito (7.1), 45°, via +
  troca de camada, bloqueio de segmento em conflito, rota = 1 undo, contorno
  poligonal, destaque de rede, fantasma de pegada — manter e refinar.

### 2.6 Verificação: ERC, DRC, paridade (`inspector_checks`, `6932-7350`)

- `Dev::recompute_checks` (`dev.rs:1293-1305`) roda DRC
  (`board_drc::run` → `Pcb::drc_report`), ERC (`schematic.erc()` aplicando
  severidade/exclusões) e paridade (`pcb.parity(&schematic)`), tudo síncrono;
  `pcb_touch` marca `checks_stale` e agenda 400 ms (`dev.rs:1249-1290`);
  `pcb_poll` chama recompute no vencimento (`1664-1696`). Chip do `top_bar`
  mostra estado e abre aba 3; `⌥C` também; `go_to_finding` (`2742-2763`)
  troca palco, centraliza, seleciona ref/rede, marca o ponto e abre
  `verificação`.
- Painel: cabeçalho `verificação` + `rodar` + estado
  (`tudo em ordem`/`N erros · M avisos`/`desatualizado`/`verificando…`);
  chips de aba `esquema/placa/paridade`; busca `filtrar achados`; aviso de
  parcial só para zonas preservadas (`6978`); grupos por regra ordenados por
  ter erro; linha = marca + texto clicável (`ir para o problema`) + botões
  `corrigir` (quando `fix`) e `excluir`; editor de exclusão inline com
  comentário obrigatório; `regras drc` recolhível com 8 limites, 27 linhas de
  severidade (`erro/aviso/off`), exclusões ativas, `restaurar padrão` em dois
  cliques, `exportar relatório` para `Dev/relatorio-verificacao.md`.
- **atritos/bugs:** estado é só `checks_stale` + `pcb_check_due` (sem
  `parcial` estruturado, sem `falhou`, sem “rodando” real, sem cobertura de
  camadas internas/arcos preservados — o aviso de parcial é só string
  `preserved.contains("(zone")`); lista sem colapso “mais N” nem filtro de
  severidade nem próximo/anterior/`Shift+Enter`; linha `ui.horizontal` sem
  quebra num painel de 328 px, com 2 botões sempre visíveis (texto longo
  empurra botões para fora); excluir/`excluir` inline sem foco inicial, sem
  `Enter`/`Esc`; regras com `edit_changed` commitado só em
  `pointer.any_released()` (`7304-7308`), arriscando edição por teclado não
  fechar; severidade “off” em inglês no meio de pt-BR; `board_drc::rule_label`
  duplicado e morto (`board_drc.rs:24-56`) vs `checks::rule_label`
  (`checks.rs:11-39`) com textos divergentes (`furo` etc.); `preflight` e
  resumo usam `ratsnest()` cru, fora do regime de severidade/exclusões;
  `rodar`/recompute é O(n²) síncrono; clicar num achado não mantém o achado
  visível/selecionado no painel depois de ir (só marcador no canvas).

### 2.7 Simulação (`sim_drawer`, `8391-8852`; `board_spice.rs`; `sim.rs`)

- Drawer no rodapé do esquema (largura clamp 480–840, altura 330 fixa), abre
  por `F6`/chip `simular`; modos `dc/transiente/varredura`; campos de
  dt/passos ou peça/de/até/passo; `rodar`; `abrir .cir`/`exportar .cir`;
  derivado do esquema por `sim::derive_circuit` com lista de não suportados e
  avisos; modo manual (`manual/do esquema`) com tabela de nós/peças editável;
  resultado DC em linhas, transiente/varredura em `SimPlot` + linhas.
- **atritos/bugs:** `derive_circuit` é chamado e clonado **todo quadro**
  (`8392-8393`); `run_sim` roda síncrono na thread da UI (`8326-8389`), sem
  progresso/cancelar mesmo com até 200.000 passos; `sim_plot_ui` (`8855-8950`)
  não tem legenda (linhas só por cor), sem eixo/grade/hover, só min/max e
  `ymin/ymax`; não persiste `sim_setup` em preferências; modo manual usa
  `egui::ComboBox`/`DragValue` padrão e botão `×` cru, destoando do kit; o
  drawer fixo pode cobrir o inspetor/parte do canvas em janela pequena.

### 2.8 Montagem e 3D (`montage_stage`, `5189-5687`; `pcb_preview.rs`)

- Palco `montagem`: canvas 2D/3D (`2d | 3d`), lista frente/verso com
  progresso `kit::progress`, busca, `↑/↓` navega, `Espaço` marca soldado,
  clique na lista seleciona e centraliza; `reiniciar montagem` em 2 cliques;
  `Dev/montagem.json`. O 3D isométrico (`draw_assembly_3d`, `9411-9659`) usa
  egui painter: placa extrudada, trilhas F.Cu, pads frente/verso, vias, caixas
  de pegada, refs, ✓; arrasto orbita, roda zoom, meio pan, `F` reenquadra.
- `pcb_preview.rs`: modal `pré-visualização da placa` (tamanho da tela
  clamp 520..1180 por 380..860, `571-573`) com 2D (`techne_render` GPU/CPU,
  1200×900, paletas KiCad/Kelvin, frente/verso) e 3D raytracing
  (`techne_eda_3d`, 800×600, básica/alta); render em thread com geração
  descartando respostas velhas; zoom/pan na imagem; `salvar PNG…` (escrita
  direta `std::fs::write`, não atômica, `541`); `fabricar ZIP…` em thread
  (`techne_eda_fab`).
- **atritos/bugs:** o modal sempre reabre em 2D (`open_with_named` força
  `mode = Board2d`, `274-275`), ignora camadas/olho do inspetor; o canvas da
  montagem não responde a clique (só a lista), seleção não é recíproca;
  `montage_toggle` (`5189-5202`) grava direto sem `remember_pcb_label` (não
  desfaz o próprio toggle; só é restaurado por snapshots vizinhos);
  `montage_reset` também não é undo; o 3D iso usa `convex_polygon` para
  contorno que pode ser côncavo (`9436-9465`; idem 2D da placa em
  `3791-3803`); três “3D” diferentes (montagem iso, prévia raytrace, bancada
  iso); 3D real não é alcançável da montagem.

### 2.9 Fabricação e exportação (`sheet_fab`, `2184-2355`; `dev.rs:export_board`; `fab.rs`; `pcb_preview.rs`)

- Folha `fabricação` (560×430 fixo): resumo (nome, tamanho, pegadas, pads),
  pré-voo de 5 itens (`DRC`, `Conexões abertas`, `Contorno`, `Pads dentro da
  placa`, `Pegadas`), texto de saída, `exportar tudo` (ou `ver problemas` +
  `exportar mesmo assim` quando há pendência), `iBOM HTML`, `ver Gerbers`,
  `abrir pasta`, `fechar`; `Esc` fecha. `exportar tudo` chama
  `fab::write_fab_package` → 14 arquivos em `Dev/fabricacao/<slug>/`
  (`F_Cu/B_Cu/F_Mask/B_Mask/F_SilkS/B_SilkS/Edge_Cuts.gbr`, `furos.drl`,
  `<slug>.kicad_pcb`, `<slug>.svg`, `bom.csv`, `posicao.csv`, `manifest.json`,
  `FABRICACAO.md`). Menu `arquivo` exporta arquivos individuais para o mesmo
  diretório via `export_board` (`dev.rs:2345-2378`) e `iBOM`.
- **atritos/bugs:** dois fluxos (`sheet_fab` vs `fabricar ZIP…` do preview
  com `techne_eda_fab`, sem pré-voo/DRC); erros e `iBOM` só vão para
  `self.status` atrás do scrim (`2321-2347`); texto de saída omite silk
  (`2248-2251`), embora 7 camadas sejam geradas; pré-voo usa `errors` do
  último `drc_report` (pode estar ≤400 ms defasado) e `unrouted`/`preflight`
  usam `ratsnest()` cru sem respeitar severidade/exclusão; `Pads dentro da
  placa` testa caixa `[0,w]×[0,h]` e não o contorno poligonal (`fab.rs:
  831-850`); a folha não mostra lista de arquivos com checkboxes (o `PCB.md`
  §3.9 prometia); `manifest.json` tem timestamp (`fab.rs:695-698`), não é
  determinístico; `export_board` é síncrono.

### 2.10 Visualizador Gerber (`gerber_sheet`, `2385-2674`; `gerber.rs`)

- Janela 820×650 fixa: chips por camada (F.Cu, B.Cu, F.Mask, B.Mask,
  F.SilkS, B.SilkS, Edge.Cuts, furos) com contagem de flashes/traços; canvas
  340 px com pan (arraste) e zoom pela roda **no centro**; recarregar do
  disco; abaixo, conferência independente `gerber::verify_dir` (veredito
  `ok/problemas/inconclusivo`, contagens, abertas/curtos/pads sem flash,
  avisos, notas).
- **atritos/bugs:** estado vazio (“exporte o pacote…”) não tem botão para
  abrir a folha de fabricação nem para exportar, e some o botão “recarregar”
  enquanto vazio (só fecha); cabeçalho ainda lista 5 camadas + drill, sem
  silk (`2415-2418`), embora o teste exija 7 camadas; zoom não preserva o
  ponto sob o ponteiro (só centro) e não há `F`/fit; não avisa quando o pacote
  é antigo em relação à placa atual (a conferência compara com `self.pcb`
  atual e pode acusar diferença que é só desatualização); sem scroll interno
  para telas <650 px; `Esc` fecha (ok).

### 2.11 Paleta, bancada, histórico, mudança externa

- Paleta (`palette_window`, `7903-8049`): janela 560×420, campo monoespaçado,
  prefixos `> @ # ! /` (`/` = comandos iguais a `>`, `7452`), vazia mostra
  fixados por palco; `↑↓/PgUp/PgDn/Home/End/Enter/Esc`, rola até seleção,
  limite 40 com aviso; ações `PalAct` cobrem ferramentas, palcos, peças, redes,
  achados, fabricação, gerber, preview, histórico, iBOM, editor, bancada etc.
- **atritos:** ranking inexistente (filtro `contains` na ordem de inserção;
  comandos primeiro; `truncate(40)` pode esconder `R1`), `palette_items` roda
  duas vezes por quadro e recalcula board_nets/net islands/netlist; sem
  “recentes”; clique fora não fecha; tooltip/teclado dependem de
  `kit::Row` (sem nome/foco visível); `/` não é menu de verdade; falta `⌘K`
  abrir com foco/IME? (foco pedido se `focused().is_none()` — ok).
- Bancada (`split_stage`): 3D iso + placa + esquema, câmeras independentes,
  seleção cruzada; somente leitura, sem maximizar painel, sem painel de
  propriedades, toggles de camada ignorados; proporções fixas.
- Histórico (`sheet_history`, 560×440 fixa): lista de arquivos com nome
  cru (`AAAAMMDD-HHMMSS-mmm.json`), resumo e `restaurar esta` (undo); sem
  “ver diferença”, sem nome legível do passo (`label` aparece só da revisão
  selecionada), erro de restauração só em `status`.
- Mudança externa (`sheet_external_change`, 540×310): vigia
  `esquema.json`, placa e `drc-regras.json` por hash a cada 800 ms
  (`dev.rs:1664-1696`), mostra resumo e oferece `recarregar do disco` (entra
  no undo) vs `manter o meu`; JSON inválido bloqueia reload; não vigia
  biblioteca/montagem/preferências; o poll roda mesmo com outra folha aberta
  (`dev.rs:1681` sem checar `modal`), podendo empilhar duas folhas.
- Novo projeto/import/open `.tpcb/.tsch`: backup antes de substituir, undo
  para `.tpcb/.tsch`, revisão só para `.kicad_pcb`; `novo projeto` valida
  medidas 20–1000 mm (`1890-1903`) enquanto o inspetor aceita 10–2000 mm
  (`6492-6511`) — inconsistente.

### 2.12 Persistência, undo e autosave

- `PcbSnap { schematic, pcb, rules, montagem }` (`dev.rs:265-270`), pilha 128,
  rótulo no feed unificado; `undo_pcb`/`redo_pcb` salvam tudo e recalculam;
  `pcb_dirty` + `pcb_last_edit` + `pcb_poll` (300 ms) → `pcb_save_now`, que
  grava **todos** os arquivos (esquema, circuito, biblioteca, regras,
  montagem, prefs, placa) com `write_atomic`; histórico de 40 revisões em
  `Dev/historico/`; `pcb_disk_state` de 3 arquivos; `refresh` carrega tudo e
  zera dirty.
- **atritos:** biblioteca fora do snapshot; `has_unsaved_work` ignora PCB
  (`dev.rs:1848-1850`) e o diálogo de saída também (`1864-1872`); cada
  `pcb_save_now` regrava 7 arquivos mesmo se só a placa mudou (e falha de
  qualquer um marca erro geral); histórico grava em cada save (inclusive
  autosave de edição contínua), deduplicado por texto; posição do cursor/aba
  não é persistida; `edit_before` focado num campo é descartado sem push se
  o valor não mudar (ok), mas `Esc` dentro de campo não restaura valor
  explicitamente.

## 3. Análise comparativa das quatro referências

### 3.1 Backplane (`BackplaneWorks/Backplane`, `d7a629f`, MIT)

**proposta.** hub Rust por máquina + clientes finos (GPUI/phone/web) em volta
de um log de eventos, git/checkpoints e um **modelo de finding** único que
alimenta painel, marcadores, relatórios, gate de pedido e “Fix with agent”.
Não reimplementa EDA: embute KiCad real (IPC/CLI/fork) e tem viewers próprios.

**evidências lidas.**

- `native/host/src/kicad/findings.rs`: `Finding { id, source, severity, rule,
  title, detail, anchors: [{ doc, text, uuid, reference, pin, net, layer,
  sheet, x, y, at }], fix }`, `Counts { error, warning, info, excluded }`;
  fonte separa `drc/erc` de checks julgados (`judged`).
- `native/gpui/src/screens/mgmt_checks.rs`: `SHUT_ROWS = 3` (grupo fechado
  mostra 3 linhas e “n more”/“Fewer”), filtro por severidade (`all/error/
  warning/excluded`) e fonte, busca no hub, linha selecionável (setas/click)
  que foca e dá zoom no item no KiCad; “Fix with agent” por linha; estados
  `running/deferred(com reason)/fresh/stale(com motivo)/failed` no cabeçalho.
- `docs/MANAGEMENT.md`: painéis `BOM`, `Checks`, `Lifecycle`, `Plan`,
  `Review` são dados do hub; painel persiste lado/tamanho por projeto
  (160–1600 px); badge `{n, tone}`; BOM agrupada e editável em commit atômico;
  checks separam fontes e mostram `stale`/`parcial`/`não verificado`.
- `docs/design-review.md`: revisão determinística (`drc, erc, fab, bom,
  outputs, assembly, mech`) separada de “agent-judged” (página + confiança
  obrigatórias); `review.md`/JSON persistentes com fingerprint; gate de
  pedido pelos “must change”; segunda opinião de DRC stock com explicação;
  cobertura do que não rodou.
- `docs/DESKTOP-INTERACTIONS.md`: zoom no ponteiro, pan com esquerdo/meio,
  Alt/Shift+roda pan direcional, duplo clique = Fit; painéis retraíveis.

**lições para o Techne (adotar / adaptar / evitar).**

- **adotar:** finding com âncora múltipla + `fix` + severidade incluindo
  `info`/`excluído`; grupo fechado com 3 + “mais N”; estado de check com razão
  (`deferred`/`stale`/`failed`/`parcial`); clique no achado mantém o painel e
  dá zoom; “ir para o problema” separado de “abrir verificação”; relatório
  legível (`review.md`) com o que não foi verificado; persistir layout de
  painéis por projeto.
- **adaptar:** o conceito de “Fix with agent” vira `corrigir` determinístico
  já existente (`DrcFix`) + futuro gancho de agente; “fontes” mapeiam para
  ERC/DRC/paridade/cobertura; grupos longos >3 linhas recolhidos.
- **evitar:** hub/processos, fork do KiCad, IPC, git/worktrees, catálogo de
  peças/estoque/“Buy”, três clientes, lock de documento — peso de ecossistema
  que o Techne nativo em Rust não precisa.

### 3.2 OpenPE (`Open-Power-Electronics/OpenPE`, `a4dd6b6`, Apache-2.0)

**proposta.** workbench elétrico Electron/TS com `ProjectCore` imutável
(undo de projeto inteiro), KiCad 10 nativo, editores Schematic/Layout/
Assembly/Source, agentes com Review/Aplicar, verificação read-only em idle.

**evidências lidas.**

- `docs/CORE.md` / `core/project-core.ts`: um commit alterado = um passo de
  undo incluindo PCB, extensões e modelos; Source com `previewSource()` /
  `applySource()` (rascunho valida sem efeito; aplicar = uma transação);
  baseline de save para “Revert” que é um undo.
- `DESIGN.md`:
  - cópia/foco/IME: foco usa o mesmo hover fill, **sem anel decorativo**, mas
    navegação/ordem/caret/foco modal preservados; menus fecham por interação
    externa; composição IME/`keyCode 229` bloqueia commit/cancelar/salvar;
    labels de ação não repetem texto em tooltip; atalhos sempre disponíveis
    para tecnologia assistiva.
  - shell: rail 44 px, alvos 36 px, header 44 px, toolbar/status 35 px; em
    largura estreita a toolbar rola horizontalmente com sombra nas bordas e
    preserve o controle focado; barra de status com `Rule` (resumo
    erro/aviso) + coordenadas + grid + estado de draft/recovery; popup de
    operação não modal no canto inferior direito acima da status.
  - Properties/Visualization/Selection em seções recolhíveis com alturas
    limitadas, filtros de seleção que **não escondem geometria**, apenas
    elegibilidade; `Alt`/`Ctrl` para bypass de snap; `Esc` em dois estágios;
    drag de pegada no corpo move pegada mesmo com cobre embaixo; clique
    ambíguo estacionário abre “Choose layout object” no ponteiro; marquee
    com modificadores consistentes; `Shift+Enter` etc.
  - `docs/DESIGN-RULES.md`: ERC/DRC/ARC em idle com debounce por tipo
    (50 ms sem input; 250 ms ao abrir Rule; 150 ms DRC / 650 ms ERC após
    edição; ponteiro pressionado adia); relatório retido e “stale” desabilita
    `Locate`; “Locate mantém Rule aberto”, seleciona/posiciona marcador
    temporário sem editar; popup não modal, foco devolvido; cobertura parcial
    explícita (`pcb.coverage`), nada de limpo sem relatório completo; `Off`
    gera relatório parcial; Rules dialog com draft compartilhado, reset com
    confirmação, `Done` valida e mantém aberto se inválido.
- `docs/LAYOUT.md`: regras de seleção por camada/empilhamento, airwires
  estimados por contato real, fills salvos, edição de propriedades valida no
  Core e mantém drafts quando rejeitada.

**lições para o Techne.**

- **adotar:** estado de verificação com `stale` real e cobertura parcial;
  idle check com debounce curto + pausa com ponteiro pressionado; localizar
  achado mantém painel aberto e não edita; `Esc` em dois estágios e IME;
  foco/teclado em toda folha (contenção e retorno); “rascunho vs aplicado”
  para Source/agente; toolbar/status responsivos com scroll horizontal e
  sombra; barra de status com resumo de verificação + coordenadas + estado;
  edição inline com commit validado/rollback; filtros de seleção como
  elegibilidade sem esconder; seleção ambígua com “escolher objeto no
  ponteiro” (adaptar para “clique repetido alterna candidato”).
- **adaptar:** o modelo de painéis e propriedades vira o inspetor de 4 abas
  do Techne (não copiar estética nem Electron); “Choose layout object” pode
  ser um mini-popover leve; política de debounce vira um `CheckScheduler`.
- **evitar:** Electron/Next/React, preservação byte-a-byte de KiCad 10,
  plugins JS/ngspice/OCCT, spec gigante antes do código, 32 camadas/HDI.

### 3.3 Kelvin (`hridaya423/kelvin`, `7310b4b`, GPL-3.0)

**proposta.** app Rust/Rune+wgpu com porte do KiCad 10: seis visões
(Board/Schematic/3D/Gerber/Footprint/Symbol), split com Link Selection,
paleta universal, painel Checks, agente com preview/DRC delta, Fab Bundle,
gerber viewer, X-ray DC.

**evidências lidas.**

- `docs/manual/window.md`: título = projeto + troca de visão; tool strip
  inferior; sidebar (Layers/Objects/Nets, presets, viewports, selection
  filter `Alt+F`); Checks à direita (`Alt+C`); Properties (`Alt+I`); Net
  Inspector; Search (`Ctrl+G`); footer com grid/zoom; split com escolha de
  parceiro, Link Selection, swap, close, expandir lado; `Ctrl+\` esconde todos
  os painéis; paleta `⌘K` com `>` `@` `#` `!` `/`, vazia mostra recentes e
  sugestões, item leva ao objeto/comando.
- `docs/manual/board.md`: `Update PCB` cria pegadas novas ao lado da placa
  sem tocar posicionamento/rotas; `T` pega e move; `O/Shift+O` seleciona
  não conectadas; `M` move, `D/G` arrasta com/shove; `R`/`Shift+R`; `Ctrl+R`
  rotação por ângulo com cartão inline que aplica no Enter e restaura no Esc
  (um undo); pan automático nas bordas durante gesto; rota `X` com HUD ao
  vivo (comprimento do segmento, total da rede, largura, impedância
  estimada/modelo de stackup); `Backspace` remove último segmento; `F`
  attempt finish; lê largura/via de netclass ou `Q` custom; drag de pegada/
  par; otimizar trilhas com formulário e um undo; autorouter em background
  com Keep/Discard e um undo; zonas refill em background cancelável; lista
  de atalhos.
- `docs/manual/checks.md`: Checks com abas DRC/ERC/Parity; estado no botão
  (`Running/Incomplete/Cancelled/Out of date/Not checked yet`); Run/Cancel;
  editar durante run descarta e pede rerun; opções (refill, paridade, todos
  erros por trilha, cross-probe, center, salvar relatório, limpar
  marcadores/exclusões, editar regras); filtros errors/warnings/ignored;
  grupos Violations/Unconnected/Parity/Ignored tests; detalhe com itens e
  valor medido vs limite; “Zoom to issue”/`Shift+Enter`; próximo/anterior
  1 de N; copiar; excluir individual/em massa com comentário; severidade de
  regra; ignoradas visíveis.
- `docs/manual/keyboard-shortcuts.md`: tabelas geradas por teste a partir do
  `keymap.rs`; precedência de escopo (editor sobrepõe “Everywhere”); mapa
  macOS; `⌘K`, `⌘F`, `F3/Shift+F3`; `Alt+K` alterna preset Kelvin/KiCad.
- `docs/manual/fabrication.md`: Fab Bundle por casa (JLCPCB/PCBWay/OSHPark)
  com opções (DRC/refill/3D no sheet), escreve arquivos + order + BOM +
  `FABRICATION.md` + prancha de pré-voo; cada linha `pass/info/warn/FAIL`;
  exit code 5; `kelvin fab check` valida pasta existente; Gerber viewer
  autodetecta zip/job; iBOM; placement; stackup/impedância; parse: tabela de
  saída diz o que será escrito.
- `docs/design-bar.md`: “manter o trabalho parado” (trocar ferramenta/camada/
  painel não move o alvo; toggle de painel não inicia fly-to; abrir Checks e
  navegar a issue são ações distintas); cada controle tem um trabalho; estado
  visível em todas as decisões; resposta no próximo quadro; >100 ms mostra
  progresso e cancelar; movimento por frequência (nada em ações diárias,
  fades curtos em diálogos/popovers); toda edição desfazível → sem confirmação
  para reversível; só ação irreversível confirma; nomear escopo (“Delete 3
  tracks”); inline antes de modal; desenhar todos os estados; erro nomeia
  arquivo/objeto, causa e comando; cada fluxo completa só com teclado; tokens
  únicos; densidade alta e calma; números tabulares; monofonte para
  coordenadas/refs/redes.
- `docs/polish/principles.md`: roteamento único de feedback (`CanvasEdit` não
  cria toast; `HiddenEdit` 1 toast com Undo e contagens; `Refusal` inline ou
  toast persistente; `CheckResult` só no botão Checks e cabeçalho do dock;
  `Saved` no rail com flash de 1,2 s; `SaveFailed` toast persistente); dica de
  ferramenta nas 3 primeiras vezes; tooltip com atalho; um `focus ring`
  visível; “um nome para uma coisa”; |dados reais.
- `docs/polish/audit.md`: autocrítica honesta (dois sistemas de diálogo, 5
  estilos de botão primário, glifo Enter quebrado, rótulos de engine na
  paleta, “dialogs não bloqueiam o canvas: parcial”) — lição: auditar
  consistência de botões/diálogos e não prometer sem ver.

**lições para o Techne.**

- **adotar:** escopo de atalhos com precedência + teste que gera mapa; HUD ao
  vivo e snap ao objeto; arrastar/rotacionar com preview real e Enter/Esc
  (um undo); pan automático opcional; abortar/cancelar checks e descartar
  resultado velho; estado detalhado do check; linha de achado com detalhe
  valor-vs-limite; exclusões individuais/em massa com comentário; opções
  recolhidas; “não confirmar reversível”; feedback roteado por tipo;
  nomes de ação com escopo; Fab Bundle honesto com `FAIL`/`FABRICATION.md`/
  pré-voo e comando de conferência de pasta; tokens únicos; `techne_ui` já
  espelha muito disso (keymap/paleta/foco/dock/tema).
- **adaptar:** HUD de impedância fica para quando houver stackup/netclass
  (P2); autorouter/zonas/X-ray ficam fora desta onda; “Checks” como painel
  direito persistente já é a aba `verificação`; usar `techne_ui` como base em
  vez de Rune.
- **evitar:** porte do KiCad, Rune/wgpu como stack de UI, dois sistemas de
  diálogo, excesso de atalhos sem teste, barra de agentes, dependência de GPU
  para 3D básico, prometer paridade sem cobertura.

### 3.4 KiCad (`KiCad/kicad-source-mirror`, `83f0f2a`, GPL-3.0)

**proposta/observação.** a fonte da semântica e dos hábitos (Eeschema/Pcbnew/
GerbView/3D). a UI é densa e cheia de diálogos, mas os fluxos e atalhos são o
padrão que usuários de EDA esperam.

**evidências lidas.**

- `pcbnew/tools/pcb_actions.cpp`: ~711 ocorrências de `FriendlyName/Tooltip`
  e ~90 `Hotkey(...)`; ações com nome, tooltip, ícone e estado; inclui
  `Select/Expand Connection`, `Unroute Selected`, `Sync Selection with Nets`,
  `highlightNetSelection`, `Find by Properties`, `showNetInspector`,
  `footprintProperties`, `Edit Track & Via Properties` (edição em massa por
  seleção), `Match Properties` (copiar propriedades), `Push Pad Properties to
  Other Pads`, `runDRC`.
- `pcbnew/dialogs/dialog_drc_base.cpp` / `dialog_drc.cpp`: diálogo flutuante
  **não modal** com abas `Violations`, `Unconnected Items`, `Schematic
  Parity`, `Ignored Tests` (contagens no título), árvore com hyperlinks,
  cross-probe com seleção/centralização, salvar relatório, rodar de novo,
  seletor de severidade/ignoradas; testes em andamento em notebook própria;
  `m_running`, `m_drcRun`, `m_footprintTestsRun`, throttle de update.
- `pcbnew/drc/drc_item.h`: ~60+ códigos `DRCE_*` (clearance, short,
  unconnected, track width/angle/length, annular, holes colocated/close,
  courtyard, invalid outline, schematic parity, footprint library/mismatch,
  silk clearance, copper sliver, etc.) — dá o vocabulário de regras a
  priorizar.
- `pcbnew/drc/` + `pcbnew/tools/drc_tool.cpp`: paridade só roda se há netlist
  e a opção está ligada; senão mensagem clara “No netlist provided, skipping
  schematic parity tests”.
- `pcbnew/tools/board_inspection_tool.cpp` / `dialog_board_setup.cpp`:
  inspeção (clearance/constraints/stats/compare footprint) e configuração
  espalhada em Board Setup (constraints, severidades, netclasses, stackup,
  mask/paste, teardrops/tuning) — poderosa, porém fragmentada.
- `pcbnew/widgets/pcb_net_inspector_panel.cpp`, `appearance_controls.cpp`,
  `panel_selection_filter.cpp`: Net Inspector (comprimento/delay/vias por
  rede, filtro, cálculo adiado quando oculto), Appearance com
  Layers/Objects/Nets e presets, Selection Filter por categoria.
- `eeschema/dialogs/dialog_erc*` / `pcbnew/dialogs/dialog_board_setup.cpp`:
  ERC análogo ao DRC; Pin conflict map; severidades em `.kicad_pro`.

**lições para o Techne.**

- **adotar:** vocabulário/regras mais úteis para 2 camadas (dangling
  track/via, holes colocated, courtyard overlap, silk/edge, track length/
  angle, board stats, compare footprint); Net Inspector com comprimento por
  rede/camada e contagem de vias (o Techne já tem base em `redes`, falta
  coluna/ordenação e cache); selection filter por categoria (trilhas, vias,
  pads, pegadas, textos) para marcar/agir sem medo; DRC/ERC não modal com
  abas e estado de “ignorados”; edição em massa de propriedades
  (`Match/Push` simplificado no inspetor); atalhos estilo KiCad como preset
  alternativo (`techne_ui` já prevê keymap com escopos e rebind).
- **adaptar:** não copiar o diálogo modal original; integrar ao inspetor/aba
  `verificação` com os estados do Techne; pin conflict map simplificado
  (matriz de tipos) quando o modelo de pinos evoluir; paridade só roda com
  esquema presente e mostra “não verificado” caso contrário.
- **evitar:** volume de 60+ regras e 422 ações de uma vez; diálogos modais
  empilhados; configuração espalhada entre vários setups; linguagem completa
  de regras custom; >2 camadas/zonas/arcos antes do recorte atual estar
  sólido; prometer que o DRC é igual ao KiCad (documentar divergências).

### 3.5 Síntese: o que adotar, adaptar e evitar

| tema | referência forte | no Techne hoje | decisão |
| --- | --- | --- | --- |
| finding + âncora + fix | Backplane/OpenPE/Kelvin | já tem `DrcError`/`fix`/âncora | evoluir para `id` estável, severidade `info`, seleção persistente e grupo 3+N |
| estado de check | Kelvin/OpenPE/Backplane | `checks_stale` + `check_due` | `CheckState` explícito + geração/descarte + parcial por cobertura |
| localizar sem editar | todos | `go_to_finding` ok | manter painel aberto, destacar linha selecionada, próximo/anterior |
| paleta | Kelvin `⌘K` | `pcb_ui` própria simples | ranking fuzzy + prefixos + recentes; usar `techne_ui::CommandPalette` |
| teclado/escopos | Kelvin/OpenPE | `handle_pcb_keys` + palcos | um dispatcher com precedência; corrigir `Esc`; testar |
| seleção/arrasto | OpenPE/Kelvin | ingênuo, com bug | candidato alternável + marquee + `Shift` + filtro; drag de pegada no corpo |
| rota com HUD | Kelvin | já tem base boa | snap a objeto, marcador de início/fim, Enter/V/Esc confiáveis |
| teclado em widgets | OpenPE/Kelvin | `kit` sem foco/nome acessível | foco visível + nomes acessíveis + `techne_ui::focus` |
| feedback único | Kelvin/OpenPE/Backplane | 82 escritas em `status` | rotear por tipo; inline em folha; toast raro em ação sem lugar |
| fab unificada | Kelvin Fab Bundle/OpenPE | 2 fluxos | uma folha, um pré-voo, um pacote + opção ZIP |
| relatório/cobertura | Backplane/Kelvin/OpenPE | relatório MD simples | incluir estados/parcial/não verificado + diff futuro |
| painéis redimensionáveis | Backplane/OpenPE/Kelvin | largura fixa | splitter + persistência por projeto; `⌘\` recolher |
| tema/tokens | Kelvin/design TOKENS | cores de canvas fixas ok | corrigir pares de contraste; `techne_ui::Theme` disponível |

## 4. Crítica de UI/UX (leis da casa + skills)

> severidade no padrão do `better-interface`: **HIGH** bloqueia/engana/perde
> dado ou é gatilho sistêmico; **MEDIUM** custa compreensão/eficiência; **LOW**
> polimento. achados com arquivo:linha.

### 4.1 Hierarquia, densidade e cromo (Hick, Miller, von Restorff, Occam, carga cognitiva)

- **[HIGH] três barras + menu de 20 itens + controles duplicados.**
  `top_bar` (`pcb_ui.rs:624-830`) mistura menu `arquivo` com 20 ações
  lineares, nome+tamanho, estado de save, 3 abas, `bancada`, e 4–5 chips à
  direita; cada palco adiciona outra faixa (`3596-3650`, `2870-2904`,
  `5296-5313`). Hick/carga: agrupar em `arquivo` (novo/abrir/importar/
  exportar submenu/histórico), `<ver>` (grade, camadas, prévia, bancada),
  e manter na barra do projeto só nome+estado, palcos, `biblioteca`,
  verificação e `fabricar…` (um primário). `prévia real` e `bancada` viram
  itens de `ver`/paleta/atalho; `simular` já vive no esquema.
- **[HIGH] duplicação de edição de placa.** nome/tamanho aparecem no resumo
  `objeto` (`6461-6512`) e de novo em `camadas` (`6872-6903`) com faixas
  diferentes (20–1000 no novo projeto em `1890` vs 10–2000 no inspetor em
  `6492`). deixar nome+tamanho **só** em `objeto` (ou num cabeçalho de
  documento clicável) e remover de `camadas`.
- **[MEDIUM] densidade tipográfica excessiva.** `panel_head` 9,5 px com
  tracking 1,3 (`chrome.rs:88-97`), `hint` 8,5–9 px (`pcb_ui.rs:301-320`),
  labels 9–10,5 px por toda parte (`5748`, `6470`, `7138-7165`); `TOKENS.md`
  fixa `micro` 11 px e o skill de tipografia pede raramente <12 px. subir
  piso de leitura para 11 px (micro/eyebrow) e 12–12,5 px para corpo de
  painel/botão, mantendo monoespaçada para números; não usar três pesos.
- **[MEDIUM] “um primário por tela” fica instável.** `fabricar…` /`atualizar
  placa` trocam de estilo preenchido/secundário conforme estado
  (`770-776`, `821-828`), mudando largura e posição do grupo à direita a cada
  edição/verificação (layout shift). manter o mesmo lugar e peso, ou usar um
  slot de primário fixo com rótulo/ação estáveis.
- **[LOW] paleta visual rica demais no canvas do esquema?** não: o canvas é
  sóbrio; o excesso está no cromo (bordas/stat tiles/`sheet_frame` com
  raio 10 px vs `TOKENS.md` raio 2–4). `sheet_frame` usa `corner_radius(10)`
  (`pcb_ui.rs:291-297`), `stat_tile` 6 (`327`), `kit` botões 7 (`kit.rs:27`),
  `TOKENS` pede 2–4 — decidir e alinhar numa rodada de tokens.

### 4.2 Seleção, manipulação e atalhos (Jakob, Fitts, Doherty, Parkison)

- **[HIGH] `Esc` morto.** ver §0; afeta `handle_pcb_keys` (`485-492`),
  `schematic_stage` (`2799`), `board_stage` (`3548`); também impede o segundo
  `Esc` limpar seleção. corrigir antes de qualquer outra coisa de teclado.
- **[HIGH] arrasto ambíguo/destrutivo na placa** (`4278-4309`, `4531-4574`);
  detalhar em P0.2. alvo de clique de 8 px em mm (`3779`) e hit-test circular
  de pad (`4604-4616`) pioram a precisão em zoom baixo/alto.
- **[HIGH] fios do esquema não alcançam pinos ±6 mm e saem da grade**
  (`eda.rs:65-74`, `pcb_ui.rs:3185`, `3308`, `3382-3407`). sem ímã de pino,
  fio/rótulo dependem de coordenada exata; adicionar ímã de 8 px de tela,
  realce do pino alvo e anel de snap (padrão OpenPE/Kelvin/design-bar:
  “snap shows its target before commit”).
- **[MEDIUM] modelo de ferramentas inconsistente entre palcos.** no esquema
  `Girar`/`Apagar` são ferramentas persistentes no rail além de `R`/`Del`
  (`2963-2987`); na placa só `Apagar` é ferramenta e `R` gira só pegada
  selecionada (`3573-3584`); `SchTool::Place`/`Label` deixam o rail marcando
  `selecionar` (`2956-2962`); `R` não gira trilha/via; `PgUp/PgDn` só na placa.
  padronizar: um conjunto estável de ferramentas (Selecionar, Rota/Fio, Via,
  Girar, Apagar) com atalhos idênticos e indicação clara do modo ativo.
- **[MEDIUM] seleção pobre.** sem `Shift`+clique, sem marquee/caixa, sem
  clique repetido alternando candidato, sem setas/nudge, sem copiar/colar/
  duplicar, sem “selecionar conexão inteira”, sem filtro de seleção; no
  esquema fio não é selecionável no modo selecionar (só ferramenta apagar) e
  rótulo não tem inspetor (`5733-5736`). adotar modelo OpenPE/KiCad: filtro
  de seleção por categoria + candidato alternável + marquee (esq→dir contém,
  dir→esq toca) + setas.
- **[MEDIUM] rota salva/verifica estados inconsistentes.** clicar em vértice
  intermediário chama `pcb_save_now` (`4426`) mas só recalcula DRC no
  `finish_route`/clique em pad; `V` no meio da rota empilha via sem salvar
  (`4180-4209`); `Esc` não cancela; não mostra alvo de snap inicial/final no
  pad; não há “Enter finaliza no cursor” com feedback visual (só texto no
  status). manter o HUD atual (bom) e acrescentar marcador de início/alvo +
  snap a pad/trilha/via + estado salvo/undo previsível.
- **[MEDIUM] teclado fora do canvas.** `E` só muda `inspector_tab=0`
  (`3537-3539`, `2791-2793`), não foca; `⌥C` só abre aba 3
  (`567-570`); `Tab` não percorre regiões; abas/chips/cartões não têm foco
  visível; `Enter` em folhas funciona (bom), mas `⌘Enter` prometido em
  `PCB.md` não tem tratamento dedicado; `⌘K`/`⌘P` ok; atalhos de ferramenta
  disparam com o canvas sem foco explícito (aceitável), mas texto focado está
  protegido por `egui_wants_keyboard_input` — manter.
- **[LOW] `Esc` em campos.** `TextEdit`/`DragValue` aplicam a cada tecla
  (`5755-5762`, `5799`); `Esc` deveria restaurar o valor do foco (padrão
  Kelvin/OpenPE); hoje confiar no comportamento padrão do egui é frágil.

### 4.3 Consistência e linguagem (semelhança, Jakob, Occam, TOKENS/UX)

- **[HIGH] nomes/terms divergentes.** `net`/`camada`/`off` em inglês
  misturados a `rede`/`camada`/`aviso` no inspetor (`5955`, `6062`, `6135`,
  `7241`); `verificação` usa “desligada” no doc mas o chip diz `off`; rótulos
  de regra duplicados com textos diferentes (`board_drc.rs:24-56` vs
  `checks.rs:11-39`); `F.SilkS` no olho e `referências` nas sobreposições
  compartilham `show_refs`; textos de fabricação/Gerber omitem `F.SilkS/
  B.SilkS` (`2248-2251`, `2415-2418`); `prévia real`/`montagem 3d`/`bancada
  3d` parecem três produtos distintos. unificar glossário e fonte única de
  rótulos (`checks::rule_label`).
- **[MEDIUM] estilos de controle misturados.** `egui::ComboBox` padrão para
  pegada (`5806-5821`) e peça da varredura (`8475-8487`), `egui::DragValue`
  padrão em várias linhas (com `ui.visuals().weak_text_color()` em
  `board_num_row:7373`), `selectable_label` na montagem (`5581`),
  `ui.button("×")` no manual (`8640`), `kit::quiet`/`chip`/`button` no resto.
  ou padronizar em `kit` (um combo/lista própria com acessibilidade) ou
  documentar exceções.
- **[MEDIUM] cópia desatualizada/promessas quebradas.** `PCB.md` fala 4
  arquivos de Gerber (já são 7 camadas + drill); UI fala “5 camadas”;
  `verificação` promete anel/anchor e “próximo/anterior” (§3.7) que não
  existem; status `salvo` no `refresh` é inicializado mesmo sem gravar; a
  dica do rail “selecionar (V)” no esquema cita tecla `V` que não é tratada
  (`2968` e `handle_pcb_keys`); `hint` de status do esquema promete “arraste
  para mover” para qualquer objeto. varrer strings ao final de cada fatia.
- **[LOW] acessibilidade de texto/contraste.** `sheet_part_editor` desenha
  símbolo com `p.text` em `canvas_dark()` (`1582`); `board_stage` mostra
  “colocando …” com `canvas_selected()` (amarelo fixo) sobre `p.bg` claro
  (`3646`); `p.faint` em textos de 8,5–9,5 px é usado em quase todo o cromo;
  medir com `theme::contrast`/`techne_ui::theme` (regra TOKENS: corpo ≥4,5:1).
  linhas do gráfico de simulação usam só cor (`8903-8920`).

### 4.4 Estados, feedback e erros (Murphy, Doherty, pico-fim, leis da casa)

- **[HIGH] erros e conclusões fora da vista.** 82 atribuições a `self.status`
  em `pcb_ui.rs`; quando há scrim, a barra fica atrás e o usuário não vê falha
  ou sucesso. casos confirmados: `sheet_fab` (`2321-2347`), `apply_import`
  (`1007-1033` fecha mesmo em erro de backup), `sheet_new_project`
  (`1944-1984`), `sheet_history` (`1384-1391`), `sheet_part_editor` (único que
  mostra erro inline, `1669-1673` — padrão a copiar). criar helper de
  `SheetFeedback { kind, text }` e renderizar acima do rodapé da folha; status
  global só para ações fora de folha.
- **[HIGH] pré-voo e chip de verificação discordam.** topo conta
  `drc_report` com severidade/exclusão (`599-611`); resumo (`6514-6540`),
  pré-voo (`fab.rs:798-808`) e `sheet_fab` (`2191-2198`) usam `ratsnest()`
  cru. se `conexoes_abertas` está `off`/excluída, topo diz “sem problemas” e
  pré-voo bloqueia; ou o inverso se `has_parts` etc. uma função
  `board_health(pcb, rules, reports, stale) -> BoardHealth` fonte única.
- **[MEDIUM] estados vazios/parciais bons, mas incompletos.** esquema vazio
  (`3161-3175`) e placa vazia (`4014-4029`) têm saída; verificação parcial só
  detecta `preserved` com “(zone” (`6978`), ignorando camadas internas/arcos/
  gráficos preservados; `gerber_sheet` vazio (`2426-2445`) não oferece ação;
  `library_drawer` tem boas mensagens; `montage` vazio ok (`5524-5532`).
  padronizar “vazio = frase + ação” (TOKENS §8.4) em todo lugar.
- **[MEDIUM] stale/“salvando…” ambíguo.** `top_bar` mostra “salvando…” em
  qualquer `pcb_dirty` mesmo antes do debounce; `pcb_saved_at` gravado como
  “salvo” no `refresh`; quando `pcb_save_error`, o chip é clicável mas o
  título só aparece no hover; erro de save também só no status. mostrar
  `salvo · hh:mm` real, `salvando…` só durante escrita, `não salvou — tentar
  de novo` inline/clicável com detalhe.
- **[MEDIUM] histórico/dicas.** `sheet_sync` fecha mesmo se nada mudou? ok
  (`open_sync` só status); sheets sem `Esc`/`Enter` em todos os fluxos?
  a maioria tem; `sheet_fab` iBOM não fecha nem confirma; `done_row` de
  fabricação não tem `abrir pasta` dentro (botão fora do done_row ok).

### 4.5 Responsividade (layout/TOKENS/skills)

- **[HIGH] larguras fixas + janela mínima 640×400.** `main.rs:114`; inspetor
  328 px (`2938`, `3677`), montagem 310 (`5327`), rail 40, folhas fixas
  (Gerber 820×650, fab 560×430, histórico 560×440, editor 560×440, novo
  440×270, sync 500×360, import 520×380, external 540×310, paleta 560×420,
  biblioteca 334×altura); em 640×400 o canvas fica ~236 px e folhas estouram
  sem scroll. criar helper `sheet_rect(screen, desired, min)` com clamp e
  `ScrollArea` no corpo; inspetor vira painel redimensionável (arrastar borda,
  largura persistida 260–420, duplo clique reseta) e recolhível (`⌘\`/botão).
- **[HIGH] top bar e status bar sem adaptação.** `top_bar` horizontal sem
  wrap/clip; `chrome::status_bar` pinta `left` e `right` sem medir largura
  (`chrome.rs:124-150`) — em 640 px os dois textos se sobrepõem. quebrar a
  barra de projeto em duas linhas ou esconder metadados por prioridade; na
  status, truncar com elipse e tooltip/expansão, ou mostrar só o essencial
  (`camada · grade · zoom · erros`) e mover o resto para o inspetor.
- **[MEDIUM] barras de camadas/ferramentas.** `horizontal_wrapped` já ajuda
  nas ferramentas de palco, mas `top_bar` não; `sheet` e `hint` não escalam
  com zoom de UI (não há zoom de UI no EDA; `techne_ui::Preferences` tem
  0,8–2,0); canvas escala pelo zoom próprio; texto de 9 px não acompanha
  configuração de acessibilidade do sistema.

### 4.6 Acessibilidade

- **[HIGH] controles sem nome acessível/anel de foco.** `kit::icon_button_sized`
  (`50-67`), `tabs` (`187-244`), `chip` (`555-583`), `Row` (`333-399`),
  `segmented` (`480+`), `menu_item` (`586+`) e os cartões manuais da
  biblioteca (`8123-8238`) não chamam `widget_info`/`Response::on_hover_text`
  não é nome acessível e nenhum pinta foco (`has_focus()`). habilitar
  `accesskit` no eframe já foi feito (`Cargo.toml:132`), falta o conteúdo:
  usar `response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ...))`
  e um anel de 2 px (`p.accent_guide`) em `has_focus()`.
- **[HIGH] canvas só de ponteiro.** não há árvore acessível nem alternativa
  de teclado para selecionar/mover/rotear objetos no canvas; `redes` e
  `montagem` cobrem partes, mas não selecionar pads/trilhas ou definir
  vértices de rota. oferecer: (a) foco de teclado no canvas com setas
  movendo cursor de grade e `Enter`/`Espaço` selecionando/colocando;
  (b) lista acessível de objetos no inspetor (já há `redes`; adicionar lista
  de achados e de objetos quando o canvas foca); (c) anúncio de mudanças
  (seleção, ferramenta, rota, DRC) via `techne_ui::focus`/AccessKit.
- **[HIGH] contraste e tamanho.** textos de 8,5–10 px e `p.faint` por toda
  parte; dois pares quebrados citados em 4.3; `chart` só por cor; estado ativo
  de chip usa fundo `accent_soft` + texto `accent_strong` (ok, não só cor),
  mas o toggle/olho usa só ícone (tem tooltip “visível/oculta”, ok se
  acessível). validar pares com `theme::contrast`/`techne_ui::theme`.
- **[MEDIUM] movimento/reduced-motion.** `kit::toggle` anima 0,12 s sem
  checar preferência (`kit.rs:434`); `techne_ui::Preferences.reduced_motion`
  existe mas não é aplicado; `animate_bool` em outros lugares (`app.rs`,
  `kit`) idem. desligar animações de UI com preferência.
- **[MEDIUM] IME/composição.** `egui_wants_keyboard_input` protege campos,
  mas não há checagem de composição de IME (`key_code == 229`) nos atalhos de
  palco; em macOS/Windows com método de entrada, teclas de letra durante
  composição podem disparar ferramenta. centralizar a guarda no dispatcher.

### 4.7 Performance e resposta (Doherty, Parkinson, leis de meta)

- **[HIGH] trabalho por quadro no caminho de desenho.** `ratsnest()` a cada
  quadro (`3835-3839`); `net_island_count`+`net_length` por rede a cada
  quadro no inspetor (`6712-6713`); `board_nets` no inspetor
  (`6694`) e na paleta (`7719-7729`); `derive_circuit` e clone a cada quadro
  (`8392-8393`); `export_pcb(&self.pcb)` a cada quadro com a prévia aberta
  (`473-476`); `palette_items` duas vezes (`7904`, `7950`); `palette_items`
  inclui `netlist()`/`board_nets` e forma strings. cachear por revisão
  (`u64` incrementado em toda mutação) e desenhar a partir do cache.
- **[HIGH] DRC síncrono O(n²).** benchmark `core/tests/eda_bench.rs`
  (100→0,11 ms; 250→0,43; 500→1,63; 1.000→6,36; 2.000→25,1; ~O(n²));
  `recompute_checks` chamado em 51 sítios incluindo soltar arrasto, cada
  clique de ferramenta, regras; placa importada de 63 pegadas/247 pads/370
  trilhas é ok, mas 2–5k itens congela. curto prazo: agendar em idle e
  cancelar/descartar por geração; médio: índice espacial/sweep por camada e
  cache incremental (F1/F4 do plano de paridade).
- **[MEDIUM] escrita de prefs por tique e save total.** `save_pcb_prefs` a
  cada `.changed()` do `DragValue` (`3606-3665`) grava JSON síncrono por
  quadro de arrasto; `pcb_save_now` grava 7 arquivos completos sempre
  (`dev.rs:1332-1403`). salvar prefs no release/blur; no autosave gravar só
  arquivos cujo conteúdo mudou (ou comparar hashes).
- **[MEDIUM] simulação e fabricação sem thread/cancelar.** `run_sim` síncrono
  (`8326-8389`); `write_fab_package` síncrono (`2321`); a prévia já tem
  padrão de worker/geração (`pcb_preview.rs:324-505`) reutilizável.
- **[LOW] export_pcb/import ok para placas pequenas**, sem corpus automático
  no CI (teste opcional).

### 4.8 Segurança de dados e confiança

- **[HIGH] perda de edição recente no fechamento** (`has_unsaved_work` em
  `dev.rs:1848-1850`; `exit_dialog` só lista buffers/3D `1864-1872`);
  autosave de 300 ms cobre quase sempre, mas fechar logo após arrastar/digitar
  pode perder; incluir `pcb_dirty || sch_dirty` e um rótulo “projeto PCB”.
- **[HIGH] biblioteca fora do undo** (`PcbSnap` `dev.rs:265-270`; ações
  `pick_import_kicad_lib` chamam `pcb_save_now` sem snapshot
  `1058-1194`; `save_part_editor` idem `1442-1471`). incluir
  `user_library` no snapshot (é pequena) ou criar undo próprio com rótulo.
- **[MEDIUM] pacote Gerber pode ficar velho sem aviso**; conferência compara
  com a placa atual (`open_gerber` `2358-2383`), então o veredito pode ser
  falso-positivo após editar; gravar hash da placa no `manifest.json`/estado
  e mostrar “pacote desatualizado — reexportar”.
- **[MEDIUM] watcher limitado a 3 arquivos** (`dev.rs:1511-1522`); pode
  empilhar folha sobre outra (`pcb_poll` sem `modal`, `1681-1695`); ampliar
  para biblioteca/montagem/preferências e adiar com modal aberto.
- **pontos fortes:** `write_atomic` com fsync+rename em quase tudo
  (`dev.rs:357-388`, `Pcb::save`, `DrcRules::save`, `UserLibrary::save`);
  backups em `Dev/backups/`; cópia da origem importada em `Dev/importadas/`;
  revisão antes de aplicar sync/import/novo; histórico 40.

## 5. Arquitetura de informação e princípios propostos

### 5.1 princípios (preservando o existente)

1. **um projeto, três palcos** (`esquema · placa · montagem`) continuam sendo
   o fluxo; biblioteca, simulação, verificação, fabricação e Gerber são
   ferramentas/visões que abrem onde o trabalho está, sem virar palco.
2. **uma seleção, todas as vistas** (esquema/placa/montagem/bancada/prévia)
   com cross-probe bidirecional; trocar de palco mantém seleção e câmera.
3. **tudo reversível e gravado**: toda edição (incluindo biblioteca, montagem
   e regras) entra no undo unificado e no autosave; confirmação só para o que
   o undo não alcança.
4. **revisar antes de aplicar** transformações em lote (sync, import, novo,
   colar/colapsar/otimizar no futuro); efeito único com `Enter`, cancelar com
   `Esc`.
5. **o achado leva ao lugar e o lugar mostra o achado**: seleção no painel
   fica destacada, canvas marca, painel não fecha; estados honestos
   (`não verificado/verificando/limpo/desatualizado/parcial/falhou`).
6. **um primário por tela, no mesmo lugar**; secundárias em chips/menus;
   ações destrutivas afastadas e com undo/dois cliques.
7. **um canal de feedback por tipo**: edição no canvas = o próprio canvas;
   resultado de folha = inline na folha; erro = inline no campo/folha ou toast
   persistente; checks = chip + painel; nunca só a barra de status atrás de
   scrim.
8. **teclado primeiro, ponteiro equivalente**: cada fluxo completa só com
   teclado; todo atalho tem comando na paleta; `Esc` sempre volta um passo;
   texto/IME/popup/folha bloqueiam atalhos de letra.
9. **IA de EDA visível**: mm, `F.Cu/B.Cu/F.SilkS/Edge.Cuts`, redes, pegadas,
   pads, DRC/ERC/paridade, Gerber; copy pt-BR direta e curta; sem marketing.
10. **honestidade de cobertura**: import/check/sim/fab dizem o que leram,
    preservaram, aproximaram e não suportam; nunca “ok” para algo não rodado.
11. **orçamento de resposta**: edição responde no próximo quadro; trabalho
    >100 ms sai da thread da UI com progresso e cancelar; nada de recalcular
    conexões/DRC/paleta por quadro.
12. **base única de UI**: usar `techne_ui` (`techne/eda_ui`: tema/contraste,
    `Keymap` com escopos, `CommandPalette` fuzzy, `FocusRing`/`A11yTree`,
    `DockLayout`) em vez de multiplicar lógica própria; `kit` continua sendo o
    desenho da casa.

### 5.2 mapa de navegação proposto

```text
dev studio / techne eda
├─ barra do projeto (uma linha, responsiva)
│  ├─ arquivo ▾  |  nome-da-placa · 100×80 mm  |  salvo · 14:32 / salvando… / não salvou
│  ├─ [esquema] [placa] [montagem]
│  └─ [biblioteca B] [✓ 0 e · 1 a] [fabricar…]        (ver ▾: grade, camadas, prévia, bancada, histórico)
├─ palco (rail 40 | canvas | inspetor redimensionável 260–420, recolhível ⌘\)
│  ├─ faixa de ferramenta contextual (só ferramentas/parâmetros do palco)
│  ├─ canvas com foco de teclado + cursor de grade + snap visual
│  └─ inspetor: [objeto] [redes] [camadas] [verificação]  (abas por teclado)
├─ drawers: biblioteca (B/A) · simulação (F6, no esquema)
├─ folhas: sync (F8) · importar KiCad · novo projeto · fabricação · histórico ·
│          editor de peça · mudou no disco · pré-visualização (2d/3d) · gerber
└─ paleta ⌘K/⌘P (> comando · @ peça · # rede · ! achado · / menu) + status bar
```

- **barra do projeto:** só o essencial; nome/tamanho clicáveis abrem `objeto`
  (documento) em vez de duplicar campos; `ver ▾` agrupa camadas/prévia/
  bancada/histórico; `bancada` e `prévia` deixam de competir com o primário
  `fabricar…`.
- **rail:** ferramentas estáveis em todos os palcos (selecionar, ferramenta
  principal do palco — fio/trilha, via, girar, apagar), atalho no tooltip e
  estado ativo sempre correto (incluindo Place/Label no esquema); o segundo
  clique no mesmo chip desarma (comportamento atual de `X`/`W` — manter).
- **faixa de parâmetros:** só aparece quando uma ferramenta precisa (trilha:
  largura; via: diâmetro/furo; fio: modo 45°/reto), no canto superior esquerdo
  do canvas (como OpenPE), em vez de poluir a barra do palco; valores persistem
  em `Dev/preferencias-pcb.json` e não sujam o projeto; gravar no blur/release.
- **inspetor:** abas `objeto · redes · camadas · verificação`; `E` foca a aba
  `objeto` (primeiro campo); `⌥C` alterna `verificação`; selecionar no canvas
  troca para `objeto` se o inspetor estava em `objeto` ou se a seleção é nova
  (não arranca o usuário de `verificação`/`redes` quando ele está navegando);
  largura arrastável e persistida; `⌘\` recolhe/expande; em telas estreitas
  vira drawer sobreposto com scrim leve.
- **camadas/visibilidade:** `camadas` só mostra controles ativos no palco
  placa (nos outros palcos explica “disponível no palco placa” ou esconde);
  separar `F.SilkS` (seda) de `referências` (rótulos de texto); incluir
  `B.SilkS`; olhos afetam placa, montagem (2D/3D) e bancada de forma
  consistente; grade desenhada em 1,25 mm igual ao snap/status.
- **padrão de folha:** helper único `sheet_window(ctx, título, largura_alvo,
  altura_alvo)` que: calcula tamanho com `ctx.content_rect()` (margem 16 px,
  clamp ao viewport, mínimo legível), envolve o corpo em `ScrollArea`, fixa
  cabeçalho e rodapé de ações (`[primário] [secundário] [fechar]`, `Enter`/
  `Esc`/`⌘Enter`), foco inicial no primeiro campo/ação segura, contenção de
  foco e retorno ao gatilho, scrim bloqueando o fundo, e um slot de
  `SheetFeedback` (erro/sucesso) visível **dentro** da folha. aplicar em todas
  as 9 folhas + editor + preview.
- **padrão de feedback:** implementar um `FeedbackKind` local (inspirado em
  Kelvin `feedback.rs`/OpenPE): edição no canvas não cria toast; operação de
  folha/drawer escreve inline; operação sem lugar (ex.: copiar/exportar
  arquivo individual) usa aviso temporário no rodapé do palco, não o `status`
  do cabeçalho; erro sempre persistente até resolver/tentar de novo.
- **paleta:** usar `techne_ui::CommandPalette` (fuzzy, exato > prefixo >
  substring > subsequência, normalização de acentos) para comandos; manter
  índice de peças/redes/achados ao lado com o mesmo ranking; consulta vazia:
  ≤5 fixados + recentes; `!` agrupa por fonte e mostra severidade; `/` lista
  menus/ações agrupados (ou renomear para `> menu` se não houver estrutura de
  menu); limite com aviso; Enter no item selecionado; clique fora fecha.
- **estado de verificação:** enum `CheckState { NotRun, Running,
  Fresh { rev }, Stale, Partial { reason }, Failed { reason } }` por relatório
  (ERC/DRC/paridade) +`CheckSummary`; fonte única `board_health` para topo,
  resumo e pré-voo; cobertura explícita `Coverage { checked, preserved_
  unsupported }` (zonas, camadas internas, arcos, gráficos preservados);
  jobs em thread/geração para placas grandes (padrão já usado no preview);
  achados com `id` estável (hash de rule/side/âncoras/refs/texto) para manter
  seleção entre reruns.

### 5.3 fluxos-chave passo a passo (proposto, sem fricção)

1. **abrir/criar:** `⌘K › novo projeto…` ou `arquivo › novo projeto…` (também
   `⌘N`): folha com nome (foco inicial), tamanho (20–1000 mm), modelos
   `vazio/divisor/fonte/filtro RC`; backup explícito no rodapé; `Enter` cria,
   `Esc` cancela; erro inline. aberto `.tpcb/.tsch/.kicad_pcb` com revisão
   para `.kicad_pcb` (manter) e toast/inline para os demais.
2. **biblioteca → esquema:** `A` abre drawer com foco na busca; `↑↓/Tab` nos
   cartões; `Enter` arma (ou duplo clique arma e coloca no centro); `Esc`
   fecha; `W`/`L` idem com fantasma; ao clicar no canvas, fantasma com snap de
   grade **e** de pino (ímã 8 px, anel + nome do pino), `Esc` cancela.
3. **desenhar fio:** `W`; clique em pino (ímã) ou ponto de grade 2,5 mm;
   prévia 45°/reto (`Shift` alterna); clique firma; `Backspace` último
   vértice; `Enter`/clique no pino destino encerra; botão direito encerra;
   `Esc` cancela e restaura o snapshot; toda a fiação = 1 undo; junção
   desenhada quando encosta em fio existente.
4. **sincronizar (`F8`):** se nada muda, aviso curto (não folha); senão
   folha com lista agrupada (novas/alteradas/removidas/mantidas), por linha
   sem pegada um `escolher` inline; `⌘Enter`/`Enter` aplica, `Esc` cancela;
   depois chip de verificação atualiza e `salvar` acontece.
5. **posicionar/rotear na placa:** seleção com clique/`Esc` (e uma tecla de
   seleção explícita no tooltip; `V` continua via); clique seleciona; clique repetido alterna
   candidato com chip ao lado do cursor; `Shift`+clique soma; arrastar vazio
   faz caixa; arrastar corpo de pegada move a pegada (não o pad; pad só com
   modificador ou no inspetor); `R` gira (90°), `F`/`⌘0` fit, `Shift+F` seleção;
   `X` rota com HUD vivo + marcas de início/alvo + snap a pad/trilha/via;
   `V` via+troca camada no meio da rota; `Enter`/duplo clique/botão direito
   encerra; `Esc` cancela rota inteira; soltar arrasto = 1 undo + DRC stale +
   autosave; `PgUp/PgDn` camada ativa.
6. **verificar (DRC/ERC/paridade):** chip no topo (estado + contagem; clique
   abre `verificação`); `⌥C` alterna; abas por teclado; busca `filtrar achados`
   + chips de severidade; grupos por regra (pior primeiro) com 3 linhas +
   “mais N”; `↑↓` navega, `Enter` vai ao problema (seleciona/enquadra/marca e
   mantém o painel aberto), `Shift+Enter` alterna âncoras; linha em duas linhas
   (texto; ações `corrigir`/`excluir` só na seleção/hover); `excluir` abre
   campo de motivo focado, `Enter` confirma, `Esc` cancela; `rodar` disponível
   sempre; estado `parcial` mostra o motivo; regras recolhidas com busca.
7. **simular (`F6`):** drawer do esquema derivado (uma vez por revisão do
   esquema), lista de não suportados com motivo; modo DC/transiente/varredura;
   `rodar` em worker se >100 ms com cancelar; gráfico com legenda clicável,
   eixos/hover; erro com causa e ação inline; `manual` explícito com aviso
   “não acompanha o esquema”; preferências persistem.
8. **fabricar:** `fabricar…` (primário quando limpo) abre **uma** folha:
   resumo, pré-voo derivado de `board_health` (DRC/abertas/contorno/pads/
   pegadas + cobertura), lista real dos arquivos do pacote (checkboxes/“14
   arquivos”), destino `Dev/fabricacao/<slug>/`, `[exportar tudo]`; se
   pendências, `[ver problemas]` primário + `[exportar mesmo assim]`
   secundário com aviso; erro/sucesso inline; `done_row` com `abrir pasta` e
   `ver Gerbers`; `ZIP para fabricante` (se mantido `techne_eda_fab`) é um
   segundo botão na **mesma** folha, com o mesmo pré-voo/snapshot.
9. **ver Gerbers:** visualizador em janela redimensionável (ou visão em
   modal) com chips de camada + furos, `F` fit, pan por arrastar/meio, roda
   no ponteiro, `Esc` fecha; se pacote velho, faixa “desatualizado — exportar
   de novo”; se vazio, CTA `abrir fabricação…`; conferência com resumo +
   `[detalhes]` rolável; atualizar do disco.
10. **montar:** palco montagem 2D/3D; clique na lista **ou no canvas**
    seleciona/destaca; `↑↓` navega, `Espaço` marca/desmarca (entra no undo),
    progresso `kit::progress`; `2d|3d` respeita camadas; botão `ver 3D real`
    abre a prévia 3D (raytrace) no componente selecionado; reset em 2
    cliques; `Dev/montagem.json`.
11. **histórico/mudou no disco:** folha com rótulos legíveis e diff resumido;
    erro inline; watcher inclui biblioteca/montagem e não abre folha se outra
    estiver aberta (adiar até fechar).

### 5.4 o que NÃO fazer

- não recomeçar do zero nem trocar os três palcos/abas/drawers; não voltar a
  `biblioteca` como palco nem criar palco `simulação`/`fabricação`.
- não acrescentar novos modais para propriedades; não empilhar folhas; não
  deixar erros só no `self.status`.
- não duplicar fabricação (dois botões “fabricar” com pipelines diferentes)
  nem 3D (manter um 3D real de referência e o iso como preview opcional).
- não remover atalhos atuais nem renomear arquivos/formatos (`Dev/*.json`,
  `.tsch/.tpcb`, `Dev/fabricacao/<slug>/`); campos novos com
  `serde(default)` e `extra` preservado.
- não introduzir dependências de UI novas (electron/iced/GPUI); usar `egui` +
  `techne_ui` + `kit`.
- não tornar síncrono nada que cresça com o tamanho da placa (DRC/ratsnest/
  import/export/simulação) no caminho da UI.
- não pintar controles `<kit>` sem nome acessível/foco; não usar cor como
  único estado; não usar texto abaixo de 11 px (`micro`) ou 12,5 px (corpo).
- não prometer paridade que não existe (zonas/arcs/>2 camadas/regras
  custom/STEP/agente) nesta onda; registrar o limite na UI.
- não apagar/reescrever dados do usuário sem backup + undo/confirmação.
- não copiar código das referências GPL/Apache/MIT: só padrões e ideias
  (licenças registradas em `THIRD_PARTY_NOTICES.md`).

## 6. Plano de implementação priorizado (fatias pequenas e verificáveis)

> ordem sugerida: P0.1 → P0.3/P0.2 → P0.4/P0.5/P0.7 → P0.6 → P1.*. cada
> fatia deve compilar sozinha, manter os testes atuais verdes e acrescentar os
> seus. **antes de qualquer build/teste** cumprir `AGENTS.md`:
> `sh scripts/disk-guard.sh --guard` e `sh scripts/cargo-safe.sh techne ...`.
> comandos de exemplo (do root do repo):
> `sh scripts/cargo-safe.sh techne test -p techne --bin techne pcb_ui`,
> `sh scripts/cargo-safe.sh techne test -p techne_core --lib eda::`,
> `sh scripts/cargo-safe.sh techne test -p techne_core --test pcb_fluxo`.

### 6.0 bugs confirmados (para corrigir nas fatias)

| # | severidade | bug | evidência | fatia |
| --- | --- | --- | --- | --- |
| 1 | HIGH | `Esc` consumido antes do palco; não cancela rota/fio/ferramenta/seleção | `pcb_ui.rs:485-492` + `2799`, `3548`; `egui-0.38 input_state/mod.rs:712-732` | P0.1 |
| 2 | HIGH | pinos ±6 mm (`fonte`, `transistor`) inalcançáveis pela grade 2,5; arrasto 1,25 desalinha pinos | `core/src/eda.rs:65-74`; `pcb_ui.rs:3185`, `3269`, `3308`, `3382-3407` | P0.3 |
| 3 | HIGH | com pegada selecionada, arrastar vazio/via move a pegada (`fp_at(...).or(self.sel_fp)` antes de via) | `pcb_ui.rs:4295` vs `4304` | P0.2 |
| 4 | HIGH | arrastar pad move só o pad; `Del` sobre pad remove o pad da pegada | `pcb_ui.rs:4279-4286`, `4547-4557` | P0.2 |
| 5 | HIGH | erros/iBOM/restauração/backup escritos só em `self.status` atrás do scrim; `apply_import` fecha folha em falha | `pcb_ui.rs:1007-1033`, `1384-1391`, `1944-1984`, `2321-2347` | P0.4 |
| 6 | HIGH | `sheet_fab`/Gerber omitem `F.SilkS/B.SilkS` no texto embora 7 camadas/14 arquivos sejam gerados | `pcb_ui.rs:2248-2251`, `2415-2418`; `fab.rs:641-652` | P0.4 |
| 7 | HIGH | pré-voo usa `ratsnest()`/contagem crua, divergindo de severidade/exclusões do chip; `Pads dentro da placa` ignora contorno poligonal | `fab.rs:798-808`, `831-850`; `pcb_ui.rs:2191-2198` vs `599-611` | P0.7 |
| 8 | HIGH | placa desenha grade 2,5 mm com snap 1,25 e status “grade 1,25” | `pcb_ui.rs:3818-3831`, `4038`, `4485` | P0.2 |
| 9 | HIGH | `F.SilkS` e “referências” ambas usam `show_refs`; olhos de camada ignorados em montagem/bancada | `pcb_ui.rs:6825-6828`, `6856`, `6862-6866`, `5426-5493` | P0.2 |
| 10 | HIGH | `PcbSnap` sem biblioteca (import/editor não desfazem); `has_unsaved_work` ignora PCB | `dev.rs:265-270`, `1848-1850`, `1864-1872` | P0.5 |
| 11 | HIGH | widgets do kit/cartões sem nome acessível e sem anel de foco; canvas sem equivalente de teclado | `kit.rs:50-67`, `187-244`, `333-399`, `555-583`; `pcb_ui.rs:8123-8238` | P1.6 |
| 12 | HIGH | contraste: `p.text` em `canvas_dark()` no editor de peça; `canvas_selected()` como texto sobre papel | `pcb_ui.rs:1582`, `3646` | P0.4/P1.6 |
| 13 | HIGH | folhas com tamanho fixo (até 820×650) e sem scroll na janela mínima 640×400; top/status bars sem adaptação | `pcb_ui.rs:1294`, `1492`, `1733`, `1837`, `2001`, `2105`, `2205`, `2407`, `7922`; `main.rs:114`; `chrome.rs:124-150` | P0.4 |
| 14 | MEDIUM | paleta sem ranking e truncando em 40 na ordem de inserção; calculada 2× por quadro | `pcb_ui.rs:7440-7760`, `7904`, `7950` | P0.6 |
| 15 | MEDIUM | `board_drc::rule_label` duplicado/morto com textos divergentes de `checks::rule_label` | `board_drc.rs:24-56`; `checks.rs:11-39` | P0.6 |
| 16 | MEDIUM | `save_pcb_prefs` a cada tique de `DragValue`; `pcb_save_now` grava 7 arquivos sempre | `pcb_ui.rs:3606-3665`; `dev.rs:1332-1403` | P0.5 |
| 17 | MEDIUM | `pcb_preview` exporta `kicad_pcb` a cada quadro aberto; segundo fluxo de fabricação sem pré-voo; PNG com `std::fs::write` | `pcb_ui.rs:473-476`; `pcb_preview.rs:367-410`, `1032-1034`, `541` | P1.5 |
| 18 | MEDIUM | `montage_toggle`/`montage_reset` não entram no undo; canvas de montagem não seleciona; 3D iso em `convex_polygon` para contorno possivelmente côncavo | `pcb_ui.rs:5189-5214`, `5386-5399`, `3791-3803`, `9436-9465` | P1.5 |
| 19 | MEDIUM | `sim_drawer` deriva circuito a cada quadro; `run_sim` síncrono; gráfico sem legenda/eixos | `pcb_ui.rs:8391-8393`, `8326-8389`, `8855-8950` | P1.4 |
| 20 | MEDIUM | nomes/estilos misturados (`net`, `off`, `ComboBox`/`DragValue` padrão, `ui.button("×")`) | `pcb_ui.rs:5955`, `5806-5821`, `7373`, `8640`, `7241`; `checks.rs` | P1.1/P1.6 |
| 21 | MEDIUM | watcher externo não vigia biblioteca/montagem/prefs e pode abrir folha sobre outra; Gerber pode estar velho sem aviso | `dev.rs:1511-1522`, `1681-1695`; `pcb_ui.rs:2358-2383` | P1.5 |
| 22 | LOW | `novo projeto` valida 20–1000 mm vs inspetor 10–2000 mm | `pcb_ui.rs:1890-1903` vs `6492-6511` | P0.4 |
| 23 | LOW | rail do esquema marca “selecionar” durante Place/Label; `Esc` para `V` no tooltip “selecionar (V)” | `pcb_ui.rs:2956-2962`, `2968` | P1.1 |
| 24 | LOW | `README`/`PCB.md` desatualizados (contagem de arquivos Gerber, recursos prometidos) | `PCB.md` §3.9/§7; `pcb_ui.rs:2248` | documentação |

### P0 — correções e fundação (alto impacto, risco baixo/médio)

#### P0.1 Teclado: um dono por tecla e `Esc` em dois estágios

- **objetivo:** devolver `Esc` (cancelar gesto/ferramenta → limpar seleção),
  remover conflitos de consumo e deixar o roteamento de teclas testável.
- **mudanças:**
  - `pcb_ui.rs` `handle_pcb_keys` (`479-572`): não consumir `Esc` incondicional;
    se `library_open` fechar e retornar; senão deixar o palco tratar (ou
    centralizar: `Esc` no handler global chama `cancel_top` que consulta
    route/wire/arm/tool/seleção; palcos deixam de consumir `Esc`). garantir que
    `E` foque o inspetor (`inspector_tab=0` + `ctx.memory_mut(|m|
    m.request_focus(id))` se o widget tiver Id estável) e que `⌥C` alterne a
    aba 3 (abrir/fechar), com `Esc` não fechando aba.
  - `schematic_stage`/`board_stage`: remover o `consume_key(Escape)` duplicado
    dentro de `plain`; usar o resultado do handler central; manter
    `Backspace` de último vértice na rota/fio e `Delete` de seleção.
  - Extrair `fn pcb_key_action(state, input) -> PcbKey` puro (ou usar
    `techne_ui::Keymap` com escopos `Global/Board/Schematic/Montage/
    Palette/Sheet`) e chamá-lo de `handle_pcb_keys`; documentar tabela de
    precedência.
- **critérios de aceite:** `Esc` durante rota cancela e restaura snapshot;
  `Esc` com ferramenta armada volta a selecionar; `Esc` sem nada limpa
  seleção; `Esc` com biblioteca aberta fecha só a biblioteca; texto focado
  recebe `Esc` normal; `Enter` finaliza rota; nenhum atalho dispara com
  texto/popup/folha/IME.
- **testes a adicionar:** em `pcb_ui.rs` (ou `pcb_ui/tests`):
  `esc_cancela_rota_antes_de_ferramenta_e_selecao`,
  `esc_fecha_biblioteca_sozinho`, `atalho_nao_dispara_com_texto_focado`; usar
  `egui::Context::run` com `RawInput { events: [Key{Escape,pressed:true,...}],
  .. }` ou testar `pcb_key_action`. filtro: `sh scripts/cargo-safe.sh techne
  test -p techne --bin techne pcb_key`.
- **riscos/dependências:** um handler central pode conflitar com atalhos do
  app/header (`1`..`5`, `Esc` global); testar precedência com `Techne` header.

#### P0.2 Placa: arrasto correto, seleção previsível, grade e camadas coerentes

- **objetivo:** eliminar arrastos surpreendentes e estados visuais errados na
  placa.
- **mudanças:**
  - `board_stage` (`4278-4310`): remover `.or(self.sel_fp)`; testar alvos na
    ordem `pad → via → trilha → pegada`; `drag_started` em pegada só quando
    `fp_at` acerta o corpo (bbox real de pads girados/courtyard simplificado);
    arrastar pad não move mais o pad — arrastar corpo/pad de pegada move a
    pegada; edição fina de pad fica no inspetor (ou `Alt`+arrasto);
    `delete_board_selection` (`4531-4574`) não apaga pad por `Del` (ou exige
    confirmação/aviso “editar pad só no inspetor”).
  - clicar no mesmo ponto alterna candidato (`pick_board_candidate` puro com
    `(items, last_candidate)`), chip ao lado do cursor; `Shift`+clique soma
    (preparar `Vec` de seleção ou primeiro passo com seleção única + estado
    para múltipla na P1); clique em objeto seleciona e (se aba atual não for
    `verificação`/`redes`) mostra `objeto`.
  - grade: desenhar em `1.25` mm (`3818-3831`) ou mudar snap/status para 2,5
    (preferir 1,25 como documentado; status `grade 1,25 mm` já correto);
    `Shift` para snap fino (0,25) no arrasto, conforme `PCB.md`.
  - camadas: separar campo `show_silk` de `show_refs` em `Dev` (serde/default
    em prefs para compatibilidade); `inspector_layers` (`6817-6930`): mostrar
    só camadas/sobreposições relevantes ao palco, ou desabilitar com motivo;
    aplicar `show_top/show_bottom/show_silk/show_edge` também na montagem 2D,
    bancada e (quando fizer sentido) no 3D; remover `show_refs` de `camadas`
    compartilhado; slider de zoom alinhado ao clamp (0,3..=20).
  - tornar `hit_test` em pixels: `tol = 8.0 / s`, hit de pad pela distância ao
    retângulo girado (usar `PadBox`/`connect::point_pad_distance` do core, ou
    helper local), `fp_at` com bbox de cantos girados.
- **critérios de aceite:** arrastar vazio/via com pegada selecionada não move
  a pegada; arrastar via move via; arrastar pegada move pegada; `Del` em pad
  não remove pad; clique repetido alterna pad/pegada/trilha; grade visual
  coincide com snap/status; olho de seda não altera refs; camadas refletem
  na montagem.
- **testes:** `arrastar_vazio_nao_move_pegada_selecionada`,
  `del_nao_remove_pad`, `candidato_alterna_no_mesmo_ponto`,
  `grade_da_placa_desenha_1_25`, `camadas_separam_silk_de_referencias`
  (filtro `pcb_ui` ou `grade_`).
- **riscos:** `PcbSnap`/`preferencias-pcb.json` ganham campo (`serde(default)`
  + leitura tolerante); o teste atual `bancada_divide_paineis...` e
  `preferencias_do_pcb_persistem` não devem quebrar (novos campos default).

#### P0.3 Esquema: ímã de pino e grade consistente

- **objetivo:** permitir conectar qualquer pino de qualquer símbolo pelo
  canvas.
- **mudanças:**
  - `schematic_stage`: antes de fixar `m` para Place/Wire/Label, buscar o pino
    mais próximo em raio de 8 px de tela (`pin_snap(schematic, pos, rect,
    zoom, pan) -> Option<(f32,f32,u8,ref)>`), priorizando pino sobre grade;
    desenhar anel + “R1.2” quando atraído; `Shift` ignora ímã (grade pura).
  - arrasto de componente/rótulo: manter snap 2,5 mm (igual à grade dos
    fios); se `Shift` permitir 1,25, o ponto de conexão do pino continua
    valendo pelo ímã; `R` gira mantendo o ponto de grade.
  - hit-test de componente/rótulo em pixels (não 9 mm/5 mm mundo);
    selecionar ruolo: componente > rótulo; `E`/inspetor para rótulo (P1).
  - `Place`: posição no grid 2.5 + ímã de pino opcional; fio/rótulo salvam e
    recalculam ao encerrar/colocar (como hoje); raio de fio centralizado em
    pixels.
- **critérios de aceite:** colocar `fonte`/`transistor` e desenhar fio com
  cliques nos pinos cria conexão na netlist (sem ajuste manual); status/grade
  coerentes; zoom não altera tolerância de clique.
- **testes:** `fio_alcanca_pino_de_fonte_fora_da_grade`,
  `pin_snap_prefere_pino_mais_proximo`, `hit_de_componente_em_pixels`
  (filtro `esquema` ou `pin_snap`). teste de core? `Schematic::netlist` já
  cobre ponto exato; adicionar no UI ao coords resultantes.
- **riscos:** pins de `Ground` em (0,0); rotação 90/180/270 usar `C::pins()`
  (já retorna mundo) — usar sempre `c.pins()`, não constantes locais.

#### P0.4 Folhas: feedback inline, responsividade e textos honestos

- **objetivo:** nenhuma folha esconder erro/sucesso, caber em 640×400 e dizer
  a verdade sobre arquivos.
- **mudanças:**
  - helper em `pcb_ui.rs`: `struct SheetScaffold { size: [f32;2] ... }`,
    `fn sheet_window(ctx, id, title, desired_w, desired_h, p, body)` que
    calcula `w = min(desired_w, screen.w - 32)`, `h = min(desired_h, screen.h
    - 32)`, `ScrollArea` no corpo, cabeçalho/rodapé fixos; usar `Vec2` mínimo
    e `ScrollArea` interno. migrar `sheet_fab`, `gerber_sheet` (820×650 →
    adaptativo), `sheet_history`, `sheet_part_editor`, `sheet_new_project`,
    `sheet_sync`, `sheet_import`, `sheet_external_change`, `palette_window`.
  - `Dev` ganha campo leve `sheet_msg: Option<(String, bool)>` (ou por folha)
    limpo ao abrir/fechar; helper `set_sheet_msg`; substituir `self.status =`
    dentro de folhas por mensagem inline no rodapé da folha, com `[tentar de
    novo]` quando erro (`sheet_fab` export/iBOM, `apply_import` backup,
    `new_project` backup, `history` restore, `gerber` reload/vazio).
  - `apply_import`: só fechar `import_preview` após backup ok; em erro manter
    folha aberta com mensagem inline.
  - `sheet_fab` (`2248-2251`): listar as 7 camadas e 14 arquivos reais (ou
    derivar de `fab::fab_files`); `gerber_sheet` (`2415-2418`) idem; texto
    “pacote de 14 arquivos”.
  - corrigir `p.text`/`canvas_selected()` sobre fundo claro/escuro do editor
    de peça e mensagem “colocando…” (usar `p.text`/`p.accent_strong` do tema).
  - unificar validação de dimensões (`20..=1000` ou `10..=2000` nos dois
    lugares; sugerir 20..=1000 no novo e manter 10..=2000 no inspetor com
    dica).
- **critérios de aceite:** abrir cada folha em 640×400 mostra conteúdo sem
  corte e com scroll; erro de exportação/iBOM aparece dentro da folha; texto
  de saída confere com arquivos gerados; contraste ≥4,5:1 nos previews.
- **testes:** helper puro `sheet_rect` com casos 640×400/1280×820/2940×1836;
  `import_com_backup_falho_mantem_folha_e_erro` (usar diretório somente
  leitura ou simular retorno); `sheet_fab_lista_silk_e_14_arquivos` (testar
  função que gera o texto a partir de `fab_files`); `paleta_em_janela_minima_cabe`.
- **riscos:** helper de janela mexe em `draw_sheets`/ordem de foco; manter
  `Esc` funcionando (depende de P0.1 para não ser consumido).

#### P0.5 Dados: undo da biblioteca, dirty no fechamento e prefs sem spam

- **objetivo:** nada de perder edição recente e toda edição reversível.
- **mudanças:**
  - `dev.rs`: incluir `user_library: board_lib::UserLibrary` em `PcbSnap`
    (derivar `Clone`, `PartialEq` já existe) e em `snap()/restore/undo/redo`;
    garantir `remember_pcb_label("importar biblioteca")` antes de
    `add_footprint/add_symbol`/`remove_*` e `save_part_editor`
    (`pcb_ui.rs:1058-1194`, `1442-1471`).
  - `has_unsaved_work` inclui `self.pcb_dirty || self.sch_dirty` (e
    `self.edit_changed`); `exit_dialog` lista “projeto PCB (esquema/placa)”
    e `AskChoice::Discard` deve descartar/recarregar PCB do disco (ou manter
    como Save/Discard coerente); não mostrar diálogo se só há PCB dirty já
    salvo? verificar `pcb_dirty`.
  - `save_pcb_prefs`: chamar só em release/blur (guardar `prefs_dirty` e
    flush no `pointer.any_released()`/foco perdido/fechar palco), não a cada
    `.changed()`; no `pcb_save_now`, gravar somente arquivos com conteúdo
    alterado (comparar com último texto em memória ou hashes) mantendo
    `write_atomic` e o mesmo retorno/erro visível.
  - `montage_toggle` (`5189-5202`) chama `remember_pcb_label("marcar
    soldado")` antes de mudar; `montage_reset` idem (“reiniciar montagem”).
- **critérios de aceite:** importar `.kicad_mod` desfaz com `⌘Z`; criar
  símbolo/peça desfaz; fechar janela com `pcb_dirty` pede salvar; arrastar
  slider de trilha não grava prefs a cada quadro; autosave só regrava o que
  mudou (contar chamadas em teste).
- **testes:** `undo_restaura_biblioteca_importada`,
  `fechar_com_pcb_sujo_pede_salvar` (testar `has_unsaved_work` via wrapper
  `pub(crate)`), `marcar_soldado_e_desfazer_com_undo`,
  `prefs_nao_gravam_por_tique` (unidade de debounce/prefs_dirty).
- **riscos:** `PcbSnap` cresce (snapshot da biblioteca é pequeno; cap 128);
  teste `undo_restaura_estado_de_montagem` continua passando.

#### P0.6 Paleta ranqueada, cacheada e rótulos únicos

- **objetivo:** achar `R1`, `GND`, `!curto`, comando em um passo, sem trabalho
  duplicado.
- **mudanças:**
  - `palette_items` (`7440-7760`): extrair ranking puro
    `rank_items(query, prefix, items)` com pontuação exato > prefixo >
    substring > subsequência (normalizada sem acento/caixa); nunca truncar
    antes de ordenar; agrupar por tipo (comandos, peças, redes, achados) com
    cabeçalho; recentes (≤3, persistir em `preferencias-pcb.json` como
    `palette_recent`) na consulta vazia após fixados; manter ≤5 fixados.
  - computar `let items = self.palette_items()` uma vez e reutilizar no
    mesmo quadro; construir `board_nets`/netlist a partir de cache por
    revisão (ver P1.7, mas já evitar chamar `netlist()` dentro de loop
    `PalAct::Net` em `7846-7857`, recomputando `pin_nets()` por componente).
  - `/`: incluir itens de menu/seções (ex.: `arquivo › exportar › …`) ou
    rotular `/` como apelido de comando; documentar.
  - remover `rule_label`, `report_lines`, `rules_summary` de `board_drc.rs`
    (`24-81`) e usar `techne_core::eda::checks` em todo lugar; ajustar testes
    de `board_drc` se referenciam (`o_relatorio_agrupa_por_regra` usa
    `rule_label`/`rules_summary` → migrar chamadas ou manter wrapper fino
    delegando, sem duplicar listas).
- **critérios de aceite:** “R1” sem prefixo traz a peça à frente de comandos;
  “@R1” traz pegada; “#gnd” traz rede; “!curto” traz achado; “fabricar” traz
  comando; nenhum item relevante é cortado antes do ranking; apenas 1
  cálculo de itens por quadro.
- **testes:** `paleta_ranqueia_exato_antes_de_substring`,
  `paleta_nao_esconde_peca_por_comandos`, `paleta_normaliza_acentos`,
  `paleta_calcula_uma_vez_por_quadro` (contador de chamadas ou helper),
  manter `paleta_vazia_mostra_so_comandos_fixados` (≤5) e
  `paleta_acha_peca_rede_e_problema_pelos_prefixos`.
- **riscos:** mudar ordem de itens pode afetar snapshot/expectativas de
  testes; manter chaves `PalAct` e rótulos PT-BR.

#### P0.7 Saúde única da placa e pré-voo coerente

- **objetivo:** um único cálculo de estado para topo, resumo, pré-voo e chip.
- **mudanças:**
  - criar em `board_drc.rs` (ou módulo novo `pcb_state.rs` pequeno) uma
    função pura `board_health(pcb, rules, drc_report, erc_report,
    parity_report, stale) -> BoardHealth { errors, warnings, open_connections,
    open_airwires, stale, state_label }`; `open_connections` vem da regra
    `conexoes_abertas` do relatório (respeita severidade/exclusão); para
    pré-voo, contar conexões abertas pela mesma regra (ou
    `pcb.ratsnest()` explicitamente rotulado como “airwires” separado).
  - `sheet_fab`/`fab::preflight`: aceitar `&DrcReport`/contagem coerente e
    aceitar `open` calculado por regra; usar `outline_points()` no teste de
    “pads dentro” (verificar ponto/cantos contra contorno, não só caixa);
    `top_bar`/`inspector_board_summary`/`sheet_fab` usam `board_health`.
  - `preflight` deve considerar `checks_stale`: se o relatório está velho,
    mostrar “verificação desatualizada — rodar antes” no item DRC em vez de
    usar contagem antiga; `recompute_checks` deve ser chamado antes de
    exportar se stale (ou bloquear até rodar; decidir: pré-voo chama
    `recompute_checks` síncrono/metadata na abertura da folha).
- **critérios de aceite:** desligar/excluir `conexoes_abertas` reflete em
  chip, resumo, pré-voo e airwires (ou é mostrado separadamente sem
  contradição); placa com contorno não retangular não acusa pad falso por
  caixa; folha aberta com relatório velho avisa.
- **testes:** core `preflight_usa_regra_e_contorno_poligonal` (novo caso em
  `eda::fab::tests`); UI/estado `board_health_concorda_com_topo_e_preflight`
  em `pcb_ui.rs`; `pre_voo_avisa_relatorio_desatualizado`.
- **riscos:** algumas exclusões deixarão airwires visíveis mesmo com regra
  “off” (intencional: `show_ratsnest` é visualização separada); decidir e
  rotular “airwires” vs “conexões abertas (DRC)”.

### P1 — fluxo, consistência e desempenho (alto impacto, risco médio)

#### P1.1 Inspector e workspace usáveis

- **objetivo:** propriedades redimensionáveis/recolhíveis, foco de teclado,
  menos duplicação.
- **mudanças:** `Dev` guarda `inspector_w: f32` (260–420, persistido em
  prefs), `inspector_open: bool` (`⌘\`); `schematic_stage`/`board_stage`
  desenham divisor arrastável (`ui.interact` na borda) e animação zero; em
  largura <900 px inspetor sobrepõe com toggle; `kit::tabs` com foco visível
  e setas esquerda/direita/Home/End; `E` foca primeiro campo de `objeto`;
  `inspector_object`: seletor de pegada com busca/filtro por pinos (substituir
  `ComboBox`); seletor de rótulo no esquema (texto/x/y) e de fio (mostrar
  extremidades); remover tamanho/nome duplicado de `camadas`; `Inspector`
  `redes` com cache e ordenação por comprimento/abertas; `camadas` com
  toggles só do palco placa e `show_silk` separado.
- **critérios:** redimensionar e persistir; `E` foca; abas por teclado com
  anel visível; selecionar objeto mostra `objeto` quando faz sentido; rótulo
  editável.
- **testes:** `inspetor_largura_clampa_e_persiste`, `e_foca_inspetor`,
  `rotulo_tem_inspetor`; `preferencias_do_pcb_persistem` estendido.
- **riscos:** layout do palco (rail/canvas/side) em `schematic_stage` e
  `board_stage` duplicado; extrair helper `stage_rects(full, rail, side)` para
  não divergir; testes de `bancada` continuam.

#### P1.2 Verificação: estados reais, grupos 3+N, teclado e ações

- **objetivo:** transformar `verificação` numa bancada à altura de
  Kelvin/OpenPE/Backplane sem copiar.
- **mudanças:**
  - `struct CheckState { kind: CheckKind, status: CheckStatus, summary:
    CheckSummary, report: DrcReport, revision: u64, coverage: Coverage }`;
    `CheckKind { Erc, Drc, Parity }`; `CheckStatus { NotRun, Running,
    Fresh, Stale, Partial{reason}, Failed{reason} }`. `Dev` guarda os três;
    `pcb_touch`/edição marca `Stale`; disparo em idle com geração/thread para
    placas grandes (reusar padrão de `pcb_preview` com `mpsc` e geração;
    para pequenas pode continuar síncrono, mas atrás da mesma interface).
  - `checks.rs`: manter regras; adicionar `FindingId` estável (hash) em
    `DrcError` ou cálculo no UI (`rule|side|x|y|refs|net|text`) para
    persistir seleção; `Coverage` inclui zonas, camadas internas, arcos,
    gráficos/textos preservados (`Pcb.preserved`, `Footprint.meta.preserved`)
    e regras `Off` (relatório parcial se alguma regra desligada).
  - `inspector_checks`: estado no cabeçalho; busca + chips de severidade
    (`todos/erros/avisos/ignorados`); grupos recolhíveis (3 linhas + “mais
    N”/“menos”); linha em duas linhas (`col` + `rule_label` + texto curto;
    detalhe/valor na segunda linha) com ações `corrigir`/`excluir` só na
    linha selecionada/hover; navegação `↑↓/Home/End/Enter/Shift+Enter`;
    `Enter` mantém painel aberto, seleciona linha e chama `go_to_finding`;
    foco visível na linha selecionada; excluir inline com foco no campo,
    `Enter` confirma (desabilitado sem comentário), `Esc` cancela; regras com
    grupos e busca, commit por blur/Enter (não `pointer.any_released`),
    “off” → “desligada”.
  - `go_to_finding`: não fechar/ocultar painel; manter `sel_check` (id) e
    rolar até linha; `Shift+Enter` alterna âncoras (refs/pads) se houver.
- **critérios:** editar → `desatualizado`; rodar → `verificando` →
  `fresco`; placa com zonas/camadas internas → `parcial` com motivo; clique
  em achado seleciona, centraliza e mantém lista; teclado percorre e ativa;
  grupos grandes colapsados; exclusão inline por teclado.
- **testes:** `estado_de_check_transita_para_stale_e_fresh`,
  `check_em_thread_descarta_geracao_velha` (mock/helper puro de geração),
  `grupo_longo_mostra_3_e_mais_n`, `cobertura_parcial_por_camada_interna`,
  `exclusao_por_teclado_confirma_e_cancela`, `selecao_do_achado_persiste`.
- **riscos:** thread + `&Dev` mutável; desenhar com snapshot/canal como
  preview; testes atuais de exclusão/severidade (`exclusao_com_comentario...`,
  `severidade_de_regra...`) precisam passar; não criar `CheckState` duplicado
  de `drc_report/erc_report/parity_report` sem migrar todos os usos.

#### P1.3 Edição de placa: seleção múltipla, marquee, nudge, preview de gesto

- **objetivo:** edição de layout comparável a editor de verdade mantendo o
  recorte 2 camadas.
- **mudanças:** `Dev` passa a ter seleção múltipla (ex.: `sel_items:
  BTreeSet<BoardItem>` + manter `sel_fp/sel_track/sel_pad/sel_via` como
  derivados ou migrar); caixa de seleção em `board_stage` (arrastar vazio);
  `Shift`+clique soma; setas movem 1 grid (0,25 com Shift); `R` gira seleção
  em torno do centro; `Del` remove seleção (sem pads); arrastar pegada aplica
  1 snapshot no início e um undo no fim; estado “fantasma” de movimento antes
  de soltar se viável; destaque de candidato e snap visual; `D`/arrastar
  trilha com endpoints; `Esc` restaura snapshot do gesto (reusar
  `route_base`/`edit_before`).
- **critérios:** gesto contínuo = 1 undo; seleção preservada em troca de
  palco; setas/Shift funcionam; conflito de DRC visível após soltar e
  revalidado em idle; sem regressão no roteamento/rota única.
- **testes:** `marquee_esq_dir_contem_dir_esq_toca`,
  `nudge_move_um_passo_de_grade`, `rotacao_de_selecao_mantem_centro`,
  `arrasto_de_pegada_e_um_undo`, `del_com_multisselecao_nao_apaga_pad`.
- **riscos:** refatorar hits/seleção mexe em `cross_select`, `inspector`,
  `bancada`, `go_to_finding`; fazer adapter mantendo funções/índices até o
  fim da fatia.

#### P1.4 Biblioteca acessível e simulação honesta/rápida

- **objetivo:** biblioteca operável por teclado e sem armadilhas; simulação
  responsiva com gráfico legível.
- **mudanças:**
  - biblioteca: cartões viram widgets acessíveis (foco/Enter/Setas), selo
    `custom` vs `embutida`, remover entrada custom com confirmação/undo,
    resultado de importação inline no drawer (não status), foco retorna ao
    campo; editor de peça: corrigir contraste, adicionar `number`/`kind`/
    `drill` a `PadSpec` (serde default) ou documentar limite; preview com
    contraste de canvas.
  - simulação: `sim_derived` cacheado por `schematic.rev` (não derivar por
    quadro); `SimJob` worker + geração + cancelar para >100 ms; `SimPlot` com
    legenda clicável (mostrar/ocultar série), eixos/ticks, hover com valor;
    persistir `sim_setup` em `preferencias-pcb.json` (novo campo default);
    erros com CTA inline (ex.: “abrir biblioteca”); estilo kit nos campos/
    botões; `Esc` fecha drawer (respeitando foco).
- **critérios:** navegar biblioteca só com teclado; importação/erro visível;
  simulação longa não congela UI e pode cancelar; gráfico identifica séries
  sem depender só de cor; configuração sobrevive a reabrir.
- **testes:** `biblioteca_navega_por_setas_e_enter`,
  `importacao_inline_mostra_erro`,`sim_derivado_nao_recalcula_sem_mudanca`
  (contador/rev), `sim_job_cancela_e_descarta_resultado`,
  `sim_preferencias_persistem`, `plot_tem_legenda_para_cada_serie`.
- **riscos:** `SimJob` thread com `Circuit` clonado; `run_sim` atual é
  síncrono em testes (`a_ui_roda_dc_transiente...` em `board_spice` não usa
  UI; `o_simulador_roda...` em `dev.rs` testa `board_spice` direto) — manter
  funções puras.

#### P1.5 Fabricação/Gerber unificados e montagem coerente

- **objetivo:** uma única história de saída e de conferência; 3D sem três
  produtos.
- **mudanças:**
  - `pcb_preview.rs`: manter como **visualizador** 2D/3D (render GPU/raytrace
    bom), mas remover o botão/pipeline `fabricar ZIP…` daqui (ou movê-lo para
    a folha de fabricação usando `techne_eda_fab` como opção “ZIP para
    fabricante”, com o mesmo snapshot/pré-voo); `open_pcb_preview` deixa de
    exportar S-expr a cada quadro (cachear `board_text` em
    `PcbPreviewState` ao abrir/atualizar; só regerar quando abrir/“atualizar”
    ou detectar `pcb.rev` mudou); PNG com `write_atomic`; preservar
    `mode` escolhido entre aberturas (não forçar 2D se já estava 3D) ou
    resetar explicitamente com preferência.
  - `sheet_fab`: lista de arquivos derivada de `fab::fab_files` com
    checkboxes (ou checklist informativa) + contagem real (14), `done_row`
    com `abrir pasta`; `iBOM` resultado inline; exportar em thread com estado
    “gerando…”/sucesso/erro inline; `manifest.json` sem timestamp volátil
    (ou campo `generated_at` fora do hash de determinismo, documentar);
    `preflight` usa `board_health`/contorno poligonal (P0.7).
  - `gerber_sheet`: redimensionável/rolável, `F` fit, roda no ponteiro,
    pan no botão do meio/esquerdo, chips com tooltip de contagens e cor,
    vazio com `[abrir fabricação…]` e `[exportar pacote]`; aviso de pacote
    desatualizado (comparar hash/mtime da placa com `manifest.json` ou
    `Dev/fabricacao/.../<slug>.kicad_pcb`/manifest); botão recarregar
    disponível também no estado vazio; `Esc` fecha.
  - montagem: clique no canvas seleciona pegada (2D e 3D via hit test
    simples), toggles de camada respeitados, botão `ver 3D real` abre
    `pcb_preview` no modo 3D; `montage_toggle`/reset undoáveis (P0.5);
    `3d` iso mantido como preview rápido (ou substituído se a performance
    do raytrace em placas grandes inviabilizar).
- **critérios:** só existe uma ação de fabricar pacote + uma opção ZIP na
  mesma folha; preview não exporta placa por quadro; Gerber vazio tem saída;
  pacote velho avisado; montagem seleciona nos dois sentidos e desfaz toggle.
- **testes:** `sheet_fab_gera_lista_de_arquivos_de_fab_files`,
  `gerber_pacote_desatualizado_gera_aviso`, `gerber_vazio_oferece_fabricar`,
  `preview_nao_reexporta_placa_sem_mudanca` (injetar contador/state),
  `montagem_clique_no_canvas_seleciona`, `montagem_reset_e_undo`.
- **riscos:** dois pipelines de fab (`techne_core::eda::fab` vs
  `techne_eda_fab`) têm saídas/regras diferentes; decidir um como padrão e o
  outro como opção explícita (não silenciosa); testes de `pcb_preview` do ZIP
  precisarão ser movidos/mantidos se a função sair (manter `export_fab_blocking`
  testada se continuar usada).

#### P1.6 Acessibilidade, tokens e kit

- **objetivo:** atender os gatilhos do `better-interface` que hoje falham.
- **mudanças:** `kit.rs`: `icon_button_sized`, `chip`, `tabs`, `Row`,
  `segmented`, `menu_*` recebem rótulo visível/acessível e chamam
  `Response::widget_info` com `WidgetInfo::labeled(...)` (usar
  `egui::WidgetType` apropriado); pintar foco de 2 px (`p.accent_guide`) em
  `has_focus()`; `toggle` sem animação se `reduced_motion` (ler de
  `Theme`/config; `techne_ui::Preferences`); textos abaixo de 11 px revisados
  no EDA (subir `hint`/labels/status/panel_head); substituir cores fixas de
  UI por pares de contraste testados (editor de peça, mensagem arm_fp);
  `pcb_ui` canvas: adicionar anel/estado de foco e atalhos de navegação
  pelo teclado quando o canvas foca (`Tab` entra, setas movem cursor de
  grade, `Enter` seleciona/coloca, `Esc` sai), e lista acessível de objetos
  no inspetor (`objetos`/`redes`); `sim_plot` legenda com padrão forma/cor;
  usar `techne_ui::focus::A11yTree`/`FocusRing` como modelo para registrar
  controles e anúncios.
- **critérios:** todo controle interativo tem nome acessível e foco visível;
  `Tab` percorre rail→canvas→inspetor; contraste ≥4,5:1 texto normal (medido);
  animações respeitam `reduced_motion`; nenhum estado depende só de cor.
- **testes:** testes de `techne_ui` já existem (`theme`, `focus`); adicionar
  em `techne` um `kit_focus_e_nome`? (difícil sem harness visual); mínimo:
  tabela de contraste dos pares de UI/canvas (`theme::contrast`), teste de
  `reduced_motion` no helper de animação, teste de `a11y_tree` do inspetor
  com `techne_ui::FocusRing` se modelado em estado puro; screenshot manual
  `ATELIET_SCREENSHOT` em claro/escuro/640×400.
- **riscos:** mexer no `kit` afeta todos os estúdios; manter constantes e
  assinaturas (novas funções/overloads), rodar `kit`/estúdios testes; não
  introduzir regressão de layout por anel de foco (desenhar dentro do rect).

#### P1.7 Desempenho estrutural: revisão/cache, índice espacial, jobs

- **objetivo:** placas reais importadas (centenas de pads/trilhas) e
  sintéticas (2k–16k) não travarem a UI.
- **mudanças:**
  - `Dev` ganha `doc_rev: u64` incrementado em toda mutação (ou usar
    `pcb_rev`/`sch_rev`); caches derivados (`CachedRatsnest`,
    `CachedNets`, `CachedNetlist`, `CachedPaletteBase`, `CachedChecks`)
    guardam `rev` e resultado; `board_stage`/`inspector`/`palette`/`sim`
    consomem cache; nunca derivar no desenho.
  - `eda::connect::ratsnest`/`net_islands`: aceitar índice/grade espacial
    (bbox de pad/trilha/via; sweep por camada) e resolver contatos só entre
    candidatos próximos, preservando resultado (teste de equivalência com
    implementação atual em fixtures/aleatório); cachear por revisão.
  - `checks::drc`: índice espacial por camada/bbox + sweep para clearances
    (mesmo resultado exato; comparar com teste atual); opcionalmente
    incremental por item editado (P2); manter API `drc`/`drc_with`.
  - UI: desagendar recompute síncrono em soltar? agendar sempre com debounce
    e estado `Stale`; para placa grande (>~500 itens) rodar em worker com
    geração; `⌘S`/exportar garantem relatório fresco antes de usar; mostrar
    progresso/cancelar no chip/painel (P1.2).
  - `pcb_preview` cache de exportação (P1.5); `sim_drawer` cache (P1.4);
    `save_pcb_prefs` debounce (P0.5); `pcb_save_now` só arquivos mudados.
  - Benchmarks: estender `core/tests/eda_bench.rs` com alvos (ex.: 16k itens
    DRC ≤100 ms em release, ratsnest 10k ≤2 ms; valores a calibrar) e teste
    de igualdade antes/depois do índice.
- **critérios:** nenhuma chamada de `ratsnest`/`netlist`/DRC no caminho de
  desenho por quadro; DRC igual ao baseline; 2k itens não bloqueiam frame
  (job/estado stale); tempo de frame estável com 500 pegadas/2k trilhas.
- **testes:** `ratsnest_com_indice_igual_ao_direto` (property/fixture),
  `drc_com_indice_igual_ao_baseline` (matriz de regras),
  `cache_invalida_quando_doc_rev_muda`,
  `check_grande_vira_job_e_cancela`, bench (ignored) atualizado.
- **riscos:** matemática exata de geometria (pad girado/roundrect); manter
  `connect` helpers como referência e comparar; memória do índice; evitar
  otimização prematura que mude arredondamento `f32` (manter mesmos
  predicados/thresholds).

### P2 — depois (paridade/engenharia, fora da onda curta)

- **zonas/preenchimento, arcos de trilha, contorno poligonal/arcos, furos de
  montagem, PTH/NPTH, pads ovais/custom, `PadSpec` com número/tipo/furo**:
  modelo + sync/render/DRC/fab/KiCad; cobertura `parcial` honesto enquanto
  preservado.
- **net classes, largura por classe, par diferencial, tuning, push-and-shove
  /walkaround/shove, autorouter em background com Keep/Discard/1 undo**
  (padrão Kelvin): só depois de P1.3/P1.7; adicionar HUD de impedância com
  stackup.
- **`.kicad_pro/.kicad_dru` (severidades/exclusões/netclasses), `.kicad_sch`
  na UI** (core já tem `import_sch`/`export_sch` não ligados; verificar
  cobertura antes), `.teda` como formato nativo com projeção KiCad.
- **agente/revisão**: usar `techne_ui`/catálogo de comandos e o modelo de
  proposta com preview no canvas, delta de DRC/ERC, Aceitar/Rejeitar, um
  undo, auditoria (Backplane/OpenPE/Kelvin); não embutir agente multi-provedor
  antes da base de comandos transacionais.
- **3D real no palco/canvas**: integrar `techne_render` como backend do
  canvas (picking por ID, LOD/culling) e usar `techne_eda_3d` como 3D
  oficial; aposentar `draw_assembly_3d` ou mantê-lo como fallback CPU leve;
  STEP/GLB/VRML quando houver demanda.
- **Gerber X2/X3 completo, IPC-2581/ODB++/DXF, painelização, stencil,
  Gerber×netlist formal, diff de gerbers**: `techne_eda_fab`/`eda_gerber`
  podem servir de base; manter `fab check` como conferência de pasta.
- **refatoração estrutural**: quebrar `pcb_ui.rs` em
  `dev/pcb/{mod,stage_sch,stage_board,stage_montage,inspector,sheets,palette,
  library,sim,fab,gerber,bancada,keys,state}.rs` e extrair sessão/undo/cache
  para módulo testável (como já proposto em `PCB.md` §4.2); só depois de
  fechar P0/P1 com testes de estado, para não misturar refatoração com
  correção.

## 7. Testes existentes relevantes e possíveis regressões

**inventário atual (contado no HEAD `bd7fbb4`, sem rodar).**

| módulo/teste | qtd | protege o quê |
| --- | ---: | --- |
| `core/src/eda.rs` (`#[cfg(test)]`) | 16 | esquema demo/netlist/SPICE, sync básico, DRC 11 regras, ratsnest, parser KiCad mínimo |
| `core/src/eda/checks.rs` | 12 | DRC com pad girado/curto, furo THT, conexões abertas somem com rota, clearances via, ERC demo/básico, paridade, exclusões+markdown, `apply_fix`, furo-furo, resumo/rótulos |
| `core/src/eda/connect.rs` | 3 | ratsnest some com trilha, via em outra camada, distância exata de pad girado |
| `core/src/eda/sync.rs` | 3 | pegada atribuída + redes por número, preserva posição/pegada da placa, remove só pegadas do esquema |
| `core/src/eda/sim.rs` | 7 | sufixos de engenharia, divisor demo 9 V/6 V, diodo não suportado, valor inválido, pino solto, sem terra, terra por símbolo/rótulo |
| `core/src/eda/fab.rs` | 11 | Gerber Cu/Mask/silk, Excellon, Edge.Cuts, SVG escape/vias, BOM/posição, `fab_files`, pacote+manifest sha256, pré-voo, iBOM offline |
| `core/src/eda/gerber.rs` | 5 | parser Gerber, conferência pacote bom/abertura/curto, Excellon, carga da pasta, LPC inconclusivo |
| `core/src/eda/kicad.rs` | 19 | import mínimo, roundtrip+preservados, versão futura recusada, erro linha/coluna, zona, `gr_line`, origem não zero, pad girado, strings com aspas, fp_text, arcos/vias cegas/camadas, ovais/custom, fallback outline, parser bruto, corpus opcional, `import_sch/export_sch`, `import_mod`, `import_sym` |
| `core/tests/pcb_fluxo.rs` | 2 | fluxo completo esquema→placa→DRC/ERC/paridade→sim→fab→roundtrip KiCad; severidade por regra |
| `core/tests/eda_bench.rs` | 1 (ignored) | baseline DRC/ratsnest 100..2000 trilhas |
| `src/studios/dev/board_lib.rs` | 3 | biblioteca embutida (12/10, QFP-32 32 pads), busca sem caixa/acento/tag, biblioteca usuário valida/salva/reabre |
| `src/studios/dev/board_drc.rs` | 2 | regras persistem/parcial carrega default, relatório agrupa/labels |
| `src/studios/dev/board_spice.rs` | 2 | DC/transiente/varredura, export/import `.cir` |
| `src/studios/dev/pcb_ui.rs` | 18 | 15 de estado/undo/folhas/paleta/gerber/bancada/modelos + 2 prefs/severidade + 1 projeção iso |
| `src/studios/dev/pcb_preview.rs` | 7 | render 2D/3D bloqueante, `open_with` thread/fechar, texto inválido/vazio, modo 3D/transições, ZIP bloqueante/worker, nome da placa |
| `src/studios/dev.rs` (PCB) | ~8 | `o_drc_conta_e_a_camada_escolhe_a_trilha`, `a_placa_sai_do_esquema`, `o_dev_guarda_e_relê...`, `a_placa_desfaz_mover_uma_pegada`, `os_pacotes_tsch_e_tpcb...`, `a_biblioteca_custom_persiste...`, `as_regras_de_drc_persistem...`, `o_simulador_roda...`, `o_esquema_mostra_seis_simbolos...` |

**nomes-chave para rodar/guardar:** `pcb_ui` (todos os 18), `pcb_preview`,
`board_drc`, `board_spice`, `board_lib`, `eda::eda_fluxo`/`pcb_fluxo`,
`eda::checks`, `eda::connect`, `eda::sync`, `eda::sim`, `eda::fab`,
`eda::gerber`, `eda::kicad`; filtros específicos:
`exclusao_com_comentario_esconde_achado_e_salva_relatorio`,
`mudanca_externa_avisa_e_recarrega_ou_mantem`,
`visualizador_gerber_carrega_pacote_e_confere`,
`severidade_de_regra_desliga_achado_no_painel`,
`preferencias_do_pcb_persistem`,
`modelos_de_projeto_criam_componentes_e_redes`,
`bancada_divide_paineis_sem_sobreposicao`,
`o_esquema_mostra_seis_simbolos_e_os_demais_no_menu`,
`a_biblioteca_embutida_tem_os_componentes_e_pegadas_pedidos`,
`fluxo_completo_do_esquema_ate_a_fabricacao`.

**lacunas de teste (vigiar).**

- não há teste de ponteiro/teclado/IME sobre UI egui (`pcb_ui` testa estado,
  não `handle_pcb_keys`/palcos) — por isso o bug do `Esc` passou; adicionar
  harness com `egui::Context::run`/`RawInput` ou extrair funções puras de
  roteamento/seleção/hit.
- não há golden/screenshot automatizado nem teste de contraste; há apenas
  driver manual `ATELIET_SCREENSHOT` (`TECHNE_DEV_MODE=pcb`,
  `TECHNE_DEV_TAB=...`, `TECHNE_PCB_3D=1`, `TECHNE_PCB_GERBER=1`).
- `eda_bench` é `#[ignore]`; nenhum teste falha por performance/regressão de
  O(n²).
- corpus KiCad real é teste opcional (`TECHNE_PCB_CORPUS`), depende de baixar
  `pic_programmer`; `kicad-cli` não validado automaticamente.
- `board_drc` tem teste acoplado a `rule_label`/`rules_summary`; ao remover a
  duplicação, migrar o teste ou manter delegador.

**regressões a vigiar nas mudanças propostas.**

1. **teclado:** `⌘Z/⇧⌘Z` (`undo_pcb`/`redo_pcb`) continuam restaurando
   esquema+placa+regras+montagem (e agora biblioteca); `⌘S` salva; `F8` abre
   revisão só quando há mudança; `B`/`A` biblioteca; `F6` simulação só no
   esquema; `⌥C` verificação; `1..5` continuam estúdios (não usar para
   camada); nenhum atalho com texto/popup/folha/IME.
2. **JSON/arquivos:** `Dev/esquema.json`, `Dev/placa.json` (ou `cfg.pcb`),
   `Dev/drc-regras.json`, `Dev/biblioteca.json`, `Dev/montagem.json`,
   `Dev/preferencias-pcb.json`, `Dev/historico/*`, `Dev/fabricacao/<slug>/`
   continuam lendo arquivos antigos (campos novos `serde(default)`, `extra`
   preservado); backups em `Dev/backups/` e origem em `Dev/importadas/`
   intactos; `write_atomic` em todo arquivo novo.
3. **fab/Gerber:** `visualizador_gerber_carrega_pacote_e_confere` espera 7
   camadas e relatório de conferência; `write_fab_package`/`fab_files` geram
   14 arquivos (7 Gerber + drill + kicad_pcb + svg + bom + posição + manifest
   + FABRICACAO); `fluxo_completo...` espera os nomes sem silk na lista antiga
   (ele checa lista fixa de 12; acrescentar silk ao teste/arquivo com cuidado
   para não quebrar asserts existentes — atualizar teste justificando).
4. **DRC/ERC/paridade:** os 27 ids de `RULE_IDS`, severidades padrão
   (`default_severity`), exclusões e relatório Markdown; a contagem de erros
   do demo (`exclusao_com_comentario...` espera `conexoes_abertas > 0` no
   demo) e o chip de severidade (`severidade_de_regra...`) devem continuar.
5. **sync:** `sincronizar_mostra_revisao_e_so_aplica_depois`,
   `sync_preserva_posicao_e_pegada_da_placa`,
   `sync_remove_so_pegadas_geradas_pelo_esquema` e o plano não aplica antes
   de confirmar; pegadas `origem: "placa"` sobrevivem.
6. **undo/autosave/externo:** `sync`/undo/redo, `backup_copia_o_pcb...`,
   `historico_grava_e_restaura_versao_com_undo`,
   `mudanca_externa_avisa_e_recarrega_ou_mantem` (manter/recarregar/inválido),
   `undo_restaura_estado_de_montagem`, `preferencias_do_pcb_persistem`.
7. **biblioteca:** contagens 12 símbolos/10 pegadas, QFP-32 32 pads,
   `search` sem caixa/acento; duplicados/ vazio rejeitados sem sobrescrever
   (`editor_de_peca_salva_pegada_e_simbolo_na_biblioteca`).
8. **preview/3D:** `pcb_preview` render em thread + geração; fechar limpa
   textura/canais/estado; `modo_3d_worker...` precisa continuar válido ao
   mexer em `fabricar ZIP`; `projecao_isometrica_sobe_com_z_e_gira_com_yaw`.
9. **bancada:** `split_panes` sem sobreposição e largura >300/900; manter ao
   introduzir splitter/redimensionamento.
10. **dev/estúdios vizinhos:** `kit.rs` é gêmeo de `ateliet/src/kit.rs`
    (comentário `kit.rs:9`) — qualquer mudança no kit deve ser espelhada ou
    feita via função nova para não divergirem (`make check` cobre fmt/clippy,
    mas não paridade visual); `dev.rs` também serve `engine`/`ide`; não
    quebrar `os_tres_modos...`, `dev_ui` e o diálogo de saída.
11. **docs:** atualizar `techne/docs/PCB.md`/`UX.md`/`PARIDADE_TECHNE_EDA.md`
    ao final de cada fatia que mudar UI/fluxo/arquivos (ex.: contagem 14
    arquivos, silk no visualizador, atalhos, novo `PcbSnap`).

**checklist de pré-entrega para cada fatia (adaptado do `PCB.md` §8.2 e dos
skills).**

- [ ] ação primária única e no mesmo lugar; estados vazios/erro/stale/parcial
  visíveis, nunca só cor.
- [ ] `Esc` em dois estágios, `Enter`/`⌘Enter`, foco visível, nomes acessíveis,
  nenhum atalho com texto/popup/folha/IME.
- [ ] contraste ≥4,5:1 texto normal; tipografia ≥11/12,5 px; alvos ≥28–32 px.
- [ ] folhas cabem em 640×400 com scroll; inspetor redimensiona/recolhe;
  barra de status não sobrepõe texto.
- [ ] feedback inline na folha; `write_atomic`; undo/save/DRC coerentes.
- [ ] nenhuma derivação O(n²)/por quadro no desenho; jobs >100 ms com
  progresso/cancelar.
- [ ] testes novos + suíte existente verde via `scripts/cargo-safe.sh`;
  `make check`; screenshots claro/escuro/640×400 quando houver UI nova
  (registrar “não verificado” se não tirou).
