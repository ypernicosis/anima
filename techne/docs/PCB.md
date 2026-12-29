# Techne EDA — estudo de ui/ux, arquitetura e formatos

> **fase 1 — estudo.** nada de código de produto foi alterado nesta fase. este
> documento compara a área **Techne EDA** (antes PCB) do dev studio com quatro
> referências, mede o fluxo atual, propõe a ux e o backlog, e diz o que fazer
> com os formatos. a implementação (fase 2) só começa depois da aprovação das
> decisões da [seção 6](#6-decisões-para-aprovação). os princípios de UI/UX da
> área estão na [seção 8](#8-princípios-de-uiux--techne-eda).

data: 2026-12-24 · âmbito: `techne` — dev studio, Techne EDA, modo `pcb`
(`techne/core/src/eda.rs`, `techne/src/studios/dev.rs`,
`techne/src/studios/dev/board_*.rs`, `techne/core/src/dev.rs`,
`techne/core/src/spice.rs`).

> os números de linha das seções 1 a 5 são a fotografia do estado estudado
> **antes** da fase 2; o código entregue está descrito na seção 7 e os
> arquivos ganharam módulos novos em `techne/core/src/eda/` e
> `techne/src/studios/dev/pcb_ui.rs`.

## 0. sumário executivo

**onde estamos.** o Techne EDA no anima já tem o esqueleto completo de um editor:
esquema com 12 símbolos, fios, rótulos e netlist; placa de duas camadas com
pegadas, pads, trilhas, vias, ratsnest, DRC configurável, biblioteca embutida
e do usuário, simulador linear em Rust (DC, transiente, varredura), exportação
KiCad/Gerber/SVG e importação `.kicad_pcb`. o núcleo é puro, testado e sem
depender do KiCad. isso é a base, não o começo.

**o problema.** o esqueleto tem partes que não se falam:

- a **biblioteca** de pegadas não é usada pelo esquema: `update_from_schematic`
  fabrica pads a partir do desenho do símbolo e **apaga** pegadas inseridas à
  mão (`techne/core/src/eda.rs:430-454`);
- o **ratsnest** ignora trilhas e vias (`eda.rs:463-487`), então nunca some
  quando a placa é roteada e o DRC acusa conexões abertas para sempre;
- a **simulação** roda sobre um `Circuit` paralelo (`Dev/circuito.json`), não
  sobre o esquema (`dev.rs:2588-2909`); o usuário redigita o circuito;
- o **roteamento** não salva nem recalcula o DRC ao criar trilha/via, e
  edições no painel de propriedades não entram no undo nem no arquivo
  (`dev.rs:3905-3957`, `dev.rs:4027-4098`);
- o **esquema** não tem undo, atalhos nem autosave; o `⌘S` não existe no modo
  Techne EDA; a persistência depende de sair da área ou de uma ação específica;
- **DRC/ERC**: só há DRC; a lista não leva ao problema, não há marcadores nem
  paridade esquema↔placa; ERC não existe;
- **fabricação**: os Gerbers são só F.Cu e B.Cu; não há furo, máscara, contorno,
  BOM, posição; o menu exige 2 ações por arquivo e grava em `Dev/placa.*`
  embora a dica diga `Dev/placas/` (`dev.rs:1394-1417`, `dev.rs:4173`);
- **montagem/3D** não existem.

**o que as referências ensinam.** os quatro resolvem o mesmo problema de
formas diferentes:

| referência | ideia central que vale para o anima |
| --- | --- |
| **Backplane** | o *finding* é um objeto de primeira classe, ancorado em itens e lugar, com fonte, severidade e correção; o painel de Checks agrupa, filtra e leva ao item; a revisão é determinística e separada da julgada; o Gerber é conferido contra a netlist; histórico e comentários são anexados à revisão |
| **OpenPE** | um **undo de projeto inteiro** compartilhado por todos os editores; **revisão antes de aplicar** propostas de agente; ERC/DRC rodam em idle e o resumo de erro/aviso mora no rodapé; clicar num achado seleciona e enquadra o objeto; destaque cruzado entre modos |
| **Kelvin** | uma **busca unificada** (`⌘K`: comandos, peças, redes, achados) resolve o "onde está/ como faço"; proposta de agente comparada no canvas com DRC nas proximidades antes de Aceitar; leitura ao vivo de comprimento/impedância durante o roteamento; Checks com estado (`desatualizado`, `incompleto`) e "Zoom to issue"; fluxo de montagem/solda e Gerber viewer |
| **KiCad** | a fonte da semântica: formatos S-expression, regras de DRC/ERC, severidades e exclusões, marcadores, cross-probe, roteador interativo, GerbView X2, 3D viewer, bibliotecas; também é o exemplo do que **não** copiar: diálogos modais densos e excesso de opções |

**a proposta em uma frase.** transformar o Techne EDA em um **projeto único com três
palcos** (`esquema · placa · montagem`), um **dock de inspetor com abas**
(`objeto · redes · camadas · verificação`), dois **drawers** (`biblioteca`,
`simulação`) e uma **folha de fabricação**; tudo sobre **um undo unificado**,
**autosave atômico**, **busca `⌘K`**, **cross-probe** e **verificação que leva
ao problema**.

**ganho de fricção estimado** (contagem detalhada na
[seção 3.11](#311-fluxo-principal-passo-a-passo-e-contagem-de-ações)):

| fluxo | hoje | proposto |
| --- | ---: | ---: |
| novo projeto limpo | não existe (9+ ações para apagar a demo) | 2 + digitação |
| inserir símbolo da biblioteca e posicionar | 4 ações, 2 trocas de aba | 3 (sem troca de aba) |
| rotear uma conexão de 2 pontos | 3 + 1 por vértice + 1 para terminar | 3 (2 pontos, termina no pad) |
| ver um problema de DRC e chegar nele | rodar DRC + caçar coordenada a olho (≥ 3, sem "ir") | 1 clique no chip + 1 no achado |
| sincronizar esquema → placa com revisão | 1 clique cego | 1 clique + 1 confirmação |
| simular o esquema atual | redigitar o circuito à mão | 1 tecla (`F6`) + 1 clique |
| exportar um pacote de fabricação | 8 cliques (4 arquivos) e sem BOM/furos | 2 cliques (abrir, exportar tudo) |

## 1. estado atual

### 1.1 inventário do que já funciona

| área | o que existe | onde | provas |
| --- | --- | --- | --- |
| modelo do esquema | `Symbol` (12 glifos), `Comp` (ref, valor, x, y, rotação), `Wire`, `Label`, `Schematic`; netlist por união de pontos/fios/rótulos | `techne/core/src/eda.rs:9-266` | `o_esquema_de_demo_tem_uma_malha_e_tres_nos`, `o_esquema_mostra_seis_simbolos_e_os_demais_no_menu` |
| export do esquema | CSV de netlist, SPICE, pacote `.tsch` (`Dev/esquema.tsch`) | `eda.rs:201-256`, `dev.rs:3029-3065` | `os_pacotes_tsch_e_tpcb_vão_e_voltam` |
| modelo da placa | `Pad` (ret/redondo), `Footprint`, `Track` (reta, 2 camadas), `Via`, `Pcb`; atualização a partir do esquema preservando posição por referência | `eda.rs:319-460` | `a_placa_recebe_pegadas_e_rede`, `a_placa_sai_do_esquema` |
| conectividade | apenas netlist do esquema; ratsnest por pads do mesmo nome de rede (Prim) | `eda.rs:125-199`, `463-487` | `o_ratsnest_liga_dois_pads_do_mesmo_no` |
| DRC | 11 regras (`fora_da_placa`, `pad_tamanho`, `borda`, `clearance_pad_pad`, `largura_trilha`, `clearance_trilha_trilha`, `clearance_trilha_pad`, `via_tamanho`, `via_furo`, `via_anel`, `ratsnest`); regras em `Dev/drc-regras.json` com defaults por campo; relatório agrupado por regra | `eda.rs:489-606`, `725-820`; `dev/board_drc.rs` | 9 testes em `eda.rs` + 2 em `board_drc.rs` |
| biblioteca | 12 símbolos e 10 pegadas embutidos; biblioteca do usuário em `Dev/biblioteca.json`; busca sem caixa/acento por nome e tags; cartões com glifo e mini-mapa de pads | `dev/board_lib.rs` | `a_biblioteca_embutida_...`, `a_busca_ignora_caixa_e_acentos_...`, `a_biblioteca_do_usuario_valida_salva_e_reabre` |
| esquema (ui) | rail (selecionar, fio, girar, apagar), 6 chips de símbolo + «mais símbolos…», campo de rótulo, canvas com grade de 2,5 mm, arraste de componentes, painel de propriedades e netlist, 2 menus (`arquivo`, `esquema`, `ver`) | `dev.rs:2911-3400` | — |
| placa (ui) | rail (selecionar, trilha, via, apagar), chips F.Cu/B.Cu/F.SilkS/Edge.Cuts, canvas com grade 1,25 mm, arraste de pad/trilha/pegada, roteamento por cliques, via, apagar trilha, painel de aparência/camadas/seleção/DRC/regras, zoom por slider | `dev.rs:3402-4175` | `o_drc_conta_e_a_camada_escolhe_a_trilha`, `a_placa_desfaz_mover_uma_pegada` |
| undo | pilha de snapshots da placa (64), rótulo no histórico unificado (`pcb_history`); undo/redo por `⌘Z`/`⇧⌘Z` só no palco placa | `dev.rs:834-883`, `406-409` | `a_placa_desfaz_mover_uma_pegada` |
| simulador | solver linear puro em Rust: DC, transiente (RLC linear), varredura; importa/exporta subconjunto SPICE (`.cir`), modos DC/transiente/varredura; resultados em linhas de texto | `techne/core/src/dev.rs`, `spice.rs`; `dev/board_spice.rs`; `dev.rs:2588-2909` | 3 testes em `board_spice.rs`, `o_simulador_roda_transiente_e_varredura_pelo_painel` |
| import/export | importa `.kicad_pcb` (subconjunto), exporta `.kicad_pcb`, Gerber F.Cu/B.Cu e SVG; pacote `.tpcb` | `eda.rs:627-722`, `1231-1310`; `dev.rs:3441-3518` | `a_placa_recebe_pegadas_e_rede` (checa presença de `footprint`, `segment`, `Edge.Cuts`, `%ADD`, `D01`/`D03`), `le_um_kicad_pcb_minimo` |
| persistência | arquivos JSON/pacotes gravados com `write_atomic` (temp + rename + sync) | `dev.rs:277-308`, `eda.rs:608-623`, `dev.rs:703-763` | `os_saves_do_dev_são_atômicos_e_limpam_o_temporário` |
| integração | área Techne EDA no seletor do dev (`engine | ide | pcb`); `dev.json` guarda modo e caminhos; `enviar para obra` no cabeçalho do estúdio | `dev.rs:53-132`, `543-763`, `4224-4343` | `os_tres_modos_e_a_engine_tem_dois_workspaces`, `o_dev_guarda_e_relê_...` |

### 1.2 fluxos atuais e fricção medida

critério de contagem: **1 ação = 1 clique ou 1 tecla**; digitação não conta
como ação, mas conta como esforço. "troca" = mudança de aba/palco ou de
diálogo.

| fluxo | passos hoje | ações | trocas | atrito principal |
| --- | --- | ---: | ---: | --- |
| começar um projeto limpo | não existe «novo»; o app abre com o exemplo (4 componentes, 4 fios, 1 rótulo); para zerar é preciso apagar um a um (ou editar/remover `Dev/esquema.json` no disco) | 9+ | 0 | não há estado vazio com saída; não há controle de "sujo/salvo" |
| biblioteca → esquema | clicar aba `biblioteca` → clicar cartão (insere sozinho no primeiro lugar livre) → clicar aba `esquema` → arrastar até o lugar | 4 | 2 | inserção automática fora do olhar; sem busca no esquema; sem fantasma; sem undo |
| símbolo rápido no esquema | clicar chip (`R`, `C`…) → clicar no canvas | 2 | 0 | sem atalho de teclado; sem pré-visualização; sem undo |
| símbolo fora dos 6 rápidos | clicar `⋯ mais símbolos…` → clicar item → clicar no canvas | 3 | 0 | menu escondido; sem busca |
| ligar dois pinos | clicar rail `fio` → clicar origem → clicar destino → botão direito para terminar | 4 | 0 | sem prévia de 45°/orto; sem ímã em pino; sem atalho `W`; sem undo |
| pôr rótulo | digitar → clicar `+ colocar` | 1 + digitação | 0 | nasce fixo em (50,50), não pode ser arrastado nem apagado; o status promete "arraste-o se quiser" (`dev.rs:3023`) |
| atualizar placa | clicar `atualizar placa` | 1 | 0 | aplicação cega: não mostra o que entra/sai/altera; apaga pegadas da biblioteca (ver 1.3) |
| biblioteca → placa | aba `biblioteca` → clicar pegada → aba `placa` | 3 | 2 | a pegada nasce sem rede e some no próximo sync |
| ajustar uma pegada | selecionar → editar largura/altura/rotação **no painel de propriedades** | 1 + edições | 0 | edições do painel não entram no undo, não salvam e não recalculam DRC (`dev.rs:4027-4098`) |
| rotear conexão de 2 pontos | clicar rail `trilha` → clicar no pad inicial → clicar no destino → (direito para encerrar) | 3–4 | 0 | largura fixa 0,25 mm; sem 45°; sem DRC ao vivo; trilha/via não são salvas nem recalculam DRC (`dev.rs:3905-3948`) |
| pôr uma via | clicar rail `via` → clicar no canvas | 2 | 0 | a rede da via é o `route_net` que estiver sobrando; via não salva nem recalcula DRC |
| apagar trilha | rail `apagar` → clicar na trilha; ou selecionar e usar o painel | 2 | 0 | rail apaga só trilha (não via/pegada); painel apaga sem undo/save |
| rodar DRC | clicar `DRC` no topo (ou aba biblioteca → `rodar DRC`) | 1 | 0 | a lista é texto; não seleciona, não enquadra, não marca o lugar; para achar o par coordenada é preciso procurar a olho |
| editar regra de DRC | rolar até «regras drc» → arrastar valor → clicar `salvar regras` | 2 + edição | 0 | 7 campos em linha; sem agrupamento; sem severidade; sem ERC/paridade |
| simular o esquema | clicar `simulação dc` (abre outro palco) → redigitar circuito/nós na tabela → `calcular` | 2 + redigitação completa | 1 | o circuito não vem do esquema; o rótulo diz "dc" mas há transiente/varredura; a seta «voltar à placa» é o único caminho |
| exportar KiCad/Gerber/SVG | menu `arquivo` → item (4 arquivos no menu) | 2 por arquivo | 0 | 8 ações para 4 arquivos; sem furos/máscara/contorno/BOM; sem pré-voo; sem feedback de onde foi |
| montagem e 3D | — | — | — | não existem |

### 1.3 problemas concretos (com evidência no código)

ordenados por impacto. **perda de dados** primeiro, depois **correção**, depois
**atrito**.

| # | tipo | problema | evidência |
| --- | --- | --- | --- |
| 1 | perda | **trilhas e vias recém-criadas não são salvas nem recalculam DRC**. `PcbTool::Route` e `PcbTool::Via` chamam `remember_pcb` e empurram o item, mas não chamam `save_pcb`/`recompute_drc`; se o app fechar ou a sessão cair, o traço some | `dev.rs:3905-3948` |
| 2 | perda | **edições do painel de propriedades não são undo/save/DRC**. largura/layer/net de trilha, net/tamanho de pad, ref/x/y/rot de pegada mutam o `Pcb` direto; só saem no `Dev::save` seguinte | `dev.rs:4027-4098`; `remember_pcb` só é chamado em drag/route/via/delete/biblioteca |
| 3 | perda | **sem undo/autosave no esquema**. colocar símbolo, fio, rótulo, girar, arrastar e apagar não têm snapshot; `has_unsaved_work` só olha buffers do IDE e o projeto 3D | `dev.rs:918-920`, `2911-3400` |
| 4 | perda | **sem `⌘S` no Techne EDA**. o salvamento de arquivo só existe no `codigo`; no Techne EDA grava-se ao trocar de área/sair, ao atualizar a placa e em ações isoladas | `dev.rs:1457` (só `codigo`); `dev.rs:703-763` |
| 5 | perda | **abrir `.kicad_pcb` sobrescreve o projeto ativo no próximo save**: o import substitui `self.pcb`, mas `pcb_rel` continua sendo `Dev/placa.json`; não há backup nem revisão | `dev.rs:3476-3500` |
| 6 | correção | **pegadas da biblioteca somem no sync**. `insert_library_footprint` cria uma ref nova (ex.: `U1`, `J1`) que não existe no esquema; `update_from_schematic` retém só refs do esquema e descarta o resto | `eda.rs:430-454`, `451`; `dev.rs:1111-1129` |
| 7 | correção | **pads são fabricados do símbolo**, não da pegada: dois pinos viram pads em ±3,75 mm; CI vira ±10/±5 mm; não há campo de pegada no componente | `eda.rs:437-449`; `Comp` em `eda.rs:61-71` |
| 8 | correção | **ratsnest ignora cobre**: agrupa todos os pads da rede e monta uma árvore Prim, sem consultar trilhas/vias; nunca some após rotear; DRC sempre emite o aviso `ratsnest` (`eda.rs:601-604`) | `eda.rs:462-487`, `601-604` |
| 9 | correção | **labels não são interativos**: o texto é desenhado, mas não há hit-test/arraste/remoção; o status diz para arrastar | `dev.rs:3013-3026`, `3197-3206` |
| 10 | correção | **pads de pegada girada são desenhados sem rotação** (retângulos ficam eixo-alinhados); o export KiCad grava `(pad … (at x y 0))` mesmo se a pegada está girada, o que deixa o pad com orientação errada no KiCad | `dev.rs:3741-3767`; `eda.rs:647` |
| 11 | correção | **`show_grid` é duas coisas**: olho de `Edge.Cuts` e grade. desligar o contorno da placa esconde a grade e vice-versa | `dev.rs:2545-2558`, `4000-4013` |
| 12 | correção | **via herda `route_net` obsoleto**: `route_net` só é definido ao clicar perto de um pad no modo trilha e não é limpo ao encerrar rota; via fora do modo trilha usa o valor que estiver na memória | `dev.rs:3908-3946` |
| 13 | correção | **simulação desconectada**: `Circuit`/`Part` vêm de `Dev/circuito.json`; o painel edita `self.circuit`; `Schematic::to_spice` só exporta um `.cir` à parte | `eda.rs:212-256`; `dev.rs:593-597`, `2588-2909`; `board_spice.rs` |
| 14 | correção | **`PlacaView::Sim` tem índice 1** (igual a `Placa`), então na simulação a aba `placa` aparece ativa; o botão de acesso diz "simulação dc" embora existam transiente e varredura | `dev.rs:205-229`, `2244`, `2749-2798` |
| 15 | correção | **export e documentação discordam**: `export_board` grava `Dev/placa.kicad_pcb`, `Dev/placa-F_Cu.gbr` etc.; a dica na tela e `docs/ESTUDIOS.md` dizem `Dev/placas/` | `dev.rs:1394-1417`, `4173`; `ESTUDIOS.md:567-568` |
| 16 | correção | **import `.kicad_pcb` é parcial e silencioso**: não lê `gr_line`/`gr_arc`/`gr_poly` de `Edge.Cuts` (só `gr_rect`; sem contorno cai em 100×80), ignora zonas, arcos, mais de duas camadas de cobre, formatos de pad além de ret/redondo, gráficos de pegada, atributos; não avisa o que ficou de fora | `eda.rs:1231-1310`; `demos/pic_programmer` tem 1 zona (nó `zone`), contorno por linhas, 63 pegadas e 247 pads |
| 17 | correção | **export KiCad mínimo e antigo**: `(version 20240108)` (KiCad 8) sem `property`, sem camadas de máscara/silk na definição de camadas, sem rotação de pad, sem outline além de `gr_rect`; não há teste com um parser KiCad real | `eda.rs:627-661` |
| 18 | correção | **Gerber só de cobre**: duas saídas F.Cu/B.Cu sem furo Excellon, máscara, contorno, silk, atributos X2, job file; nenhum teste de geometria/coordenadas | `eda.rs:663-711`; `dev.rs:3506-3516` |
| 19 | atrito | **DRC não navegável**: `drc: Vec<DrcError>` só tem `texto`/`rule`/`error`; sem âncora (item, ponto), sem seleção, sem zoom, sem marcador | `eda.rs:725-731`; `dev.rs:4111-4118` |
| 20 | atrito | **sem ERC, sem paridade esquema↔placa**, sem severidades/exclusões | ausência em `eda.rs` e `board_drc.rs` |
| 21 | atrito | **canvas sem pan/zoom de roda nem fit**: zoom só por slider; sem arrastar a vista; sem enquadrar seleção; a placa fica sempre centrada em escala fixa | `dev.rs:3394`, `4024`; `pcb_scale` em `dev.rs:4641-4658` |
| 22 | atrito | **atalhos inexistentes no Techne EDA**: só `Esc`, `⌘Z`/`⇧⌘Z` (placa) e o `⌘P` do IDE; ferramentas só pelo rail; sem `W`/`X`/`V`/`R`/`Del` | `dev.rs:2911-2922`, `3402-3434` |
| 23 | atrito | **sem cross-probe**: `sel_comp` e `sel_fp` são independentes; selecionar `R1` no esquema não destaca `R1` na placa; a netlist não destaca fios/pads | `Dev` em `dev.rs:351-360` |
| 24 | atrito | **paleta só no IDE** e limitada a comandos/arquivos; não abre peças, redes, achados nem comandos do Techne EDA | `dev.rs:1421-1462`, `2010-2220`; chamada só em `codigo` |
| 25 | atrito | **biblioteca longe do canvas**: inserir exige trocar de aba; não há editor de símbolo/pegada (só dois botões de exemplo `MINHA-2P` e `resistor 10k`); não importa biblioteca KiCad | `dev.rs:2443-2495`; `board_lib.rs:717-793` |
| 26 | atrito | **estado do projeto invisível**: sem indicador de salvo/sujo, sem nome de placa editável, sem tamanho de placa editável (100×80 fixo no código), sem "novo" | `eda.rs:418-427`; `dev.rs:542-660` |
| 27 | atrito | **sem montagem, BOM, posição, 3D**; não há como conferir a placa montada nem fechar a obra | ausência |
| 28 | desempenho | netlist recalculada várias vezes por quadro (desenho, contador, painel); DRC compara pares de pads/trilhas em O(n²), sem índice espacial; biblioteca e plano funcionam, mas placa importada grande pode travar | `dev.rs:2972-2977`, `3351-3389`, `3382`; `eda.rs:523-578` |
| 29 | correção | **rótulos de mesmo nome não se unem pelo nome**: `netlist()` só nomeia o nó onde o rótulo está; dois «GND» em pontos separados viram dois `Net` chamados «GND» no esquema, enquanto na placa os pads com net «GND» viram uma rede só — esquema e placa discordam | `eda.rs:159-199`; dica em `dev.rs:3391` |
| 30 | correção | **referências duplicam após apagar**: `Schematic::add` numera por `count()+1`; apagar R2 e inserir outro resistor cria outro `R2`, e editar a referência à mão também duplica | `eda.rs:126-132` |
| 31 | correção | **o `.cir` exportado pelo esquema não volta no importador**: `to_spice` emite D/LED/Q, que `spice::parse_netlist` não lê (só R/C/L/V/I/E/G); só funciona para lineares | `eda.rs:230-250`; `spice.rs` |

### 1.4 o que preservar

- **núcleo puro em Rust**, sem KiCad nem binário externo; `techne_core::eda`
  como dono do modelo e das regras, `board_*` como camadas de UI/persistência.
- **escritas atômicas** (`write_atomic`, `write_atomic_bytes` com `sync_all` e
  rename): manter em todo arquivo novo.
- **identidade visual**: cromo de papel/nanquim/azul, canvas de placa verde
  escuro com cobre superior dourado e inferior azul, glifos finos de símbolo,
  cartões de biblioteca com mini-mapa de pads, rail de 32 px, barra de status
  com coordenada em monoespaçada, menus de texto.
- **regras DRC como dados**: `DrcRules` com `#[serde(default)]`, leitura
  parcial tolerante, relatório agrupado e rótulos em voz baixa
  (`board_drc::rule_label`); crescer esse arquivo, não criar outro.
- **biblioteca embutida + do usuário** com busca sem caixa/acento por tags;
  manter e ampliar.
- **solver linear puro** e import/export SPICE; aproximar dele o esquema, não
  jogá-lo fora.
- **atalhos e hábitos da casa**: `Esc` sai da ferramenta e depois limpa a
  seleção; `⌘P`/`⌘K` abrem busca; `⌘Z`/`⇧⌘Z` desfazem; diálogos confirmam
  com `Enter` e cancelam com `Esc`; nenhum atalho dispara com texto focado.
- **pacotes `.tsch`/`.tpcb`** e os caminhos `Dev/esquema.json` /
  `Dev/placa.json` / `Dev/circuito.json` / `Dev/biblioteca.json` /
  `Dev/drc-regras.json` continuam válidos; arquivos antigos abrem sem migração
  destrutiva.

## 2. estudo dos quatro repositórios

### 2.1 método

clones rasos em `2026-12-24`, leitura de código, documentação e testes; nenhum
código foi copiado. commits:

| repositório | commit | natureza |
| --- | --- | --- |
| Backplane (`BackplaneWorks/Backplane`) | `c9aa198` | workspace open-source de hardware com KiCad embutido, agente e revisão (MIT) |
| OpenPE (`Open-Power-Electronics/OpenPE`) | `1c57a69` | workbench de eletrônica de potência em Electron/TS com núcleo próprio e KiCad 10 nativo (Apache-2.0) |
| Kelvin (`hridaya423/kelvin`) | `2199d10` | editor de PCB em Rust com porte do KiCad 10, Rune/wgpu (GPL-3.0) |
| KiCad (`KiCad/kicad-source-mirror`) | `d86b1a3` | espelho do código-fonte; `cmake/KiCadVersion.cmake` em `11.0.0-rc1`; checkout esparso de `eeschema`, `pcbnew`, `gerbview`, `3d-viewer`, `common`, `include`, `demos`, `cmake` |

### 2.2 Backplane

**o que é e arquitetura.** um *hub* Rust por máquina (`native/host`, ~345 mil
linhas) guarda o log de eventos, processos de agentes, git/worktrees, lock por
documento e clientes; a UI desktop é GPUI (`native/gpui`), com web e mobile
nativos falando com o mesmo hub. o desenho central é "UI fina, hub dono do
estado e das decisões" (`AGENTS.md`).

**relação com o KiCad.** o Backplane **não reimplementa EDA**; ele embute o
KiCad real de três formas: IPC com um KiCad aberto (`docs/kicad-coedit.md`,
`native/host/src/kicad/ipc.rs`), `kicad-cli` headless e arquivos como
fallback (`docs/kicad-ipc.md`), e um fork do KiCad GUI (10.99.0-bp.N) para
edição ao vivo (`docs/embedded-editors.md`). os visualizadores (Board,
Schematic, 3D, Gerber, split) são próprios: parser S-expr, plot em chunks e
pintura GPUI (`native/gpui/src/screens/plotview.rs`, `native/host/src/kicad/plotgen.rs`).

**o que faz melhor (e evidência).**

- **finding como objeto de primeira classe.** `kicad/findings.rs:10-35` define
  `Finding { id, source, severity, rule, title, detail, anchors, fix }` e
  `Anchor { doc, text, uuid, reference, pin, net, layer, sheet, x, y, at }`.
  a mesma lista alimenta painel, marcadores no KiCad, telefone, `review.md` e
  o botão "Fix with agent" (`native/gpui/src/screens/mgmt_checks.rs:1-4`).
- **revisão determinística separada da julgada.** `review/mod.rs:22` lista as
  fontes `drc, erc, stockdrc, fab, bom, outputs, assembly, mech`; o que o
  agente julga (datasheets) tem `source: "judged"`, selo próprio, página e
  confiança obrigatórias (`.backplane/design-review.json`, `.backplane/review.md`;
  `docs/design-review.md`). o `order_review` usa os "must change" como gate.
- **verificação Gerber × netlist.** o núcleo formal em Lean 4
  (`formal/gerber_iso`, 72 teoremas, 33 auditados) e o motor Rust
  `kicad/gerber/iso_verify.rs` respondem se o cobre dos Gerbers, com furos
  plated, conecta os pinos exatamente como a netlist; o benchmark
  (`docs/CERTIFIED_GERBER_NETLIST_BENCHMARK.md`) mede 12/12 contra 4/12 do
  raster 25 µm em casos sintéticos e 12/12 falhas injetadas contra 0/12.
- **checkpoints e revisão por git.** cada edição de agente que muda arquivo
  vira um "step" com commit, arquivos e anterior (`kicad/histsteps.rs:1-4`);
  comentários ancorados em item/layer/ponto/linha (`kicad/comment.rs`,
  `files/rv.rs`), "Comment to Backplane" (Ctrl+;) com captura de seleção e
  screenshot, redlines (`kicad/redline.rs`) e coedição com undo por ator.
- **BOM e fabricação.** BOM agrupada, edição de MPN/LCSC/DNP via commit no
  KiCad, estoque/ciclo de vida; checagens de `fab` comparando limites da
  fábrica com regras, stackup, trilha/via e arquivos; `outputs` confere o
  conjunto Gerber mais novo e re-exporta para comparar (`docs/design-review.md:15-29`).

**ux que importa.** painel Checks agrupado por fonte/regra, pior primeiro,
grupo recolhido com 3 linhas e «n more»; filtros de severidade e busca
resolvidos no hub; estado por check com razão (running/stale/deferred/failed);
clique no achado seleciona e dá zoom no KiCad aberto e acende os viewers;
marcadores no editor (`review` markers, até 400 por documento); "Fix with
agent" só aparece no hover/linha selecionada. cross-probe bidirecional:
`editor.kicad.select { references, nets, pins, zoom, show }` seleciona no
KiCad e publica um `probe` que todos os viewers leem (`kicad/xprobe.rs:1-12`).
pré-aquecimento do KiCad, presets de mouse e botões voltar/avançar
(`docs/DESKTOP-INTERACTIONS.md`).

**limites.** depende de um **fork** do KiCad, com capabilities `-bp.N`,
`kicad-cli`, processos KiCad pesados (GB de RSS, guards de memória, pool de 2
servidores), suíte E2E X11/Windows e embed só em Linux/Windows (macOS em
janela separada). o benchmark formal cobre 2 camadas e 5 placas reais, com
motor espelhado mantido à mão. o review julgado depende de agente externo e
de catálogo de peças. a UI é três vezes reimplementada (GPUI, web, mobile).
o `design-review` só roda com a cópia do usuário e escrita de `.backplane/`.

**para o anima.** adotar: o **modelo de finding com âncoras e `fix`**, a
severidade em três tons (erro/aviso/nota) com `ignorado/excluído`, o
agrupamento com "mais N", o estado de verificação com razão, "ir para o
problema" a partir do achado, o relatório de cobertura e a separação entre
verificação determinística e qualquer coisa julgada. também o hábito de
guardar `manifest`/`review.md` legível no cofre. **não copiar:** embutir o
KiCad, IPC/Protobuf, fork, coedição, locks, pool de processos, worktrees,
"Buy/Order", catálogo de peças, nem o modelo de três clientes. o valor do
Backplane está no fluxo em volta da verificação, não no encanamento com o
KiCad.

### 2.3 OpenPE

**o que é e arquitetura.** Electron + Next.js/React no renderer, Express em
loopback autenticado no processo principal, `ProjectCore` em TypeScript como
dono do estado imutável, `rust/pcb-geometry` como WASM para contatos e
cobre, e sete plugins embarcados (SPICE/ngspice, Pulsim, Layout Thermal com
Gmsh+Elmer, Layout Parasitics, EMC Analysis, Power Integrity, PE Layout
Skill) (`README.md`, `docs/ARCHITECTURE.md`, `docs/CORE.md`).

**o que faz melhor (e evidência).**

- **KiCad 10 nativo de verdade.** lê e grava `.kicad_pro/.kicad_sch/.kicad_pcb`
  do KiCad 10 e preserva os bytes de arquivos não alterados
  (`docs/FORMAT.md:3-18`); um conjunto limitado de formatos e tamanhos, mas
  com testes de bytes e defaults omitidos.
- **um undo para o projeto inteiro.** todo commit bem-sucedido guarda o
  snapshot anterior do projeto (60 passos) e uma revisão; Schematic, Layout,
  Assembly, Model CAD, regras e Source aplicado compartilham o mesmo
  histórico (`docs/CORE.md:5-19`, `core/project-core.ts:1333-1371`). drafts de
  Source têm `previewSource()` sem efeito e `applySource()` que valida o
  conjunto e commita uma vez.
- **revisão antes de aplicar.** o modo Review do agente deixa queries e
  observações passarem, mas edições de desenho, drafts e escritas exigem
  **Apply/Reject**; cartões capturam argumentos imutáveis contra a revisão e
  Apply revalida schema, alvos, Source, cancelamento e fechamento
  (`docs/CORE.md:378-432`, `DESIGN.md:422`). há contador de pendências e
  botão Review acima do compositor.
- **verificação barata e localizável.** ERC, DRC e ARC rodam em idle
  (50 ms de silêncio inicial, 250 ms ao abrir Rule, 150 ms DRC / 650 ms ERC
  após edição, pausa com ponteiro preso) e são read-only; o resumo
  Error/Warning mora no rodapé e abre um popup não-modal; clicar num achado
  mantém o popup, revela o editor, seleciona/enquadra e marca temporariamente,
  sem editar (`docs/DESIGN-RULES.md:5-25`, `DESIGN.md:1175-1185`). regras de
  severidade e limites de placa vivem no `.kicad_pro` nativo e entram no undo.
- **destaque entre modos e tags.** um único highlight de rede/tag entre
  Schematic, Layout e Assembly; com componente selecionado, "Highlight in the
  other two modes" troca de modo e centraliza (`DESIGN.md:293-308`,
  `321-326`). os filtros de seleção mudam só elegibilidade, não escondem
  geometria.
- **Find contextual e chooser.** `⌘F` pertence ao painel sob o ponteiro
  (transcrição ou canvas/código), 240 px, 1.000 destaques, sem modal
  (`DESIGN.md:313-320`); o chooser de componente é modal centrado com preview
  2D/3D e busca; clique ambíguo no layout abre "Choose layout object" no
  ponteiro (`DESIGN.md:1251-1257`).
- **fabricação ampla e honesta.** Gerber X2, Excellon (PTH/NPTH/slots/cegueira),
  DXF de contorno, stencil, BOM, placement, ZIP JLCPCB, IPC-2581/ODB++; o
  export **não** roda DRC nem refaz zonas e **recusa** geometria não suportada
  em vez de omitir (`docs/FORMAT.md:683-822`). os plugins declaram limites
  (o EMC é sempre `partial`, o Thermal é estacionário e sem ar, etc.).

**limites.** peso de stack (Electron/Next/React/Express/QuickJS/Three/OCCT)
e de documentação (DESIGN.md com 1.671 linhas); depende de binários externos
pinados (ngspice 47, Pulsim, Gmsh, Elmer, OCCT, git) em três plataformas;
sem autorouter/importador geral; cobertura elétrica estreita apesar do volume
(SPICE de perfis revisados, Pulsim idealizado, EMC triagem, PI com uma fonte
e até 16 cargas, Parasitics RL de baixa frequência); preservar bytes do KiCad
10 é um imposto de manutenção enorme; o agente é assistivo (sem nível `task`).

**para o anima.** adotar: **undo de projeto inteiro com revisão e baseline**,
preview/commit separados (candidato validado pela mesma função, sem efeito não
gera undo), catálogo de comandos/queries como contrato entre UI/CLI/agente,
**localizar objeto** (`(documento, item) → vista`), DRC/ERC em idle com estado
`completo/parcial` e debounce curto, resumo de erros no rodapé + popup não
modal, highlight compartilhado, filtros de seleção que não escondem, Find
contextual, erros acionáveis sem fechar o painel, e a postura de **recusar em
vez de omitir**. **não copiar:** a pilha Electron/Next/Express/QuickJS, a
preservação byte-a-byte de KiCad 10, 32 camadas/HDI/backdrill, MCAD/FreeCAD,
STEP/OpenSCAD, explosão 3D, catálogos online, a suíte de plugins JS/7
binários, a especificação de UI inteira antes do código e os múltiplos
adaptadores de agente.

### 2.4 Kelvin

**o que é e arquitetura.** monorepo Rust (edição 2024, ~900 mil linhas em
`crates/` e `vendor/`), nove crates: `engine` (porte do KiCad 10.0.8: arquivos,
geometria, comandos, checks, roteador, Gerber, fabricação, simulação),
`render` (wgpu 2D/3D/Gerber), `app` (UI própria em **Rune** + wgpu, não egui),
`ax`/`cli`/`api` (MCP, CLI, IPC), `plugins` (QuickJS/Python), `launcher`,
`xtask` (`Cargo.toml`, `docs/development.md`). licença GPL-3.0-or-later.

**o que faz melhor (e evidência).**

- **uma janela, seis visões, split.** Board, Schematic, 3D, Gerber, Footprint,
  Symbol; split com câmeras independentes e **Link Selection**; quando o
  objeto não existe do outro lado, o split mostra um CTA ("Update board…")
  em vez de esconder (`docs/manual/window.md:23-47`, `split/chrome.rs`).
- **busca unificada `⌘K`.** sem prefixo busca comandos, peças, nets e
  achados; `>` comandos, `@` peças, `#` nets, `!` checks, `/` menus; vazio
  mostra recentes e sugestões; resultados agrupados e com limite
  (`docs/manual/window.md:72-83`, `crates/app/src/shell/palette.rs`).
- **roteamento com leitura viva.** `X` roteia com push-and-shove; o HUD junto
  ao cursor mostra camada, comprimento do segmento, largura, impedância
  estimada, modelo/plano assumido, comprimento total da rede, par P/N e skew;
  halos de clearance/violação acompanham o cursor
  (`docs/manual/board.md:62-64`, `shell/tools/route_hud.rs`). o **autorouter**
  roda em background, mostra rotas/falhas/não tentadas e termina em
  **Keep**/**Discard** com um único undo (`autoroute_review.rs`,
  `docs/manual/board.md:105-109`).
- **Checks como bancada.** painel de 320 px com abas DRC/ERC/Parity, estado
  (`Running`, `Incomplete`, `Cancelled`, `Out of date`, `Not checked yet`),
  filtros errors/warnings/ignored, grupos por regra, detalhe valor-vs-limite,
  itens clicáveis, **Zoom to issue** (`Shift+Enter`) e anterior/próximo;
  exclusões com comentário e severidade persistidas nos arquivos que o KiCad
  10 lê (`docs/manual/checks.md`, `checks/panel.rs`, `checks/detail.rs`).
- **revisão de agente com preview real e DRC delta.** modos **Review** (cartão
  com autor, contagem de edições, delta DRC "N new violations / No new
  violations / Check did not run", olho para esconder preview, Aceitar/
  Rejeitar, um undo), **Auto-apply** (Keep/Undo run) e **Trusted** (salva,
  mantém Undo run e escopos de acesso `read/design/project/all`); proposta
  obsoleta vira "No longer applies: …" com Dismiss e Aceitar desabilitado
  (`docs/manual/ai.md:80-105`, `shell/agentbar/review.rs:74-176`).
- **fabricação e bancada.** Fab Bundle (JLCPCB/PCBWay/OSH Park) escreve
  arquivos, pedido, `FABRICATION.md`, prancha de preflight e relatório
  `pass/info/warn/FAIL` (CLI sai 5 em falha); Gerber viewer com autodetecção/
  zip/job e export de volta ao PCB; Interactive HTML BOM offline; **Assembly
  mode** com lista frente/verso/busca, progresso "N of M placed", checkboxes
  persistidos em `.assembly.json`, pin-1 destacado (`docs/manual/fabrication.md`,
  `shell/plugins/assembly.rs`).
- **fluxo completo pelo teclado** e `Checks` com "Fix with agent"/X-ray DC.

**limites.** beta com avisos de crash/cópia; GPL e obra derivada do KiCad
(não dá para copiar código sem obrigação); escopo gigante; divergências de
DRC/ERC em relação ao KiCad são documentadas (`docs/deviations.md`) e o
próprio README manda conferir nos dois antes de fabricar; autorouter limitado
a 2 camadas pequenas/médias, sem BGA/QFN escape, sem arcos/teardrops; depende
de GPU/wgpu (3D pode falhar em alguns drivers Intel); agentes externos
instalados/logados; qualidade de IA incerta (chips ~6/10 erros achados, ~1
em 40 avisos falso); custo de manutenção de ~880 mil linhas e paridade de
menus KiCad.

**para o anima.** adotar como **padrão reimplementado em egui**: `⌘K` com
prefixos, um único painel de Checks com estados e "ir para o problema",
readout ao vivo no roteamento, preview de operações em lote com
Keep/Discard/undo atômico, proposta/pendência com preview e delta de DRC,
palco de montagem com progresso persistido e Fab Bundle reduzido (pré-voo +
pacote + relatório legível). adotar a disciplina de estados do `design-bar`
(vazio/carregando/erro/stale/filtro sem resultado) e o hábito de testes por
fluxo de teclado/snapshots. **não copiar:** o porte do KiCad, Rune/wgpu como
stack de UI (egui já é a casa), a barra de agentes externos inteira, 3D
studio/Blender, panelizador, iBOM HTML, importadores amplos, datasheets com
IA e auto-update. Kelvin mostra o teto; o anima precisa do piso útil.

### 2.5 KiCad (fonte canônica)

**versão e formatos.** o master está em `11.0.0-rc1`
(`cmake/KiCadVersion.cmake:36`). versões de arquivo atuais no master:
`.kicad_pcb` `SEXPR_BOARD_FILE_VERSION 20261217`
(`pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr.h:230`), `.kicad_mod`
`SEXPR_FOOTPRINT_LIB_FILE_VERSION 20261217` (novo escritor emite
`(kicad_footprint_lib …)`, o parser ainda aceita `(footprint …)` antigo),
`.kicad_sch`/`.kicad_sym` `20261130` (`eeschema/sch_file_versions.h:71,165`),
`.kicad_pro` schema JSON `4` (`common/project/project_file.cpp:44`). os demos
do repositório trazem `pic_programmer` em `.kicad_pcb` `version 20260206`
(KiCad 10), `.kicad_sch` `20260101`, 63 pegadas, 370 segmentos, 6 vias e 4
zonas; `royalblue54L_feather` em `20241229` (KiCad 9) com 8 camadas de cobre e
esquema com 4 subfolhas; há 20 `.kicad_pcb`, 116 `.kicad_sch` e 326
`.kicad_mod` no checkout. a estrutura real de `.kicad_pcb` traz `version`,
`generator`, `general`, `paper`, `title_block`, `layers`, `setup`, `net`,
`footprint` (com `property`, `fp_*`, `pad`, `model`), `segment`/`arc`, `via`,
`zone`, `gr_*`, `dimension`, `group`, `image`, etc. — muito além do
subconjunto que o anima lê hoje. **mudança crítica para compatibilidade:**
desde `FIRST_FP_AFFINE_TRANSFORM = 20260616` (`pcb_io_kicad_sexpr.h:213,237`),
filhos de pegada são gravados em frame de biblioteca e transformados por
`(transform)`; antes eram gravados em frame de placa. o parser rejeita versão
maior que a sua (`FUTURE_FORMAT_ERROR`, `pcb_io_kicad_sexpr_parser.cpp:6346`).
`.kicad_pro` guarda `net_settings.classes`, `board.design_settings` (regras,
severidades, `drc_exclusions`, larguras de trilha/via), `erc` (`pin_map`,
severidades, exclusões); `.kicad_dru` guarda regras custom em S-expression
(`(version 1) (rule … (constraint …) (severity …))`).

**regras.** `pcbnew/drc/drc_item.h:45-145` enumera dezenas de códigos
(`DRCE_CLEARANCE`, `DRCE_SHORTING_ITEMS`, `DRCE_UNCONNECTED_ITEMS`,
`DRCE_TRACK_WIDTH`, `DRCE_ANNULAR_WIDTH`, `DRCE_EDGE_CLEARANCE`,
`DRCE_DRILLED_HOLES_TOO_CLOSE`, `DRCE_OVERLAPPING_FOOTPRINTS`,
`DRCE_SCHEMATIC_PARITY`, `DRCE_SILK_CLEARANCE`, `DRCE_LENGTH_OUT_OF_RANGE`,
`DRCE_CREEPAGE`, `DRCE_MICROVIA_*`, `DRCE_COPPER_SLIVER`, `DRCE_INVALID_OUTLINE`
etc.), cada um com um `drc_provider_*.cpp` (33 arquivos em `pcbnew/drc/`), mais
`DRC_ENGINE` (`pcbnew/drc/drc_engine.cpp`) que carrega regras implícitas do
board setup/netclasses/tuning profiles/keepouts e as regras explícitas do
`.kicad_dru`; erro de compilação das regras custom torna a rodada incompleta.
severidades (`RPT_SEVERITY_*`) e exclusões (com comentário) são persistidas no
`.kicad_pro`; marcadores **não** entram no `.kicad_pcb` (são regenerados) e
aparecem no canvas. o ERC tem `ERCE_T` em `eeschema/erc/erc_settings.h:39+`
(pino não conectado/não dirigido, conflito de driver, rótulo solto, folha
duplicada, barramento, off-grid…) e uma matriz `ELECTRICAL_PINTYPE ×
ELECTRICAL_PINTYPE` (`OK/WARNING/ERROR/UNCONNECTED`, `erc_settings.cpp:43-71`)
persistida em `erc.pin_map`. `pcbnew/tools/drc_tool.cpp:169-176`: o teste de
paridade só roda se houver netlist do esquema e a opção estiver ligada; sem
isso, "No netlist provided, skipping schematic parity tests". o DRC tem abas
`Violations / Unconnected Items / Schematic Parity / Ignored Tests`, filtros,
`Cross-probe Selected Items`, `Center on Cross-probe`, `Report All Errors for
Each Track`, salvar relatório TXT/JSON e exclusões em massa
(`pcbnew/dialogs/dialog_drc*.cpp`); o ERC tem o equivalente
(`eeschema/dialogs/dialog_erc.cpp`). `Inspect` inclui *Clearance Resolution*,
*Constraints Resolution*, *Compare Footprint with Library*, *Board Statistics*
e *Show Footprint Associations* (`pcb_actions.cpp:2673-2715`).

**ux dos editores.** sistema de `TOOL_ACTION` com nome, atalho, ícone, tooltip
e estado; `pcb_actions.cpp` tem ~422 ações (91 com hotkey padrão), incluindo
`X` rota trilha, pares diferenciais, tuning (`7/8/9`), `M`, `R`, `V`
alternar camada, `F`, destaque de rede (`` ` ``/`~`), `Ctrl+<` opções do
roteador; o roteador PNS tem `MarkObstacles`, `Shove` e `Walkaround`
(`pcbnew/router/pns_routing_settings.h`) e não é um autorouter geral — há
"Route Selected" e "Attempt Finish". `Appearance` tem abas `Layers`,
`Objects`, `Nets`, presets e viewports; o **Selection Filter** tem categorias
(Footprints, Text, Tracks, Vias, Pads, Graphics, Zones, Rule Areas, Dimensions,
Grid Items, Points, Other) e "Only <item>"; o **Net Inspector** é um painel
dockável com Name, Net Chain, Netclass, Total Delay/Length, Via Count, Via/
Track Delay/Length, Unreached Length, filtro e agrupamento (cálculo de
comprimento adiado enquanto oculto, `pcb_net_inspector_panel.cpp`). Pcbnew e
Eeschema conversam por **cross-probe** (`pcbnew/cross-probing.cpp`,
`eeschema/cross-probing.cpp`, sockets 4242/4243 e KiWay) com
`ZoomFitCrossProbeBBox`. os editores de símbolo e pegada têm árvore de
biblioteca, canvas, propriedades, **Pad Table**/**Pin Table** para edição em
massa, checker, comparar com biblioteca, derivar/herdar/achatar. o
**GerbView** tem camadas, X2 parcial (`X2_gerber_attributes.cpp`), diff
geométrico em job/API (`gerber_diff.cpp`), `export to pcbnew` (aproximado:
sem conectividade real, `net 0`), abrir zip/job/autodetect, DCodes, código
fonte, medição; o **3D viewer** tem órbita/pan/zoom, views ortogonais
(X/Y/Z, frente/verso, flip), toggles de camadas/opacidade, modos
realista/sólido/CAD e ray tracing.

**forças.** é a definição completa de semântica: formato, camadas, regras,
exclusões, roteador, bibliotecas, fabricação. décadas de casos de borda
testados. é a referência para a qual nossos arquivos exportados precisam
abrir.

**fraquezas/atritos.** interface wxWidgets densa, muitos diálogos modais
(escolher arquivo, mapear camadas, confirmações) convivendo com modeless
(DRC/ERC), configuração espalhada entre *Board Setup* (stackup, regras,
severidades, net classes, custom rules), *Schematic Setup* (ERC severities,
pin conflicts map), Preferences e Appearance; regras custom em S-expression
com erro que bloqueia a rodada; paridade e cross-probe dependem de opções e
do ambiente do projeto; marcadores não persistem; Net Inspector é caro quando
visível; GerbView X2 cobre só parte dos atributos; workspace grande e pesado
(~880 mil linhas no Kelvin para portá-lo); cada editor tem undo por documento
(sem projeto inteiro). o próprio README do Kelvin documenta divergências e
crashes de DRC em relação ao KiCad.

**para o anima.** usar como **especificação**, não como código: nomes de
camada e semântica de pads/rotação/outline e de unidades; lista de regras
para priorizar o que importa em 2 camadas; ideia de severidade/exclusão/
comentário, marcadores e "ir para o problema"; cross-probe e inspetor de rede
(com comprimento por rede — barato e útil em 2 camadas); GerbView X2 como
referência de saída e de conferência. validar contorno fechado de
`Edge.Cuts` e usar o mesmo polígono no DRC de borda, no render e no 3D.
**não copiar:** o volume de regras e diálogos, wxWidgets, a linguagem
completa de regras custom, a matriz 12×12 de ERC, o roteador PNS completo,
stackup multi-camada, ray tracing, bibliotecas e gestão de projetos do
KiCad.

### 2.6 comparação de ux

**como cada um cobre o fluxo de trabalho:**

| etapa | Backplane | OpenPE | Kelvin | KiCad |
| --- | --- | --- | --- | --- |
| criar/abrir projeto | projeto = pasta com KiCad; onboarding detecta agente e instala a runtime; sem "novo" próprio | Home com Recent/Examples (6+9 em lotes), "New project" cria `Untitled` com Schematic/PCB/Model vazios; Sources | tela inicial com Recent/Demo; `Novo projeto`/`Abrir .kicad_pro`; abas de projeto; Project Manager | Project Manager, New/Open, wizard de projeto |
| biblioteca | biblioteca KiCad embutida (199 pegadas/42 STEP) gerenciada por perfil; símbolos/pegadas vêm do KiCad | bibliotecas KiCad 10 empacotadas + catálogos online + chooser com preview 2D/3D; desenho de símbolo/pegada gera embutidos | bibliotecas KiCad + Symbol/Footprint editor + plugins Part Import/LCSC; busca no `⌘K` | Symbol Editor, Footprint Editor, bibliotecas de sistema/projeto; chooser |
| esquema | viewer + KiCad embutido (edição real) + revisão | editor próprio sobre `.kicad_sch` com folhas hierárquicas, tags, seleção por direção de arraste, Find | editor próprio sobre `.kicad_sch` com folhas, barramentos, ERC | Eeschema completo |
| netlist | derivada pelo KiCad; nomes clicáveis no timeline fazem cross-probe | sincronização automática com o Layout por pacote/rede/folha; tags `#SPICE/#Pulsim` | sincronização (Update PCB from Schematic), labels/redes na paleta | gera netlist e atualiza PCB (F8) |
| layout/roteamento | KiCad embutido; visualizador próprio para conferir | Walk Around 45° com clearance fixo 0,25 mm, arraste conectado com Shove, zonas com refill em background, largura/via em faixa de ferramenta | roteador PNS (shove/walkaround), pares diferenciais, tuning, zonas, autorouter com preview Keep/Discard; HUD ao vivo de comprimento/impedância | roteador interativo PNS, tuning, zonas, regras; atalhos X/V/Del |
| verificação (DRC/ERC) | painel Checks agrupado por fonte/regra; "Fix with agent"; marcadores `review` no KiCad; `stockdrc` como 2ª opinião | ERC/DRC/ARC read-only em idle; resumo no rodapé; popup Rule com `Locate` que seleciona/enquadra sem editar; regras/severidades no `.kicad_pro` | painel Checks com abas DRC/ERC/Parity, estados, filtros, detalhe valor-vs-limite, Zoom to issue, exclusões/severidades, datasheets por IA | DRC/ERC em diálogo, marcadores, exclusões, regras customizadas `.kicad_dru`; parity no DRC |
| simulação | via KiCad/ngspice | ngspice, Pulsim, parasitários, térmico, EMC, PI (plugins) | Simulator ngspice + X-ray DC no cobre (pior primeiro, alarga trilha dentro do DRC) | ngspice no Eeschema (integração externa) |
| fabricação/Gerber | revisão `fab/outputs`, verificação Gerber-vs-netlist formal, Gerber viewer | Gerber X2, Excellon, DXF, BOM, placement, ZIP, IPC-2581/ODB++; recusa o não suportado | Fab Bundle com preflight pass/info/warn/FAIL + `FABRICATION.md`; Gerber viewer; iBOM | Plot, Gerbers, Excellon, BOM, pos, GerbView, X2/diff |
| montagem/3D | 3D viewer próprio; Mech (SolidCraft/FreeCAD) | Assembly 3D (OCCT/STEP, explosão, sketch/extrusão), ARC | Assembly mode 2D com progresso persistido + pin-1; 3D com modelos | 3D viewer com modelos e raytracing; sem modo de montagem |

**padrões que reduzem atrito (e quem os pratica):**

| padrão | Backplane | OpenPE | Kelvin | KiCad | anima hoje |
| --- | --- | --- | --- | --- | --- |
| busca unificada (peça, rede, comando, achado) | parcial (paleta de comandos + links) | parcial (Find + choosers) | **sim (`⌘K`, prefixos)** | Find/filtros separados | só IDE |
| cross-probe / seleção compartilhada | **sim (bi-direcional)** | **sim (highlight entre modos)** | **sim (split + Link Selection)** | **sim (PCB↔SCH)** | não |
| propriedades contextuais no mesmo lugar | painéis de gestão | **sim (`Properties/Visualization/Selection`)** | sidebar/inspetor + HUD | diálogo de propriedades | painel fixo longo |
| atalhos de ferramenta + paleta | atalhos KiCad | V/H/W/A/M/G/R etc. | **sim, keymaps Kelvin/KiCad** | **sim (91 no PCB)** | quase nenhum |
| feedback ao vivo / preview real | viewers ao vivo | preview=commit, overlays | **HUD de rota, ghost, autoroute preview** | roteador ao vivo | pouco |
| undo unificado do projeto | undo por ator no KiCad + git | **sim, 60 passos** | undo do motor (1 passo por operação em lote) | por documento | só placa (64) |
| revisão antes de aplicar | review de código/design + coedição | **Review/Apply para agente/source** | **Review/Auto/Trusted com delta DRC** | rascunhos de roteador/edição | não |
| verificação em idle + estado explícito | estado por check | **sim (150/650 ms, parcial)** | **sim (fases, stale, completo)** | manual | manual, sem estado |
| clicar no achado e ir ao lugar | **sim** | **sim (popup Rule + locate)** | **sim (Zoom to issue)** | **sim (markers/zoom)** | não |
| painéis dispensáveis e retomáveis | abas de painel persistidas | **sim (dock, seções)** | **sim (sidebar/checks, `Ctrl+\\`)** | painéis wx | parcial |
| erros acionáveis no lugar | fallback explica e oferece saída | **toast único com causa/ação** | **estados vazios com CTA** | diálogos | status em texto |
| estados vazios com saída | parcial | **sim** | **sim** | pouco | não |

### 2.7 o que os quatro convergem

1. **o achado precisa de endereço.** todos menos o anima ligam um problema a
   um item/lugar e dão um gesto para chegar nele. é o maior ganho de confiança
   por linha de código.
2. **uma fonte única de estado e histórico.** OpenPE (Core), Backplane (hub)
   e Kelvin (motor) compartilham o documento e o undo/observação entre
   vistas; o KiCad faz por editor e sofre com isso.
3. **transformação em lote mostra o que muda e aplica com um passo de undo.**
   proposta de agente (OpenPE/Kelvin), autoroute (Kelvin), sync/patch de
   Source (OpenPE) — todos pedem revisão, têm preview e desfazem tudo junto.
4. **verificação é contínua, barata e honesta.** em idle depois de editar,
   com estado (velho/parcial/falhou) e sem chamar de limpo o que não rodou.
5. **busca e paleta substituem menus escondidos** quando o app cresce (Kelvin
   `⌘K`; OpenPE Find contextual; Backplane paleta + links; KiCad começou a
   adicionar busca de ações).
6. **toda exportação é um artefato conferível**, não um clique no vazio:
   relatório legível, manifest, pré-voo, e em Backplane até prova formal.
7. **o teclado tem que dar conta do fluxo**, com foco/IME respeitados e
   atalhos que não mudam debaixo do usuário.

**o que descartar das quatro (para o anima):** embed de KiCad e todo o custo
de fork/IPC; stack Electron/Next/QuickJS; porte byte-a-byte do KiCad; 3D/STEP
completo, MCAD, EMC/térmico/PI/parasitários; datasheets com IA; catálogos e
preços online; plugins; auto-update; multi-cliente. o anima tem um recorte
mais estreito (2 camadas, Rust+egui, cofre de arquivos) e deve ser o melhor
editor **desse recorte**, não um KiCad menor.

## 3. proposta de ux para o Techne EDA

### 3.1 princípios

herda as leis da casa (uma continuação, uma tecla; o índice é o atalho;
estado vazio com saída; o teclado respeita o texto; três cores e fios de
cabelo; barra de status ensina) e acrescenta seis regras do Techne EDA:

1. **um projeto, três palcos.** `esquema · placa · montagem` são o fluxo;
   biblioteca, simulação, verificação e fabricação são **ferramentas** que
   abrem onde o trabalho está, sem virar palcos.
2. **uma seleção, todas as vistas.** componente e rede selecionados valem no
   esquema, na placa e na montagem; trocar de palco não perde a seleção nem a
   câmera de cada palco.
3. **tudo é reversível e gravado.** toda edição aplicada entra no undo
   unificado e no autosave atômico; só o que o undo não alcança (substituir o
   projeto, apagar arquivos) pede confirmação.
4. **revisar antes de aplicar.** sincronizar esquema→placa, importar KiCad e
   qualquer transformação em lote mostram o que muda; aplicar é um `Enter`.
5. **o achado leva ao lugar.** todo problema de verificação tem âncora, é um
   botão, e um clique seleciona e enquadra o objeto no canvas.
6. **honestidade de cobertura.** importação, verificação e simulação dizem o
   que leram, o que preservaram e o que não suportam; nunca "ok" para o que
   não rodou.

### 3.2 arquitetura da informação

```text
dev studio
├─ engine   (jogo 3d · construção de cidade/cenários)
├─ ide
└─ techne eda
   ├─ barra do projeto:   placa · 100×80 mm · salvo 14:32   [esquema|placa|montagem]      [biblioteca B] [✓ 0 e · 1 a] [fabricar…]
   ├─ palco esquema
   │   ├─ canvas (rail esquerdo: selecionar, fio, rótulo, girar, apagar)
   │   ├─ inspetor direito: [objeto] [redes] [camadas] [verificação]
   │   ├─ drawer biblioteca (B / A)
   │   └─ drawer simulação (F6, rodapé)
   ├─ palco placa
   │   ├─ canvas (rail: selecionar, trilha, via, apagar; faixa de parâmetros da ferramenta)
   │   ├─ inspetor direito: [objeto] [redes] [camadas] [verificação]
   │   ├─ drawer biblioteca (B / A)
   │   └─ folha fabricação (botão fabricar…)
   ├─ palco montagem
   │   ├─ canvas da placa com destaque do componente
   │   └─ lista frente/verso com progresso e marcar soldado
   ├─ busca unificada (⌘K / ⌘P) sobre tudo
   └─ folhas: revisão (sync/importar), fabricação, novo projeto, avisos
```

**o que muda em relação à tela atual**

| hoje | proposto | porquê |
| --- | --- | --- |
| abas `esquema | placa | biblioteca` + botão `simulação dc` no canto | palcos `esquema | placa | montagem`; biblioteca vira drawer; simulação vira drawer do esquema | biblioteca é ferramenta, não etapa; a simulação deixa de ser um palco escondido e com aba errada acesa |
| `biblioteca` acumula cartões, «minha biblioteca», pegadas na placa, camadas, netlist e DRC | cada coisa no seu lugar: biblioteca (drawer), camadas e redes (inspetor), DRC (verificação) | a tela de biblioteca hoje é cinco telas empilhadas |
| painel direito único com rolagem longa (aparência → sobreposições → DRC → regras → dica) | inspetor com 4 abas: `objeto`, `redes`, `camadas`, `verificação` | o essencial fica a um clique; regras e DRC não disputam espaço com propriedades |
| menus `arquivo`, `placa`/`esquema`, `ver` com ações duplicadas | um menu `arquivo` (novo, abrir/importar, salvar como, exportar) e `ver` (grade, camadas, zoom); ações frequentes viram botões/chips | Hick: tira opções duplicadas; cada ação frequente fica visível uma vez |
| DRC só no painel da placa | chip de verificação com contagem em todos os palcos; painel com `esquema`/`placa`/`paridade` | o problema aparece onde o usuário está |
| sem paleta no Techne EDA | `⌘K` unificada em todos os palcos do Techne EDA (e a paleta do IDE continua) | acha peça, rede, comando e achado sem saber onde está |
| status dentro do painel e no topo | barra de status fixa: coordenada, grade, ferramenta, resumo curto; projeto e salvo na barra do projeto | uma casa para cada informação |

### 3.3 cromo e navegação

```text
┌ techne / dev studio ─────────────────────────────────────────────────────────────────────────┐
│ [⚙ engine] [‹› ide] [◈ techne eda]                                                           │
│ ┌ placa 100×80 mm · salvo 14:32 ───────────────────────────────────────────────────────────┐ │
│ │ [esquema]  [placa]  [montagem]                 [biblioteca B] [✓ 0 e · 1 a] [fabricar…] │ │
│ └──────────────────────────────────────────────────────────────────────────────────────────┘ │
│ ┌ rail ┐┌────────────── canvas ──────────────────────────────────┐┌ inspetor ──────────────┐ │
│ │  ▸   ││                                                        ││ [objeto][redes][camadas]│ │
│ │  ⌁   ││                    (desenho)                           ││ [verificação]          │ │
│ │  ●   ││                                                        ││                        │ │
│ │  ⌫   ││                                                        ││ propriedades do objeto │ │
│ └──────┘└────────────────────────────────────────────────────────┘└────────────────────────┘ │
│ x 34,75  y 22,50 mm · grade 1,25 mm · F.Cu · trilha 0,25 mm · 3 trilhas           ⌘K buscar │
└──────────────────────────────────────────────────────────────────────────────────────────────┘
```

- **barra do projeto**: nome da placa (clique abre `arquivo`), tamanho, estado
  `salvo · hh:mm` / `salvando…` / `não salvou — tentar de novo`; palcos à
  esquerda; ferramentas à direita: `biblioteca` (drawer), chip de verificação
  com contagem (abre o inspetor em `verificação`), `fabricar…` (folha).
- **rail** de 34 px com alvos de 32: `selecionar`, ferramenta principal do palco
  (`fio` no esquema; `trilha` e `via` na placa), `girar`, `apagar`. cada botão
  mostra o atalho no tooltip (`W`, `X`, `V`, `R`, `Del`). ferramenta ativa em
  azul; `Esc` volta a `selecionar`.
- **faixa de parâmetros**: só aparece com ferramenta armada (trilha: largura,
  via: diâmetro/furo, rótulo: texto), no canto superior esquerdo do canvas,
  como no OpenPE. os valores persistem entre usos e não sujam o projeto.
- **inspetor** (300 px, arrastável 260–380): abas `objeto` (seleção; sem
  seleção mostra resumo da placa e ações), `redes`, `camadas` (camadas +
  sobreposições + tamanho da placa), `verificação` (checks + regras). o estado
  da aba aberta persiste; a seleção de um problema abre `verificação`; a de um
  objeto abre `objeto` só se o inspetor já estava visível.
- **ordem de foco**: canvas é o foco padrão; `E` foca o inspetor; `Tab`
  percorre rail → canvas → inspetor; nenhum atalho de letra dispara com texto
  focado, popup aberto, folha aberta ou composição de IME.
- **um primário por tela**: `atualizar placa` quando há mudanças do esquema;
  `fabricar…` quando a placa está limpa e sem conexões abertas; `rodar` dentro
  da simulação; `exportar tudo` na folha de fabricação.

### 3.4 biblioteca (drawer)

```text
┌ biblioteca ────────────────────────────────┐
│ busca: [ resistor                    ]     │
│ recentes: [R] [C] [fonte] [GND]            │
│ ─ símbolos (12 + 2 meus) ─                 │
│ ┌───────┐ ┌───────┐ ┌───────┐              │
│ │  ∿    │ │  ⊣⊢   │ │  ▭    │              │
│ │resistor│ │capacit.│ │diodo  │              │
│ └───────┘ └───────┘ └───────┘              │
│ ─ pegadas (10 + 1 minha) ─                 │
│ ┌──────────┐ ┌──────────┐                  │
│ │ ▪ ▪      │ │ ▪▪▪      │                  │
│ │0805 · 2p │ │SOIC-8 ·8p│                  │
│ └──────────┘ └──────────┘                  │
│ [importar KiCad…]            [nova pegada] │
└────────────────────────────────────────────┘
```

- abre com `A` (armar para colocar) ou `B` (só consultar); foco no campo de
  busca; a busca é a mesma de hoje (sem caixa/acento, nome+tags), com
  `Esc` fechando e devolvendo o foco ao canvas.
- **um clique arma a colocação** (não insere sozinho): o cartão fica ativo e
  um fantasma segue o ponteiro com ímã na grade; clique ou `Enter` coloca;
  `Esc` cancela. duplo clique arma e coloca no centro da vista.
- no esquema a seção `símbolos` vem primeiro; na placa, `pegadas`. os
  `recentes` (≤7, persistidos em `Dev/preferencias-pcb.json`) dão o
  "um clique a mais e pronto".
- cada símbolo inserido nasce com `reference` sem colisão (`R2` some?
  `Schematic::add` passa a pegar o menor número livre, não `count+1`), e a
  **pegada associada** vem do componente (padrão do símbolo ou escolhida em
  `objeto`). o cartão de pegada mostra "compatível com 2 pinos" quando o
  contexto é um componente de 2 pinos.
- `importar KiCad (.kicad_mod/.kicad_sym)…` (implementado; também no menu
  `arquivo › importar biblioteca KiCad…` e na paleta) lê a pegada ou os
  símbolos e acrescenta à biblioteca do projeto em `Dev/biblioteca.json`
  (`UserLibrary`), com procedência nas tags. `.kicad_pcb` continua entrando
  pelo menu `importar .kicad_pcb…` com revisão antes de aplicar.
- **limites da importação de biblioteca**: a pegada entra com posição,
  tamanho e redondez dos pads (formas `rect`/`roundrect` viram retângulo,
  `circle` vira redondo; `oval`/custom são aproximados por retângulo com
  aviso); os pads recebem numeração 1..n porque `PadSpec` não guarda número;
  silk/fab/courtyard e modelos 3D são contados/avisados, não desenhados. o
  símbolo vira uma linha com o glifo embutido mais próximo do prefixo/nome
  (`R`, `C`, `L`, `D`, `LED`, `Q`, `Y`, `J`, `GND`, `U`…), guarda valor,
  referência e contagem de pinos nas tags, mas não reproduz a geometria nem
  os nomes de pinos do KiCad (o modelo `Comp` só desenha glifos embutidos).
- `nova pegada` (P1, ainda não) abre um editor simples de pads (linha, coluna,
  DIP/SOIC por número de pinos) em vez dos dois botões de exemplo atuais.

### 3.5 palco esquema

```text
┌ rail ┐┌──────────────────────────── esquema ─────────────────────────────┐┌ objeto: R2 ─────────┐
│  ▸   ││  R1                                               ┌─────────────┐  ││ [R2] resistor 2k    │
│  ⌁ W ││   ──/\/\/──●──────────────● R2 ──/\/\/──            │ (fantasma   │  ││ valor  [2k       ]  │
│  T L ││            │              │                         │  ao lado do │  ││ pegada [0805     ▾] │
│  ↻ R ││            │              │                         │  ponteiro)  │  ││ x [55,0] y [45,0]  │
│  ⌫   ││           ( ) V1 9V     ⏚ GND                      └─────────────┘  ││ girar 90°          │
│      ││            │              │                                        ││ rede: Net-1 · 2 pinos│
└──────┘└───────────────────────────────────────────────────────────────────┘│ [apagar]            │
 x 12,50  y 8,75 mm · grade 2,5 mm · fio · clique no pino, 45°/reto, Enter  ⌘K buscar                │
┌ simulação (F6) ────────────────────────────────────────────────────────────────────────────────────┐
│ [dc] [transiente] [varredura]         do esquema: 4 peças · 1 não suportada (D1)       [avançado] │
│ V1 9 V · R1 1 kΩ · R2 2 kΩ · C1 100 nF                                              [rodar ▸]   │
│ nó 1  9,000 V     nó 2  5,400 V     nó 3  0 V                              (gráfico/tabela)       │
└────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

- **ferramentas e gestos**
  - `V`/`Esc` seleciona; clique seleciona componente/fio/rótulo; `⇧`clique
    soma; arrastar no vazio faz caixa (esq→dir contém, dir→esq toca);
    arrastar componente move; `R` gira 90°; `Del` apaga; `M` move com o
    ponteiro (clique solta); setas movem 1 passo de grade.
  - `W` fio: prévia viva em 45° ou reto; ímã no pino mais próximo (8 px de
    tela), clique firma vértice, clique num pino ou `Enter`/duplo clique
    encerra; `Backspace` remove o último vértice; botão direito cancela o fio
    atual; `Esc` sai. o fio é salvo como segmentos `Wire` (compatível com o
    JSON atual). encostar no meio de outro fio cria conexão (junção desenhada).
  - `L` rótulo: digita no lugar (`Enter` confirma) e nasce ancorado no ponto
    clicado; é selecionável, arrastável e apagável; **rótulos com o mesmo nome
    ligam as redes entre si** (corrige a divergência esquema×placa).
  - `A` abre a biblioteca para colocar símbolo; os chips de símbolos rápidos
    saem do topo do esquema — os `recentes` da biblioteca cumprem esse papel
    sem uma segunda fileira de botões.
- **propriedades (`E`/aba objeto)**: referência, valor, **pegada** (seletor com
  busca, filtrado por pinos compatíveis; opção "genérica"), rotação, x/y,
  rede do pino selecionado, botão apagar. toda edição é um passo de undo e
  autosave ao confirmar (Enter/blur), com `Esc` restaurando o valor.
- **netlist viva** na aba `redes`: lista por nome, contagem de pinos, busca;
  clicar destaca todos os pinos/fios da rede no esquema e, se houver placa,
  também os pads/trilhas/vias na placa; a rede selecionada aparece em `objeto`
  (pinos, comprimento, conexões abertas). contagem e netlist ficam em cache
  por revisão (sem recalcular por quadro).
- **atualizar placa (`F8`)** é o primário quando o esquema mudou desde a última
  sincronização; ver 3.15.
- **estados**: sem componentes, o canvas mostra "o esquema está vazio — `A`
  coloca um símbolo, ou `⌘K` busca"; componentes sem pegada aparecem com um
  ponto discreto no glifo e são listados no sync.

### 3.6 palco placa e roteamento

```text
┌ rail ┐┌─────────────────────────────── placa ─────────────────────────────────┐┌ objeto: trilha 3 ───┐
│  ▸   ││ trilha: largura [0,25] via [0,80/0,40]             modo: 45° ▾       ││ rede  GND           │
│  X   ││                                                                      ││ largura [0,25 mm]   │
│  V   ││        ● R1 ━━━━━━━━━━━━● R2                                          ││ camada  (F.Cu)(B.Cu)│
│  ↻   ││                         ╎ (ratsnest)    ┌──────────────┐               ││ de (10,0 20,0)      │
│  ⌫   ││    ┌──── Edge.Cuts 100×80 mm ─────────┐│ 4,82 mm      │               ││ até (25,0 20,0)     │
│      ││    │                                    ││ F.Cu · GND   │               ││ [apagar]            │
│      ││    └────────────────────────────────────┘└──────────────┘               ││                     │
└──────┘└──────────────────────────────────────────────────────────────────────────┘└─────────────────────┘
 x 25,00  y 20,00 mm · grade 1,25 mm · F.Cu · trilha 0,25 mm · 4,82 mm · clearance ok      ⌘K buscar
```

- **câmera**: roda o zoom no ponto sob o ponteiro (1,0×–20×); arrastar com o
  botão do meio ou `Espaço`+arrastar move a vista; `F`/`⌘0` enquadra a placa;
  `⇧F` enquadra a seleção; duplo clique no botão do meio ou `F` com seleção
  vazia enquadra tudo. a vista é por palco e persiste na sessão.
- **seleção**: clique escolhe pad > trilha/via > pegada > nada (prioridade de
  cima para baixo no desenho); clique repetido no mesmo ponto alterna o
  candidato (pad › trilha › via › pegada) e um chip discreto ao lado do
  cursor mostra qual é o atual; `Shift`+clique soma à seleção; caixa de
  seleção como no esquema; `Del` apaga trilha, via ou pegada (pegada removida
  é reversível; trilhas que a tocavam ficam, e a revisão de sync avisa que o
  esquema ainda tem o componente).
- **mover**: arrastar pegada (selecionada ou não, pelo corpo), trilha ou via;
  ímã de 1,25 mm (ou 0,25 mm com `⇧`); arrastar o ponto de extremidade de uma
  trilha muda só aquele vértice; `R` gira a pegada 90° (pads giram junto no
  desenho, no DRC e na exportação). mover não recalcula DRC a cada quadro, só
  no soltar.
- **roteamento (`X`)** com ímã em pad/trilha/via (8 px de tela):
  - clique inicial num pad/trilha define **rede e camada** (se vazio, a rede
    fica "sem rede" e aparece no readout); prévia em 45°/reto (`Shift`
    segurado alterna 45° ↔ reto durante a prévia; solto, volta ao modo da
    faixa);
  - cada clique firma um vértice; `V` (ou `PgDn`) põe uma **via** no ponto
    atual (diâmetro/furo da faixa), troca de camada e continua a mesma rede;
  - clicar noutro pad da mesma rede encerra a conexão; clicar noutro pad de
    rede diferente não conecta (aviso discreto "outra rede: R2.2 é VCC");
  - duplo clique ou `Enter` encerra; botão direito remove o último vértice e,
    se não houver nenhum, encerra; `Esc` cancela a rota inteira;
  - **readout vivo** junto ao cursor: rede, camada, largura, comprimento do
    segmento e total da rede, e estado de clearance contra o DRC atual
    (`ok` ou `muito perto de R2.1: 0,12 < 0,20 mm`, em vermelho). o segmento
    com conflito não é firmado; o usuário vê a distância antes de clicar. o
    DRC ignora a rota em andamento (a rota é um rascunho);
  - a rota inteira (até encerrar) vira **um** passo de undo; `Esc` descarta.
- **via (`V`)** fora de rota: clique coloca via com a rede selecionada (ou sem
  rede); a via atravessa F.Cu↔B.Cu.
- **camadas (`PgUp`/`PgDn`)** trocam a camada ativa; `camadas` no inspetor
  mostra olho de visibilidade por camada e camada ativa. **não usar `1`/`2`**:
  os números `1`..`5` são dos estúdios no cabeçalho do techne.
- **faixa de ferramenta**: largura da trilha (0,1–4 mm; padrão 0,25) e via
  (0,4–2 mm; furo 0,2–1 mm). alterar a faixa vale para os próximos itens e
  persiste em `Dev/preferencias-pcb.json`; não suja o projeto.
- **inspetor**: `objeto` edita tudo do item selecionado (trilha: rede,
  largura, camada, extremidades, comprimento; via: rede, diâmetro, furo, x/y;
  pad: rede, forma, largura/altura; pegada: ref, valor, pegada da biblioteca,
  rotação, x/y, lado); cada campo confirma com Enter/blur = 1 passo de undo +
  autosave + DRC em idle. `redes`: redes com pinos, comprimento por camada e
  conexões abertas; clique destaca; `camadas`: olhos + ativos + tamanho da
  placa (editável, com confirmação e undo) + sobreposições (ratsnest,
  referências, grade, preenchimentos importados).
- **ratsnest** passa a ser derivado da conectividade real: ilhas de pads
  ligadas por trilhas/vias/pads do mesmo net; só aparecem airwires entre
  ilhas desconectadas; ao terminar uma rota o airwire some na hora.
- **sem cobre de zona nesta fase** (P1); zonas importadas do KiCad aparecem
  como contorno preservado e entram no relatório como "não editáveis / não
  preenchidas".

### 3.7 verificação: ERC, DRC e paridade

```text
[verificação]                                            ✓ 0 erros · 2 avisos      [rodar ↻]
[esquema ERC]  [placa DRC]  [paridade]
busca: [               ]    severidade: [todos ▾]
▾ Conexões abertas (1)
   ⚠ R2.2 não conectado a GND                                      → ir para o problema
▾ Clearance (1)
   ✕ R1.1 × trilha 3: 0,12 mm < 0,20 mm (F.Cu)                    → ir para o problema
▾ Regras (colapsado)                                                             >
```

- **um relatório por documento**, sempre com estado visível: `não
  verificado`, `verificando…`, `0 erros · 0 avisos`, `desatualizado`
  (editado depois de rodar; ainda clicável, mas com aviso), `parcial` (parte
  não verificada), `falhou` (com motivo). nunca mostrar "limpo" para relatório
  velho/incompleto.
- **automático em idle**: depois de 650 ms sem edição no esquema (ERC) ou
  400 ms na placa (DRC), e ao abrir o inspetor em `verificação`; edição
  continua interrompe e reinicia; `rodar` força na hora. barato para o tamanho
  atual graças ao índice espacial (3.16).
- **cada achado é um botão** com âncora:
  `{ source, severity, rule, title, detail, anchors: [{palco, ref, pin, net, layer, x, y, item}], fix? }`.
  - clique/`Enter` seleciona e enquadra os itens no palco certo (esquema para
    ERC, placa para DRC), acende o objeto e desenha um marcador temporário
    (anel + linha) que some ao clicar noutro lugar; em `paridade` enquadra o
    componente na placa e mostra o símbolo correspondente em miniatura.
  - agrupamento por regra, pior severidade primeiro; grupos longos mostram 3
    linhas e «mais N» (como Backplane); filtro por severidade e busca em
    linguagem natural (`"R1"`, `"clearance"`, `"borda"`).
  - teclado: `↑`/`↓` percorre, `Enter` vai ao problema, `Shift+Enter` alterna
    a seleção entre os itens da âncora múltipla.
- **regras** (aba dentro de verificação ou rodapé «regras…»): as 7 atuais +
  novas (`furo`, `clearance trilha-via`, `via-via`, `via-pad`,
  `conexão aberta`, `curto`). cada regra tem severidade `erro | aviso | desligada`
  e limite; valores salvos em `Dev/drc-regras.json` (mantendo os campos
  atuais; campos novos com default). «restaurar padrão» pede um clique de
  confirmação e entra no undo.
- **exclusões com comentário** (implementado): cada achado na lista tem o
  botão `excluir`; abre um campo de motivo (obrigatório) e grava
  `DrcExclusion { rule, side, net, refs, text, comment }` em
  `Dev/drc-regras.json`. campos vazios são curinga, mas é preciso pelo menos
  um critério (uma exclusão vazia nunca esconde tudo); a exclusão esconde só
  achados que casam em todos os critérios preenchidos e vale para DRC, ERC e
  paridade. em «regras drc › exclusões ativas» cada uma aparece com o
  comentário e `remover`; ambas as ações entram no undo e recalculam a
  verificação. exclusões nunca apagam o achado do relatório exportado: elas
  são listadas com o comentário.
- **relatório exportável** (implementado): `exportar relatório` no rodapé da
  verificação grava `Dev/relatorio-verificacao.md` com cabeçalho do projeto,
  resumo das regras/severidades/exclusões, seções `esquema (ERC)`,
  `placa (DRC)` e `paridade` (contagem e cada achado com severidade, regra,
  coordenadas, rede e refs) e a lista de exclusões ativas com comentário.
- **ERC mínimo (fase 2)**: `ref_duplicada`, `pino_solto` (pino sem fio, sem
  rótulo e sem flag de não-conectar), `rotulo_solto`, `rede_sem_driver`
  (rede só com entradas/passivos), `conflito_de_driver` (duas saídas),
  `fio_solto` (extremidade sem conexão), `label_mesmo_nome` (informativo).
  regras e mensagens em voz baixa e com o item nomeado.
- **paridade (fase 2)**: componente no esquema sem pegada, pegada na placa sem
  componente (marcada como "extra", não erro se criada à mão), rede do pad
  diferente da rede do pino, valor/referência divergentes, pegada ausente.
  `paridade` roda junto do sync e sob demanda.
- **DRC atual vira DRC novo**: as regras atuais continuam com os mesmos ids;
  `ratsnest` vira `conexoes_abertas` (baseado em conectividade real, não em
  contagem de pads). clearance deixa de aproximar pad por círculo
  `max(w,h)/2` e usa retângulo girado/retângulo arredondado (distância exata
  seg–retângulo).
- **"corrigir"** (P1): para achados simples, um botão `corrigir` inline
  (ex.: largura abaixo do mínimo → aplicar o mínimo; trilha solta → apagar;
  pino sem fio → nada). sem agente; a edição é normal, undoável.

### 3.8 simulação (drawer do esquema)

- **derivada do esquema**, não redigitada. ao abrir (`F6`), o anima monta o
  `Circuit` a partir da netlist viva: redes viram nós (a rede do símbolo
  `GND`/rótulo `GND`/`terra` vira nó 0), `R`→`Resistor` (valor lido com
  sufixos `k`, `M`, `m`, `u`, `n`, `p`), `C`→`Capacitor`, `L`→`Indutor`,
  `fonte`→`Fonte`; `D`, `LED`, `Q`, `cristal`, `CI`, `conector` aparecem
  listados como **não suportados pelo solver linear**, com o botão
  «exportar .cir» (o `.cir` já inclui D/Q etc. para ngspice/LTspice).
- **modos**: `dc`, `transiente`, `varredura` (o mesmo `SimMode` atual), com os
  campos certos à vista (dt/passos; peça, de, até, passo). o botão `rodar`
  executa em thread se demorar; resultado é tabela + **gráfico de linhas**
  (egui painter, eixo x tempo/valor varrido, uma linha por nó; para DC só a
  tabela de tensões/correntes/potências).
- **erros com causa e saída**: "não há fonte no esquema"; "nenhuma rede ligada
  ao terra (GND): ponha um símbolo terra ou um rótulo GND"; "matriz singular —
  verifique fonte em curto ou nó sem referência"; "valor inválido em R2:
  «10k?»".
- **modo avançado** (dobra «avançado»): a tabela manual de `Circuit` e o
  importar `.cir` de hoje continuam, para circuitos que não existem no
  esquema; ao editar manualmente, aparece um aviso «circuito manual — não
  acompanha o esquema» com botão «voltar ao esquema». `Dev/circuito.json`
  permanece (compatível) e passa a guardar também o modo avançado e os
  últimos parâmetros.
- **sem** simulação de placa (parasitários/térmica/EMC/PI) na fase 2; P1.

### 3.9 fabricação (folha)

```text
┌ fabricação ─────────────────────────────────────────────────────────────────┐
│ placa 100×80 mm · 2 camadas · 63 pegadas · 247 pads                        │
│ pré-voo:  ✓ DRC 0 erros   ✓ 0 conexões abertas   ✓ contorno fechado        │
│ saída:    Dev/fabricacao/placa/                                            │
│ ☑ F.Cu.gbr   ☑ B.Cu.gbr   ☑ F.Mask.gbr   ☑ B.Mask.gbr   ☑ Edge.Cuts.gbr   │
│ ☑ furos.drl (Excellon)   ☑ placa.kicad_pcb   ☑ placa.svg                   │
│ ☑ bom.csv    ☑ posicao.csv    ☐ F.Silkscreen.gbr   ☐ B.Silkscreen.gbr      │
│ [exportar tudo]                                                            │
└────────────────────────────────────────────────────────────────────────────┘
depois:  ✓ exportado · 11 arquivos · 0 erros        [abrir pasta] [revelar]
```

- abre por `fabricar…` na barra (ou `⌘K › fabricar`), com a placa no fundo;
  `Esc` fecha. **é uma folha de revisão e saída, não um palco.**
- **pré-voo**: estado atual do DRC (auto), conexões abertas, contorno
  fechado, pads fora da placa, nomes de arquivo. se algo falha, a linha diz
  o quê e `ver problemas` leva ao painel; `exportar tudo` continua disponível
  como ação secundária («exportar mesmo assim») com aviso no `manifest.json`.
- **saídas**: Gerber X2 com `%TF.GenerationSoftware`, `%TF.FileFunction`,
  `%TF.FilePolarity` e atributos de pad/rede; camadas F.Cu, B.Cu, F.Mask,
  B.Mask, **F.SilkS/B.SilkS** (contorno simplificado da pegada + marca de pin-1,
  0,15 mm; ver 7.10) e Edge.Cuts;
  Excellon `.drl` com furos de vias e pads PTH; `.kicad_pcb` no formato KiCad
  10; `.svg`; `bom.csv` (referência, valor, pegada, lado, quantidade);
  `posicao.csv` (ref, x, y, rotação, lado) para pick-and-place;
  `manifest.json` (arquivos, sha256, data, resumo DRC, contagens);
  `FABRICACAO.md` (o mesmo em prosa, legível no cofre).
- **destino**: `Dev/fabricacao/<slug>/` (slug do nome da placa), nunca
  sobrescreve a origem importada; export sucessivo substitui só os arquivos
  gerados após gravar num temporário e renomear. a folha mostra o caminho e
  o `done_row` tem `abrir pasta` (revela no Finder/Explorer) e `revelar`.
- **individual**: o menu `arquivo › exportar` mantém atalhos para um arquivo
  só (KiCad, Gerber, SVG, `.cir`), mas gravam no mesmo destino e avisam o
  caminho.
- **iBOM HTML offline** (`arquivo › exportar iBOM HTML`, `⌘K › exportar iBOM
  HTML` ou botão `iBOM HTML` na folha de fabricação): grava
  `Dev/fabricacao/<slug>/ibom.html`, um arquivo único sem rede externa com
  BOM agrupada (valor, pegada, qtd, referências), tabela de montagem com
  frente/verso, posição/rotação, busca, filtro de lado, "ocultar soldados" e
  caixas de soldado que persistem em `localStorage` e partem de
  `Dev/montagem.json`. o HTML/CSS/JS é inline; nomes/valores são escapados.
- **visualizador Gerber** (`arquivo › visualizador Gerber…`, `⌘K ›
  visualizador Gerber` ou `ver Gerbers` depois de exportar): abre uma janela
  sobre o palco com as sete camadas Gerber (F.Cu, B.Cu, F.Mask, B.Mask,
  F.SilkS, B.SilkS, Edge.Cuts) e `furos.drl` do pacote em
  `Dev/fabricacao/<slug>/`; chips ligam/desligam camada e furos, arraste faz
  pan, roda faz zoom (a 1:1 no enquadramento inicial), `Esc` fecha e
  `recarregar do disco` relê os arquivos. abaixo do desenho, a **conferência
  independente** (`eda/gerber.rs`): refaz o cobre a partir dos flashes,
  traços e furos dos Gerbers e compara com pads/redes/vias da placa; mostra
  `✓ OK`, `✕ PROBLEMAS` ou `? INCONCLUSIVO` com contagem de flashes, traços,
  pads com flash, furos esperados/encontrados, abertas, curtos, pads sem
  flash, avisos (ex.: `LPC` clear, macro/arco aproximado, `.drl` ausente) e
  notas. a pasta precisa existir (exporte fabricação antes); se faltar, a
  janela explica. a checagem é geométrica e conservadora: regiões `G36/G37`
  não entram na conectividade, arcos/macros são aproximados e o resultado é
  `inconclusivo` quando há avisos sem falha dura — não é prova formal.

### 3.10 montagem (e 3D)

```text
[esquema] [placa] [montagem]                             [biblioteca B] [✓ 0 e · 0 a] [fabricar…]
┌ rail ┐┌──────────────── placa · frente ──────────────────────┐┌ montagem ────────────────────────┐
│  ▸   ││                                                      ││ frente 12/24  ▓▓▓▓▓▓▓▓░░░░░░░░░░  │
│      ││        ▣ R1 (destacado)      C3                       ││ verso   0/8   ░░░░░░░░░░░░░░░░░░  │
│      ││                                                      ││ busca: [                    ]    │
│      ││                                                      ││ ▸ R1   10k   0805   [✓]          │
│      ││                                                      ││   C3   100n  0603   [ ]          │
│      ││                                                      ││   U1   ATmega DIP-8 [ ]          │
└──────┘└──────────────────────────────────────────────────────────┘└──────────────────────────────────┘
```

- **palco `montagem`**: a placa em 2D (frente/verso), sem edição; a lista
  agrupa por lado e ordena por referência ou posição; busca por ref/valor;
  `↑`/`↓` percorre, `Enter`/clique enquadra e destaca a pegada no canvas,
  `Espaço` marca/desmarca **soldado**. o progresso usa `kit::progress`
  («12 de 24 soldados · frente 12/12 · verso 0/8»), e o estado persiste em
  `Dev/montagem.json` por referência (referências que sumirem do projeto são
  descartadas; `reiniciar montagem` com confirmação de um clique).
- **3D** (`P1`, implementado): o chip `3d` ao lado de `2d` alterna o palco
  para um viewport isométrico em egui: placa extrudada (1,6 mm), contorno
  poligonal, trilhas de F.Cu, pads nas duas faces, vias com furo e caixas de
  pegada por altura aproximada (frente sobe, verso desce; soldadas em verde,
  selecionada em destaque, referência e `✓`). arraste com o botão esquerdo
  orbita (`yaw`/`pitch`), roda faz zoom, botão do meio faz pan, `F` reenquadra
  (também volta `yaw`/`pitch` ao padrão). a escolha 2d/3d e os ângulos
  persistem em `Dev/preferencias-pcb.json`; `TECHNE_PCB_3D=1` abre em 3D.
  sem STEP/GLB nem modelos de componente; render com materiais fica fora do
  escopo.

### 3.11 fluxo principal passo a passo e contagem de ações

**da placa vazia à obra pronta (proposto):**

1. **abrir/criar**: no dev, a área Techne EDA (`pcb`) já abre o projeto do cofre. `⌘K` →
   `novo projeto` (ou menu `arquivo › novo…`) abre uma folha: nome, tamanho
   (padrão 100×80 mm), `criar` (`Enter`). o projeto anterior é copiado para
   `Dev/backups/<data>-<slug>/` antes de qualquer substituição. 2 ações +
   digitação.
2. **esquema**: `A` abre a biblioteca; digita `fonte`, `↓`, `Enter` arma,
   clique coloca; repete com `R`, `C`, `terra` (os recentes poupam a busca);
   `W` e dois cliques por fio (45°); `L` e clique para rótulo; `R`/`Del`
   conforme precisa. a netlist se atualiza sozinha em `redes`.
3. **verificar cedo**: o chip de verificação já mostra a contagem; `⌥C`
   abre, clique num achado leva a ele (0 ação extra se você já está vendo o
   chip).
4. **atualizar placa**: `F8` (ou clique no primário) abre a revisão: «4
   pegadas novas · 0 alteradas · 0 removidas · 4 sem pegada (genérica)»;
   em cada linha sem pegada, `escolher` abre o seletor; `Enter` aplica. a
   placa abre já com a seleção de antes preservada. 2 ações (abrir + aplicar).
5. **arrumar e rotear**: no palco `placa`, arrasta as pegadas; `X`, clique no
   pad de origem, vértices, `V` para trocar de camada, clique no pad de
   destino; o readout mostra rede/comprimento/largura e o clearance; ao
   soltar o DRC revalida em idle. cada rota é 1 passo de undo.
6. **verificação**: o chip mostra `0 e · 0 a` quando limpo; se houver
   achado, `⌥C`, clique no achado, corrigir, DRC revalida sozinho. 1–2 ações
   por problema.
7. **simular**: `F6` abre o drawer no esquema com o circuito derivado; escolhe
   `dc`/`transiente`/`varredura` (1), `rodar` (1). 2 ações.
8. **fabricar**: `fabricar…` (1), confere o pré-voo, `exportar tudo` (1);
   `done_row` oferece `abrir pasta`. 2 ações.
9. **montar**: palco `montagem` (1), `↑/↓` + `Espaço` por componente; a
   barra de progresso mostra o que falta. 1 + 2 por componente.
10. **enviar para obra** (herdado): o cabeçalho já tem o botão.

**contagem comparada** (ações; digitação não contada):

| fluxo | antes | depois | como o ganho aparece |
| --- | ---: | ---: | --- |
| novo projeto | inexistente (9+ para limpar a demo) | 2 | folha de novo com backup e Enter |
| inserir símbolo e posicionar | 4 (2 trocas de aba) | 3 (A, item, clique) — ou 2 com recente | fantasma armado direto no canvas |
| símbolo fora dos 6 | 3 + menu escondido | 3 (A, busca, Enter + clique) | biblioteca com busca no canvas |
| fio de 2 pontos | 4 (rail, 2 cliques, direito) | 3 (W, 2 cliques; termina no pino) | ferramenta por atalho, ímã no pino |
| rótulo | 1 + digitação, imóvel | 2 (L, clique) + digitação | rótulo nasce onde clicou e é editável |
| biblioteca→placa | 3 + sync apaga | 3 (A, item, clique) | pegada entra vinculada e sobrevive ao sync |
| rotear 2 pontos | 3–4 + salvar incerto | 3 (X, 2 cliques; termina no pad) | net/camada herdados, salva e valida |
| via no meio da rota | trocar ferramenta + 2 cliques | 1 tecla (V) | via + troca de camada sem sair da rota |
| editar propriedade | edição sem undo/save/DRC | edição + Enter | undo, autosave e DRC em idle |
| DRC → chegar ao problema | rodar + caçar a olho (≥ 3) | 2 (chip, achado) | âncora e marcador |
| simular o esquema | redigitar o circuito | 2 (F6, rodar) | circuito derivado da netlist |
| exportar fabricação | 8 (4 arquivos, sem furo/máscara/BOM) | 2 | folha com pré-voo e pacote completo |
| montagem | inexistente | 1 + 2 por peça | palco com progresso persistido |

### 3.12 mapa de atalhos

todos os atalhos sem modificador são desligados quando há texto focado,
popup, folha, diálogo ou composição de IME. `1`..`5` continuam sendo os
estúdios do techne (por isso camadas usam `PgUp`/`PgDn`).

| tecla | onde | ação |
| --- | --- | --- |
| `⌘K` ou `⌘P` | Techne EDA | busca unificada (comandos, peças, redes, achados, menus) |
| `⌘Z` / `⇧⌘Z` | Techne EDA | desfazer / refazer unificado (esquema, placa, biblioteca, simulação) |
| `⌘S` | Techne EDA | salvar agora (o autosave já grava; isto força e confirma) |
| `⌘0` ou `F` | Techne EDA | enquadrar tudo; `⇧F` enquadra a seleção |
| `Esc` | Techne EDA | cancela ferramenta/gesto; segunda vez limpa a seleção |
| `⌘Enter` | folhas | aplicar/confirmar (revisão de sync, importar, exportar) |
| `E` | Techne EDA | foca o inspetor em `objeto` |
| `⌥C` | Techne EDA | mostra/esconde o inspetor em `verificação` |
| `B` | Techne EDA | abre/fecha a biblioteca (consulta) |
| `A` | esquema/placa | abre a biblioteca para adicionar (arma colocação) |
| `F6` | esquema | abre/fecha o drawer de simulação |
| `F8` | Techne EDA | atualizar placa a partir do esquema (abre a revisão) |
| `W` | esquema | fio |
| `L` | esquema | rótulo |
| `X` | placa | trilha |
| `V` | placa | via (durante a rota: via + troca de camada) |
| `PgUp` / `PgDn` | placa | camada ativa B.Cu / F.Cu |
| `R` | esquema/placa | girar seleção 90° |
| `Del` / `Backspace` | esquema/placa | apagar seleção (em rota: apaga último vértice) |
| `↑`/`↓`, `Enter` | listas, busca, montagem | navegar, abrir, ir ao problema |
| `Espaço` | montagem / canvas | marcar soldado / pan com arraste |
| roda / arraste do meio | canvas | zoom no ponteiro / pan |

### 3.13 busca unificada (`⌘K`)

- abre centralizada no topo (mesma janela da paleta atual do dev, 540 px),
  campo focado, `Esc` fecha e devolve o foco ao canvas.
- **consulta vazia**: até 5 comandos fixados pelo palco (esquema: `adicionar
  símbolo`, `fio`, `rótulo`, `atualizar placa`, `verificar`; placa: `trilha`,
  `via`, `atualizar do esquema`, `verificar`, `fabricar`), depois recentes
  (≤3) e «mais N — digite para filtrar». nada de lista infinita.
- **prefixos** (uma linha de dica discreta no rodapé da paleta):
  `>` comandos · `@` componentes/pegadas (ref, valor, pegada) · `#` redes ·
  `!` problemas do relatório atual · `/` itens de menu.
- **sem prefixo**: ranqueia por correspondência exata de referência/rede,
  depois prefixo, depois substring sem caixa/acento; comandos e peças juntos,
  agrupados por tipo. cada linha mostra ícone, título, detalhe curto e o
  atalho quando houver.
- **ação**: componente → troca para o palco onde ele vive (esquema ou placa),
  seleciona e enquadra; rede → destaca em ambos; problema → abre
  `verificação`, seleciona o achado e vai ao lugar; comando → executa.
- **nada encontrado**: «nada para "xyz" — tente `@R1`, `#GND`, `!curto` ou
  `>fabricar`».
- a paleta do IDE (`codigo`) continua com o comportamento atual; a do Techne EDA
  entra no mesmo componente de janela e nos testes de teclado.

### 3.14 estados vazios, erros e mensagens

| situação | onde | o que aparece | saída |
| --- | --- | --- | --- |
| nenhum projeto/placa | canvas | «nenhuma placa ainda · comece por um símbolo ou importe um `.kicad_pcb`» | `[novo]` `[importar…]` |
| esquema vazio | canvas | «o esquema está vazio · `A` coloca um símbolo · `⌘K` busca» | foco na dica, sem ensinouca |
| placa vazia | canvas | «a placa ainda não tem pegadas · `F8` atualiza a partir do esquema» | ação `atualizar placa` |
| componente sem pegada | `objeto` + revisão | «R3 sem pegada — será criada uma genérica de 2 pads» | `[escolher pegada…]` |
| placa desatualizada | barra | primário `atualizar placa · 2 mudanças` | abre revisão |
| sync com remoções | folha de revisão | lista «removidas (1): C4» em vermelho + «3 pegadas fora do esquema serão mantidas» | `Enter` aplica / `Esc` cancela |
| verificação limpa | chip + painel | `✓ 0 erros · 0 avisos` · «nenhum problema · 11 regras verificadas» | — |
| verificação velha | chip + painel | «desatualizado · editado após a última verificação» (âmbar) | `[rodar ↻]` |
| verificação parcial | painel | «relatório parcial: zonas importadas não são verificadas» | — |
| verificação falhou | painel | «não consegui verificar: <motivo>» | `[tentar de novo]` |
| DRC: item fora da placa | linha | «C1.2 fora da placa (x 102,4 > 100,0 mm)» | `[ir para o problema]` |
| DRC: clearance | linha | «R1.1 × trilha 3: 0,12 mm < 0,20 mm (F.Cu)» | `[ir para o problema]` |
| simulação sem fonte | drawer | «não há fonte no esquema — `A` › fonte» | `[abrir biblioteca]` |
| simulação sem terra | drawer | «nenhuma rede ligada ao GND — ponha um símbolo terra ou rótulo GND» | — |
| simulação com peça não linear | drawer | «D1 (diodo) não entra no solver linear — exporte `.cir` para ngspice» | `[exportar .cir]` |
| simulação matriz singular | drawer | «matriz singular: verifique fonte em curto ou nó sem referência» | — |
| fabricação com pendências | folha | «pré-voo: 2 erros de DRC · 1 conexão aberta» | `[ver problemas]` ou `[exportar mesmo assim]` |
| fabricação pronta | folha | `✓ exportado · 11 arquivos · 0 erros` | `[abrir pasta]` `[revelar]` |
| importação KiCad | folha + aviso | «importado: 63 pegadas, 247 pads, 370 trilhas, 6 vias, 111 redes · preservado: 1 zona, 12 textos» | `[detalhes]` |
| importação falhou | folha | «`placa.kicad_pcb:42`: esperava `)`, veio `pad`» | `[escolher outro arquivo]` |
| autosave falhou | aviso | «não consegui salvar a placa: permissão negada — ⌘S tenta de novo» | `[tentar de novo]` |
| arquivo mudou fora do app (P1) | aviso | «`Dev/placa.json` mudou no disco» | `[recarregar]` `[manter o meu]` |

regras de redação: causa concreta + objeto nomeado + uma ação que resolve;
sem "erro inesperado" sem contexto; erros de campo ficam inline no inspetor e
não fecham o painel; odeia-se confirmar o que é reversível.

### 3.15 revisar antes de aplicar

| operação | o que a folha mostra | ações |
| --- | --- | --- |
| `atualizar placa` (esquema→placa) | novas, alteradas (valor/pegada/rotação/rede), removidas; pegadas só da placa «mantidas»; componentes sem pegada; se nada mudou, não abre folha, só um aviso de 2 s | `Enter` aplica, `Esc` cancela |
| `importar .kicad_pcb` / `.tpcb` | arquivo, contagens lidas, cobertura (preservado / não suportado), aviso de que o projeto atual vai para `Dev/backups/…` | `Enter` importa, `Esc` cancela |
| `novo projeto` | nome, tamanho, o que será arquivado | `Enter` cria, `Esc` cancela |
| `limpar trilhas e vias`, `limpar fios` | contagem do que sai; o backup está no undo | `Enter` limpa, `Esc` cancela; (é reversível — pode ser só um clique com undo; a folha vale se a ação for grande) |
| exclusão de pegada | não pede confirmação (undo); avisa no sync se o esquema ainda tem o componente | — |

o motor do sync nunca apaga pegadas "fora do esquema" automaticamente sem
estarem listadas; pegadas da biblioteca/criadas à mão recebem `origem:
"placa"` e são preservadas.

### 3.16 undo, autosave e persistência

- **um snapshot do documento PCB** (`Schematic` + `Pcb` + atribuições e,
  opcionalmente, biblioteca) por passo; pilhas de 128; rótulo do passo no feed
  do histórico unificado («mover R1», «rotear GND», «editar largura de
  trilha», «atualizar placa (2)», «apagar via»). gestos contínuos (arrastar,
  rota) viram **um** passo ao soltar; campos confirmam ao sair/Enter.
- **autosave** com debounce de 300 ms depois do passo aplicado, gravando só
  os arquivos alterados com `write_atomic`; durante arrasto nada é gravado.
  o indicador na barra do projeto mostra `salvo · hh:mm` / `salvando…` /
  erro clicável. `⌘S` força a gravação e mostra confirmação curta.
- **desempenho**: netlist e DRC com cache por revisão (um contador de
  revisão incremental no documento); DRC com índice espacial (grade 2 mm ou
  sweep) para clearances; simulação em thread quando passar de 100 ms;
  `Esc` cancela a verificação/simulação em andamento. isso evita o
  recálculo por quadro atual e torna placa importada grande utilizável.
- **formato**: os arquivos atuais mantêm nome e forma; campos novos entram
  com `#[serde(default)]`; campos desconhecidos são preservados por
  `#[serde(flatten)] extra` no documento e nos objetos (ver seção 5). um
  campo `versao` opcional facilita migrações futuras; sem migração
  destrutiva — arquivo antigo abre como está.
- **novo/importar** arquiva os arquivos PCB atuais em
  `Dev/backups/<AAAAMMDD-HHMMSS>-pcb/` (esquema, placa, biblioteca, regras,
  circuito, montagem) antes de escrever; o backup é mencionado na folha e na
  mensagem de sucesso; não apaga backups antigos automaticamente (P1 limpeza
  com aviso).

### 3.17 consistência visual com o anima

- **cromo**: papel/nanquim/azul; títulos de painel em versalete pequeno
  (`panel_head`), seções em minúsculas, fios de cabelo, a mesma barra de
  status monoespaçada, os mesmos `kit::*` (alvos ≥ 28–32 px, foco visível).
- **canvas da placa**: verde escuro atual `#0f3d2e`, cobre F.Cu `#c9a227`,
  cobre B.Cu `#6090d0`, seda `#d9d4c5`, contorno em tinta clara; seleção em
  `p.accent_strong`; erro em `p.error`; aviso em âmbar; marcador de achado =
  anel fino + linha curta, temporário, some ao próximo clique. nada de
  gradiente, brilho ou emoji.
- **nomes**: os mesmos objetos e rótulos em UI, arquivos, mensagens e docs
  (KiCad: `F.Cu`, `B.Cu`, `F.SilkS`, `Edge.Cuts`, `pad`, `rede`, `pegada`,
  `trilha`, `via`, `DRC`, `ERC`).
- **um primário por tela**, já descrito em 3.3; ações destrutivas nunca
  ficam coladas ao primário; `apagar` no menu/rail e `Del`.
- **movimento**: zero animação para troca de ferramenta/seleção/zoom;
  drawer e folhas aparecem com fade curto; `reduced motion` desliga. o
  marcador de achado não pulsa.
- **acessibilidade**: todos os controles têm nome acessível e tooltip com o
  atalho; o foco volta ao gatilho ao fechar folha/drawer; listas aceitam
  setas; o canvas tem uma lista equivalente (`redes`, `montagem`,
  `verificação`) para tudo que é acionável por ponteiro.

## 4. lacunas, backlog e riscos

### 4.1 lacunas frente às referências

| capacidade | anima hoje | Backplane | OpenPE | Kelvin | KiCad | prioridade |
| --- | --- | --- | --- | --- | --- | --- |
| esquema com biblioteca, fios, rótulos, netlist | sim (básico) | sim (KiCad) | sim | sim | sim | base |
| hierarquia/folhas, barramentos | não | sim | sim | sim | sim | P2 |
| pegada atribuída ao símbolo | não | sim | sim | sim | sim | **P0** |
| undo unificado esquema+placa | não (só placa) | undo do KiCad por ator + git | projeto inteiro (60) | undo do motor | undo por editor | **P0** |
| autosave/salvamento atômico | só ações/saída | hub + git | sim (snapshots) | sim | save explícito | **P0** |
| conectividade real (ratsnest por ilhas) | não | sim (KiCad) | sim | sim | sim | **P0** |
| roteamento 45° + via/troca de camada + DRC ao vivo | reto, sem DRC | KiCad embutido | Walk Around + Shove | push-and-shove + HUD | shove/walkaround + tuning | **P0** (45°+via+clearance) |
| zonas/preenchimento | não (import ignorado) | sim | sim | sim | sim | P1 |
| par diferencial/ajuste de comprimento | não | sim (KiCad) | não (só regra) | sim | sim | P2 |
| ERC | não | sim (KiCad + review) | sim | sim | sim | **P0** (básico) |
| DRC expansível + severidade/exclusão | severidade por regra + âncora; exclusões ainda não | sim + 2ª opinião stock | read-only com severidade | sim + exclusões | completo | **P0** (âncora + conectividade) / P1 exclusões |
| paridade esquema↔placa | não | via DRC | sincronização | Parity tab | DRC parity | **P0** |
| achado → ir ao problema | não | sim | sim | sim | sim (markers) | **P0** |
| cross-probe/destaque de rede | não | sim (bi-direcional) | cross-mode highlight | split + Link Selection | sim (PCB↔SCH) | **P0** |
| busca unificada ⌘K | só IDE | paleta + referências | Find + choosers | ⌘K com prefixos | Find / filtros | **P0** |
| simulação ligada ao esquema | não (circuito paralelo) | via KiCad/ngspice | sim (SPICE/Pulsim) | Simulator ngspice | ngspice | **P0** (linear, derivado) |
| análise térmica/EMC/PI/parasitária | não | não (só review fab) | sim (plugins) | X-ray DC + SPICE | não (externo) | P2 |
| fabricação completa (Gerber X2, Excellon, máscara, BOM, CPL) | não (só 2 Gerbers) | via KiCad + revisão | sim | sim + Fab Bundle | sim | **P0** (pacote base) |
| pré-voo/DFM | não | sim (fab review) | verifica conservador | Fab Bundle pass/warn/FAIL | DRC + fabricante | **P0** (pré-voo simples) |
| importar KiCad sem perder dados | parcial e silencioso | nativo (KiCad) | nativo com bytes preservados | nativo | nativo | **P0** (placa + cobertura) / P1 (esquema) |
| montagem/solda | sim (lista 2D + progresso persistido) | não | Assembly (3D) | Assembly mode + iBOM | não | **P0** (lista 2D) |
| 3D/STEP | isométrico simples (sem STEP/GLB) | sim (3D próprio/embutido) | sim | sim | sim | P1 (isométrico simples, feito) / P2 (STEP) |
| Gerber viewer / verificação Gerber-vs-netlist | viewer próprio + conferência geométrica independente (sem Lean) | sim (kernel formal) | não (só exporta) | sim (GerbView) | sim (GerbView) | P1 (viewer, feito) / P2 (isomorfismo formal) |
| agente/revisão antes de aplicar | não | sim (coedição + review) | sim (Review/Apply) | sim (Review/Auto/Trusted) | — | P1 (gancho; sem agente novo) |
| histórico de versões/git | não (histórico unificado de undo) | sim (git/checkpoint) | sim (git local) | opcional | não | P1 |

### 4.2 backlog priorizado

**P0 — essencial (fase 2).** em oito etapas pequenas, cada uma compila, passa
nos testes existentes e acrescenta os seus. a ordem foi escolhida para que o
fluxo ponta a ponta feche o mais cedo possível (etapas 1–5 já dão
esquema→placa→DRC/ERC→simulação; 6–7 fecham fabricação e montagem).

| etapa | entrega | critérios de aceite / testes |
| --- | --- | --- |
| **1. fundação** | documento PCB com revisão; undo unificado (esquema+placa+biblioteca) com rótulos no feed; autosave 300 ms atômico; `⌘S`; indicador `salvo/salvando/erro`; backup de projeto antes de novo/importar (`Dev/backups/`); barra do projeto + palcos `esquema|placa|montagem`; inspetor com abas; drawers; rail/status; atalhos e `⌘K`; esquema de dados `versao` + `extra` preservado; caches por revisão | testes: undo atravessa esquema→placa; autosave grava e reabre; backup existe e contém os arquivos anteriores; arquivo antigo (fixture atual) abre sem mudança; `⌘Z` em cada palco; paleta acha comando/peça/rede; nenhum atalho com texto focado; `⌘K`/`⌘P` |
| **2. biblioteca e esquema** | biblioteca em drawer com busca, recentes e colocação por fantasma; `Comp.footprint` + seletor; pegadas embutidas/de projeto com pads reais; sync preserva pegadas da placa e mostra revisão; esquema: atalhos `W/A/L/R/Del`, caixa de seleção, fio 45°/reto com ímã e junção, rótulos por nome, rótulo editável/arrastável, refs sem colisão, `redes` clicável com destaque, cross-probe seleção | testes: rótulos de mesmo nome unem rede (esquema e placa concordam); fio em segmentos mantém JSON compatível; ref livre após apagar; sync com pegada atribuída mapeia pads por número; pegada só da placa é preservada e listada; undo/save em cada edição; selo de "sem pegada" |
| **3. conectividade e placa** | grafo de conectividade (pads/trilhas/vias); ratsnest real; regra `conexoes_abertas`; destaque de rede; câmera pan/zoom no ponteiro/fit; seleção por caixa e clique repetido no candidato; editar câmera e tamanho da placa; rota 45° com via (`V`) e troca de camada, readout ao vivo (rede, camada, largura, comprimento, clearance), bloqueio de segmento em conflito, rota = 1 undo; faixa de parâmetros persistida; propriedades com undo+save+DRC; rotação de pegada gira pads no desenho/DRC/export; `Del` para trilha/via/pegada; `show_grid` separado de `Edge.Cuts` | testes: rede roteada zera airwires e não acusa `conexoes_abertas`; rota parcial mostra só ilhas restantes; via muda camada e conecta; undo da rota remove tudo; editar largura desfaz/salva/recalcula; pegada girada exporta `(at … rot)` e pads girados; zoom mantém ponto sob cursor; sem regressão dos testes de DRC atuais |
| **4. verificação** | painel `verificação` com abas `esquema (ERC)` / `placa (DRC)` / `paridade`; achados com âncora, severidade, grupo, filtro e busca; estado `não verificado/verificando/limpo/desatualizado/parcial/falhou`; idle re-check; clique seleciona/enquadra/marca; ERC mínimo; paridade; regras com severidade e novos limites em `drc-regras.json`; DRC de clearance com retângulos girados e índice espacial (sem aproximar pad por círculo) | testes de cada regra (positivo e negativo); clique no achado seleciona o item certo; edição deixa `desatualizado`; regras persistem e migram campos novos com default; placa de exemplo `pic_programmer` roda DRC sem travar e reporta cobertura (zonas não verificadas); sem falso "limpo" |
| **5. simulação** | drawer no esquema derivado da netlist (R/C/L/V→Part, GND→nó 0, sufixos de engenharia, valores inválidos apontados); lista de não suportados + exportar `.cir`; modos dc/transiente/varredura; gráfico de linhas + tabela; erros com causa; modo avançado manual com `Dev/circuito.json` preservado; thread se >100 ms | testes: divisor do esquema demo dá 6,0 V / 3,0 V etc. (segundo os valores); erro sem fonte/sem terra/singular; não suportado listado; modo manual continua igual; `Dev/circuito.json` antigo carrega |
| **6. fabricação e KiCad** | folha de fabricação com pré-voo e `exportar tudo` para `Dev/fabricacao/<slug>/`; Gerber X2 (F.Cu, B.Cu, F.Mask, B.Mask, Edge.Cuts, silk quando houver) + Excellon + `.kicad_pcb` versão 20260206 + SVG + `bom.csv` + `posicao.csv` + `manifest.json` + `FABRICACAO.md`; import `.kicad_pcb` robusto (contorno por `gr_line/rect/arc/poly`, pads/props/rotação/lado, trilhas/vias/redes) com cópia da origem, nós preservados (`zonas`, gráficos, textos, dimensões, setup) e relatório de cobertura; export KiCad 10 válido com rotação de pad/camadas certas/escapes; menu individual mantido | testes: importa fixture real KiCad 10 e confere contagens/contorno/rotas; roundtrip `from(to(pcb))` preserva pegadas/pads/trilhas/vias/redes/rotação; nós preservados voltam no export; Gerber contém X2/atributos e cancela o que não suporta (não omite em silêncio); drill = furos de vias + PTH; manifest com sha256; folha mostra pré-voo e `done_row`; SVGs com texto escapado e vias; opcionalmente `kicad-cli pcb drc` no corpus |
| **7. montagem** | palco `montagem` com placa 2D, lista frente/verso, busca, destaque/seleção cruzada, `Espaço` marca soldado, progresso `kit::progress`, `Dev/montagem.json`, `reiniciar montagem`; 3D isométrico simples fica para P1 | testes: marcar persiste e reabre; refs que somem são descartadas; progresso soma certo; clique na lista seleciona a pegada; funciona com placa importada |
| **8. documentação e QA** | atualizar `docs/ESTUDIOS.md` (Techne EDA × KiCad), `docs/FORMATOS.md`, `docs/UX.md`, `docs/COMPATIBILIDADE.md`, `README.md`; este `PCB.md` vira manual (formatos, limites, atalhos); capturas de tela das telas principais; script de corpus com licenças e instruções; `make test`, `make check` | `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` verdes; nenhum teste antigo removido/ajustado para passar sem justificativa; docs conferem com o código |

**P1 — desejável (depois do fluxo ponta a ponta).**

- importar `.kicad_sch` (símbolos genéricos a partir de `lib_symbols` embutidos,
  fios/rótulos/folhas) e exportar `.kicad_sch` simples (pendente);
  ~~`.kicad_sym`/`.kicad_mod` como biblioteca~~ — **feito de forma aproximada**
  (seção 7.7);
- ~~editor de pegada/símbolo no app~~ **parcial: feito** editor de pads
  (x/y/w/h/redondo) e de símbolo (glifo/valor/tags) salvando em
  `Dev/biblioteca.json` (seção 7.10); faltam contorno/silk, pinos próprios,
  pastas e remoção pela UI;
- zonas de cobre/preenchimento, arcos de trilha, contorno poligonal/arco,
  keepouts, furos de montagem, PTH/NPTH e pads ovais;
- classes de rede, larguras por classe, par diferencial, ajuste de comprimento,
  comprimento por rede na aba `redes` (leitura ao vivo já em P0);
- DRC: ~~furo-furo~~ **feito** (7.10), trilha-via/via-via/via-pad já em P0;
  faltam isolamento de cobre genérico, seda, pátio, regras por classe; ERC
  mais regras de driver/tipo de pino;
- ~~"corrigir" inline para achados simples~~ **feito** para largura de trilha,
  tamanho/furo de via e tamanho de pad (`DrcFix` + botão `corrigir`, 7.10);
  sugestões para os demais pendentes;
- ~~visualizador de Gerber no app e conferência independente Gerber+drill ×
  netlist do próprio esquema (sem Lean; checagem geométrica em Rust)~~ —
  **feito** (seção 7.5);
- ~~3D isométrico simples no palco `montagem`~~ — **feito** (seção 7.5);
  importar modelos `.step`/`.wrl` se houver demanda;
- ~~histórico de versões por snapshots e restauração~~ **feito** local em
  `Dev/historico/` (seção 7.10; falta integração git/checkpoints nomeados);
  ~~recarregar quando `Dev/*.json` mudar fora do app~~ — **feito** (seção
  7.9); modo revisão para o agente do IDE (propostas com preview/DRC
  delta/Aceitar/Rejeitar) pendente;
- multi-placa por projeto (`Dev/placas/<slug>/`); ~~projeto novo a partir de
  modelo (divisor, fonte, filtro RC)~~ **feito** (seção 7.10);
- ~~iBOM HTML offline~~ — **feito** (seção 7.8); BOM com MPN/fornecedor,
  preços/estoque; DXF; IPC-2581; pick-and-place por lado; painelização
  simples;
- análise DC de cobre (queda IR/potência) reaproveitando o grafo de
  conectividade e o solver linear; térmica/EMC/PI ficam para depois.

**P2 — fora de escopo (nesta fase, não prometer).**

- embutir/rodar KiCad, IPC, coedição, locks, servidores headless, "Buy/Order";
- >2 camadas de cobre, pilha de camadas/stackup gerenciado, HDI, blind/buried
  via, backdrill, impedância controlada de fabricante;
- paridade completa com regras DRC/ERC do KiCad; verificação formal (Lean) e
  benchmark de isomorfismo;
- SPICE não linear/ngspice embarcado, Pulsim, térmico FEM, EMC, integridade de
  potência, parasitários; autorouter; tuning diferencial/avançado;
- 3D com modelos STEP/FreeCAD/OpenCASCADE, explosão, render com materiais,
  Blender; editor mecânico;
- importadores Altium/Eagle/Allegro/P-CAD etc. (entram por KiCad/Gerber);
- catálogos/fornecedores online, plugins JS, múltiplos CLIs de agente,
  worktrees, nuvem/telefone;
- sistema de plugins.

**arquitetura de código sugerida para a fase 2.** não continuar engordando
`dev.rs` (5.360 linhas, ~1.900 só do Techne EDA). mover o Techne EDA para
`techne/src/studios/dev/pcb/` com `mod.rs` (estado, dispatch), `doc.rs`
(documento/revisão/undo/autosave), `lib.rs` (drawer), `schematic.rs`,
`board.rs`, `checks.rs`, `sim.rs`, `fab.rs`, `assembly.rs`, `palette.rs`;
`eda.rs` ganha submódulos puros (`connect`, `drc`, `erc`, `sync`, `kicad`,
`gerber`, `excellon`, `bom`, `outline`). o despacho em `dev.rs` continua
chamando `pcb::ui`, e os testes atuais de `dev.rs` seguem onde estão (ou
migram junto). `board_*` existentes podem ser absorvidos por `pcb/` mantendo
os nomes das funções públicas testadas.

### 4.3 riscos e mitigação

| risco | como cai |
| --- | --- |
| escopo grande demais (8 etapas) para uma rodada | cada etapa é entregável e testável sozinha; o fluxo ponta a ponta fecha já em 1–5 (esquema→placa→verificação→simulação) e 6–7 fecham fabricação/montagem; P1/P2 explícitos |
| perda de dados do usuário em mudança de formato | campos novos com `#[serde(default)]`, `extra` preservando o desconhecido, arquivo antigo como fixture de teste, backup antes de novo/importar, escrita atômica em tudo, `versao` só para migração aditiva |
| prometer compatibilidade KiCad demais | cobertura declarada no app e na doc; nunca chamar de "paridade"; validar com projetos reais e, quando houver `kicad-cli`, rodar DRC no arquivo exportado; o `.kicad_pcb` importado original nunca é sobrescrito |
| regressão nos outros estúdios / no IDE | o Techne EDA vive em módulo próprio; `dev.rs` só despacha; `palette_ui` do IDE intocada (a do Techne EDA é um componente separado); testes existentes verdes a cada etapa |
| egui imediato + undo por passo | snapshot no início do gesto e commit no fim; nunca `remember` durante arrasto; edições de campo só commitam em Enter/blur; `Esc` restaura o rascunho |
| placa grande travar (import de 63 pegadas/370 trilhas já é pequeno, mas 2.000+ itens pesa) | cache por revisão; índice espacial; verificação/simulação fora do quadro quando >100 ms com progresso e cancelamento; teste de desempenho com `pic_programmer` e uma placa sintética de 2.000 trilhas |
| corrupção de JSON por crash durante save | `write_atomic` (temp + sync + rename) já existe e é testado; manter em todo arquivo novo; autosave nunca durante gesto |
| licenças das referências | Backplane é MIT, OpenPE Apache-2.0, Kelvin GPL-3.0 e KiCad GPL-3.0. **nenhum código será copiado**; só ideias e padrões de interação, implementados de forma original em Rust/egui; a doc cita as fontes |
| âncoras de DRC erradas por rotação de pad/pegada | teste dedicado de âncora para pad girado, trilha, via e limite de placa; DRC geométrico com retângulo girado; nenhum centroide aproximado |
| autosave/estado "salvo" mentir | só marcar salvo depois do `rename` bem-sucedido; erro de gravação vira toast com `tentar de novo` e o indicador fica em `não salvou`; teste com pasta somente-leitura |
| simulação automática errar a topologia | derivar do mesmo `netlist()` do esquema (fonte única), testar GND por símbolo/rótulo, listar sempre as peças não suportadas e permitir modo manual; nunca fingir resultado |

## 5. compatibilidade de formatos

### 5.1 formatos próprios (fonte da verdade)

| arquivo | conteúdo | quem grava | regra de compatibilidade |
| --- | --- | --- | --- |
| `Dev/esquema.json` | `Schematic { comps, wires, labels }` em mm | editor, sync, autosave | arquivos atuais abrem; novos campos `Comp.footprint`, `Comp.origem`, `Wire` em segmentos, `Label.ancora` opcionais com default; `extra` preserva chaves desconhecidas |
| `Dev/placa.json` (ou `cfg.pcb`, ex.: `Dev/placas/<slug>.pcb.json`) | `Pcb { name, width, height, footprints, tracks, vias }` + `outline`, `preservado`, `origem` | editor, sync, autosave | idem: `Footprint.lado`, `Footprint.library_id`, `Footprint.origem`, `Pad.shape` (com `round` legado lido e mantido), `Track` reto; `preservado` guarda nós KiCad brutos |
| `Dev/biblioteca.json` | `UserLibrary { symbols, footprints }` | biblioteca | símbolos custom = nome + glifo + valor + tags; pegadas = pads (x,y,w,h,round; novos campos opcionais); entradas KiCad importadas ganham `fonte` e `id` |
| `Dev/drc-regras.json` | `DrcRules` (limites de DRC incl. `min_hole_clearance` + `severity` por regra + `exclusions: DrcExclusion[]` com comentário) | painel de regras/verificação | leitura parcial com default por campo (como hoje); campos novos (`severity`, `exclusions`, `min_hole_clearance`) não quebram arquivo antigo; `exclusions` só casa achados quando tem ao menos um critério |
| `Dev/historico/*.json` (novo) | `HistoryDoc { time, label, schematic, pcb, rules, montagem }` | autosave/edições | revisões automáticas (últimas 40, deduplicadas por conteúdo); restauração entra no undo; campos novos com default |
| `Dev/relatorio-verificacao.md` (novo) | relatório Markdown de ERC + DRC + paridade + regras + exclusões | botão `exportar relatório` | derivado; regravado a cada exportação; não é fonte de verdade |
| `Dev/circuito.json` / `Dev/circuito.cir` | `Circuit` manual / netlist SPICE | simulador avançado | preservado; o modo derivado do esquema não o sobrescreve sem ação do usuário |
| `Dev/esquema.cir`, `Dev/netlist.csv` | export SPICE/CSV do esquema | menus e simulação | iguais aos atuais |
| `Dev/esquema.tsch`, `Dev/placa.tpcb` | pacotes `techne/1` (`manifest.json` + `content.json`) | salvar como | **snapshot** do estado atual; não substitui o documento vivo; formato de pacote intocado |
| `Dev/preferencias-pcb.json` (novo) | largura de trilha/via, modo de canto, grade, camada ativa, abas do inspetor, recentes da biblioteca | UI | descartável; ausência = padrões |
| `Dev/montagem.json` (novo) | `{ "soldados": { "R1": true, ... }, "revisao": "..." }` | palco montagem | por referência; refs ausentes são ignoradas/limpas no load; “reiniciar” pede confirmação |
| `Dev/importadas/<slug>/…` (novo) | cópia somente-leitura do `.kicad_pcb` importado | importação | nunca sobrescrita pela exportação; `origem` na placa aponta o sha256 |
| `Dev/fabricacao/<slug>/` (novo) | Gerbers (Cu/Mask/Silk/Edge), `.drl`, `.kicad_pcb`, `.svg`, `bom.csv`, `posicao.csv`, `manifest.json`, `FABRICACAO.md`; opcional `ibom.html` | folha fabricação / menu | regravável; escrita atômica por arquivo; `manifest.json` registra sha256 e contagens; `ibom.html` é gerado sob demanda e não entra no manifest |
| `Dev/backups/<AAAAMMDD-HHMMSS>-pcb/` (novo) | cópia dos arquivos PCB antes de novo/importar | projeto | preserva dados; retenção manual/P1 |
| `.anima/techne/dev.json` | modo, workspace, caminhos, chaves antigas | dev | inalterado; `mode: "pcb"` continua |

### 5.2 mapa KiCad ↔ anima

**placa `.kicad_pcb`** (importação e exportação):

| conceito KiCad | anima | importação hoje | importação P0 | exportação atual | exportação P0 |
| --- | --- | --- | --- | --- | --- |
| `(kicad_pcb (version …))` | `Pcb` (`versao_kicad` guardada) | aceita só com `child_is`, ignora versão | lê 6+ até `20260206`; versão maior (ex.: KiCad 11 `20261217`) é **recusada com mensagem clara** (não ler errado rotação/frame); relatório de cobertura | `version 20240108`, `generator techne 8.0` | `version 20260206` (KiCad 10, antes de `20260616`), `generator "techne"`, `generator_version "10.0"` |
| `(layers …)` / setup / stackup | não modelado; `extra` | ignora | preserva bruto; lê o básico de 2 camadas | lista 2 cobre + 4 camadas com IDs errados (36 B.Mask/37 F.Mask…), sem `F.Fab` declarada | lista completa com IDs certos (36 B.SilkS, 37 F.SilkS, 38 B.Mask, 39 F.Mask, 44 Edge.Cuts), `setup` mínimo; `extra` do original re-emitido |
| contorno `Edge.Cuts` | `width`/`height` (retângulo); novo `outline` | só `gr_rect`; ignora `gr_line/arc/poly/circle` e cai em 100×80 | detecta `gr_line/rect/arc/poly/circle`; retângulo → `width/height`; não retangular → `outline` (P0: caixa + polígono/segmentos; arco aproximado, listado) | `gr_rect (start 0 0)(end w h)` | `gr_rect` para retângulo; `gr_line/gr_poly` para `outline` |
| `footprint` | `Footprint { reference, value, x, y, rotation, pads, … }` | lê `at`, `fp_text`, `property` Reference/Value, pads; ignora graphics, attr, modelo, lib_id, lado | + `library_id`, `lado` (F.Cu/B.Cu), `attr`, `origem`/uuid, `preservado` (silk/fab/courtyard/fp_text/texts/model) | `(footprint "techne:<ref>" (layer "F.Cu") (at x y rot))`, só `fp_text` ref/value; sem attr | `(footprint "<lib_id>" (layer "F.Cu"|"B.Cu") (at x y rot))`, `property "Reference"/"Value"`, `attr`, uuid estável, graphics preservados/omitidos declarados |
| `pad` | `Pad { number, net, x, y, w, h, round }` | lê número/net/at/size; tudo ret/redondo (`round=false` sempre); ignora rotação, tipo, camadas, drill, roundrect ratio | + `shape` (rect/roundrect/oval/circle), rotação, tipo SMD/THT, drill, camadas; formas compostas/custom → retângulo envolvente + aviso | `(pad "N" smd roundrect|circle (at px py 0) (size w h) (layers "F.Cu" "F.Paste" "F.Mask") (net id "nome"))`; **rotação 0 mesmo com pegada girada**, sem furo, sem escapar aspas | rotação absoluta `footprint.rotation + pad.rot`; `through_hole` com `(drill …)` e camadas `*.Cu *.Mask`; net por id/name; `roundrect_rratio`; strings escapadas |
| `segment`/`arc` de trilha | `Track { a, b, width, layer, net }` (reta); `arc` P1 | lê `segment`; só `B.Cu` vira Bottom; ignora `arc` | lê `segment` F.Cu/B.Cu; `arc` e trilhas em camadas internas vão para `preservado` (aproximação/lista na cobertura), não para o desenho | `(segment (start a)(end b)(width w)(layer "F.Cu"|"B.Cu")(net id))` | idem + uuid, net por id/name, preservados re-emitidos |
| `via` | `Via { x, y, size, drill, net }` | lê `at/size/drill/net`; ignora camadas | + through; blind/buried preservado/avisado | `(via (at x y)(size s)(drill d)(layers "F.Cu" "B.Cu")(net id))` | idem + uuid; `free`/blind fora do escopo |
| `net` | nome no pad/trilha | lê tabela `(net id "nome")` por id | idem + `<name>` | `(net 0 "")`… + `(net id "nome")` nos itens | igual, ordenado e estável |
| `zone` | não editável; `Pcb.preservado` | **ignora** (perde no export) | preserva S-expr bruto; desenha contorno tracejado; DRC marca cobertura "zonas não verificadas"; export re-emite | não exporta | re-emite o nó bruto quando a placa não foi reestruturada; avisa que o KiCad deve refazer o preenchimento |
| textos, dimensões, grupos, imagens, regras `.kicad_dru`, net classes | não modelado; `preservado` | ignora | preserva bruto e lista na cobertura; não editável | não exporta | re-emite bruto; sem edição no app |
| `uuid` de pegada/pad/segmento/via | não modelado | ignora | lido e guardado (`origem`/`uuid`); re-emitido estável para novos itens | inventa `techne-fp-1`/`techne-pad-2` (não são UUID) | UUIDv4 estável por item; preserva o do importado |
| `.kicad_pro` / `.kicad_dru` irmãos | não lidos | — | nunca sobrescritos; ficam no disco e são citados na cobertura (net classes/severidades/exclusões do KiCad não são aplicadas) | — | não gerados; o projeto importado mantém os seus |

**esquema**:

| conceito | anima | situação |
| --- | --- | --- |
| `.kicad_sch` (símbolos, fios, rótulos, folhas, `lib_symbols`) | 12 glifos + `Comp/Wire/Label`; netlist | **não há importação KiCad** na fase 2; export só SPICE/CSV. P1: importar `.kicad_sch` plano/hierárquico mapeando `lib_symbols` embutidos para símbolos genéricos (novo tipo de símbolo com polilinhas/pinos), fios/rótulos/junções; sem isso, a ponte é KiCad→netlist SPICE ou redesenhar no esquema |
| `.kicad_sym` / `.kicad_mod` | biblioteca do usuário | P1 (importar como símbolo/pegada da biblioteca do projeto) |
| `.kicad_pro` | `dev.json`/regras | não lido; o `.kicad_pro` ao lado do `.kicad_pcb` não é alterado; regras de DRC do KiCad ficam no arquivo original e na cobertura |

**fabricação e simulação**:

| saída | estado atual | P0 | observação |
| --- | --- | --- | --- |
| Gerber F.Cu / B.Cu | sim (RS-274X mínimo, 4.6 mm, sem X2, todos os pads/vias nas duas) | Gerber X2 com `%TF.FileFunction`/`%TF.GenerationSoftware`/`%TF.FilePolarity`, atributos `TO.P` por pad, só pads do lado certo, rotação de pad, máscaras de máscara | validar Aperture/coordenadas com um leitor Gerber/KiCad; escrever teste de geometria |
| F.Mask / B.Mask | não | sim (abertura de pad por lado, `%TF.FileFunction,Soldermask,Top/Bot`) | |
| Edge.Cuts | não | sim (retângulo/polígono) | |
| F.Silkscreen / B.Silkscreen | não | só se houver desenho de silk (refs em traço vetorial simples) e declarado; caso contrário omitir e listar | não prometer seda artística |
| furação | não | Excellon `.drl` (PTH/NPTH, furos de via e de pad THT), `manifest` com contagem | |
| `.kicad_pcb` | sim (KiCad 8 mínimo) | KiCad 10 com estrutura válida; original importado nunca sobrescrito | |
| `.svg` | sim (placa, pads, trilhas, refs) | escapar texto, incluir vias, rotação de pad, cores por camada | |
| BOM / posição | não | `bom.csv` (ref, valor, pegada, lado, qtd) e `posicao.csv` (ref, x, y, rotação, lado) | |
| SPICE | `.cir` do esquema (R/C/L/V/D/LED/Q + modelos mínimos) e do circuito manual | igual; simulador linear cobre R/C/L/V/I/controladas; D/Q/cristal só no `.cir` | |
| `.kicad_sch` | não | não (P1) | declarado |

### 5.3 política de preservação de dados

1. **origem intocada.** importar `.kicad_pcb` nunca modifica o arquivo
   original; uma cópia entra em `Dev/importadas/<slug>/` e o caminho/hash
   fica em `origem`.
2. **preservar o que não se edita.** nós S-expression desconhecidos são
   guardados como texto em `Pcb.preservado` (lista ordenada) e em
   `Footprint.preservado`/`Pad.preservado`; na exportação, os preservados de
   objetos que continuam existindo são re-emitidos como estavam. objeto
   editado perde só o preservado *daquele* objeto, e o `manifest.json` e o
   relatório de exportação dizem quais foram reescritos.
3. **cobertura falada.** todo import/export devolve `{lido, preservado,
   ignorado, avisos}`; a UI mostra o resumo e um `[detalhes]` expansível. o
   relatório de DRC inclui `parcial` quando zonas ou itens preservados não
   entram na verificação.
4. **backup antes de substituir.** `novo projeto` e `importar` copiam os
   arquivos PCB atuais para `Dev/backups/<data>-pcb/` e dizem onde.
5. **migração aditiva.** campos novos sempre com default na leitura; nunca
   renomear/remover campo existente; JSON desconhecido preservado; arquivos
   antigos usados como fixture de teste em `techne/core/tests` ou no módulo.
   se um dia houver migração destrutiva, o original vira `.bak` atômico antes.
6. **escrita atômica e retomada.** `write_atomic` (já existente) em todos os
   arquivos novos e nos existentes; autosave nunca durante gesto; se a
   gravação falhar, o estado em memória, o undo e a cópia em disco anterior
   ficam intactos, e o erro fica visível.
7. **limpar o que é derivado.** `Dev/fabricacao/` é derivado (pode ser
   refeito), `Dev/backups/` e `Dev/importadas/` são do usuário e nunca são
   apagados automaticamente.

### 5.4 versões e corpus de validação

- versões de arquivo KiCad no espelho (commit `d86b1a3`, app `11.0.0-rc1`):
  `.kicad_pcb` e `.kicad_mod` `20261217`; `.kicad_sch`/`.kicad_sym`
  `20261130`; `.kicad_pro` schema JSON `4`. demos reais: `pic_programmer`
  com `.kicad_pcb` `20260206` (KiCad 10), `.kicad_sch` `20260101`, 63
  pegadas, 247 pads, 370 segmentos, 6 vias, 111 redes e 1 zona;
  `RoyalBlue54L-Feather` com `20241229` (KiCad 9), 8 camadas de cobre, 71
  pegadas e esquema com 4 subfolhas. o KiCad rejeita arquivo com versão maior que a sua
  (`FUTURE_FORMAT_ERROR`), e desde `20260616` (`FIRST_FP_AFFINE_TRANSFORM`)
  os filhos de pegada vão em frame de biblioteca com `(transform)` — por isso
  o anima **importa** o subconjunto suportado de versões 6+ **até
  `20260206`** (mais nova é recusada com mensagem clara, nunca lida pela
  metade) e **exporta `20260206`** (KiCad 10.x, antes da mudança de frame), a
  mesma versão que OpenPE e Kelvin usam como alvo. `.kicad_mod` novo
  (`(kicad_footprint_lib …)`) fica para o importador de bibliotecas P1.
- **corpus** (não guardar projetos de terceiros no repositório; script
  `techne/scripts/pcb-corpus.sh` baixa para um diretório temporário e confere
  as licenças):
  - KiCad `demos/pic_programmer`: 63 pegadas, 247 pads, 370 segmentos, 6 vias,
    111 redes, 1 zona e contorno poligonal de 5 pontos; tem 2 folhas no esquema (só placa na fase 2);
  - KiCad `demos/royalblue54L_feather` (KiCad 9, 8 camadas: F.Cu/B.Cu são
    editáveis; camadas internas e seus objetos ficam em `preservado`, não
    desenhados nem verificados, e o relatório marca `parcial`) e
    `demos/video`, `demos/stickhub`, `demos/cm5_minima`;
  - OpenPE `examples/` (Apache-2.0) — projetos KiCad 10 com 6 exemplos de
    potência que o próprio OpenPE documenta;
  - fixture pequena própria em `tests/fixtures/` (JSON antigo, `.kicad_pcb`
    mínimo, placa girada com pads retangulares, contorno em `gr_line`).
- **testes obrigatórios por formato**
  - importar cada fixture e afirmar contagens, contorno, rotação, nets,
    cobertura;
  - `from_kicad_pcb(to_kicad_pcb(p))` preserva pegadas, ref, valor, posição,
    rotação, pads (número/net/posição girada), trilhas, vias, nets e outline;
  - o `.kicad_pcb` exportado faz *roundtrip* pelo parser de import e, quando
    `kicad-cli` estiver disponível na máquina (fora do CI), `kicad-cli pcb drc
    --format json` não deve falhar por sintaxe; o teste se pula com aviso se o
    binário não existir (padrão dos testes de ffmpeg/Forma no repositório);
  - Gerber: cada camada tem cabeçalho X2, apertures referenciados e fecho
    `M02*`; drill tem um furo por via/pad THT; manifest tem hashes;
  - JSON: arquivos antigos (cópia dos schemas atuais) abrem, são editados,
    salvam e reabrem; campos desconhecidos voltam.

### 5.5 limitações declaradas (fase 2)

- importação `.kicad_pcb` é do **subconjunto suportado**; zonas e gráficos
  ficam preservados, não editáveis nem preenchidos, e tornam o DRC `parcial`;
  `.kicad_mod`/`.kicad_sym` entram para a biblioteca de forma aproximada
  (pads por posição/tamanho/redondez, símbolos com glifo embutido; sem
  geometria de pinos nem silk/3D); há editor simples de pegada/símbolo no app
  (pads tabelados, sem número/rotação/furo; glifos embutidos); não há
  importação de `.kicad_sch` nem exportação de `.kicad_sch`;
- o arquivo exportado é KiCad 10 (`20260206`); não se promete que KiCad 8/9
  abra recursos novos; o `.kicad_pcb` original importado nunca é reescrito;
- duas camadas de cobre (F.Cu/B.Cu), trilhas retas/45°, vias passantes, pads
  retângulo/arredondado/oval/círculo; sem zonas editáveis, arcos, HDI,
  multidão, impedance controlada;
- DRC/ERC do anima são regras próprias, **não** paridade com o KiCad;
  exclusões são por regra/lado/rede/refs/texto com comentário e ficam no
  relatório exportado (sem UI do KiCad nem `.kicad_dru`);
- simulação é linear (R/C/L/V/I/controladas) e derivada do esquema; D/LED/Q/
  cristal/CI só saem em `.cir`;
- 3D é um isométrico simples desenhado em egui (placa extrudada + caixas),
  sem modelos STEP/GLB/WRL, explosão ou materiais; montagem/lista continuam
  em 2D;
- Gerber viewer e conferência Gerber+drill × netlist são próprios e
  geométricos (seção 7.5), não formais: regiões `G36/G37` não entram na
  conectividade, arcos/macros/LPC são aproximados/avisados e o pacote ainda
  deve passar pelo pré-voo e pelo manifest antes de fabricar.

## 6. decisões para aprovação

as decisões abaixo mudam o produto e não dá para inferir com segurança só do
pedido. cada uma traz opções e a recomendação. "aprovado" = todas as
recomendações; para mudar, basta indicar o código (ex.: `D4 = B`).

| # | decisão | opções | recomendação |
| --- | --- | --- | --- |
| **D1** | palcos e biblioteca | **A)** 3 palcos `esquema · placa · montagem`; biblioteca vira drawer (`B`/`A`), simulação drawer do esquema, verificação no inspetor, fabricação em folha · B) manter 4–5 abas (`esquema · placa · biblioteca · simulação · fabricação`) · C) 2 palcos (`esquema · placa`) e todo o resto em abas do inspetor | **A** — segue o fluxo do trabalho, corta trocas de aba e resolve o índice errado de `Sim`; `montagem` é o único palco novo |
| **D2** | simulação | **A)** derivada automaticamente da netlist do esquema, com modo avançado manual preservado (`Dev/circuito.json`) · B) manter o circuito manual e só adicionar botão "importar do esquema" copiando valores · C) remover o simulador manual e deixar só derivado | **A** — o usuário vê o próprio circuito sem redigitar; o modo manual continua para experimentos |
| **D3** | destino dos arquivos de fabricação | **A)** pacote unificado em `Dev/fabricacao/<slug>/` com `manifest.json`/`FABRICACAO.md`; menu individual mantido e apontando para lá · B) manter `Dev/placa.kicad_pcb`, `Dev/placa-F_Cu.gbr` na raiz de `Dev/` · C) `Dev/placas/<slug>/` | **A** — resolve a divergência doc/UI, dá um `done_row` único e um lugar para pré-voo e hashes |
| **D4** | ambição de compatibilidade KiCad | **A)** `.kicad_pcb` (importar subconjunto com preservação/cobertura + exportar KiCad 10); `.kicad_sch`/bibliotecas KiCad só em P1 · B) incluir importar `.kicad_sch` já na fase 2 (exige símbolos genéricos e hierarquia; empurra o restante) · C) só exportar KiCad, sem prometer import | **A** — cumpre "importar/exportar documentado e testado" sem deixar o fluxo ponta a ponta inacabado; B fica como P1 explícito |
| **D5** | escopo do roteamento na fase 2 | **A)** trilhas 45°/retas, via+troca de camada, DRC de clearance ao vivo, largura/via configuráveis, conectividade real; sem zonas/arcos/push-and-shove · B) incluir zonas e preenchimento já (mais uma frente grande) · C) só corrigir bugs do roteamento atual | **A** — é o mínimo que faz "esquema→placa" parecer um editor de verdade; zonas ficam P1 |
| **D6** | 3D | **A)** sem 3D na fase 2; 3D isométrico simples em P1 dentro de `montagem`; STEP/GLB fora · B) 3D isométrico já na fase 2 · C) 3D com modelos STEP/WRL já na fase 2 | **A** — montagem 2D + progresso já fecha o fluxo; 3D real é caro e não bloqueia fabricação |
| **D7** | profundidade de ERC/DRC | **A)** ERC básico (7 regras), DRC atual ampliado (short, conexão aberta real, clearance exato, novos pares) e paridade; sem exclusões na fase 2 (P1) · B) tentar paridade com as dezenas de regras do KiCad já · C) manter só DRC atual e adicionar só "ir para o problema" | **A** — o que fecha o fluxo com confiança; exclusões e regras finas ficam P1 |
| **D8** | projeto único ou multi-placa | **A)** manter um projeto PCB ativo por cofre (`Dev/esquema.json`/`placa.json`), com backup antes de novo/importar; multi-placa `Dev/placas/<slug>/` em P1 · B) já criar gerência de vários projetos/placas na fase 2 | **A** — menor mudança de dados para quem já usa o cofre; o backup cobre a substituição e `Pcb::rel` fica para P1 |
| **D9** | paleta | **A)** `⌘K` e `⌘P` abrem a mesma busca no PCB com prefixos `> @ # ! /`; IDE mantém a paleta atual · B) deixar `⌘K` só no IDE e pôr a busca do PCB em `⌘P` | **A** — `⌘K` é o padrão que Kelvin e usuários de editores conhecem; `⌘P` continua funcionando |
| **D10** | código das referências | **A)** implementação original; só padrões de UX e ideias, sem copiar código (Backplane MIT, OpenPE Apache-2.0, Kelvin/KiCad GPL-3.0) · B) reutilizar trechos de código das referências | **A** — obrigatório para manter o techne livre de obrigações GPL e coerente com o resto do repositório; os estudos ficam como evidência em `PCB.md` |

