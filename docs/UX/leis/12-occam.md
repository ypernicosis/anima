# 12 · navalha de occam

> prescrição do vídeo (conforme o dono): «simplifique interfaces complexas».
> em uma linha: entre duas telas que fazem a mesma coisa, fica a que tem menos peças — e cada elemento visível precisa ganhar o seu lugar.

## o que é

- **origem.** guilherme de ockham (c. 1285–1347), frade franciscano e lógico inglês. a «navalha» é a imagem que corta suposições desnecessárias: entre duas explicações que preveem o mesmo, escolhe-se a que precisa de menos suposições.
- **a fórmula que ficou famosa.** «entia non sunt multiplicanda praeter necessitatem» — «as entidades não devem ser multiplicadas além da necessidade». ressalva: é uma paráfrase posterior, não uma frase literal de ockham; ockham não inventou a navalha, usou-a à exaustão (yablonski).
- **em design.** «entre dois designs com a mesma função, escolha o mais simples» e «analise cada elemento e remova o máximo possível sem comprometer a função» (soegaard, ixdf). yablonski traduz para uma pergunta de trabalho: «qual é a menor quantidade de ui que ainda deixa o conteúdo ser achado e comunicado?».
- **o que não é.** não é minimalismo estético nem apagar função. é um teste de necessidade aplicado a cada elemento visível: o que não ajuda a decidir, agir ou conferir estado sai da tela — vira hover, menu de contexto, estado vazio ou nada.
- **mecanismo.** três custos por elemento: (1) atenção — compete com o que é acionável; (2) decisão — cada rótulo pede leitura e escolha; (3) manutenção — cada cópia diverge com o tempo (ver `techne/src/kit.rs` × `ateliet/src/kit.rs`). repetição não reforça: vira ruído.
- **o limite.** cortar demais também é erro: se o essencial some, o usuário caça. a régua é «o mínimo que ainda dá conta da tarefa», não «o mínimo possível».

as cinco perguntas da navalha, para cada elemento visível:

1. qual é a tarefa desta tela? (se não houver uma, a tela ainda não está desenhada)
2. este elemento ajuda a decidir, agir ou conferir estado — ou só enfeita, repete ou ensina o que já está ensinado?
3. já existe outro lugar, no mesmo quadro, dizendo ou fazendo a mesma coisa?
4. ele pode aparecer só quando o usuário pedir, quando for relevante para o estado atual, ou quando for atenção/erro?
5. se sumir, o que quebra? se nada quebra, some; se quebra, o problema é achabilidade, não falta de elemento.

## números e critérios práticos

régua da casa (proposta para calibrar com uso real — não é lei física):

| grandeza | o que conta | meta |
|---|---|---|
| cav — controles acionáveis visíveis | botões, ícones clicáveis, abas, campos, toggles na moldura da tela | ≤ 1 ação primária por tela; ≤ 7 no cromo de um estúdio |
| rr — rótulos repetidos | mesma palavra ou frase visível 2+ vezes no mesmo quadro | 0 (exceção: contexto diferente, com um deles oculto) |
| ta — gatilhos por ação | caminhos visíveis simultâneos para a mesma ação | 1 visível + atalho de teclado; 2+ = cortar ou esconder no menu |
| te — texto explicativo | linhas ou parágrafos de ajuda na tela de decisão | 0 parágrafos; ≤ 1 linha de subtítulo |
| ce — canais por estado | canais visuais (ponto, rótulo, botão, caminho) para o mesmo estado | 1 canal + 1 texto; o resto deriva |

