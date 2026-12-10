# qa — o que é testado e o que ainda não é

> o qa não procura culpados; procura a suposição errada. cada bug vira um
> teste que falha antes de virar uma correção.

## 1. pirâmide

| nível | o que cobre | onde |
| --- | --- | --- |
| unidade | contrato da anima (config, launch, modos), helpers de UI, motor dos estúdios | `crates/*/src`, `techne/core` |
| integração | cli da anima, import/export de formatos, render de um frame, cena | `crates/anima/tests`, `techne/tests` |
| fumaça | abre a anima, lista modos, abre techne no estúdio, screenshot | script + `ATELIET_SCREENSHOT`/`ANIMA_SCREENSHOT` |
| manual | fluxo de 5 minutos por estúdio | roteiro abaixo |

## 2. matriz de risco

| área | risco | teste mínimo |
| --- | --- | --- |
| config da anima | perder o último vault | roundtrip + corrupção |
| launch | abrir o app errado ou sem vault | spec do `open`/binário |
| cinema | perder chaves ao salvar | roundtrip `.tcinema`, import `.ecproj` |
| visual | apagar geometria sem undo | undo/redo de operação |
| dev/jogo | rodar comando e não ver saída | captura de stdout |
| dev/código | salvar arquivo errado | buffer + save + reload |
| dev/placa | DRC falso-negativo | projeto com erro conhecido |
| dedup | remover demais e quebrar o ateliet | `cargo test` no ateliet |
| limpeza | apagar arquivo vivo | dry-run + whitelist + symlink |

## 3. roteiro de fumaça (5 minutos)

1. abrir a anima; `1`/`2` trocam o modo; `enter` abre o último; `t` troca o tema.
2. techne: hub mostra os cinco estúdios e o último trabalho; `1`..`5` abrem.
3. cinema: nova composição → texto → keyframe de opacidade → espaço toca →
   salvar → reabrir e conferir a chave.
4. visual: cubo → Tab editar → mover um vértice → Tab objeto → salvar.
5. dev/jogo: criar nó → adicionar script → abrir no modo código → salvar →
   voltar ao jogo → play.
6. dev/placa: abrir exemplo → mover uma trilha → DRC → exportar SVG.
7. ateliet: abrir o mesmo vault → nota → journal → voltar; confirmar que os
   estúdios não estão mais lá.

## 4. orçamentos

| métrica | meta | como medir |
| --- | --- | --- |
| startup da anima | < 300 ms | `time` do binário release até o primeiro frame |
| frame | < 16,7 ms | contador do egui / Instruments |
| memória em repouso | < 250 MB | `ps -o rss` |
| salvar composição 100 MB | < 1 s | teste de carga |
| teste do workspace | < 5 min | `cargo test` |

## 5. automação

- `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test` no CI.
- screenshots determinísticas: `ANIMA_SCREENSHOT`, `ATELIET_SCREENSHOT`.
- smoke script: `anima --list` + abrir cada estúdio com um vault de teste e
  conferir que o processo não morre em 5 s.
- bugs conhecidos: issues no github com etiqueta `bug` e um teste que
  reproduz.

## 6. o que ainda não é testado

(preenchido pelo agente a8 depois da integração)

- colaboração/multiplayer do zed: não existe.
- plugins de terceiros: não existe.
- assinatura/notarização: não existe.
- windows/linux: compila no CI, mas sem teste de UI real.