se as recomendações forem aprovadas, a fase 2 começa pela **etapa 1
(fundação)** e entrega o fluxo ponta a ponta ao fim da **etapa 6**, com
fabricação e montagem nas etapas 6 e 7 e a documentação/QA na etapa 8.




> **aprovação.** o dono aprovou as recomendações desta seção em 2026-12-24
> («siga, rode múltiplos agentes até terminar»): D1..D10 = A. a fase 2 foi
> implementada e está registrada na seção 7.

## 7. fase 2 — o que foi implementado

### 7.1 por etapa

| etapa | entregue | onde |
| --- | --- | --- |
| 1. fundação | documento único de undo (esquema + placa + regras, 128 passos) com rótulos no feed; autosave atômico com debounce de 300 ms; `⌘S`; indicador `salvo · hh:mm` / `salvando…` / `não salvou`; backup em `Dev/backups/<data>-pcb/` antes de novo/importar; barra do projeto, palcos `esquema · placa · montagem`; inspetor de 4 abas; drawers; atalhos; paleta `⌘K`/`⌘P`; campos novos com `serde(default)` e `extra` preservado | `dev.rs` (`PcbSnap`, undo, `pcb_save_now`, `pcb_poll`, `backup_pcb`), `dev/pcb_ui.rs` |
| 2. biblioteca e esquema | biblioteca em drawer com busca, recentes, cartões e colocação por fantasma; `Comp.footprint` + seletor; sync com unidades de pegada (pads por número de pino), preservando pegadas fora do esquema e mostrando revisão; fio 45° com prévia e ímã, rótulo por nome arrastável, refs sem colisão, `A/W/L/R/Del/Esc`, pan/zoom no ponteiro | `eda/sync.rs`, `eda.rs` (netlist), `dev/board_lib.rs` (`template_map`), `pcb_ui.rs` |
| 3. conectividade e placa | ilhas de cobre reais (pads, trilhas, vias), ratsnest entre ilhas, `pads_connected`, comprimento por rede; câmera pan/zoom/fit; rota 45° com `V` (via + troca de camada), faixa de parâmetros persistida em `Dev/preferencias-pcb.json`, readout vivo (rede, camada, largura, comprimento, clearance) e bloqueio de segmento em conflito (`segment_conflict`); rota = 1 undo; via, trilha, pad e pegada editáveis com undo/save/DRC; `Del` para via/trilha/pad/pegada; pegada girada gira pads no desenho/DRC/export; `show_edge` separado da grade | `eda/connect.rs`, `eda/checks.rs` (`segment_conflict`), `pcb_ui.rs` |
| 4. verificação | painel com `esquema (ERC)` / `placa (DRC)` / `paridade`; achados agrupados por regra, com âncora, clicáveis (`ir para o problema`), marcador temporário; estado desatualizado em idle (400 ms); novas regras de DRC (`curto`, `conexoes_abertas` real, clearances de via, `furo`), ERC básico (6 regras) e paridade (4); **severidade por regra** (`erro`/`aviso`/`off`) para DRC/ERC/paridade persistida em `Dev/drc-regras.json`; regras com undo e `restaurar padrão` em dois cliques; **exclusões com comentário** (`excluir` em cada achado, `remover` em regras) e **relatório Markdown exportável** (`Dev/relatorio-verificacao.md`) — ver 7.6 | `eda/checks.rs`, `eda.rs` (`DrcExclusion`), `dev/board_drc.rs`, `pcb_ui.rs` (`inspector_checks`) |
| 5. simulação | drawer no esquema com circuito derivado da netlist (`sim::derive_circuit`), sufixos de engenharia, terra por símbolo/rótulo, lista de não suportados, DC/transiente/varredura, gráfico de linhas, erros com causa, modo manual com `Dev/circuito.json`, exportar/abrir `.cir` | `eda/sim.rs`, `pcb_ui.rs` (`sim_drawer`, `sim_plot_ui`) |
| 6. fabricação e KiCad | folha de fabricação com pré-voo, `exportar tudo`, `done_row` e `abrir pasta`; pacote em `Dev/fabricacao/<slug>/`: Gerber X2 (F.Cu, B.Cu, F.Mask, B.Mask, Edge.Cuts), Excellon `furos.drl`, `.kicad_pcb` `20260206`, `.svg`, `bom.csv`, `posicao.csv`, `manifest.json` (sha256), `FABRICACAO.md`; importador KiCad 6–10 com contorno, pads/rotação/lado, cópia da origem, preservação de zonas/gráficos/textos/camadas internas/arcos/vias cegas e relatório de cobertura; versão > `20260206` recusada com mensagem; exportações individuais e `.tsch`/`.tpcb`/CSV/SPICE no menu | `eda/fab.rs`, `eda/kicad.rs`, `pcb_ui.rs` (`sheet_fab`, `sheet_import`) |
| 7. montagem | palco com placa 2D, lista frente/verso, busca, progresso `kit::progress`, `↑/↓`, `Espaço` marca soldado persistido em `Dev/montagem.json`, destaque cruzado | `pcb_ui.rs` (`montage_stage`, `montage_toggle`) |
| 8. docs e QA | esta seção, `ESTUDIOS.md`, `FORMATOS.md`, `UX.md`; testes novos; corpus real validado | `techne/docs/`, `core/tests/pcb_fluxo.rs` |