- **duplicação de rótulos.** contar ocorrências do mesmo texto no quadro; «obra junta…» três vezes na mesma tela é rr = 3 (auditoria, a5).
- **ruído visual.** densidade = linhas de texto explicativo + ícones decorativos ÷ área útil; ícone ao lado de título curto só entra se for o mesmo símbolo que o usuário clicou para chegar ali (aí é âncora, não ornamento).
- **ações redundantes.** mesma ação em botão inline + menu de contexto + clique no cartão = 3 gatilhos; escolher um como principal e o resto como descoberta (menu) ou atalho.
- **progressive disclosure.** o secundário só aparece quando (a) o usuário pede (hover, clique direito, popup), (b) é relevante para o estado atual (ex.: «usar atual» só com produto aberto) ou (c) é atenção/erro. o frequente e primário fica sempre visível. para onde vai cada coisa:

| o que é | onde mora |
|---|---|
| ação primária da tela | botão visível, um só, com rótulo |
| ação secundária frequente | clique na linha/cartão ou ícone com tooltip |
| ação rara ou variante | `context_menu` ou `Popup` (clique direito / menu) |
| estado | 1 canal (ponto ou rótulo) + texto curto; nunca 3 canais |
| explicação longa | `on_hover_text` (≤ 2 linhas), estado vazio ou diálogo de decisão |
| atalho de teclado | keycap no próprio controle **ou** rodapé; nunca os dois |

- **como medir.** inventário por tela: `elemento | tipo (ação/estado/rótulo/texto/ícone) | ação que executa | o que some se sumir | veredicto (fica · vira hover · vira menu · sai)`. contar cav, rr, ta, te e ce antes e depois. teste do «se sumir»: passaram 5 s de tarefa sem ninguém sentir falta? fica fora. se sentiram falta, o problema é achabilidade, não presença.

## regras de aplicação (egui desktop)

1. **um estado, um canal.** pinte o estado uma vez e derive o resto; nada de ponto colorido + rótulo «instalado» + botão «abrir» dizendo a mesma coisa.
2. **uma ação, um gatilho visível.** o botão só existe se for a ação primária; o clique na linha ou no cartão cobre o resto. atalho de teclado não vira segundo botão.
3. **atalho se ensina uma vez.** ou no keycap do próprio controle, ou no rodapé — nunca nos dois, nunca repetido num subtítulo da mesma tela.
4. **explicação não mora na tela de decisão.** no máximo 1 linha; o resto vai para `on_hover_text`, menu ou estado vazio que some. nunca o mesmo texto em dois blocos do mesmo quadro.
5. **secundário atrás de gesto.** `context_menu` e `Popup` para o que é raro; nada de 4 microações de 14 px num cartão de 176 px (alvo confortável ~24–28 px, como em `kit::icon_button`).
6. **tooltip é frase, não manual.** até 2 linhas curtas; parágrafo de 100+ caracteres no hover é sintoma de um desenho que precisa se explicar.
7. **número só onde decide.** um contador por lugar, colado à ação que ele informa; não repetir o mesmo total no rodapé, no cabeçalho e no corpo.
8. **um componente, um lugar no código.** `rule`/`hairline`, `status_bar`/`status_bar_hints`, `kit` duplicado entre crates: se o mesmo bloco existe duas vezes, é o mesmo elemento contado duas vezes.

duas ressalvas para não usar a navalha errado:

- **cortar não é esconder no hover.** o que é essencial para a tarefa e some atrás de hover fica invisível para quem navega por teclado ou toque; só esconda o que é secundário ou repetido. e o que sobe para menu precisa continuar alcançável sem mouse (foco + Enter).
- **a navalha não escolhe hierarquia.** ela diz o que tira, não o que fica em primeiro; hierarquia e foco são decisão de composição (outra lei). também não substitui teste com quem usa: a contagem é régua de revisão, não métrica automática.

## como o anima/ateliet/techne estão hoje

achados (arquivo:linha; aspas literais do código):

