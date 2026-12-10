# bugs — o que quebrou, como reproduzir, o que foi feito

> rodada a8 (qa), 2026-12-09. severidade: **alta** = bloqueia o fluxo
> documentado; **média** = fluxo errado com contorno; **baixa** = cosmético ou
> observação. bug sem prova não entra aqui.

| id | bug | severidade | estado |
| --- | --- | --- | --- |
| b1 | `cargo run` na raiz do workspace é ambíguo | alta | corrigido |
| b2 | `dist/` fora do `.gitignore` | baixa | corrigido |
| b3 | `--open` repassa vault que não existe mais | média | corrigido |
| b4 | `--vault` relativo é gravado relativo | média | corrigido |
| b5 | `vault_name` devolve o caminho inteiro para `..` | baixa | documentado |
| b6 | `--studio` sem `--open` é ignorado em silêncio | baixa | corrigido |
| b7 | erros de `Config::save` são descartados | baixa | corrigido no cli |

## corrigidos

### b1 — `cargo run` na raiz do workspace é ambíguo (alta)

**sintoma.** o comando documentado no README e em `make run` falhava antes de
abrir a anima:

```text
$ cargo run -- --list
error: `cargo run` could not determine which binary to run.
Use the `--bin` option to specify a binary, or the `default-run` manifest key.
available binaries: anima, anima-clean
```

**causa.** o workspace tem dois binários e nenhum `default-members`; o
`default-run` de `crates/anima` não vale na raiz. O mesmo erro quebrava
`make run`, `make shot`, `just run`, `just shot` e `scripts/smoke.sh`.

**correção.** `cargo run -p anima` em `Makefile`, `justfile`,
`scripts/smoke.sh`, `README.md` e no bloco "como reproduzir" de
`docs/EVIDENCIA.md`.

**prova.** `cargo run -p anima -- --list`, `--help` e `--version` saem com 0;
`sh scripts/smoke.sh` termina em `anima: smoke verde`; `make -n` mostra
`cargo run -p anima`.

### b2 — `dist/` não estava no `.gitignore` (baixa)

**sintoma.** `make bundle` cria `dist/anima.app` (binário + ícone) como
diretório não rastreado; um `git add -A` distraído commitaria o app inteiro.

**correção.** `dist/` entrou no `.gitignore`.

**prova.** `git status --short` depois do bundle não mostra `dist/`.

## documentados (o que ficou)

b3, b4, b6 e b7 (no cli) foram corrigidos depois deste relatório; as seções
abaixo mantêm a reprodução para não perder o rastro. b5 continua aberto.


### b3 — `--open` repassa um vault que não existe mais (média)

**sintoma.** com `last_vault` apontando para uma pasta apagada, o CLI imprime
sucesso e entrega o caminho morto ao app:

```text
$ anima --open techne
anima: techne aberto em /caminho/que/nao/existe   # exit 0
```

O app filho recebe `/caminho/que/nao/existe` como argumento. A janela
(`Anima::open`) filtra com `p.is_dir()`; o caminho de CLI
(`crates/anima/src/main.rs`, `let vault = cfg.last_vault.clone()`) não filtra.

**reprodução.** config com `"last_vault": "/caminho/que/nao/existe"`,
`ANIMA_TECHNE` apontando para um script que grava os argumentos; rodar
`anima --open techne`. O script recebe o caminho morto e o anima sai com 0.

**não corrigido porque** a correção vive em `main.rs` (arquivo com trabalho de
outro agente nesta rodada) e o contrato pediu teste/documentação antes de
cirurgia. correção sugerida: filtrar `is_dir` antes de `launch_with`, como a
janela já faz.

### b4 — `--vault` relativo é gravado relativo (média)

**sintoma.** `cd /tmp/projeto && anima --vault notas --open techne` grava
`"last_vault": "notas"` no config. Na execução seguinte, a partir de outro
diretório, o caminho resolve contra o cwd errado e o vault é ignorado (ou abre
outra pasta chamada `notas`).

**reprodução.** o mesmo script acima; o config termina com
`"last_vault": "notas"` e `"vaults": [{"path": "notas", ...}]`.

**não corrigido porque** a normalização pertence a `Config::remember` ou ao
parse do CLI; mudar `remember` altera o contrato de todos os chamadores nesta
rodada. correção sugerida: `path.canonicalize()` (o caminho já foi validado com
`is_dir`) antes de `cfg.remember`.

### b5 — `vault_name` devolve o caminho inteiro para `..` (baixa)

**sintoma.** `vault_name(Path::new("/Users/a/..")) == "/Users/a/.."` e
`vault_name(Path::new("")) == ""`; o nome aparece assim no chip de recentes.
Para `/` o fallback `/` é aceitável; para `..` e vazio, não é um nome.

**reprodução.** teste
`nome_do_vault_cobre_espaco_barra_final_e_sem_componente` em
`crates/anima-core/src/lib.rs`.

**não corrigido porque** é cosmético e a correção pede decidir entre
canonicalizar (toca o disco) ou pegar o último componente normal. o teste
documenta o comportamento atual.

### b6 — `--studio` sem `--open` é ignorado em silêncio (baixa)

**sintoma.** `anima --studio cinema` aceita a flag, não reclama e abre a
janela de escolha; o estúdio é descartado. `--studio` só tem efeito dentro do
ramo `--open techne`.

**reprodução.** leitura de `crates/anima/src/main.rs`: `studio` é lido no parse,
mas só é consultado em `if let Some(mode) = open`. não há teste automático
porque o caminho abre janela.

**não corrigido porque** exigiria `main.rs`; correção sugerida: erro de uso
(exit 2) quando `studio.is_some() && open.is_none()`, ou implicar `--open
techne`.

### b7 — erros de `Config::save` são descartados (baixa)

**sintoma.** todos os `cfg.save()` da janela e do CLI usam `let _ = ...`. Com
`~/Library/Application Support/anima` somente-leitura, tema, último modo e
último vault não são gravados e o usuário não vê aviso.

**reprodução.** não testado (precisa de HOME somente-leitura e uma janela).
ver `crates/anima/src/main.rs`, chamadas em `open`, `pick_vault`,
`toggle_theme`, `footer` e no parse de `--theme`.

**não corrigido porque** é uma decisão de UX (aviso na janela) que passa por
`main.rs`; fica registrado para a próxima rodada.