### 7.2 desvios em relação à proposta (honestos)

- **não entrou** (ficou como P1): seleção por caixa/marquee e seleção múltipla;
  alternância de candidato sob o ponteiro; `M` mover com o ponteiro; setas
  movendo 1 passo; editor de "nova pegada" e importação
  `.kicad_mod`/`.kicad_sym`; `.kicad_sch`. (largura de trilha, via, recentes
  da biblioteca e aba do inspetor persistem em `Dev/preferencias-pcb.json`;
  a severidade por regra persiste em `Dev/drc-regras.json`.)
- **silk na fabricação**: F_SilkS/B_SilkS são **simplificadas** — contorno
  dos pads + cruz de pin-1, sem texto nem desenho importado; a seda original
  do KiCad continua preservada só no nó bruto re-emitido no `.kicad_pcb` e não
  é reproduzida nos Gerbers (ver 7.10).
- **`.kicad_pro`/`.kicad_dru`**: o importador não os lê nem os altera; net
  classes/severidades do KiCad não são aplicadas. o `.kicad_pcb` original
  nunca é sobrescrito: uma cópia entra em `Dev/importadas/` (registrada em
  `origin_path`), a importação grava o modelo em `Dev/placa.json` e o projeto
  anterior vai para `Dev/backups/`.
