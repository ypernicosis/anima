# 19 · carga cognitiva

> prescrição do vídeo: **revele a complexidade aos poucos**. a lei mede o gasto de memória de trabalho
> antes da tarefa. auditoria do código em 2026-12-20; alvos a validar com pessoas.

## 1. o que é

**definição.** carga cognitiva é o esforço que a memória de trabalho sustenta enquanto alguém lê,
decide e executa. a *cognitive load theory* (CLT), de John Sweller, parte de uma arquitetura: a
memória de trabalho é limitada em capacidade e duração; a de longo prazo guarda esquemas que dispensam
esse limite. quando tela, lembrança e decisão passam do limite, o usuário não desiste por preguiça:
perde o fio (objetivo, termo, passo) e erra.

**origem.** Sweller (1988, *Cognitive Science* 12(2), 257–285) mostrou que aprender resolvendo
problemas por tentativa e erro sobrecarrega a memória de trabalho, comparado a estudar exemplos
resolvidos. em 1994 separou três cargas; em 2019 o grupo revisou a taxonomia:

| carga | o que é | quem controla |
| --- | --- | --- |
| intrínseca | dificuldade inerente: quantos elementos precisam ser processados juntos (*element interactivity*) e o que a pessoa já sabe | a tarefa e a experiência; o design dosa, pré-treina, segmenta |
| extrínseca | esforço imposto por como a informação foi apresentada: procurar, decifrar jargão, reconciliar repetição, guardar o lugar | o design |
| germânica | em 1994, o esforço de construir esquema; em Sweller, van Merriënboer & Paas (2019), os recursos de memória dedicados à própria carga intrínseca | não é mais fonte independente; o que o design mexe é a extrínseca |

**mecanismo.** três efeitos sustentam a lei: *atenção dividida* (o olho salta entre lugares para
entender um controle), *redundância* (repetir a mesma informação em texto, rótulo e rodapé não
reforça: soma carga) e *reversão por expertise* (o andaime do novato atrapalha o veterano). "revelar
aos poucos" é alinhar o visível com a decisão presente e deixar o avançado a um passo nomeado —
divulgação progressiva: adiar o avançado para uma tela secundária. **o que não pede:** interface vazia
nem esconder recurso de quem usa todo dia; pede cortar o que só o design explica.

## 2. números e critérios práticos

memória de trabalho: cerca de **4 unidades novas que interagem** (Cowan, 2001) — não 7; o "7±2" de
Miller (1956) vale para itens pouco interativos e não é cota de botões. alvos abaixo = heurística da
casa, não lei empírica:

| critério | alvo prático | como medir |
| --- | --- | --- |
| controles visíveis | tela de decisão (lançador, hub, vazio): ≤ 4–7 alvos, 1 ação primária; barra de estúdio: ≤ 12–14 (menu conta 1) | contar alvos no primeiro quadro |
| decisões simultâneas | ≤ 4 grupos de escolha; o resto em aba, menu ou próximo passo | contar grupos, não botões |
| texto | ajuste em 1 frase, ≤ ~90 caracteres; título não se repete em eyebrow + H1 + subtítulo | contar caracteres, linhas e títulos por bloco |
| jargão | 0 termo não traduzido na entrada (`vault`, hash, commit, GLSL, `upstream`); 1 nome por conceito | lista fechada; grep no código |
| divulgação progressiva | ≤ 2 níveis; fechado por padrão; o gatilho nomeia o conteúdo ("detalhes técnicos"); o de toda tarefa nunca some | contar `CollapsingHeader`/popups, ler rótulos |
| reconhecer > lembrar | opção nomeada; atalho no item que ele aciona; ícone ambíguo ganha rótulo; tooltip só completa | teste de 5 s (seção 6) |
| consistência | mesmo nome, posição e ícone para a mesma ação; ícones distintos para ações opostas | revisão lado a lado |

**reduzir a extrínseca:** corte texto redundante, jargão, densidade e decisões simultâneas; agrupe o
avançado atrás de um gatilho nomeado ("detalhes", "ajuste fino"), fechado por padrão, em até 2 níveis
(Nielsen, 2006). consistência: um conceito, um nome, um ícone; o mesmo ícone não pode ser "exportar" e
"baixar da internet". reconhecer > lembrar: opção nomeada e atalho no próprio item.

## 3. regras de aplicação (egui desktop)

