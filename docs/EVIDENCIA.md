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
  ateliet  /Applications/Ateliet.app
  techne   /Applications/Techne.app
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
| a2 cinema | `agent/cinema` | `docs/evidencia/cinema-*.png`, testes `studios::cinema` |
| a3 visual | `agent/visual` | `docs/evidencia/visual-*.png`, testes `studios::model` |
| a4 dev | `agent/dev` | `docs/evidencia/dev-*.png`, testes `studios::dev` |
| a5 home | `agent/home` | `docs/evidencia/home-*.png`, `docs/UX.md` |
| a6 marca | main | `brand/preview/*.png`, `brand/README.md` |
| a7 inspiração | main | `design/INSPIRACAO.md`, `design/paletas.json` |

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
