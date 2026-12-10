# agentes — carteiras de trabalho

> cada agente tem um dono de arquivos, um contrato e uma prova. agente que não
> mostra prova não terminou.

## regras comuns

- Trabalhar no worktree indicado, nunca no checkout principal do outro agente.
- `cargo fmt` antes de entregar; `cargo check` e `cargo test` verdes.
- Commit pequeno, mensagem no imperativo e em minúsculas.
- Não tocar em arquivos de outro agente. Se precisar, pedir ao orquestrador.
- Nada de código GPL copiado. Comportamento sim; texto não.
- Toda decisão difícil vai para `anima/docs/DECISOES.md` (ou comentário no
  código, se for local).
- A prova é: diff, saída de comando, screenshot ou teste. "Ficou pronto" sem
  prova não conta.

## a1 — ateliet, fronteira

**missão.** tirar do ateliet o que agora é do techne, para não existir função
repetida: Scriptorium (livros/enredo/mundo/mapas), editor de storyboard e modo
de biblioteca de imagens. O ateliet fica com notas, journal, leitor, tracker e
a leitura de mídia do vault.

**donos.** `ateliet/src/app.rs`, `ateliet/src/commands.rs`,
`ateliet/src/settings_pages.rs`, `ateliet/src/sc/**`,
`ateliet/src/board_ui/**`, `ateliet/src/images_ui/**`, `ateliet/Cargo.toml`,
`ateliet/README.md`.

**prova.** `cargo check` e `cargo test` verdes; `README` atualizado; um
relatório `anima/docs/DEDUP_ATELIET.md` com o antes/depois de linhas e a lista
do que saiu. Se a remoção completa não fechar, entregar a auditoria + o menor
corte que compile e explicar o resto.

## a2 — cinema (EffectCraft)

**missão.** dar ao cinema a cara do EffectCraft, nas cores do ateliet, sem
perder o motor: barra de ferramentas, dock projeto/viewer/propriedades,
linha do tempo + fila de renderização, estado vazio com "nova composição",
painel de efeitos pesquisável, atalhos (espaço, setas, I/O, Delete).

**donos.** `techne/src/studios/cinema.rs`, `techne/core/src/compositor*` (só o
necessário), `techne/src/studios/chrome.rs` (só adições).

**prova.** `cargo test -p techne studios::cinema` verde; screenshot do estado
vazio e de uma composição com camadas; `anima/docs/evidencia/cinema-*.png`.

## a3 — visual/modelagem (Blender)

**missão.** dar ao modo modelagem a gramática do Blender: abas de workspace,
viewport com grade/eixos/gizmo, outliner, propriedades, barra de ferramentas,
modo objeto/editar, atalhos G/R/S/Tab/Shift+A/X/E, criar primitivas e
selecionar faces. Cores do ateliet.

**donos.** `techne/src/studios/model.rs`, `techne/src/studios/visual.rs`,
`techne/core/src/model/**` (só o necessário).

**prova.** testes verdes; screenshot de objeto e de modo editar; doc de
paridade `anima/docs/evidencia/visual-*.png` + `PARIDADE.md` atualizado.

## a4 — dev (Godot + Zed + KiCad)

**missão.** transformar o dev studio numa casa com três modos explícitos:
**jogo** (cara do Godot: scene tree, inspector, output, play), **código**
(cara do Zed: árvore, abas, breadcrumbs, command palette, editor com números
de linha e highlight) e **placa** (cara do KiCad: esquema/placa, rail,
camadas, DRC). O código do jogo abre no modo código; o modo código conhece o
projeto do jogo.

**donos.** `techne/src/studios/dev.rs` e novos `techne/src/studios/dev/**`.
Não tocar em `cinema.rs` nem `model.rs`.

**prova.** testes verdes; screenshots dos três modos; `PARIDADE.md` com o que
é L0/L1/L2.

## a5 — home/ux

**missão.** revisar o hub e o cromo: hierarquia, densidade, estados vazios,
atalhos, onboarding de primeiro uso. O hub deve dizer "escolha o estúdio" e
mostrar o último trabalho em uma linha. Refinar `chrome.rs` sem quebrar a API.

**donos.** `techne/src/studios/home.rs`, `techne/src/studios/chrome.rs`,
`techne/src/studios/mod.rs` (só o header), `techne/docs/UX.md`.

**prova.** antes/depois em screenshot; doc com princípios, mapa de atalhos e
uma lista de fricções medidas (cliques/keystrokes).

## a6 — marca (anima + engrenagem do techne)

**missão.** criar a identidade da anima (símbolo, logotipo, lockups, ícones,
paleta, folha de construção) e transformar a marca do techne com a estética
de engrenagens, mantendo as três cores e a tipografia. Tudo gerado por código.

**donos.** `anima/brand/**`, `techne/brand/**`.

**prova.** SVGs válidos, `brand/README.md` atualizado, PNGs de conferência,
commits separados por marca.

## a7 — inspiração (biblioteca de imagens)

**missão.** olhar a biblioteca real do usuário (`Minha_Biblioteca`,
`desenhos`, `Lady of Steel`) e extrair paletas, motivos, texturas e soluções
de composição. Produzir um moodboard e um `design/INSPIRACAO.md` com cores
medidas (hex) e regras que evitam genérico/IA slop.

**donos.** `anima/design/**`.

**prova.** amostras de imagem com hex extraído, moodboard PNG, doc com pelo
menos 8 decisões de design justificadas por uma referência.

## a8 — qa

**missão.** caçar bugs e provar que o conjunto funciona: testes de unidade e
integração, smoke test dos modos, `clippy`, `fmt`, CI do github, matriz de
paridade. Escrever `anima/docs/QA.md` com o que foi testado e o que falta.

**donos.** `anima/tests/**`, `.github/workflows/**`, `anima/docs/QA.md`,
`techne/tests/**` (novos).

**prova.** saída de `cargo test`/`clippy`; issues abertas no github para bugs
conhecidos; CI verde.

## a9 — limpeza

**missão.** agente de disco para macOS: quando o volume livre chegar a 2 GB,
limpar caches temporários, lixo de build, downloads antigos e ferramentas sem
uso, com lista branca/negra, dry-run e log. Instalar via launchd.

**donos.** `anima/tools/cleanup/**`, `anima/docs/LIMPEZA.md`.

**prova.** `--dry-run` mostrando o que faria; `--now` seguro; log; plist;
teste com diretório temporário.

## a10 — orquestrador

**missão.** manter o plano, distribuir trabalho, revisar merges, medir, e
não deixar o escopo virar desculpa. É o único que fala com o usuário.