- **a1 · lançador, 4 textos de moldura antes do primeiro cartão.** `crates/anima/src/main.rs:1719` «o lugar de escolher», `:1726` «escolha o modo.», `:1734` «o mesmo vault, dois jeitos de trabalhar. sem janela intermediária, sem espera.», mais `:1217` «a suíte» ao lado do wordmark. a tela tem duas ações (ateliet, techne) e três camadas de texto introdutório.
- **a2 · lançador, o estado «instalado» em 4 canais no mesmo cartão.** ponto colorido `crates/anima/src/main.rs:1326-1335`, rótulo «instalado»/«não encontrado» `:1336-1351`, botão «abrir  ↵»/«indisponível» `:1413-1417`, caminho ou «esperado em …» `:1386-1404`. o botão já diz se pode abrir; o ponto só repete o rótulo (ce = 4).
- **a3 · lançador, rodapé repete o que a tela mostra.** `crates/anima/src/main.rs:1601` «1 ateliet   2 techne   enter abrir   t tema   esc sair» duplica «abrir  ↵» do cartão (`:1414`), o rótulo de tema do cabeçalho (`:1223-1230`) e os números dos cartões; `:1664-1670` «rust · local-first» é assinatura decorativa.
- **a4 · techne hub, o mesmo atalho ensinado em 4 lugares.** hints do rodapé `techne/src/studios/home.rs:542-545` («1–5», «n», «↵»), eyebrow + «1–5 abrem direto» `:648-651`, keycap numerado em cada `studio_row` `:246-267` (o comentário diz «the number is the shortcut: the index teaches the key»), keycap «↵» dentro do `continue_band` `:435-451`. quatro dispositivos para o mesmo conjunto de teclas.
- **a5 · techne hub, a explicação de «obra» 3 vezes no mesmo quadro (4 com o diálogo).** onboarding `techne/src/studios/home.rs:476` («… uma obra junta tudo numa pasta»), vazio `:676-679` («uma obra junta os produtos dos estúdios numa pasta final»), rodapé `:705` («… a obra recolhe os arquivos numa pasta final.») e diálogo `:1094` («uma obra junta os produtos de um ou mais estúdios num produto final.»). num cofre novo, as três primeiras aparecem juntas (rr = 3).
- **a6 · techne hub, contadores e «nova obra» duplicados.** eyebrow «obras em montagem» + «0 em montagem · 0 prontas» `techne/src/studios/home.rs:664-666` (repete a palavra do título); rodapé «5 estúdios · {products} produtos · {obras} obras» `:538-541`; rodapé da página «{notas} notas do ateliet · {produtos} techne · {mídias} mídias» `:698`; botão «nova obra» `:668` + hint «n nova obra» `:542`.
- **a7 · techne hub, frontispício carrega o cabeçalho dos estúdios + 2 extras.** `techne/src/studios/home.rs:570-571` marca + «techne» + «os cinco ofícios numa casa só»; à direita 5 controles: configurações `:574`, notas `:578`, ateliet `:583`, «baixar» `:591` (atalho do estúdio cinema morando no hub) e «cofre · {name}» `:601`. o cabeçalho compartilhado (`techne/src/studios/mod.rs:592-598`, `:610`, `:624-638`, `:639-649`, `:651-653`) já traz cofre, enviar, ateliet, notas, histórico e workspace: o hub refaz 3 e soma 2.
- **a8 · techne obra, título e produtos em dobro.** rodapé «obra · {work.title}» `techne/src/studios/home.rs:804-807` repete o título da página `:828-832` (eyebrow + título serif 31 + `about()`); o pipeline já mostra `a.title` do primeiro produto `:899-903` e a lista «produtos» mostra o mesmo produto de novo `:946-985`; cada nó tem «abrir» `:910-912` e «usar atual» `:919-923`, e o título na lista também é clicável `:955-966` (mesmo destino de «abrir»).
- **a9 · techne cromo/kit, funções gêmeas.** `status_bar` e `status_bar_hints` repetem tarja, linha e texto esquerdo (`techne/src/studios/chrome.rs:124-149` × `:153-197`); `rule` e `hairline` têm corpo idêntico (`techne/src/kit.rs:177-180` × `:182-185`); `techne/src/kit.rs` (486 linhas) e `ateliet/src/kit.rs` (379) são cópias divergentes (botão: raio 8 e fonte 12.5 em `techne/src/kit.rs:84` × raio 7 e fonte `UI` em `ateliet/src/kit.rs:84`; `chip`: borda em `ateliet/src/kit.rs:319` × sem borda em `techne/src/kit.rs:426`).
- **a10 · techne visual, subtítulo repetido e barra com 7 controles.** `techne/src/studios/visual.rs:126` header «visual studio», «pintura e modelagem» e logo abaixo `:191` `kit::segmented(… [("", "pintura"), ("", "modelagem")] …)`; na mesma linha convivem ComboBox de storyboard, «+», «materiais», «renda», «retícula» e «abrir em aba» (`:191-249`).
- **a11 · techne visual/materiais, o painel repete o botão que o abriu e o CTA aparece duas vezes.** botão «materiais» `techne/src/studios/visual.rs:231` → cabeçalho com ícone + «materiais» + «a biblioteca de imagens · Pinterest, pasta do cofre, coleções» `:476-478`; «abrir a biblioteca» quiet no topo direito `:487-491` e primário no vazio `:512-514`, com outra linha explicativa em `:511`; o tooltip do botão (`:231`) já dizia «A biblioteca de imagens do cofre (Pinterest incluído)».
- **a12 · techne visual/materiais, 9 gatilhos para 5 ações por cartão.** cada cartão de 176 px tem 4 microações inline — `("ref", …), ("quadro", …), ("3D", …), ("retícula", …)` em alvos de 41×14 px (`techne/src/studios/visual.rs:543-557`) — e o menu de contexto repete 4 delas + «textura do material 3D» (`:561-582`); o clique no cartão ainda dispara «ref»/«3D» (`:558-560`). 4 + 5 + 1 clique = 9 gatilhos para 5 ações.
- **a13 · techne visual, cabeçalhos ornamentais.** renda: ícone + «renda» + «a mesma receita, dois destinos» (`techne/src/studios/visual.rs:637-639`); retícula: ícone + «retícula» + «a galeria de filtros de impressão» `:689-691`; ambos repetem o rótulo dos botões `:234` e `:237`. início da pintura: «pintura» + «um storyboard, uma página de mangá, uma tela infinita — os mesmos pincéis.» `:396-398`; e os dois imports «.clip» e «PSD» usam o mesmo ícone `icons::UPLOAD` `:446`, `:451` (ícone decorativo idêntico para ações diferentes).
- **a14 · techne visual, diálogo de saída com 4 frases para 3 botões.** `techne/src/studios/visual.rs:293` («o modelo «{}» tem mudanças que ainda não estão no disco.»), `:302` («{where_to} fecha o modelo sem salvar, a não ser que você salve agora.»), `:305` (nota condicional «este modelo nunca foi salvo…») e `:319` («Esc mantém»). te = 4.
- **a15 · ateliet, barra de status acumula o que a tela já diz.** `ateliet/src/panels.rs:1593-1596` «cofre {name}» + `mode_label` («nota» · «journal» · «tracker» · «leitor», `ateliet/src/app.rs:609-619`) enquanto o ribbon já acende o modo ativo (`ateliet/src/panels.rs:203-213` e `:207`); `:1600-1608` «techne»/«techne ausente» (mesma informação do cartão do lançador); `:1613-1615` backlinks + caracteres + palavras (dois números para o mesmo texto).
- **a16 · ateliet/techne, ajuda em parágrafo e dica de arrasto repetida.** `ateliet/src/app.rs:2983-2986`: «A mesma nota em outro painel: o que escrever num aparece no outro. Arraste para mudar de lugar.» e «Arraste para mudar o painel de lugar: solte na borda de outro painel para pô-lo ao lado, acima ou abaixo, ou no meio para trocar os dois.» (130+ caracteres no hover). a mesma instrução volta em `techne/src/panels.rs:1438` e em `techne/src/studios/chrome.rs:258`.

