# 03 — lei de jakob

> prescrição do vídeo: «siga padrões familiares».
> fontes: jakob nielsen, *end of web design* (nng, 22 jul. 2000) e *jakob's law of the internet user experience* (nng, 2017/2023); *laws of ux*; docs de godot 4.6, zed, kicad 10 e blender 5.3; atalhos do effectcraft (skill local).
> auditoria: só leitura, 20/12/2026. citações `arquivo:linha` relativas a `anima/`.

## 1. o que é

**definição.** «os usuários passam a maior parte do tempo em outros sites. isso significa que preferem que o seu site funcione do mesmo jeito que todos os outros que já conhecem» (nielsen, 2000, tradução nossa). em desktop, troque «sites» por «apps»: ninguém chega ao ateliet ou ao techne zerado; chega com o finder, o navegador, o obsidian, o godot, o zed e o blender nos dedos.

**origem.** nielsen formulou a lei em 2000, no artigo *end of web design*, como «jakob's law of the internet user experience». ele insiste que não é lei votada nem invenção de lista: «descreve como as coisas são» (vídeo da nng, 2017). em 2023 reafirmou que vale para qualquer domínio em que a pessoa usa muitos apps diferentes — o seu é só mais um.

**mecanismo.** modelo mental e transferência de expectativa. o usuário não lê a interface do zero: aplica o que aprendeu em mil telas (⌘Z desfaz, esc sai, enter confirma, seta anda, duplo clique abre) e só repara na interface quando a transferência falha. cada falha cobra um micro-treino e um pouco de confiança; o acumulado vira «esse app é esquisito».

**duas consistências.** externa (com o sistema e com os apps que a casa imita) e interna (uma tela com a outra do mesmo produto). a suíte já é forte na interna visual — paleta, `kit`, cromo de estúdio; a dívida está no teclado, no rótulo do atalho e no foco.

**o limite.** jakob não manda copiar tudo. a casa diverge de propósito no visual (serifa, papel, minúsculas, cromo quieto) e essa é a marca; o atrito não pode morar nos reflexos.

## 2. números e critérios práticos

convenções de desktop (macos primeiro; entre parênteses, onde o app de referência confirma):

| reflexo | convenção | por que existe |
| --- | --- | --- |
| desfazer / refazer | ⌘Z / ⇧⌘Z (blender, zed, godot) | o usuário testa sem medo |
| buscar | ⌘F; no projeto ⇧⌘F (zed, godot) | mesma tecla em todo app |
| preferências | ⌘, (godot, zed, blender) | um só lugar para configurar |
| fechar aba / arquivo | ⌘W (godot, zed, obsidian) | fecha o que está na frente |
| cancelar / voltar | esc fecha modal, cancela ferramenta, limpa seleção (kicad) | saída de emergência sempre viva |
| confirmar | enter dispara a ação primária (abrir, salvar, criar) | o botão primário é o default |
| mover foco | tab / ⇧tab, com anel de foco visível | teclado alcança tudo |
| navegar lista | ↑ ↓; enter abre; delete apaga | paleta, árvore, menu |
| abrir | duplo clique (arquivo, nó com script, item) | abre sem caçar botão |
| menu de contexto | clique direito ou ⌃clique; atalho à direita | descobre sem manual |
| paleta de comandos | ↑↓ + enter + esc; atalho escrito à direita | o usuário já sabe pilotar |

apps que a casa imita (o «outro site» de quem usa a suíte):

