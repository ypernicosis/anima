# evidência

> o que foi executado, onde está o resultado. atualizado a cada onda.

## repositório

- https://github.com/ypernicosis/anima (público)
- commits iniciais: `41c9b0c` (lançador), `fb19e1e` (engrenagem/temas),
  `3d08334` (cli/bundle), `126acd3` (--studio/--theme/qa).

## anima

```text
$ anima --list
anima 0.1.0
  ateliet  /Applications/anima.app/Contents/MacOS/ateliet
  techne   /Applications/anima.app/Contents/MacOS/techne
  vault    /Users/omena/Documents/drive/ocean
```

```text
$ cargo test --workspace
anima-core: 15 passed
anima (unit): 3 passed
anima (cli): 11 passed
anima-clean (unit): 11 passed
anima-clean (cli): 4 passed
```

Screenshots (geradas pelo próprio app, `ANIMA_SCREENSHOT`):

- `docs/evidencia/anima-escuro.png`
- `docs/evidencia/anima-claro.png`
- `docs/evidencia/effectcraft-referencia.jpg` (referência do cinema)

## marca

| peça | commit | prova |
| --- | --- | --- |
| anima: engrenagem aberta, wordmark, ícones, spec | `02a92a1` | `brand/preview/contact-sheet.png` |
| techne: engrenagem sólida | `b5883d8` + `940bec6` | `techne/brand/preview/contact-sheet.png` |
| ícone do app techne regenerado | `7374a9f` | `techne/icons/icon.icns` |

## inspiração

`2049c72` — 16 imagens medidas, `design/INSPIRACAO.md`, `design/TOKENS.md`,
`design/paletas.json`; moodboard local (gitignored) com SHA-256
`a2f1392f4febf1977d864719b358d33b2f0e3f6f41fabf8e4f77903b02c5677c`.

## techne — estado final

```text
cargo test -p techne --features screenshot studios
  running 43 tests
  test result: ok. 43 passed; 0 failed; 150 filtered out
```

| estúdio | evidência | lacunas |
| --- | --- | --- |
| cinema | `cinema-vazio.png`, `cinema-camadas.png` | dock arrastável, bezier, áudio na timeline |
| visual | `visual-objeto.png`, `visual-editar.png` | faca, UV/escultura/animação, render de produção |
| dev | `dev-jogo.png`, `dev-codigo.png`, `dev-placa.png` | física, LSP/terminal, biblioteca KiCad, SPICE |
| home | `home-depois.png` | continuação sem fixar obra |

## ateliet

`5587d6e` (merge) — fronteira integrada e trabalho remoto preservado.

```text
src/ antes: 75.113 linhas
src/ depois: 45.180 linhas
diff: 66 arquivos, +1.599 / −31.446
cargo test: 119 passed; 0 failed; 8 ignored
```

`docs/DEDUP.md` no repo ateliet tem o inventário completo.

## techne (em obra nos worktrees)

| agente | branch | evidência esperada |
| --- | --- | --- |
| a2 cinema | merge `4de282b` | `cinema-vazio.png`, `cinema-camadas.png`; 10 testes |
| a3 visual | merge `5971351` | `visual-objeto.png`, `visual-editar.png`; 5 testes |
| a4 dev | merge `ad42d1d` | `dev-jogo.png`, `dev-codigo.png`, `dev-placa.png`; 15 testes |
| a5 home | merge `92fb9e7` | `home-depois.png`; 20 testes |
| a6 marca | `02a92a1`, `b5883d8` | `brand/preview/contact-sheet.png` |
| a7 inspiração | `2049c72` | `design/INSPIRACAO.md`, `design/paletas.json` |

## ateliet (em obra)

| agente | branch | evidência esperada |
| --- | --- | --- |
| a1 dedup | `agent/dedup` | `docs/DEDUP.md`, `git diff --stat`, `cargo test` |

## limpeza

| agente | branch | evidência esperada |
| --- | --- | --- |
| a9 limpeza | main | `cargo test -p anima-clean`, dry-run, plist |

## como reproduzir

```sh
cd anima && cargo test --workspace
ANIMA_SCREENSHOT="$PWD/docs/evidencia/anima-escuro.png" cargo run -p anima
```

No techne, os agentes usam
`CARGO_TARGET_DIR=/Users/omena/Library/Caches/anima/target-techne` e
`--features screenshot`; o binário é copiado para `/tmp/techne-<agente>` antes
de rodar, para a screenshot não pegar o build de outro agente.