**saldo honesto.** techne e ateliet já são contidos em cromo (tarjas de 20–22 px, sem barras de ferramentas pesadas, muito ícone sem rótulo). o que sobra é repetição de *ensino* (atalhos, explicações, contadores) e de *gatilhos* (o mesmo destino em botão, pipeline, menu e clique) — exatamente o que a navalha corta sem tirar função.

## mudanças propostas (executáveis nesta rodada)

- **m1 · `crates/anima/src/main.rs` — `fn ui`.** apagar o eyebrow `:1717-1721` e o parágrafo `:1731-1737`; fica só «escolha o modo.» (`:1723-1729`) e os cartões sobem ~77 px. remover «a suíte» `:1214-1220`.
- **m2 · `crates/anima/src/main.rs` — `fn card`.** apagar o ponto `:1325-1335` e o rótulo «instalado» `:1336-1351`; o estado ausente passa a ser dito uma vez, em `p.error` («não encontrado»), e o botão «abrir  ↵» já carrega o estado presente. ce: 4 → 1.
- **m3 · `crates/anima/src/main.rs` — `fn footer`.** trocar a linha `:1601` por só «esc sair» (o resto já está na tela) e apagar «rust · local-first» `:1664-1670`.
- **m4 · `techne/src/studios/home.rs` — `fn hub_ui`.** remover «1–5 abrem direto» `:649-651` e os hints «1–5» e «↵» `:542-545` (o keycap da linha `:246-267` e o keycap do `continue_band` já ensinam); o rodapé fica com contadores + `("n", "nova obra")`. remover a linha `:666` ao lado do eyebrow. remover «baixar» `:591-595` do frontispício (a ação é do estúdio cinema; levá-la para o menu «arquivo» de `cinema.rs`, que já existe em `techne/src/studios/cinema.rs:4107`).
- **m5 · `techne/src/studios/home.rs` — `onboarding_band` + `hub_ui` + `studio_dialogs`.** uma frase de «obra» por tela: manter a do onboarding `:476`, reduzir o vazio `:674-683` a «nenhuma obra ainda.» e apagar a frase `:705`; manter a do diálogo `:1093-1098` (é onde se decide). mover «abrir a pasta» `:700` para dentro do botão «cofre · {name}» `:601` (ou para o menu do cofre) e apagar a linha de contagem `:698`.
- **m6 · `techne/src/studios/home.rs` — `fn work_ui`.** rodapé `:802-807` fica só «esc obras»; apagar «o que cada estúdio entrega» `:869`; apagar o título do primeiro produto no nó do pipeline `:899-903` (a lista «produtos» é a fonte de verdade); o pipeline fica com papel + estado + «abrir»/«usar atual».
- **m7 · `techne/src/studios/chrome.rs` + `kit.rs`.** fundir `status_bar` e `status_bar_hints` numa só (`status_bar_hints(ui, left, &[], p)` cobre os chamadores de `cinema.rs:6857` e `dev.rs:4822,5444`); apagar `rule` de `techne/src/kit.rs:177-180` e trocar os 8 usos por `hairline`; alinhar os defaults divergentes de `kit.rs` entre techne e ateliet (ou extrair para crate comum numa próxima rodada).
- **m8 · `techne/src/studios/visual.rs` — `visual_ui`.** header `:126` vira `header(self, st, ui, "visual studio", "")` (o segmented `:191` já nomeia os modos).
- **m9 · `techne/src/studios/visual.rs` — `visual_materials`.** apagar o título + descrição `:476-478` (o painel herda o nome do botão) e a linha `:511`; manter um único «abrir a biblioteca»: o primário do vazio `:512-514`; apagar o quiet `:487-491`. nos cartões, apagar a fileira de microações `:541-557` e deixar as 5 ações no `context_menu` `:561-582` (mais o clique default `:558-560`): gatilhos por ação caem de 9 para ≤ 5 e os alvos de 14 px viram itens de 28 px.
- **m10 · `techne/src/studios/visual.rs` — `visual_lace_tool`, `visual_print_tool`, `model_exit_dialog`.** apagar os subtítulos `:639` e `:691`; no diálogo, deixar uma frase («o modelo «{}» tem mudanças não salvas. {where_to} fecha sem salvar.») e apagar `:305` e `:319`.
- **m11 · `ateliet/src/panels.rs` — `status_bar`.** remover `mode_label` `:1595` (o ribbon já acende o modo, `:203-213`), mostrar «techne ausente» só quando ausente `:1599-1608` e manter só «palavras» no lugar de caracteres + palavras `:1614-1615`. em `ateliet/src/app.rs:2983-2986`, encurtar os dois tooltips para uma linha cada («mesma nota neste e noutro painel» · «arraste para dividir ou trocar de painel»).

