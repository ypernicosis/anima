# lacunas fechadas — segunda onda (L1+)

> decisão do usuário em 2026-12-10: **L1+ estável**, com L2 por demanda.
> este documento lista apenas o que foi fechado nesta onda, com prova.

## cinema

- **undo/redo**: pilha de snapshots do `Comp` (limite 32), agrupada por gesto;
  `⌘Z`/`⌘⇧Z`, menu `editar`. Cobre transform, chave e efeito.
- **save atômico**: `.tcinema`, `.comp.json` e o instantâneo `.ecproj` passam
  por `write_atomic_bytes` (temporário no mesmo diretório + rename). O arquivo
  antigo sobrevive a falha; teste em `core/src/vault.rs`.
- **aviso ao sair**: diálogo `salvar / descartar / cancelar` quando o cinema
  está sujo.
- **testes**: `studios::cinema` **17 passed**.
- **screenshot**: `docs/evidencia/cinema-sair.png`.

## visual/modelagem

- **undo/redo**: snapshots da cena/malha antes de operações destrutivas;
  `⌘Z`/`⌘⇧Z` e menu.
- **save atômico**: `.tmodel`, OBJ e STL com temporário + rename.
- **aviso ao sair**: o mesmo `salvar / descartar / cancelar`.
- **testes**: `studios::model` **9 passed**, incluindo “a operação de malha
  volta no desfazer e refazer” e “salvar no diálogo grava e limpa o sujo”.

## dev

- **undo/redo**: histórico por buffer no modo código (sobrevive à troca de
  aba), snapshots da cena no jogo e da placa.
- **saves atômicos**: `Dev/jogo.json`, `esquema.json`, `circuito.json`, `.tsch`
  e `.tpcb`.
- **aviso ao sair**: diálogo ao trocar de estúdio ou fechar a janela; cancelar
  mantém.
- **física/play**: runner 2D real — gravidade 1800 px/s², setas/A-D, pulo,
  AABB contra chão/porta/colisões, pause/stop, reset e HUD. O screenshot mostra
  `player 709,382`, `25 colisões`, `pousou · t 0.22s`.
- **biblioteca KiCad**: 6 símbolos (R, C, LED, diodo, transistor, CI) e 4
  pegadas (0603, 0805, SOIC-8, DIP-8), busca e inserção persistida.
- **testes**: `studios::dev` **32 passed**.
- **screenshots**: `dev-jogo-play.png`, `dev-biblioteca.png`.

## ateliet

- **barra lateral**: cabeçalho `arquivos`, filtro por nome e estado vazio.
- **abas**: menu `todas as abas` (fechar as outras/à direita) e o chevron.
- **status**: cofre, modo, palavras, caracteres, backlinks e indicador `techne`.
- **paleta**: grupo `techne` + `⌘⌥T` do visual; comandos removidos não voltam.
- **testes**: suíte do ateliet **128 passed** no worktree.
- **screenshots**: `ateliet-cromo.png`, `ateliet-abas.png`.

## o que continua fora (L2, por demanda)

- cinema: dock arrastável, bezier real, áudio na timeline, fila persistente.
- visual: faca, UV, escultura, animação por chaves, render de produção.
- dev: física de plataformas/áreas, LSP/terminal, importação da biblioteca
  oficial KiCad, SPICE.
- ateliet: temas da comunidade, plugins.
- distribuição: notarização/assinatura, testes Windows/Linux de UI.

Nada aqui entra em `PARIDADE.md` como “igual” sem teste ou screenshot.