- **obsidian (ateliet):** ⌘P comandos, ⌘O ir para arquivo, ⌘, opções, ⌘F buscar, ⌘W fechar aba, menu de contexto no clique direito. o ateliet já segue quase tudo (`ateliet/src/commands.rs:129-148`).
- **godot (dev/jogo):** f5 roda o projeto, f6 a cena, f8 para; abas 2d/3d/script/assetlib; árvore + inspetor + saída; paleta ⇧⌘P. no mac o godot remapeia play para ⌘B; a suíte mantém f5/f6/f8 e ensina no tooltip (`techne/src/studios/dev.rs:1642-1658`) — divergência visível, aceitável.
- **zed (dev/código):** ⇧⌘P paleta, ⌘P ir para arquivo, ⌘F buscar, ⇧⌘F buscar no projeto, ⌘S salvar, ⌘` terminal, ⌘, opções.
- **kicad (dev/placa):** esc cancela a ferramenta ativa e volta à seleção; outro esc limpa a seleção; x roteia trilha, a adiciona símbolo, w desenha fio; clique direito abre contexto.
- **blender (modelagem):** tab alterna objeto/editar, g/r/s transformam, ⇧A adiciona, f3 busca, ⌘Z/⇧⌘Z; letra solta só no viewport, nunca em campo de texto.
- **effectcraft (cinema):** espaço reproduz, f9 easy ease, setas movem, delete apaga, ⌘D duplica, ⌘Z/⇧⌘Z, paleta com atalho à direita.

critérios mensuráveis (medidos por leitura hoje):

- **70** linhas com `Ctrl+` literal em strings de `ateliet/src`, `techne/src` e `crates/anima/src` (26 + 44 + 0); `format_shortcut` aparece 10 vezes e só em paletas e configurações. num mac, menu dizendo «Ctrl+C» está errado: o reflexo é ⌘C. meta: **0**.
- **2** atalhos para a mesma paleta: ⌘P no ateliet e nas notas (`ateliet/src/commands.rs:465-468`), ⇧⌘P no dev (`techne/src/studios/dev.rs:2832-2833`). cada app copia a sua referência (obsidian usa ⌘P; zed e godot, ⇧⌘P), mas dentro da suíte a mesma paleta troca de tecla conforme o estúdio. meta: aceitar as duas nos dois lugares.
- **0** chamadas a `widget_info` em ateliet e techne: botões e linhas pintados à mão não têm rótulo de acessibilidade.
- meta de aceite: todo modal fecha com esc e confirma com enter; toda paleta aceita ↑↓/enter/esc; todo ícone crítico tem tooltip com a tecla quando houver.

sinais de que a lei está sendo violada (procure em qualquer tela nova):

- o menu de contexto ou o tooltip diz uma tecla que o app não escuta, ou diz «Ctrl» num mac.
- um diálogo com campo de texto não fecha com esc, ou o botão primário não responde a enter.
- a paleta lista itens com destaque, mas enter executa outro item (ou as setas não andam).
- o rodapé anuncia um atalho que só funciona com o mouse fora do campo, ou some quando o usuário mais precisa.
- uma tela usa «Ctrl+W» para fechar e outra usa «⌘W» para a mesma coisa.

## 3. regras de aplicação (ui desktop em egui)

1. **teclado primeiro, mouse em paralelo.** honre ⌘Z/⇧⌘Z, ⌘S, ⌘F, ⌘W, ⌘, em todas as telas; o mouse nunca é o único caminho para uma ação primária.
2. **esc cancela, enter confirma.** esc fecha modal, cancela ferramenta e limpa seleção; enter dispara o botão primário. consuma a tecla depois de agir para ela não vazar para a tela de baixo.
3. **paleta é uma gramática só.** ↑↓ anda, enter executa o item destacado, esc fecha, clique também escolhe, rodapé ensina as teclas. escolha um atalho (ou aceite os dois) e propague.
4. **rótulo de atalho é gerado, não digitado.** `ctx.format_shortcut` em menus, tooltips, estados vazios e rodapés; «Ctrl+» literal no código é dívida.
5. **seleção e gesto.** setas andam na lista, enter ou duplo clique abre, clique direito abre menu de contexto, clique do meio fecha aba; digitar num campo desliga atalhos de letra.
6. **tab é sagrado.** tab/⇧tab move o foco; só o viewport de um editor modal (3d, quadro) pode interceptar, com a tecla escrita na tela.
7. **foco visível e nomeado.** todo widget pintado à mão mostra anel de foco quando `has_focus()` e declara `widget_info` (papel + rótulo).
8. **onde a casa diverge, ensine.** keycap no rodapé, número no índice, tooltip com a tecla: a divergência vira recurso aprendido em vez de armadilha.

## 4. como anima, ateliet e techne estão hoje

**o que já fala jakob:**

- **anima, teclado do lançador:** `1` ateliet, `2` techne, enter abre, `t` tema, esc sai (`crates/anima/src/main.rs:1681-1707`), tudo escrito no rodapé (`:1601`); duplo clique no cartão abre (`:1426-1428`) e o botão diz «abrir  ↵» (`:1414`). o modal de atualização fecha por `modal.should_close()` (`:1190`). bom.
- **ateliet, atalhos padrão:** ⌘N, ⌘E, ⌘S, ⌘W, ⌘F, ⌥⌘F, ⇧⌘F, ⌘O, **⌘,**, ⌘⇧J, ⌘⇧T, ⌃tab/⌃⇧tab (`ateliet/src/commands.rs:126-150`). o editor ainda aceita `hotkeys.json` no formato do obsidian (`:225-247`).
- **ateliet, paleta modelo:** ↑↓ (`:641-646`), enter executa e consome a tecla (`:773-782`), esc fecha (`:649`), atalhos como keycaps via `format_shortcut` (`:584-590`), rodapé «↑↓ navegar · ↵ executar · esc fechar» (`:758-767`). é a referência interna a copiar.
- **ateliet, diálogos e gestos:** `ask_dialog` confirma com enter e cancela com esc (`ateliet/src/panels.rs:1681-1686`); esc fecha configurações (`:1758`, tooltip `:1793`), limpa seleção na árvore (`:420-422`) e fecha busca (`ateliet/src/commands.rs:459-463`); clique do meio fecha aba (`ateliet/src/panels.rs:1311-1313`).
- **techne, índice que ensina:** «1–5 abrem direto» (`techne/src/studios/home.rs:650`), hub consome `1..5`, enter/c e n (`:714-753`), rodapé em keycaps (`:542-551`, `techne/src/studios/chrome.rs:153-197`), «o número é o atalho» (`home.rs:246`); esc volta da obra (`home.rs:790-796`, rodapé `:805`).
- **techne, dev/jogo e host:** ⌘Z/⇧⌘Z e f5/f6/f8 em `dev.rs:1598-1616` e `:1629-1631`, com tooltip «play (f5)», «pausar / seguir (f6)», «parar (f8)» (`:1642-1658`); árvore do jogo com menu de contexto (`:1866-1881`) e duplo clique no script (`:2361-2363`); o host garante ⌘Z/⇧⌘Z em todo estúdio (`techne/src/app.rs:2236-2239`, `techne/src/studios/history.rs:737-768`).

**o que foge do padrão:**

- **anima sem setas:** o lançador alterna os dois modos só por clique ou `1`/`2`; ←/→ não fazem nada (`crates/anima/src/main.rs:1682-1690`). quem chega pelo teclado espera andar entre cartões.
- **rótulo «Ctrl+» num app de mac:** menu de contexto do editor com «Ctrl+X/C/V/A/B/I» (`ateliet/src/editor.rs:1850-1875`); barra de abas com «Ctrl+W», «Ctrl+Tab», «Ctrl+Shift+Tab» (`ateliet/src/panels.rs:1317`, `:1409`, `:1412`); estado vazio com «Ctrl+N/ Ctrl+O» (`:1635`); techne com «Desfazer (Ctrl+Z)» e «Refazer (Ctrl+Shift+Z)» (`techne/src/board_ui.rs:1099-1104`, `techne/src/images_ui/moodboard.rs:2422-2427`, `:2609`). a própria paleta do mesmo app usa `format_shortcut`.
- **duas paletas, dois comportamentos:** a do dev tem `palette_sel`, pinta a linha selecionada (`techne/src/studios/dev.rs:3462`), mas não trata ↑↓ e o enter pega sempre `filtered.first()` (`:3451-3453`), ignorando a seleção; não há rodapé de teclas. a do ateliet é completa.
- **«nova obra» sem esc:** enter cria (`home.rs:1137-1140`) e a dica diz «↵ cria» (`:1150`), mas esc não fecha; só o x da janela (`:1085-1089`) e o botão «cancelar» (`:1145-1148`).
- **«enviar para obra» sem enter nem esc:** só clique em «enviar» ou «cancelar» (`home.rs:1181-1226`); é um diálogo sem campo de texto, onde enter deveria ser o caminho.
- **dev/saída sem enter:** `exit_dialog` aceita esc como cancelar (`techne/src/studios/dev.rs:992-997`), mas «salvar» (primário) e «descartar» só respondem a clique (`:982-990`).
- **placa e esquema sem esc:** as ferramentas `SchTool` e `PcbTool` só trocam pelo rail (`dev.rs:4593-4600`, `:5103-5110`); não há esc para cancelar a ferramenta e voltar à seleção, como no kicad — `Escape` em `dev.rs` só aparece no `exit_dialog`.
- **tab sequestrado:** com storyboard ou moodboard aberto, `raw_input_hook` remove todo `Tab` dos eventos (`techne/src/app.rs:1911-1938`) e alterna o modo foco; fora do canvas o tab deixa de andar. no blender tab só age no viewport.
- **foco invisível e sem nome:** `icon_button_sized`, `Row::show` e `menu_entry` são pintados à mão e nunca checam `has_focus()` nem chamam `widget_info` (`ateliet/src/kit.rs:33`, `:165`, `:341`; `techne/src/kit.rs:33`, `:241`, `:448`). no egui 0.38 `Sense::click()` é focável e enter/espaço geram clique, mas a tela não mostra onde está o foco e o leitor de tela não sabe o que é.
- **⌘, existe e não se anuncia:** o atalho funciona (`techne/src/commands.rs:170`), mas o botão de engrenagem do hub só diz «configurações» (`home.rs:574`), sem a tecla; e o botão do histórico anuncia «⌘Z · ⇧⌘Z» (`techne/src/studios/mod.rs:639-649`), teclas que desfazem e refazem sem abrir o painel.

## 5. mudanças propostas (executáveis nesta rodada)

- **m1 — rótulo de atalho único.** criar `shortcut_label(ctx, Modifiers, Key)` no `kit` dos dois apps (ou usar `ctx.format_shortcut` direto) e trocar todo literal: `ateliet/src/editor.rs` `editing_extras` (`Cmd+X/C/V/A/B/I`), `ateliet/src/panels.rs` `tab_bar` (⌘W, ⌃tab, ⌃⇧tab), `empty_state` (⌘N, ⌘O via `default_shortcut`), `techne/src/board_ui.rs:1099-1104`, `techne/src/images_ui/moodboard.rs:2422-2427,2609`. aceite: `grep -rn '"[^"]*Ctrl+' ateliet/src techne/src` vazio.
- **m2 — paleta do dev igual à do ateliet.** em `techne/src/studios/dev.rs` `palette_ui`: ler ↑/↓ e pgup/pgdn, atualizar `self.palette_sel` (zerar quando a query muda), enter executar `filtered.get(self.palette_sel)`, pintar seleção, rodapé com «↑↓ navegar · ↵ executar · esc fechar». em `codigo` (`:2832-2833`) aceitar também ⌘P; em `ateliet/src/commands.rs:465` aceitar também ⇧⌘P (os dois abrem a mesma paleta).
- **m3 — esc e enter nas ferramentas do dev.** `exit_dialog` (`dev.rs:922-1002`): enter sem campo focado devolve `AskChoice::Save` e a dica vira «↵ salvar · esc cancelar». em `schematic` e `board`: consumir esc quando `!egui_wants_keyboard_input()`; se `sch_tool`/`pcb_tool` não for `Select`, voltar a `Select`; senão, limpar a seleção. aceite: esc sai de «fio» e «trilha»; segundo esc desmarca.
- **m4 — diálogos do hub com teclado.** `home.rs` `studio_dialogs`: esc cancela `new_work` e `pending_asset`; enter com `chosen.is_some()` dispara `send` em «enviar para obra»; linha de dica «esc cancelar · ↵ enviar».
- **m5 — tab de volta.** em `techne/src/app.rs` `raw_input_hook`, só interceptar `Tab` quando o canvas do quadro/moodboard tiver foco (flag ligada no clique do canvas, desligada ao sair) ou quando `!ctx.any_popup_open()` e o ponteiro estiver sobre o canvas; escrever «tab foco» no rodapé do quadro. se não couber, trocar o modo foco para ⌃espaço (blender: maximizar área) e anunciar.
- **m6 — anima com setas e foco.** em `Anima::ui` (`crates/anima/src/main.rs:1682-1706`) consumir `ArrowLeft`/`ArrowRight` alternando `selected`; rodapé «← → escolher · enter abrir · esc sair» (`:1601`). em `paint_button` (`:683-743`) e `card` (`:1284-1300`): anel de foco de 1,5 px quando `resp.has_focus()` e `resp.widget_info(...)` com papel e rótulo.
- **m7 — foco visível no kit.** `Row::show`, `icon_button_sized`, `menu_entry` e `primary/button/quiet` ganham contorno de foco quando `has_focus()` e `widget_info` (botão/linha + rótulo); a engrenagem do hub vira «configurações (⌘,)» (`home.rs:574`) e o tooltip do histórico vira «abrir histórico · ⌘Z desfaz · ⇧⌘Z refaz» (`mod.rs:639-649`).

## 6. prova sugerida

- **estática:** contagem antes/depois de `"…Ctrl+` (70 → 0 em strings visíveis), `format_shortcut` sobe de 10; `grep -n "Escape" techne/src/studios/dev.rs` passa a mostrar `schematic` e `board`.
- **testes de lógica pura (sem janela):** extrair `palette_step(sel, len, delta)` e testar volta e clamp; testar `hub_key` já existente (`home.rs:1430-1434`) e um `dialog_key` para esc/enter dos diálogos; em `ateliet/src/commands.rs:805-832` os atalhos padrão já têm teste — acrescentar ⌘, e a paleta.
- **harness egui (como `ateliet/src/live.rs`):** injetar teclas e conferir estado: paleta do dev com ↓ + enter abre o segundo item; esc fecha; `exit_dialog` com enter salva.
- **roteiro manual só com teclado (8 capturas em `docs/evidencia/ux-03-*.png`):** anima ← → enter; ateliet ⌘P, ↓↓, enter, esc; ⌘, abre e esc fecha; clique direito no editor mostra ⌘C/⌘V; techne hub `1`–`5`, `n` + esc, enter; «enviar para obra» só com setas/enter/esc; dev código ⇧⌘P e ⌘P abrem a mesma paleta, esc fecha; dev jogo altera a cena, fecha a janela e enter salva; placa esc sai da trilha; moodboard com tab fora do canvas anda o foco.
- **critério de aceite:** cada item do roteiro passa sem tocar no mouse (salvo o próprio clique que abre menu de contexto); no mac nenhuma tela mostra «Ctrl+».

fontes consultadas: nngroup.com/articles/end-of-web-design/ · uxtigers.com/post/jakobs-law · lawsofux.com/jakobs-law/ · docs.godotengine.org/en/4.6/tutorials/editor/default_key_mapping.html · zed.dev/docs/getting-started · docs.kicad.org/10.0/en/pcbnew/pcbnew.html · docs.blender.org/manual/en/latest/interface/keymap/blender_default.html · skill local do effectcraft (referências de comandos).