## prova sugerida

- **contagem antes/depois** nas cinco telas (lançador, hub, obra, visual/materiais, ateliet nota): cav, rr, ta, te e ce. alvos verificáveis: lançador ce do cartão 4 → 1 e textos de moldura 4 → 1; hub ensinos de «1–5» 4 → 1 e ocorrências de «obra junta…» na mesma tela 3 → 1; visual/materiais «abrir a biblioteca» 2 → 1 e gatilhos por cartão 9 → 5; ateliet itens na barra de status 6 → 3.
- **screenshots antes/depois** pelos ganchos que já existem (`crates/anima/src/main.rs:824` e `techne/src/app.rs:1871`): conferir 1 ação primária por tela, 0 rótulo repetido no mesmo quadro, 0 alvo clicável abaixo de 24 px.
- **teste da primeira ação (5 s):** pedir a alguém que abra o lançador e diga em voz alta o que fazer para (a) abrir o techne, (b) criar uma obra, (c) pôr uma imagem nas referências. anotar hesitações entre rótulos iguais — cada hesitação é um rr ou ta que sobrou.
- **teste do «se sumir»:** cada corte vira um item de checklist; se em uma semana de uso ninguém pedir de volta, ficou cortado; se pedirem, o retorno é tooltip ou menu, não um segundo botão.
- **regressão:** os testes existentes de `home.rs` (`a_continuacao_segue_o_ultimo_toque…`, `a_obra_diz_o_que_falta_sem_inventar`) não dependem de layout e devem continuar verdes; para os cortes de cromo, `grep` pelos rótulos removidos («1–5 abrem direto», «abrir a biblioteca», «rust · local-first») garante que não sobrou chamada órfã.