- **fonte de `Dev/fabricacao`**: o pacote não roda DRC por si; a folha usa o
  último relatório e o pré-voo mostra as contagens; `manifest.json` registra
  o resumo. `posicao.csv`/`bom.csv` são por componente (uma linha por
  referência), sem agrupar BOM por valor.
- **simulação**: só o circuito linear (R/C/L/V/I/controladas); D/LED/Q/
  cristal/CI/conector aparecem como não suportados e vão para o `.cir`; o
  gráfico mostra tensões por nó em transiente/varredura; não há análise AC,
  Fourier, corrente de ramo no gráfico, nem térmica/parasitária.
- **regras**: severidade por regra funciona (erro/aviso/off); exclusões com
  comentário e relatório exportável entraram na continuação P1 (7.6); ainda
  não há "corrigir" automático; `restaurar padrão` confirma em dois cliques
  e é reversível pelo undo.
- **teclado**: `⌥C` (verificação) e o foco por `Tab` não foram ligados à
  navegação do inspetor; a verificação abre pelo chip de erros/avisos ou por
  `⌘K › verificação`. `⌘Enter` nas folhas funciona como `Enter` (aplicar).
  A busca por prefixo `/` lista os mesmos comandos de `>`.
- **UI**: o menu `ver` foi absorvido pelo inspetor (`camadas`); os chips de 6
  símbolos rápidos continuam no topo do esquema (o teste existente confere os
  6 + 6 do catálogo) e a biblioteca drawer usa os mesmos cartões; os atalhos
  de exemplo «pegada 2p» e «símbolo 10k» continuam no rodapé da biblioteca
  (`Dev/biblioteca.json`); um editor de pegada/símbolo próprio fica para P1.
