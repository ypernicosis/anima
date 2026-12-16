# l2 — próximos passos, delegação e provas

> onda 2 do roadmap ("próxima onda (l2)"), executada em 2026-12-16 com um
> agente por função em worktree/branch próprio (`agent/l2-*`) e integração no
> `main` pelo orquestrador. Nenhuma linha entra como pronta sem teste.

## mapa

| # | função (próximo passo) | agente / branch | commit | prova no main |
| --- | --- | --- | --- | --- |
| 1 | dock arrastável: abas, splits, workspace salvo por estúdio | `agent/l2-dock` | `77d9a44` | `studios::dock` 10 passed |
| 2 | undo/redo unificado entre estúdios e anima | `agent/l2-undo` | `e828308` | `studios::history` 11 passed; CLI `--history`/`--history-clear` |
| 3 | cinema: fila persistente, proxies, bezier com alças, presets | `agent/l2-cinema` | `144243f` | `studios::cinema` 22; `cinema::` 8; `motion::` 12 |
| 4 | visual: UV, escultura, animação, materiais, glTF | `agent/l2-visual` | `1d38a32` | `studios::model` 14; `model::` 72 |
| 5 | dev/código: tree-sitter, LSP opcional, terminal, busca global | `agent/l2-dev-code` | `5c7d20a` | incluído em `studios::dev` 101 |
| 6 | dev/jogo: física/colisão, exportação de cena, breakpoints | `agent/l2-dev-game` | `effe862` | incluído em `studios::dev` 101 |
| 7 | dev/placa: biblioteca, SPICE, DRC configurável | `agent/l2-dev-board` | `e152ffa` | incluído em `studios::dev` 101 |
| 8 | anima: atualização assinada, config v2, continuar último arquivo | `agent/l2-anima` | `6aae301` | `cargo test --workspace`: 91 passed |
| 9 | colaboração | — (decisão: local-first, nenhuma) | — | `DECISOES.md` d8 |
| + | **áudio → MIDI** no modo áudio (pedido extra) | `agent/l2-audio-midi` | `c4160a5` | `daw::transcribe` 17; `studios::audio` 2 |
| + | **limpeza constante** do lixo gerado (pedido extra) | `agent/l2-limpeza` | `68a9a60`, `402ddaf` | `anima-clean` 17 + CLI 7; LaunchAgent `ai.anima.clean.dev` 15 min |

## verificação final no `main`

```text
cargo fmt --all --check                   ok
cargo test --workspace                    91 passed (anima-core 47, anima 4+16, anima-clean 17+7)
cargo test -p techne_core --lib           498 passed, 1 ignored
cargo test -p techne --bin techne         317 passed, 9 ignored
```

## o que cada função entrega

- **dock** (`techne/src/studios/dock.rs`): layout serializável com grupos de abas,
  splits redimensionáveis, arrastar para reordenar/dividir, fechar, menu de
  painéis, workspace por estúdio em `.obsidian/techne/workspaces/<estúdio>.json`
  (escrita atômica + fallback). Painéis compartilhados: obras, notas, cofre,
  atalhos. Lacuna: os painéis internos fixos de cinema/model/dev/audio ainda não
  foram migrados para o dock.
- **undo/redo unificado** (`techne/src/studios/history.rs` +
  `crates/anima-core/src/history.rs`): pilha global com limite 128, agrupamento,
  entradas de todos os estúdios, painel e botão no cromo, diário no vault e
  `anima --history [--vault]` / `--history-clear`. O ateliet (outro binário)
  ainda mantém undo próprio.
- **cinema** (`techne/core/src/cinema.rs` + `motion.rs` + `compositor.rs`):
  `RenderQueue` persistida em `.obsidian/techne/cinema-queue.json` (retomada,
  reordenar, reexecutar), `ProxyMode` 1/2 e 1/4 na prévia/saída, `ValueCurve`
  com alças bezier editáveis no editor de curva, `EffectLibrary`/presets
  nomeados em `.obsidian/techne/cinema.json`. ffmpeg real não é exercitado em
  teste; curva escalar (opacidade/rotação).
