# Regras para agentes neste repositório

## Disco e memória (Mac de 16 GB) — obrigatório

O build completo do `techne` com DWARF completo e 8 jobs já encheu `target/`
(20 GB) e travou o sistema por RAM/swap. Não repetir:

- **Antes de qualquer comando que compile** (`cargo build`, `cargo check`,
  `cargo test`, `cargo clippy`, `make`, `just`), rode:
  `sh scripts/disk-guard.sh --guard`.
  Se sair com código 75 ou o disco livre ficar abaixo de ~8 GB, **pare** e
  limpe antes de prosseguir.
- **Use sempre o wrapper** `sh scripts/cargo-safe.sh <workspace> <args>` em
  vez de `cargo` puro. Exemplos:
  - `sh scripts/cargo-safe.sh techne test -p techne_core --lib peel`
  - `sh scripts/cargo-safe.sh techne test -p motor --test engine3d`
  - `sh scripts/cargo-safe.sh . test --workspace`
  Ele limpa `target/` do repo quando o disco aperta, recusa começar sem folga,
  força `CARGO_BUILD_JOBS=2` e informa o tamanho dos targets no fim.
- **Nunca** rode builds em paralelo neste Mac nem use `-j` acima de 2.
- Prefira testes filtrados/por pacote a `cargo test --workspace` no `techne`
  inteiro (só esse build leva ~9 min e muitos GB). Não rode o mesmo build
  duas vezes.
- Depois de um build pesado, confira `sh scripts/disk-guard.sh --report`. Se
  `techne/target` passar de ~6 GB e não houver `cargo`/`rustc` rodando, limpe
  com `sh scripts/disk-guard.sh --clean` (ou `cargo clean` no workspace).
- **Não remova** as travas já configuradas no repo:
  - `techne/Cargo.toml`: `[profile.dev] debug = "line-tables-only"` e
    `[profile.dev.package."*"] debug = false`;
  - `techne/.cargo/config.toml` e `.cargo/config.toml`: `[build] jobs = 2`.

## Se o disco ainda estiver cheio

`sh scripts/disk-guard.sh --clean` apaga só os `target/` do `anima`
(`target/`, `techne/target/`, `ateliet/target/`) e nunca durante build ativo.
Para faxina automática em todos os projetos, o repo tem
`sh tools/cleanup/install.sh` (`anima-clean --targets`, a cada 5 min, com
quietude de 120 s e pausa se houver build rodando). Se o disco continuar
baixo, pare e avise o usuário em vez de iniciar um build.