definição de pronto para esta lei (marcar tela a tela):

- [ ] nenhum rótulo aparece duas vezes no mesmo quadro (rr = 0)
- [ ] cada ação tem um gatilho principal; o resto é menu, clique na linha ou atalho (ta ≤ 1 + atalho)
- [ ] cada estado é dito por um canal + um texto (ce ≤ 2, sem ponto ornamental)
- [ ] nenhuma tela de decisão tem parágrafo explicativo; no máximo 1 linha de subtítulo (te ≤ 1)
- [ ] nenhum alvo clicável abaixo de 24 px; nada de 4 microações num cartão
- [ ] nenhuma função duplicada em `kit.rs`, `chrome.rs` ou nos dois `kit.rs` (techne × ateliet)
- [ ] o inventário antes/depois preenchido para as cinco telas, com os números caindo

## fontes

- soegaard, mads. *occam's razor: the simplest solution is always the best*. interaction design foundation (ixdf). https://interaction-design.org/literature/article/occam-s-razor-the-simplest-solution-is-always-the-best
- yablonski, jon. *designing with occam's razor* (2017). https://jonyablonski.com/articles/2017/designing-with-occams-razor
- o vídeo citado pelo dono («20 leis de ux»), prescrição da lei 12: «simplifique interfaces complexas».
