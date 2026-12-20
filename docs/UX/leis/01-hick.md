# 01 — lei de hick

> prescrição do vídeo: **reduz as opções por tela**. a pesquisa sustenta a
> direção, com condições: com mais opções crescem a decisão (log) **e**, no uso
> real de menus, a busca visual (linear). este documento separa o que a lei diz
> do que a interface paga, mede a suíte e propõe cortes.

## o que é

**definição.** o tempo de reação de escolha cresce com o logaritmo da quantidade
de alternativas (ou, mais precisamente, da informação transmitida por elas).

**origem.**
- w. e. hick (1952), *on the rate of gain of information*, quarterly journal of
  experimental psychology 4(1), 11–26: de 2 a 10 lâmpadas equiprováveis, sujeito
  com mais de 8 mil práticas; no experimento i, `RT = 0,518 · log10(n + 1)` s,
  ou `T = b · log2(n + 1)`. o `+1` é a hipótese de "nenhum estímulo ainda"
  durante a espera.
- r. hyman (1953), *stimulus information as a determinant of reaction time*,
  journal of experimental psychology 45(3), 188–196: variou tamanho do conjunto,
  probabilidade e dependência sequencial; os dados colapsaram numa reta contra
  os bits `H = −Σ pᵢ log2 pᵢ`, não contra `n`. revisão: proctor & schneider
  (2018), QJEP 71(6), 1281–1299.

**mecanismo (o que realmente custa numa ui).**
1. a lei mede decisão entre alternativas **conhecidas, equiprováveis e com
   resposta treinada**. isso quase nunca é um menu aberto pela primeira vez.
2. para quem nunca viu a tela, o custo dominante é busca visual, que cresce
   **linearmente**: `T ≈ 0,08·n + 0,30` s; para quem já decorou, a decisão é
   logarítmica: `T ≈ 0,08·H + 0,24` s (cockburn, gutwin & greenberg, CHI 2007,
   *a predictive model of menu performance*, fórmulas citadas via revisão
   secundária).
3. prática achata a curva; compatibilidade alta (posição fixa + ação óbvia)
   quase anula o efeito; o efeito de conjunto é descrito para 2–8 alternativas.
4. logo, "reduzir opções" vale mais para **novatos e telas episódicas** (hub,
   diálogos, estúdios visitados de vez em quando) e menos para o rail de um
   editor usado todo dia — onde o ganho real é organizar e dar atalho.

| escolhas `n` | bits `log2(n+1)` | decisão `0,08·H` | busca visual `0,08n+0,30` |
| --- | --- | --- | --- |
| 2 | 1,58 | 0,13 s | 0,46 s |
| 5 | 2,58 | 0,21 s | 0,70 s |
| 8 | 3,17 | 0,25 s | 0,94 s |
| 12 | 3,70 | 0,30 s | 1,26 s |
| 56 | 5,83 | 0,47 s | 4,78 s |

(o logaritmo é a parte barata; a varredura é a cara. cortar de 12 para 5 poupa
~0,56 s de procura para o novato e ~0,09 s de decisão para o veterano.)

## números e critérios práticos mensuráveis

| zona | alvo | teto | ao estourar |
| --- | --- | --- | --- |
| escolhas de mesma hierarquia no cabeçalho de um estúdio ou rail | 3–5 | 5 | esconder atrás de `⋯` |
| ações visíveis na barra de uma tela de edição | 5–6 | 7 | `⋯`, menu ou paleta |
| itens num menu aberto (um nível) | 5–7 | 7 | grupos, separador ou busca |
| ações `kit::primary` por tela | 1 | 1 | rebaixar para `button`/`quiet` |
| escolhas num diálogo sem campo de busca | 3–7 | 7 | filtro no topo + lista truncada |
| itens na paleta/lista com a consulta vazia | 3–7 | 7 | recentes/frequentes + "mais N" |
| saídas num estado vazio | 1–3 | 3 | escolher a mais provável |
| keycaps no rodapé contextual | 2–3 | 4 | tirar o menos usado |

**quando usar `⋯` / menu:** ação rara, secundária ou destrutiva que não é o
caminho principal; leva nome por extenso e, se houver, atalho.
**quando usar busca (paleta):** universo acima de ~10 itens, crescente
(arquivos, obras, símbolos, comandos) ou quando se sabe o nome do alvo. busca
não absolve despejo: com consulta vazia, mostrar recentes/frequentes, não o
catálogo inteiro.