1. **uma tela, uma decisão, uma ação primária** (`kit::primary`; `kit.rs:51`); o resto é menu ou aba.
2. **cromo:** ≤ 1 linha de menus/abas/ferramentas e ≤ 1 de contexto; subtítulo vira tooltip.
3. **fechado por padrão (≤ 2 níveis):** código, hash, repo e ajuste fino em popup ou
   `CollapsingHeader`; o gatilho nomeia o conteúdo.
4. **um nome por conceito:** "cofre" (não "vault"), "baixar vídeo" (não "baixar"), "exportar MP4".
5. **corte a repetição:** cada dado num lugar; descrição em 1 frase; o que repete o título, apague.
6. **reconhecer > lembrar:** atalho no item (`abrir ↵`), tecla só do que funciona ali; ícone ambíguo
   ganha rótulo.
7. **formação em 1 frase acionável e temporária** (`home.rs:458-492`); o especialista mantém o atalho.
8. **nada reflui sem ação:** selecionar não muda layout; trocar de modo é anunciado, não silencioso.

## 4. como o anima/ateliet/techne estão hoje

o que já está certo: o log de atualização fica atrás de "Detalhes da atualização"
(`ateliet/src/panels.rs:2088`, `techne/src/panels.rs:2195`), o `kit::setting` põe rótulo à esquerda e
controle à direita (`techne/src/kit.rs:322-340`). mas divulgação progressiva é exceção: só 3
`CollapsingHeader` na suíte inteira (duas de atualização e "referências",
`techne/src/board_ui/studio.rs:76`).

1. **lançador, texto demais para duas opções:** eyebrow "o lugar de escolher"
   (`crates/anima/src/main.rs:1719`), display "escolha o modo." (`:1726`) e subtítulo "o mesmo vault,
   dois jeitos de trabalhar." (`:1734`) dizem o mesmo; os cartões repetem `craft()` (`:1360-1366`) e
   `description()` (`:1367-1374`; `crates/anima-core/src/lib.rs:54-65`); a tela diz "vault" (`:1444`,
   `:1475`, `:1532`, `:1734`) e o resto da suíte diz "cofre" (`ateliet/src/panels.rs:1594`, `:2004`;
   `techne/src/studios/mod.rs:595`). ainda: `:1744-1748` alterna cartões 58/42 e reflui o "abrir ↵"
   (`:1406-1422`); o rodapé traz `t tema` (`:1601`, duplicando "claro/escuro" no topo) e "rust ·
   local-first" (`:1664-1670`).
2. **lançador, modal de atualização = log cru:** `main.rs:1136-1155` mostra
   `self.update.log.join("\n")` em quadro de 320 px, com "suíte em … (monorepo)" (`:957-961`),
   "conferindo assinatura em …" (`:972-975`) e "assinatura válida · chave {} · versão {} · artefato
   confere (sha256)" (`:992-1001`); o veredito só vem depois (`:1160-1175`).
3. **techne hub, contagem repetida e frase-manifesto:** "1–5 abrem direto"
   (`techne/src/studios/home.rs:650`) repete os keycaps (`:247-267`) e o rodapé (`:542`); as contagens
   `:666` ("N em montagem") e `:698` ("N notas do ateliet · N produtos techne · N mídias") repetem as
   linhas de estúdio (`:292-301`) e o rodapé (`:538-541`); `:705` diz "o cofre é a fonte da verdade";
   "baixar" (`:591-595`) troca `st.kind = Kind::Cinema` sem avisar.
4. **cinema, ~20 controles em 36 px e 27 antes do canvas:** painel de topo
   (`techne/src/studios/cinema.rs:6845-6851`) com `top_bar` (`:4103-4364`): 6 menus (`:4107`, `:4155`,
   `:4179`, `:4223`, `:4230`, `:4270`), 4 workspaces (`:4291-4295`), 7 ferramentas (`:4299-4313`),
   "exportar MP4" (`:4333`), "baixar vídeo" com o mesmo ícone `DOWNLOAD` (`:4338-4350`); acima,
   `techne/src/studios/mod.rs:552-654` soma 7 alvos e o subtítulo decorativo (`:6787`).