- **cinematica**: o port de `cinematica/src/assets` (fora do Techne EDA, em rascunho
  no worktree) não compilava e foi mantido atrás do feature `assets`
  (`cinematica/Cargo.toml`), sem apagar nenhum arquivo, para o workspace
  voltar a compilar.

### 7.3 provas

executados nesta máquina (Rust 1.100.1, macOS arm64):

```text
cd techne && cargo test -p techne_core                      622 ok (0 failed, 1 ignorado) + 2 integração
cd techne && cargo test -p techne_core --lib eda::           74 ok (DRC/ERC, sync, KiCad, Gerber, seda, iBOM)
cd techne && cargo test -p techne_core --test pcb_fluxo      2 ok (fluxo completo + severidade)
cd techne && cargo test -p techne --bin techne pcb_ui        17 ok (3D, Gerber, exclusões, reload, bancada, editor, histórico, undo montagem, modelos)
cd techne && cargo test -p techne --bin techne               370 ok, 9 ignorados (Techne EDA e cinemática verdes na rodada final)
TECHNE_PCB_CORPUS=<pasta> cargo test -p techne_core \
  eda::kicad::tests::teste_opcional_corpus -- --nocapture    ok
  corpus: 63 pegadas, 247 pads, 370 trilhas, 6 vias, 111 redes;
          contorno polígono de 5 pontos; preservado: 19 gr_text, 1 zone
cd techne && cargo check -p techne --bin techne              sem warnings
make test                                                   verde (workspace raiz)
make check                                                  verde (fmt + clippy da raiz)
```