**como medir.** (1) contagem por zona — elementos clicáveis de mesma hierarquia
numa captura e no código (listas `const`, `.take(n)`, `for x in TODOS`);
(2) teste dos 5 segundos — "onde você clicaria para X?"; acima de 20% de erro
ou hesitação > 2 s = opção concorrente demais; (3) primeira ação correta
cronometrada com 5 pessoas, antes e depois.

## regras de aplicação (egui desktop)

1. **teto por zona, não por tela.** cabeçalho/rail: no máximo 5 controles de
   mesmo nível; o resto entra num `⋯` (`kit::overflow_menu`) ou na paleta.
   contar também ícones sem rótulo — eles competem igual.
2. **uma primária.** o comentário de `kit::primary` ("the one strong button of
   a screen") vira regra: uma `primary`/`primary_icon` por tela, na ação que
   conclui a tarefa; destrutivas e raras ficam em `quiet` ou aparecem no hover.
3. **progressão em vez de despejo.** listas longas (símbolos, tipos, obras)
   mostram 5–7 itens e oferecem `⋯ mais…` com busca; com consulta vazia, a
   paleta mostra recentes/frequentes (≤ 7) e uma linha "mais N — digite para
   filtrar", com ↑/↓ e Enter coerentes.
4. **busca antes do catálogo.** paletas abrem com foco no campo; filtram por
   substring/fuzzy; nunca ordenam e exibem 50+ itens de uma vez. arquivos,
   comandos e modos podem ser grupos, não tudo no mesmo nível.
5. **diálogo é funil.** um campo/uma decisão por passo, foco no primeiro campo,
   Enter confirma, Esc cancela, duas ações no rodapé (primária + cancelar).
   escolha entre > 7 objetos ganha filtro no topo.
6. **tecla é compressão.** `1`..`5` desenhados como keycap transformam 5
   escolhas em uma; o rodapé lista só os atalhos vivos naquela tela (≤ 4).
   não criar alias não anunciado (ou anunciar).
7. **hover é para o raro.** revelar "tirar"/destrutivo no hover ok; ação
   principal nunca depende de hover (descoberta zero para toque e teclado).

## como a suíte está hoje

| # | onde | o que há | veredito |
| --- | --- | --- | --- |
| 1 | `crates/anima/src/main.rs:1758-1759` | launcher desenha exatamente dois cartões (`Mode::Ateliet`, `Mode::Techne`); rodapé com 5 keycaps em `main.rs:1601`; recentes limitados a 4 em `main.rs:1527` | ok |
| 2 | `techne/src/studios/home.rs:542` | rodapé do hub anuncia 2–3 keycaps (`1–5`, `n` e `↵`); `home.rs:218` aceita `C` como alias de continuar sem anunciar | ok, com sobra |
| 3 | `techne/src/studios/home.rs:971-983` | "tirar" só existe no hover da linha do produto (`interact` dentro de `if row.hovered()`) | ok |
| 4 | `techne/src/studios/home.rs:1141-1152` | diálogo "nova obra": `primary("criar obra")` + `quiet("cancelar")`; foco no título (`1107-1109`) e `↵ cria` (`1150`) | ok |
| 5 | `techne/src/studios/home.rs:573-608` | frontispício: 5 ações à direita — configurações (`574`), notas (`578`), ateliet (`583`), **baixar** (`591`, que troca para o cinema e abre o download em `592-594`) e o botão do cofre (`601`) | **violação** |
| 6 | `techne/src/studios/home.rs:910-930` | no pipeline da obra cada nó tem "abrir" (`912`) e "usar atual" (`923`): até 10 ações inline (2 × 5 nós) | **violação** |
| 7 | `techne/src/studios/home.rs:1199-1209` | diálogo "enviar para obra" lista todas as obras em `ui.radio(...)`, sem filtro nem teto | **violação** |
| 8 | `techne/src/studios/dev.rs:4457-4481` | barra do esquema mostra 12 chips de símbolo (R, C, L, D, LED, NPN, PNP, Y, J, V, GND, IC) + campo "rótulo" (`4484-4488`) + "colocar" (`4489`) | **violação** |
| 9 | `techne/src/studios/dev.rs:2886-2941` | modo código: 5 `quiet` (rodar, salvar, comandos, busca, terminal) + `TextEdit` de comando (`2937-2940`); com `símbolos` (`3169`) e o ⌘F local, são quatro caminhos de procura na mesma tela | **violação** |
| 10 | `techne/src/studios/dev.rs:1634-1673` | modo jogo: 4 abas (`1636`) + parar/pausar/play (`1642-1661`) + "exportar" (`1662`) = 8 ações | **violação** |
| 11 | `techne/src/studios/dev.rs:3397-3414`, `3460` | paleta do dev monta 13 comandos + até 120 arquivos, filtra por `contains` (`3418`), lista até 60 e Enter pega `filtered.first()` (`3451-3453`), sem ↑/↓ | **violação** |
| 12 | `techne/src/studios/dev.rs:4904-4981` | menu "arquivo" da placa: 9 itens num nível (salvar, abrir .tpcb, abrir .kicad_pcb, exportar .kicad_pcb, gerber F.Cu, gerber B.Cu, svg) | **violação** |
| 13 | `ateliet/src/panels.rs:193-256` | ribbon com 13 botões (10 no corpo + 3 no rodapé; 12 fora do macOS): arquivos, buscar, favoritos, journal, ateliê, leitor, vídeo, nota de hoje, modelo, comandos, configurações, atualizar, abrir outro cofre — todos com o mesmo peso | **violação** |
| 14 | `ateliet/src/commands.rs:67-124`, `604-606`, `639` | 56 comandos no catálogo; paleta sem consulta ordena por grupo e exibe tudo (corta em 60 na linha `639`); nenhum grupo de recentes | **violação leve** |
| 15 | `techne/src/studios/dev.rs:5682-5690`, `4581-4591`, `5086-5101`; `techne/src/studios/chrome.rs:218-256` | seletor de modo do dev com 4 itens; rails do esquema e da placa com 4 ferramentas; menu "painéis" com 4 toggles + 3 presets = 7 | ok |
| 16 | `ateliet/src/panels.rs:1635`; `ateliet/src/app.rs:2298-2317`, `2347` | estado vazio com 3 saídas; paleta global desenhada por cima de qualquer modo (`show_palette`), acessível pelo ribbon (`panels.rs:226`) | ok |
| 17 | `techne/src/kit.rs:51-58`, `445-467`; `ateliet/src/kit.rs:51-58`, `338-341` | o kit promete "the one strong button of a screen" mas não limita nem conta primárias; `menu_entry` não tem teto nem overflow; não há helper de `⋯` (o ícone `ELLIPSIS` existe em `techne/src/icons.rs:62` sem uso no kit) | **lacuna** |

resumo: a suíte acerta onde funila (launcher, hub, diálogos, estados vazios);
erra onde **empilha controles de mesmo peso no topo** (frontispício do hub,
cabeçalhos do dev, ribbon do ateliet) e onde **abre listas sem teto nem busca**.

## mudanças propostas (para esta rodada)

| # | arquivo / função | mudança | efeito |
| --- | --- | --- | --- |
| m1 | `techne/src/kit.rs` e `ateliet/src/kit.rs` (`kit`) | constantes `HICK_HEADER_MAX = 5`, `HICK_MENU_MAX = 7`, `HICK_IDLE_MAX = 7`; `pub fn overflow_menu(ui, p, f)` com `icons::ELLIPSIS`, tooltip "mais…", reusando o `scope` de `chrome::menu` | uma saída padrão para o excedente |
| m2 | `techne/src/studios/home.rs` `hub_ui` (`573-608`) e `hub_key` (`218`) | deixar visíveis `notas` e `cofre · {name}`; mover `configurações`, `ateliet` e `baixar` para `overflow_menu`; remover o alias `C` (ou anunciá-lo) | 5 → 2 ações no frontispício |
| m3 | `techne/src/studios/home.rs` `work_ui` (`884-935`) e `studio_dialogs` (`1199-1209`) | "usar atual" só no nó sob o ponteiro (`rr.hovered()`); no diálogo, `kit::search_field` quando `works.items.len() > 7`, filtrando a lista | 10 → 5 + 1; lista de obras limitada |
| m4 | `techne/src/studios/dev.rs` `schematic` (`4457-4490`) | 5 chips fixos (R, C, L, D, GND) + último usado + `glyph_menu` (já existe em `5839`) "mais símbolos…" com busca | 12 → 6 visíveis; os 12 seguem a um clique |
| m5 | `techne/src/studios/dev.rs` `codigo` (`2886-2942`) | visíveis "rodar", "comandos" e `⋯` (salvar, busca global, terminal, abrir pasta); remover o `TextEdit` solto de `2937-2940` (a paleta já tem campo em `3439-3444`) | 6 → 3 controles; uma porta de busca |
| m6 | `techne/src/studios/dev.rs` `jogo` (`1634-1673`) | "play" fica; "parar", "pausar/seguir" e "exportar" vão para `⋯` (ou para a paleta, que já os lista em `3400-3401`) | 8 → 5 ações |
| m7 | `techne/src/studios/dev.rs` `palette_ui` (`3382-3522`) | consulta vazia → ≤ 7 recentes + linha "mais N — digite para filtrar"; ↑/↓ mudam `palette_sel`; Enter usa `filtered[palette_sel]`; guardar `recent: Vec<String>` em `Dev` | despejo de 60 → 7 + busca |
| m8 | `ateliet/src/panels.rs` `ribbon` (`180-260`) e `ateliet/src/commands.rs` `show_palette` (`604-639`) | ribbon: 5 visíveis (arquivos, buscar, journal, comandos, configurações) + `⋯` com o resto; paleta com consulta vazia → ≤ 7 recentes/frequentes + "mais N" | 13 → 5 no rail; 56 → 7 na abertura |
| m9 | `crates/anima/src/main.rs` | sem mudança de layout; registrar `const LAUNCH_MODES: usize = 2` e teste de regressão para `recent().take(4)` | trava o acerto |

nada aqui depende de API nova do egui: tudo usa `menu_button`, `Row`, `search_field`, `overflow_menu` e campos já existentes em `Dev`/`Studio`.

## prova sugerida

- **testes de constante (puros, sem gpu):**
  - `techne/src/studios/home.rs` (`mod tests`): `o_frontispicio_do_hub_tem_no_maximo_cinco_saidas` — `HUB_VISIBLE_DOORS + 1 <= HICK_HEADER_MAX`; `o_pipeline_mostra_no_maximo_uma_acao_extra` — `pipeline_visible_actions(n, hovered) <= n + 1`.
  - `techne/src/studios/dev.rs` (`mod tests`): `o_esquema_mostra_no_maximo_seis_simbolos` — `SCH_QUICK_SYMBOLS.len() + 1 <= 6`; `a_paleta_ociosa_mostra_no_maximo_sete`; `setas_movem_a_selecao_da_paleta`.
  - `ateliet/src/commands.rs` (`mod tests`): `a_paleta_ociosa_mostra_no_maximo_sete` (query vazia → `idle_commands(&recent).len() <= 7`); `o_ribbon_tem_cinco_botoes_visiveis` — `RIBBON_VISIBLE.len() == 5`.
- **screenshots antes/depois** (`docs/evidencia/hick-*.png`): hub do techne, dev/código, dev/esquema, paleta do ateliet (o hook `ATELIET_PALETTE=1` já existe em `ateliet/src/app.rs:534-535`).
- **teste dos 5 segundos** com 5 pessoas em 3 telas (hub, dev/código, ribbon do ateliet); **contagem mecânica** por `grep` das listas citadas (`COMMANDS`, chips do esquema, `.take(`) antes/depois, colada no relatório da rodada.

## o que fica de fora (honesto)

- a lei não prova que cortar itens acelera o veterano: o ganho grande é do
  novato (busca visual). o rail diário do editor pode continuar com 4–5
  ferramentas sem culpa.
- a paleta deixa de ser catálogo e passa a ser "recentes + busca": descobrir um
  comando pelo nome passa a exigir digitar (o que já é o gesto).
- menus de contexto (clique direito) e atalhos de teclado não foram medidos
  nesta rodada; nenhuma mudança foi aplicada ainda — este documento é o estudo
  e o plano.
