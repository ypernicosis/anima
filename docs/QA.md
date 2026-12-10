# qa — o que é testado e o que ainda não é

> o qa não procura culpados; procura a suposição errada. cada bug vira um
> teste que falha antes de virar uma correção.

## 1. pirâmide

| nível | o que cobre | onde |
| --- | --- | --- |
| unidade | contrato da anima (config, launch, modos), helpers de UI, motor dos estúdios | `crates/*/src`, `techne/core` |
| integração | cli da anima, import/export de formatos, render de um frame, cena | `crates/anima/tests`, `techne/tests` |
| fumaça | lista modos, ajuda, versão e confere as screenshots de evidência | `scripts/smoke.sh` + `ANIMA_SCREENSHOT` |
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
- smoke script: `scripts/smoke.sh` roda os testes, `anima --list`, `anima --help`
  e confere as screenshots; abrir cada estúdio de verdade é manual.
- bugs conhecidos: `docs/BUGS.md` com reprodução e um teste que documenta o
  comportamento atual quando possível.

## 6. o que ainda não é testado

- **janela (egui)**: atalhos `1`/`2`/`enter`/`t`/`esc`, troca de tema ao vivo,
  clique nos cards, chips de recentes, toast e o seletor de pasta (`osascript`)
  não têm teste automatizado; a prova é screenshot manual.
- **abertura real dos apps**: o contrato de `open -a … --args …` é testado por
  `LaunchSpec`; nenhum teste abre o Ateliet/Techne de verdade. A captura de
  argumentos com app falso foi manual (e revelou b3/b4).
- **b3, b4, b6 e b7** de `docs/BUGS.md`: têm reprodução manual, mas ainda não
  têm teste de regressão — b3/b6 abrem processo/janela, b4 depende do cwd, b7
  depende de HOME somente-leitura.
- **falha de abertura** (`anima --open` sem app instalado, exit 1): não coberta;
  nesta máquina `/Applications` tem os dois apps.
- **config somente-leitura**: erro de `Config::save` não é exercitado.
- **anima-clean no HOME real**: `--now`, instalação do LaunchAgent e
  `tools/cleanup/install.sh` não rodaram por contrato; só árvores temporárias.
- **anima-clean sob corrida**: troca de symlink entre o scan e a remoção
  (TOCTOU), hard links contados duas vezes, espaço "purgeable" do APFS.
- **desempenho**: startup < 300 ms, frame < 16,7 ms, memória < 250 MB e salvar
  composição de 100 MB não foram medidos nesta rodada.
- **windows/linux**: o CI compila e roda os testes de contrato; a janela real
  não é aberta em nenhum dos dois.
- **assinatura/notarização**: não existe; `bundle-macos.sh` usa `codesign -s -`
  (ad-hoc) quando disponível.
- **`just`**: não está instalado nesta máquina; o `justfile` foi ajustado, mas
  só o `Makefile` foi exercitado.

## 7. prova desta rodada (2026-12-09)

`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`
e `cargo test --workspace` verdes. 44 testes no total: 3 em `anima` (unidade),
11 em `anima` (cli), 15 em `anima-core`, 11 em `anima-clean` (unidade) e 4 em
`anima-clean` (cli).

| teste | o que prova | resultado |
| --- | --- | --- |
| `config_corrompida_devolve_erro_e_cai_no_default` | JSON quebrado devolve erro com o caminho e `unwrap_or_default` dá o default limpo | passa |
| `config_vazia_tambem_devolve_erro` | arquivo vazio é erro, não panic | passa |
| `bundle_sem_vault_com_estudio_mantem_a_ordem` | `open -a … --args --studio=cinema`; sem extras não há `--args` | passa |
| `binario_sem_vault_recebe_so_os_extras` | binário solto recebe só `--studio=cinema` | passa |
| `nome_do_vault_cobre_espaco_barra_final_e_sem_componente` | espaço, barra final, `..` e vazio (documenta b5) | passa |
| `caminho_relativo_fica_relativo_documentando_b4` | `remember("notas")` guarda relativo (documenta b4) | passa |
| `argumento_desconhecido_sai_com_2` | flag desconhecida → exit 2 + mensagem | passa |
| `vault_inexistente_sai_com_2` | `--vault` morto → exit 2 + mensagem | passa |
| `tema_invalido_sai_com_2` | `--theme roxo` → exit 2 + mensagem | passa |
| `opcoes_sem_valor_saem_com_2` | `--open`/`--vault`/`--theme`/`--studio` sem valor → exit 2 | passa |
| `estudio_fora_do_techne_sai_com_2` | `--open ateliet --studio cinema` → exit 2 | passa |
| `valores_vazios_nao_panicam` | `""` em open/vault/theme → exit 2, sem panic | passa |
| `list_sobrevive_a_config_corrompida` | HOME/XDG falsos com config inválida; `--list` sai 0 | passa |
| `lista_os_dois_modos` | `--list` tem linha de ateliet, techne e vault | passa |
| `ajuda_mostra_o_contrato` | `--help` contém `--open`, `--vault`, `--studio`, `--list`, `enter abrir` | passa |
| `scan_respects_ages_whitelist_and_symlinks` | idades, lista branca (anima/techne/ateliet/cargo), rustup protegido e symlink | passa |
| `stale_lock_is_broken_and_the_run_proceeds` | lock com 13 dias é reciclado e o run continua | passa |
| `fresh_lock_makes_run_refuse_without_deleting` | lock vivo bloqueia o `--now` sem apagar nada | passa |
| `dry_run_deletes_nothing` | dry-run lista e não remove | passa |
| `now_deletes_only_candidates_and_keeps_the_rest` | `--now` apaga só os 5 candidatos e poupa o resto | passa |
| `symlink_inside_a_candidate_is_not_followed` | link dentro de candidato não é seguido | passa |
| `downloads_need_the_flag` | Downloads só entram com `--downloads` | passa |
| `unknown_argument_is_rejected_before_touching_the_tree` (anima-clean cli) | argumento inválido falha sem apagar | passa |
| `dry_run_and_now_are_exclusive` (anima-clean cli) | `--dry-run --now` falha sem apagar | passa |
| `dry_run_then_now_on_a_temp_tree` (anima-clean cli) | fim a fim: dry-run, depois `--now`, no binário | passa |
| `cargo run -p anima -- --list/--help/--version` | contrato de saída e exit 0 | passa |
| `sh scripts/smoke.sh` | testes + modos + ajuda + screenshots | passa |
| `sh scripts/bundle-macos.sh` | gera `dist/anima.app` e o binário responde | passa |
| `cargo fmt --all --check` | formatação | passa |
| `cargo clippy --workspace --all-targets -- -D warnings` | lints | passa |
| `cargo test --workspace` | 44 testes | passa |