validação visual: o app foi aberto com `ATELIET_SCREENSHOT` em 1440×900
(`TECHNE_DEV_MODE=pcb`, `TECHNE_DEV_TAB=esquema|placa|montagem`,
`TECHNE_PCB_3D=1` e `TECHNE_PCB_GERBER=1`) sem panics; as capturas do Techne EDA
anteriores estão em `techne/docs/screenshots/dev-esquema.png` e
`dev-placa.png`, e nesta continuação foram conferidas capturas do palco
`montagem` em 3D (placa extrudada + caixas de pegada + lista 0/4) e do
`visualizador Gerber` (sete camadas + furos, conferência com veredito
`PROBLEMAS` num projeto demo sem trilhas: 7 flashes, 7/7 pads, 3 abertas).
o canvas cobre o dock inferior do shell (pintura de fundo `p.bg` em `full`)
para não deixar vazar os painéis de obras/notas por baixo.

o corpus usado é o `demos/pic_programmer/pic_programmer.kicad_pcb` do
KiCad 10 (o arquivo não é versionado neste repositório; o teste só roda com
`TECHNE_PCB_CORPUS` apontando para uma cópia local, que
`techne/scripts/pcb-corpus.sh` baixa com checkout esparso). `kicad-cli` não está
instalado nesta máquina; a validação do `.kicad_pcb` exportado foi feita pelo
nosso importador (roundtrip de contagens, redes, contorno, rotação e
preservados) e pelos testes unitários do formato — quando `kicad-cli` existir,
rodar `kicad-cli pcb drc --format json` no arquivo exportado antes de
fabricar. os testes de `cinematica` e do resto do workspace não fazem parte
desta entrega; o feature `assets` acima isola o rascunho alheio.