- **visual** (`techne/core/src/model/{uv,sculpt,anim,materials,gltf}.rs`):
  UV planar/caixa/esfera com editor 2D e roundtrip no `.tmodel`, pincéis
  inflar/suavizar/puxar com undo, keyframes de transform com play a 24 fps,
  biblioteca em `Modelos/materiais.json`, importação `.gltf`/`.glb` com
  materiais. Limitações: UV por vértice (sem costuras), glTF só triângulos
  POSITION/índices, animação de uma trilha por objeto.
- **dev/código** (`techne/src/studios/dev/code_*.rs`): tree-sitter real
  (`tree-sitter`, `tree-sitter-rust`, `tree-sitter-gdscript`) para highlight,
  símbolos, dobras e erro de sintaxe; cliente LSP JSON-RPC stdio opcional
  (`rust-analyzer` configurável); terminal com stdout/stderr em tempo real e
  parar processo; busca global com `arquivo:linha:trecho`. Sem PTY e LSP
  disparado por botão.
- **dev/jogo** (`techne/src/studios/dev/game/{physics,export,debug}.rs`):
  AABB contínuo (sem tunneling), plataformas móveis e one-way, triggers
  entrar/sair; exportação standalone (`manifest.json` + `cena.json` + scripts);
  depurador de subconjunto de GDScript com breakpoints, passo, pilha e locais.
- **dev/placa** (`techne/core/src/spice.rs`, `techne/src/studios/dev/board_*.rs`):
  12 símbolos e 10 pegadas (biblioteca custom em `Dev/biblioteca.json`), SPICE
  DC ampliado + transiente RC/RL + parser/export netlist, `DrcRules` em
  `Dev/drc-regras.json` com relatório por regra.
- **anima** (`crates/anima-core/src/signed.rs`, `scripts/sign-update.sh`):
  manifesto JSON assinado Ed25519 via `ssh-keygen -Y verify`, chave pública
  fixada em `PINNED_UPDATE_KEY` (gerar a chave real da casa com
  `scripts/sign-update.sh keygen`), sha256 do artefato em Rust; config v2 com
  migração de v1 + backup `config.json.v1.bak`; `last_file`/`recent_files`,
  `continuar:` no cartão, `--file`, `--continue`.
- **áudio → MIDI** (`techne/core/src/daw/transcribe.rs` + `midi.rs` +
  `techne/src/studios/audio/transcribe_ui.rs`): YIN próprio (FFT radix-2),
  portão de energia, segmentação de notas, quantização por BPM, velocity,
  saída `MidiNote` na faixa ou nova faixa MIDI, escritor Standard MIDI File e
  exportação `.mid`; botão "áudio → midi" no modo áudio. Monofônico (acordes
  viram uma nota; documentado em teste).
- **limpeza constante** (`crates/anima-clean`, `tools/cleanup/`): modo `--dev`
  (dist, temporários, `.DS_Store`, `.work` antigo, incremental de target),
  dry-run padrão, whitelist para `.work/l2` e `venv`, recusa worktree sujo;
  binário novo em `~/Library/Application Support/anima/bin/anima-clean` e
  LaunchAgent `ai.anima.clean.dev` a cada 15 min (`--dev --now`, log em
  `~/Library/Logs/anima-clean-dev.log`), além do agente horário existente.
  `tools/cleanup/clean-dev.sh` para rodar à mão.

## próximos passos depois desta onda

- migrar os painéis internos de cinema/model/dev/audio para o dock e levar o
  histórico unificado ao ateliet;
- gerar e fixar a chave real de assinatura de releases;
- exercitar ffmpeg/UI real (screenshots) e completar as lacunas listadas em
  cada função acima;
- remover os worktrees `agent/l2-*` depois da integração e manter o agente de
  limpeza periódico ativo.
