# Kelvin vendorizado no Techne EDA

- Origem: https://github.com/hridaya423/kelvin (workspace 0.2.5, port Rust do KiCad 10.0.8)
- Licença: GPL-3.0-or-later (ver `LICENSE`/`NOTICE`); uso pessoal autorizado pelo dono do projeto.
- Cópia vendorizada em 2026-12-25: `crates/{engine,render,launcher,ax,cli,plugins,api}`, `vendor/{earcut,skrifa,wgpu-hal}`, `build/drop_pdb.rs`, `docs/ax/ipc.md`, `crates/app/assets/fonts/*` (usado por `render/src/diff/page.rs`).
- Alterações locais mínimas:
  - `Cargo.toml` reduzido aos membros vendorizados, sem os patches/crates do shell Rune (`app`/`xtask` não incluídos);
  - nenhuma alteração de código-fonte em `crates/*` até o momento.
- Uso: `cd vendor/kelvin && cargo build -p kelvin-cli`; binário `target/debug/kelvin` validado com `kelvin pcb drc` no exemplo OpenPE `battery-balancer` (125 violações, 0 abertas).
- Próximo passo: transformar os crates em dependências do workspace `techne` (`techne_eda_*`) com os patches `skrifa`/`earcut`/`wgpu-hal` no manifesto raiz, camada `.teda` e adaptador KiCad; a UI própria (`techne_render`/`techne_ui`) vem nas fases F3/F7.