### 7.4 como usar (resumo)

1. `dev studio → Techne EDA`; menu `arquivo → novo projeto…` (ou `⌘K › novo projeto`).
2. esquema: `A` abre a biblioteca; clique num símbolo e clique no canvas;
   `W` desenha fio (clique pontos; direito encerra; Esc cancela); `L` põe
   rótulo (digite o texto na barra); `R` gira; `Del` apaga.
3. `F8` abre a revisão de «atualizar placa»; `Enter` aplica.
4. placa: `X` roteia (clique no pad, vértices, `V` põe via e troca camada,
   clique noutro pad encerra); `PgUp`/`PgDn` troca camada; `R` gira pegada;
   `Del` apaga; roda = zoom no ponteiro; `F` enquadra.
5. verificação: clique no chip de erros/avisos na barra do projeto (ou
   `⌘K › verificação`); o inspetor abre na aba `verificação`; clique num
   achado para ir ao lugar.
6. `F6` (no esquema) simula o circuito derivado; `fabricar…` exporta o pacote
   em `Dev/fabricacao/<slug>/`; `montagem` marca o que já foi soldado.


### 7.5 P1 — 3D isométrico e visualizador Gerber (esta entrega)

- **3D no palco montagem**: `montage_stage` desenha em egui (sem shader, sem
  GPU própria) a placa extrudada a partir de `Pcb::outline_points()`, trilhas
  de F.Cu, pads frente/verso, vias com furo e caixas de pegada (altura
  aproximada 1,45 mm; frente sobe, verso desce). chips `2d | 3d` na barra do
  palco; arraste esquerdo orbita, roda faz zoom, botão do meio faz pan, `F`
  reenquadra e zera a órbita; a escolha e `montage_yaw`/`montage_pitch`
  persistem em `Dev/preferencias-pcb.json`; `TECHNE_PCB_3D=1` força 3D para
  capturas. teste unitário da projeção (`iso_tests`): `z` sobe e `yaw` gira.
- **Gerber/Excellon independentes** (`core/src/eda/gerber.rs`): parser Gerber
  RS-274X/X2 (FS/MO/AD de C/R/O/P, D01/D02/D03, G01/G02/G03 aproximado por
  reta com aviso, regiões G36/G37, `%TF.FileFunction`, `LPD/LPC`) e parser
  Excellon (M48, METRIC/INCH, TnCdiâmetro, X/Y absolutos). `load_fab_dir`
  lê F_Cu/B_Cu/F_Mask/B_Mask/F_SilkS/B_SilkS/Edge_Cuts e `furos.drl`; `verify_dir` remonta
  união-busca de flashes+tracos (contato círculo/retângulo com tolerância
  0,02 mm), liga pads (SMD pelo lado da pegada, PTH/NPTH nas duas camadas),
  liga vias entre camadas, marca pads sem flash, redes abertas (ilhas
  diferentes), curtos (duas redes na mesma ilha) e contagem de furos, com
  veredito `ok`/`problemas`/`inconclusivo`. regiões não entram na
  conectividade; LPC, macros e arcos geram aviso (podem virar
  `inconclusivo`).