5. **cinema, abas + gaveta + sub-abas:** `cinema.rs:5122-5157` junta "prévia | propriedades" à gaveta
   de efeitos fixa de 250 px (`:5140`); em propriedades, 5 sub-abas (`:5302-5309`); em `effects_panel`
   (`:5702-5891`), 6 efeitos, "na camada", "presets nomeados" e campo de nome; o rim light abre 9
   controles, 4 `DragValue` sem rótulo e "normal DirectX" (`:3921-3989`). o rodapé (`:6842`) põe 5
   atalhos em texto corrido 9,5 px (`chrome.rs:124-149`), sem `status_bar_hints` (`:153-197`).
6. **dev/placa, três níveis e 12 chips sempre visíveis:** abas + "simulação dc"
   (`techne/src/studios/dev.rs:3528-3542`); menus, "atualizar placa" e contadores (`:4395-4455`); 12
   chips (R, C, L, D, LED, NPN, PNP, Y, J, V, GND, IC) + "rótulo" + "colocar", todos com o ícone
   `COMPONENT` (`:4457-4504`, `:4474`); rail de 4 ferramentas (`:4581-4591`), propriedades, netlist e
   zoom (`:4825-4875`): quase 30 alvos.
7. **dev/assetlib, GLSL e quatro passos técnicos sempre abertos:** `dev.rs:4363-4386` traz "copiar
   GLSL", o shader inteiro em `TextEdit` de 16 linhas (`:4383`) e "como usar" com "opengl (verde para
   cima)", `u_light`, `u_behind`, `u_flip_green` (`:4385`); a aba se chama "assetlib" ao lado de "2d",
   "3d", "script" (`:1636`).
8. **configurações, 9 páginas no ateliet, 10 no techne:** `ateliet/src/panels.rs:1763`,
   `techne/src/panels.rs:1778`. com cena, `wallpaper_page` (`ateliet/src/settings_pages.rs:265-343`,
   espelho em `techne/src/settings_pages.rs:265-472`) + "Cores e tipografia"
   (`ateliet/src/panels.rs:1811-1856`) põem 14 controles na mesma rolagem (até 17 com efeito) e
   descrições de 150+ caracteres ("Sem desfoque: uma lavagem uniforme.",
   `ateliet/src/settings_pages.rs:324`), além de sintaxe em "Links em Markdown" (`:51`).
9. **atualização, botão de desenvolvedor na linha principal:** `ateliet/src/panels.rs:2130-2132` e
   `techne/src/panels.rs:2230-2232` deixam "Escolher pasta…" ao lado de "Fechar" em qualquer estado; o
   diálogo é "Pasta do repositório do Ateliet/Techne" (`:2139` / `:2239`).

## 5. mudanças propostas (executáveis nesta rodada)