- **UI**: janela `visualizador Gerber` (`gerber_sheet`) com chips por camada,
  furos, pan/zoom, recarregar do disco, relatório da conferência e atalho no
  menu `arquivo`, na paleta (`⌘K`) e botão `ver Gerbers` na folha de
  fabricação após exportar. `Esc` fecha. estado em `Dev` (`gerber_*`).
- **testes**: 5 testes novos em `eda::gerber` (parse de Gerber exportado,
  pacote bom, aberto por falta de trilha, curto por ponte, Excellon, carga da
  pasta, `LPC`); teste de UI `visualizador_gerber_carrega_pacote_e_confere`.

### 7.6 P1 — exclusões com comentário e relatório exportável

- **dados**: `DrcRules` ganhou `exclusions: Vec<DrcExclusion>` (default vazio,
  `skip_serializing_if`); `DrcExclusion { rule, side, net, refs, text,
  comment }` com `matches(&DrcError)` (todos os critérios preenchidos têm de
  casar; refs exigem que todas apareçam no achado; texto é substring sem
  caixa; entrada vazia não casa nada). `apply_severities` passou a aplicar
  severidades e depois exclusions, então DRC (`Pcb::drc_report`/`drc_with`),
  ERC e paridade escondem o mesmo achado sem lógica duplicada.
- **UI** (`inspector_checks`): botão `excluir` em cada achado abre o campo de
  comentário (confirmar só habilita com motivo); `excluir` grava a exclusão
  copiando regra/lado/rede/refs/texto do achado, recalcula, salva
  `Dev/drc-regras.json` e entra no undo; `regras drc › exclusões ativas`
  lista `descrição — "comentário"` com `remover` (undo + recálculo). estado
  transitório `Dev.excl_edit`.
- **relatório**: `checks::report_markdown` + botão `exportar relatório`
  gravam `Dev/relatorio-verificacao.md` (seções ERC/DRC/paridade, cada achado
  com severidade, regra, coordenadas, rede e refs, resumo de regras e
  exclusões ativas com comentário; sem timestamp para ser determinístico).
- **testes**: `exclusoes_com_comentario_escondem_so_o_achado_casado` em
  `eda::checks::tests` cobre curingas, casamento por regra/lado/rede/texto,
  persistência/arquivo antigo e o Markdown; `o_relatorio_agrupa_por_regra`
  continua verde.

### 7.7 P1 — importar `.kicad_mod` e `.kicad_sym` para a biblioteca

- **núcleo** (`eda/kicad.rs`): `import_mod(text, fallback)` lê a raiz
  `(footprint …)` (KiCad 6+) ou `(module …)` (KiCad 5 legado), extrai nome,
  pads via o mesmo `parse_pad` do `.kicad_pcb` (posição, tamanho, tipo, furo,
  shape original) e conta elementos gráficos e modelos 3D como avisos;
  `import_sym(text, fallback)` percorre `(kicad_symbol_lib … (symbol …))` e
  devolve todos os símbolos com `Reference`/`Value`, nós `pin`
  recursivamente (número:nome) e um glifo embutido sugerido por
  prefixo/nome; avisa quando a contagem de pinos difere do glifo. erros de
  leitura citam `.kicad_mod`/`.kicad_sym`.
- **biblioteca/UI** (`pcb_ui.rs`, `board_lib.rs`): `pick_import_kicad_lib`
  escolhe `.kicad_mod`/`.kicad_sym`, valida via `UserLibrary::add_footprint`
  /`add_symbol` (duplicados são recusados sem sobrescrever), salva
  `Dev/biblioteca.json` e mostra no `status` o resumo + avisos. pegada entra
  com prefixo sugerido (`R`/`C`/`J`/`Q`/`U`), tags `kicad importada …`;
  símbolos entram com tags com referência e nº de pinos. acessível pelo menu
  `arquivo › importar biblioteca KiCad…`, pelo botão do drawer da biblioteca e
  pela paleta (`⌘K › importar biblioteca KiCad`).
- **testes**: `importa_kicad_mod_com_pads_geometria_e_avisos` e
  `importa_kicad_sym_com_simbolos_pinos_e_glifo_sugerido` em
  `eda::kicad::tests` cobrem formato novo/legado, formas e avisos, múltiplos
  símbolos, propriedades, pinos e rejeição de arquivo errado.
- **limitações honestas**: sem editor de pegada/símbolo; sem nomes/números
  de pinos no desenho (o glifo embutido tem pinos fixos); `PadSpec` não
  guarda número de pad, rotação nem furo; silk/courtyard/3D não entram.

### 7.8 P1 — iBOM HTML offline

- **núcleo** (`eda/fab.rs`): `ibom_html(pcb, soldados)` gera um HTML único com
  CSS/JS inline (sem `http`/CDN/`<link>`), BOM agrupada por valor+pegada,
  tabela de montagem ordenada por lado/ref com posição, rotação, nº de pads,
  checkbox de soldado (estado inicial de `soldados`), busca, filtro de lado e
  "ocultar soldados"; checkboxes persistem em `localStorage` com chave
  `anima-ibom:<nome>`. todo texto do projeto passa por escape HTML.
  `write_ibom(root, pcb, soldados)` grava atomicamente
  `Dev/fabricacao/<slug>/ibom.html` (cria a pasta se preciso).
- **UI**: menu `arquivo › exportar iBOM HTML`, comando `⌘K › exportar iBOM
  HTML`, e botão `iBOM HTML` na folha de fabricação (funciona antes ou
  depois de exportar o pacote; não altera `manifest.json`). estado de
  montagem vem de `Dev/montagem.json` (`Dev.montagem`).
- **testes**: `ibom_html_e_offline_escapa_e_persiste_marcacoes` em `fab.rs`
  verifica DOCTYPE, escape de nome/ref/valor com `<script>`, ausência de
  rede, `localStorage`, classe `sold`, contagem de soldados, placa vazia e o
  arquivo gravado em `Dev/fabricacao/<slug>/ibom.html`.
- **limites**: sem MPN/fornecedor/preço, sem layout gráfico do mapa da placa
  (a tabela é a interface), sem canvas de posição; persistência é do
  navegador que abrir o arquivo, não volta para `Dev/montagem.json`.

### 7.9 P1 — recarregar quando `Dev/*.json` muda fora do app

- **vigilância**: `Dev` guarda hashes por arquivo (`pcb_disk_state`) de
  `Dev/esquema.json`, do arquivo da placa (`pcb_rel`, padrão
  `Dev/placa.json`) e `Dev/drc-regras.json`; `pcb_save_now` atualiza esses
  hashes, então o autosave do próprio app não dispara o aviso. `pcb_poll`
  confere a cada ~800 ms quando não há edição suja nem folha aberta; se o
  conteúdo mudou, `check_external_change` lê e valida os arquivos alterados
  e abre a folha «arquivo mudou no disco».
- **folha**: lista os arquivos alterados e um resumo do que veio do disco
  (placa: nome/pegadas/trilhas/vias; esquema: contagens; regras: clearance e
  exclusões); se algum JSON estiver inválido, mostra o erro e desabilita
  `recarregar do disco`. `manter o meu` (ou `Esc`) descarta o aviso e grava o
  novo estado no vigilante sem mexer no buffer; `recarregar do disco`
  (`reload_external_change`) troca os documentos pelos do disco, limpa
  seleções/caches de simulação, recalcula verificação e marca o estado como
  limpo. o reload entra no undo unificado (`recarregar do disco`), então
  `⌘Z` restaura o estado anterior do buffer. `TECHNE_PCB_GERBER=1` abre o
  visualizador na inicialização (para capturas; exporta o pacote se faltar).
- **testes**: `mudanca_externa_avisa_e_recarrega_ou_mantem` em
  `pcb_ui::tests` cobre aviso com arquivo alterado, `manter o meu`, reload
  com undo e JSON inválido bloqueando o reload; `cargo test -p techne --bin
  techne pcb_ui` 12 ok.
- **limites**: só os três arquivos do documento PCB são vigiados
  (`montagem.json`, biblioteca e preferências não); a comparação é por
  conteúdo a cada 800 ms, sem inotify/FSEvents; com uma folha/modal aberto o
  poll espera o modal fechar; não há merge campo a campo (o arquivo inteiro
  ou é aceito ou mantido).

## 8. Princípios de UI/UX — Techne EDA

> síntese das referências de design da área (`ui-ux-pro-max-skill`,
> `design-anti-slop`, `emilkowalski/skills`, `jakubkrehel/skills` e os padrões
> de `affectui.com/components`). valem para toda tela do Techne EDA, nova ou
> existente. a implementação é original em Rust/egui (D10): as referências dão
> padrões de interação, não código.

### 8.1 diretrizes

- **hierarquia e contraste antes de enfeite.** uma ação primária por tela,
  agrupamento claro e texto com contraste mínimo de 4,5:1; o canvas e os dados
  da placa mandam na composição. evitar dashboard genérico, cartões iguais sem
  razão, gradientes roxo/índigo, sombras decorativas e hierarquia fraca. a
  especificidade é de EDA: mm, camadas (`F.Cu`, `B.Cu`, `Edge.Cuts`), redes,
  pegadas, DRC/ERC, Gerber — não vocabulário genérico.
- **estados completos e visíveis.** todo controle e superfície prevê
  `hover`, `focus`, `disabled`, `loading`, `empty`, `error` e `stale`
  (desatualizado); estado nunca só por cor. foco de teclado sempre visível,
  `badges` com texto/ícone/forma além da cor, `chips` que quebram linha sem
  cortar texto. erro diz causa e saída; vazio diz o próximo passo (tecla/ação).
- **movimento curto e discreto.** transições ≤ ~150 ms, fade/deslocamento
  mínimo, sem animar seleção/zoom/troca de ferramenta, sem pulso em marcador
  de achado; `reduced motion` desliga tudo.
- **ritmo consistente e alinhamento óptico.** spacing, raio, borda, sombra,
  tipografia e altura de alvo saem do `kit` (32/28 px, fios de cabelo), não
  de valores soltos; alinhar por peso óptico, não só por caixa; ícones e
  rótulos na mesma linha de base.
- **copy direta e domínio primeiro.** rótulos curtos em português, sem jargão
  de marketing; nome do objeto, unidade e consequência (ex.: «trilha 0,25 mm ·
  F.Cu», «salvando…», «2 conexões abertas»). menus e paletas dizem o que será
  feito, não só o nome do comando.
- **padrões de interação, sem copiar React.** usar os padrões de
  `affectui.com/components` reimplementados no kit: **Segmented Control**
  (`2d | 3d`, severidade), **Command Menu** (`⌘K`/`⌘P`), **Context Menu**,
  **Tooltip/Kbd**, **Empty State**, **Status/Toast** (salvar/exportar),
  **Data Table** (BOM, montagem, redes), **Resizable/Split** (inspetor),
  **Tabs** (inspetor), **Filter Menu** (verificação), **Popover**, **Progress
  Tracker** (montagem, fabricação), **Badge** e **Switch** (camadas/olhos).
  teclado não dispara com texto focado; foco volta ao gatilho ao fechar
  popover/folha.

### 8.2 checklist de pré-entrega

- [ ] há uma ação primária clara e a hierarquia se lê sem zoom; texto ≥ 4,5:1.
- [ ] `hover`, `focus`, `disabled`, `loading`, `empty`, `error` e `stale` conferidos quando aplicável.
- [ ] foco de teclado visível; `Tab`/setas/`Esc`/`Enter` funcionam e não disparam com texto focado.
- [ ] chips quebram linha sem cortar texto; badges não dependem só de cor.
- [ ] vazio tem próximo passo; erro tem causa e saída; copy direta e em pt-BR.
- [ ] sem dashboard genérico, cartões iguais sem razão, gradiente roxo/índigo, sombra decorativa ou hierarquia fraca; vocabulário e dados são de EDA.
- [ ] spacing/raio/sombra/alvo vêm do kit; alinhamento óptico conferido; split/inspetor redimensionável não corta conteúdo.
- [ ] movimento curto/discreto; reduced-motion desliga animações; nada pulsa.
- [ ] padrões da lista (Segmented Control, Command Menu, Context Menu, Tooltip/Kbd, Empty State, Status/Toast, Data Table, Resizable/Split, Tabs, Filter Menu, Popover, Progress Tracker, Badge, Switch) usados quando cabem, sem copiar código/React.
- [ ] `make check` e testes do estúdio verdes; nenhuma regressão de teclado ou estado.

### 7.10 P1 — continuação: regras, seda, editor, histórico e modelos

- **DRC `furo_furo`** (`min_hole_clearance`, padrão 0,25 mm): compara furo a
  furo entre vias e pads PTH/NPTH (aresta a aresta), com achado ancorado no
  ponto médio, refs do pad e regra na lista de severidades/relatório; UI ganhou
  o campo `furo-furo` e `board_drc::rules_summary`/`report_markdown` incluem o
  limite. teste `furo_furo_acusa_furos_proximos_e_respeita_o_minimo`.
- **Gerber de seda simplificado**: `fab::gerber_silk(pcb, side)` gera
  `F_SilkS.gbr`/`B_SilkS.gbr` (X2 `Other,Silkscreen,Top|Bot`) com contorno dos
  pads de cada pegada + cruz de pin-1; o pacote passa a ter 14 arquivos e o
  visualizador lê 7 camadas (F.Cu, B.Cu, F.Mask, B.Mask, F.SilkS, B.SilkS,
  Edge.Cuts). seda artística/importada continua fora dos Gerbers (preservada
  no `.kicad_pcb`). teste `gerber_silk_desenha_contorno_e_marca_pino_1_por_lado`.
- **Editor de peça no app** (`nova pegada`/`novo símbolo` no drawer da
  biblioteca, menu de paleta): folha com nome/prefixo/tags e tabela de pads
  (x, y, w, h, redondo, adicionar/remover) ou glifo embutido/valor, com
  preview; valida via `UserLibrary::add_*` e salva em `Dev/biblioteca.json`.
  teste `editor_de_peca_salva_pegada_e_simbolo_na_biblioteca`.
- **Histórico de versões**: `Dev/historico/*.json` (até 40 revisões
  automáticas, deduplicadas por conteúdo, gravadas após cada save bem-sucedido
  com `HistoryDoc` incluindo montagem); folha `histórico…` (menu `arquivo` e
  paleta) lista revisões, mostra resumo e restaura (`restore_history`, entra
  no undo). `PcbSnap` agora inclui `montagem`, então apagar/renomear peça e
  desfazer restaura soldados. testes `historico_grava_e_restaura_versao_com_undo`
  e `undo_restaura_estado_de_montagem`.
- **Modelos de projeto**: folha `novo projeto` ganhou chips `vazio`, `divisor`
  (`Schematic::add_demo`), `fonte` (12 V + resistor + GND) e `filtro RC`
  (5 V + R 1k + C 100n + GND), já sincronizando as pegadas na placa. teste
  `modelos_de_projeto_criam_componentes_e_redes`.
- **Outros**: `R`/fix seguro de DRC (`DrcFix` estruturado em `DrcError` +
  botão `corrigir` para largura de trilha, tamanho/furo de via e tamanho de
  pad, com undo), busca em `verificação` (`check_query`), aviso `furo-furo`
  nos logs, `⌥C` abre verificação, `Enter`/`Esc` em formulários simples e
  validação inline de dimensões em `novo projeto`.

### 7.12 UI/UX — rodada PCB_UX (2026-12-29)

Implementação das fatias P0 do estudo `PCB_UX.md` (e alguns itens P1 de baixo
risco), preservando os três palcos, o inspetor de quatro abas, os drawers e
os arquivos de `Dev/`:

- **teclado**: dispatcher global puro (`pcb_key_action`) + `Esc` em dois
  estágios (`pcb_esc_action`: gesto → ferramenta/arma → seleção → achado →
  simulação → biblioteca). Esc cancela rota/fio restaurando o snapshot,
  desarma ferramenta, limpa seleção e só então fecha drawer; texto focado,
  popup e IME bloqueiam atalhos; `E` foca o inspetor, `⌘\` recolhe/expande,
  `⌥C` alterna verificação; atalhos `W/L/A/X/V/R/PgUp/PgDn/Del/F/⌘K` mantidos.
- **placa**: arrastar vazio/via não move pegada selecionada; arrastar pad
  move a pegada (Alt+arrasto edita o pad); `Del` em pad não apaga pad nem
  pegada; candidato alterna no mesmo ponto (pad→via→trilha→pegada); hit-test
  de pad é retângulo girado com tolerância em pixels e `fp_at` usa o bbox dos
  cantos girados; marquee básico (arrastar vazio seleciona pegadas: esq→dir
  contém, dir→esq toca; Del apaga a seleção múltipla sem tocar pads); grade
  visual/snap/status em 1,25 mm (Shift 0,25 mm); rota
  faz snap a pad/via/extremidade de trilha com alvo visual; `F.SilkS`/`B.SilkS`
  separados de `referências` e camadas respeitadas em placa, montagem, bancada
  e 3D.
- **esquema**: ímã de pino com raio de 8 px e feedback (anel + `R1.2`) para
  fio/rótulo/colocação, priorizando pino sobre a grade 2,5 mm; Shift desliga o
  ímã; arrasto de componente/rótulo em 2,5 mm (Shift 1,25); hit-test em
  pixels; fios alcançam pinos ±6 mm (`fonte`/`transistor`) e a netlist une.
- **folhas/feedback**: `sheet_rect` responsivo (margem 16 px, 640×400 cabe com
  rolagem via `vscroll`), slot `sheet_msg` inline em fabricação/importação/
  novo projeto/histórico/biblioteca; `apply_import` mantém a folha aberta se
  o backup falhar; textos de fabricação/Gerber listam as 7 camadas e 14
  arquivos (F.SilkS/B.SilkS); contraste do editor de peça e “colocando…”
  corrigidos.
- **fabricação**: `fabricar…` é a única folha; o ZIP opcional
  (`techne_eda_fab`) foi movido da prévia para “ZIP para fabricante…” na mesma
  folha; `board_health` é fonte única para topo/resumo/pré-voo; pré-voo usa a
  contagem da regra `conexoes_abertas` (severidade/exclusão coerentes), mostra
  airwires separados, avisa relatório desatualizado e testa pads contra o
  contorno poligonal real; Gerber mostra aviso de pacote desatualizado e
  estado vazio com CTA “abrir fabricação…”.
- **dados/undo**: `PcbSnap`/`HistoryDoc` incluem a biblioteca custom; importar
  `.kicad_mod/.kicad_sym` e salvar no editor entram no undo; `has_unsaved_work`
  inclui PCB/edit; “descartar” recarrega PCB do disco; preferências gravam com
  debounce (release/blur/450 ms) e `pcb_save_now` pula arquivos inalterados;
  marcar soldado/reiniciar montagem entram no undo.
- **paleta**: ranking puro `palette_items` com `exato > prefixo > substring >
  subsequência` (sem acento/caixa), sem truncar antes de ordenar, calculado
  uma vez por quadro, fecha com clique fora; `board_drc::rule_label` duplicado
  removido (fonte única em `checks::rule_label`); `/` documentado como alias
  de comando.
- **P1 parcial**: inspetor redimensionável (260–420 px, persistido) e
  recolhível; cartões da biblioteca com nome acessível, anel de foco, Enter e
  selo `minha`; biblioteca mostra resultado da importação inline; simulação
  cacheia `derive_circuit` por revisão e o gráfico ganhou legenda; montagem
  clica no canvas (2D) e respeita camadas; visualizador Gerber responsivo.
- **limitações honestas**: DRC continua O(n²) síncrono no debounce (sem
  índice espacial/incremental); ratsnest e métricas de redes têm cache por
  `pcb_rev`, mas não há revisão incremental item a item; o marquee básico
  seleciona pegadas, mas Shift+clique, nudge, arrasto em grupo e rotação de
  seleção múltipla ficam para a P1.3; watcher externo ainda cobre só
  esquema/placa/regras; ZIP `techne_eda_fab` não roda o pré-voo do pacote do
  projeto; `manifest.json` mantém timestamp.

### 7.11 UI/UX — Techne EDA (revisão aplicada)

- **marca e navegação**: breadcrumb e seletor mostram `techne eda`; título da
  área `techne eda · esquema, placa, montagem e fabricação`; removida a
  duplicação grosseira de marca na barra (o eyebrow repetido) e o duplo check
  do chip de verificação; chip agora fala `sem problemas`, `N erros · M avisos`
  ou `verificação desatualizada`/`verificando…` (nunca limpo com relatório
  velho; `fabricar…` só é primário com peças, sem dívida e verificação fresca).
- **modalidade real**: qualquer folha/paleta fecha o teclado global, desabilita
  a barra do projeto, bloqueia cliques nos três painéis da bancada e desenha
  um scrim (`kit::scrim`) atrás das folhas; estado vazio de placa/esquema
  ganhou chamada no canvas (`placa vazia · F8…`, `esquema vazio · A/⌘K`) e o
  inspetor da placa ganhou tiles de métricas, tom de status, cartão `próximo
  passo` acionável (`atualizar do esquema`, `rotear com X`, `ver redes`,
  `abrir verificação`, `fabricar…`) e keycaps reais (`hint`).
- **contraste/legibilidade**: canvases (placa, esquema, montagem, 3D, Gerber,
  bancada) usam tinta escura fixa e cores de conteúdo independentes do tema
  (`canvas_ref`, `canvas_selected`, `canvas_airwire`, `canvas_dark`), refs e
  airwires legíveis no tema claro; tons de UI `ui_warn`/`ui_ok` escolhem
  variante clara/escura com contraste ≥4,5:1; HUD de rota e marca de achado
  usam cores de canvas; 3D ficou com corpo escuro/metal e destaque âmbar.
- **bancada multipainel (`bancada`)**: chip na barra (ou `⌘K › abrir bancada`)
  abre 3D + placa + esquema simultâneos, câmeras independentes (pan/zoom/órbita),
  seleção cruzada por clique (peça destacada nos três, rede destacada), cabeçalhos
  e rodapé com contagens; `Esc` não fecha a bancada (o chip alterna).
- **desempenho/teclado**: `⌘K` rola até a seleção, PgUp/PgDn/Home/End e aviso de
  limite de 40; busca do drawer de biblioteca recebe foco ao abrir, `Esc`
  fecha; montagem mostra `frente x/y · verso x/y`, botões com texto
  `marcar/soldado`, `N pads` e `reiniciar montagem` em dois cliques; folha de
  fabricação com pendências promove `ver problemas` a primário e rebaixa
  `exportar mesmo assim`.
- **testes**: `pcb_ui` foi a 17 testes (bancada, editor, histórico, undo
  montagem, modelos, gerber 7 camadas, exclusão, reload externo, paleta etc.);
  capturas atualizadas em `docs/screenshots/dev-placa.png` e
  `docs/screenshots/dev-bancada.png` (ver 7.3).