| # | arquivo · função | mudança | achado |
| --- | --- | --- | --- |
| 1 | `crates/anima/src/main.rs` · `update_modal` (`:1078-1193`) | status curto em cima; log inteiro em `CollapsingHeader::new("detalhes técnicos").default_open(false)` | 2 |
| 2 | `crates/anima/src/main.rs` · `ui` e `card` (`:1716-1737`, `:1360-1374`) | remover eyebrow "o lugar de escolher" e `craft().to_uppercase()`; fica "escolha o modo." + "o mesmo cofre, duas formas de trabalhar."; "vault" → "cofre" em `:1444`, `:1475`, `:1532`, `:1734` | 1 |
| 3 | `crates/anima/src/main.rs` · `ui` (`:1744-1748`), `footer` (`:1589-1671`) | largura fixa dos cartões (seleção já se distingue por borda e fundo, `:1296-1315`); apagar "rust · local-first" (`:1664-1670`) e `t tema` (`:1601`) | 1 |
| 4 | `techne/src/studios/home.rs` · `hub_ui` | remover "1–5 abrem direto" (`:649-651`) e o bloco `:697-705`; "abrir a pasta" vai para o menu do cofre (`:601`); "baixar" → "baixar vídeo", tooltip "abre o cinema › baixar" (`:591`) | 3 |
| 5 | `techne/src/studios/mod.rs` · `header` (`:580-583`) | não pintar `subtitle`; vira tooltip do breadcrumb (some `cinema.rs:6787` e `dev.rs:5656`) | 4 |
| 6 | `techne/src/studios/cinema.rs` · `top_bar` (`:4103-4364`) | "baixar vídeo" vai para o menu "arquivo" (`:4107-4154`) com ícone próprio; remover "W×H · fps" (`:4351-4360`), repetido na aba prévia (`:5219-5263`) | 4 |
| 7 | `techne/src/studios/cinema.rs` · `cinema_ui` (`:6842`) | trocar a string de 5 atalhos por `status_bar_hints` com 3 pares: `espaço`/play, `i·o`/in·out, `⌘D`/duplicar | 5 |
| 8 | `techne/src/studios/cinema.rs` · `RightTab` (`:2114-2127`), `right_panel` (`:5122-5157`), `effect_controls` (`:3921-3989`) | "efeitos" vira 3ª aba no lugar da gaveta fixa; rotular os 4 `DragValue` do rim light e esconder "normal DirectX" atrás de "mais" | 5 |
| 9 | `techne/src/studios/dev.rs` · `schematic` (`:4395-4504`) | 12 chips viram botão "+ componente" com menu em 4 grupos (passivos, ativos, fontes e terra, conectores) + "rótulo" dentro; contadores (`:4443-4453`) em tooltip | 6 |
| 10 | `techne/src/studios/dev.rs` · `assets` (`:4363-4387`), `jogo` (`:1636`) | shader (`:4383`) e "como usar" (`:4385`) em `CollapsingHeader::new("detalhes técnicos (GLSL)").default_open(false)`; "assetlib" → "luz" | 7 |
| 11 | `ateliet/src/panels.rs` · `update_window` (`:2130-2132`), `techne/src/panels.rs` (`:2230-2232`) | "Escolher pasta…" para dentro do `CollapsingHeader` "Detalhes da atualização" (`:2088` / `:2195`); linha principal só com ação do estado + "Fechar" | 9 |
| 12 | `ateliet/src/settings_pages.rs` · `wallpaper_page`, `techne/src/settings_pages.rs` | visíveis: tipo de fundo, cena/arquivo, "Animar"; "Tratamento da imagem", "Janela", "Papel", "Escurecer", "Mover" em `CollapsingHeader::new("ajuste fino").default_open(false)`; cortar "Sem desfoque: uma lavagem uniforme." (`:324` / `:431`) | 8 |

## 6. prova sugerida

- **contagem antes/depois** (no PR): lançador 9 alvos e 3 camadas de título → ≤ 9 e 1; `"vault"`
  visível 4 → 0; hub 5 ações no topo e o mesmo dado em 3 lugares → 1; cinema 20 alvos na barra → ≤ 14
  (7 no cabeçalho → 6); Aparência 14–17 controles → ≤ 7; `CollapsingHeader` na suíte 3 → ≥ 7.
- **teste de 5 segundos:** mostrar lançador e hub por 5 s; "o que dá para fazer aqui?"; contar quantos
  dos 3 itens esperados (continuar, escolher estúdio, nova obra) a pessoa nomeia.
- **primeira ação, 5 pessoas × 3 tarefas:** "criar uma obra no techne", "trocar o tema para escuro",
  "baixar um vídeo para o cofre"; medir tempo até o 1º clique, erros e ajuda, antes e depois.
- **revisão de texto:** `grep -rn '"vault' crates/anima/src/main.rs` sem rótulo; "Escolher pasta…" só
  em "Detalhes da atualização"; "cofre" e "baixar vídeo" iguais nas três telas.
- **regressão:** `cargo test --workspace` (testes de rótulos e atalhos em
  `crates/anima/src/main.rs:1854` e `techne/src/studios/home.rs:1412`).
- **honestidade:** alvos da seção 2 são heurísticos até o teste com pessoas; sem ganho no teste de
  primeira ação, a mudança não entra só porque "parece mais limpa".

## fontes

- Sweller, J. (1988). Cognitive load during problem solving: Effects on learning. *Cognitive Science*, 12(2), 257–285. doi:10.1207/s15516709cog1202_4
- Sweller, J. (1994). Cognitive load theory, learning difficulty, and instructional design. *Learning and Instruction*, 4(4), 295–312. doi:10.1016/0959-4752(94)90003-5
- Sweller, J., van Merriënboer, J. J. G., & Paas, F. (2019). Cognitive architecture and instructional design: 20 years later. *Educational Psychology Review*, 31(2), 261–292. doi:10.1007/s10648-019-09465-5
- Cowan, N. (2001). The magical number 4 in short-term memory: A reconsideration of mental storage capacity. *Behavioral and Brain Sciences*, 24(1), 87–114.
- Nielsen, J. (2006, 3 de dezembro). Progressive disclosure. Nielsen Norman Group. https://www.nngroup.com/articles/progressive-disclosure/
