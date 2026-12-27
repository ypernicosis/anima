# Windows

Windows é alvo **secundário** e ainda pouco exercitado. O CI oficial é o
`.github/workflows/windows.yml` (runner `windows-latest`).

## Como buildar

Pré-requisitos: Windows 10/11, Rust stable (`rustup`) e os Build Tools do
Visual Studio com cargas C++ (linker do MSVC). Desenvolvimento a partir do
Linux também funciona usando o workflow do GitHub (workflow_dispatch).

Na raiz (PowerShell):

```powershell
cargo test --workspace
cargo build --release
```

No `ateliet`, **sem vision** (vision depende de ONNX Runtime e está fora do
escopo no Windows):

```powershell
cargo test --manifest-path ateliet/Cargo.toml -p ateliet_core
cargo build --release --manifest-path ateliet/Cargo.toml -p ateliet --no-default-features --features audio
```

O binário sai em `ateliet\target\release\` (ou `target\release\` se o
`ateliet` compartilhar o target da raiz) como `*.exe`. O CI sobe esses `.exe`
como artefato `anima-windows`.

## webcanvas no Windows: fallback

No Windows o webcanvas é **fallback**, não o caminho principal:

- continua gerando canvas/quadros e persistentes (o estado é salvo em disco);
- o resultado é aberto no **navegador padrão do sistema**;
- **não há página viva**: nada de servidor/página interativa ao vivo. A
  visualização é o quadro/arquivo gerado, aberto no navegador.

Ou seja: o fluxo de edição ao vivo com página servida pelo anima não é
suportado aqui; sirva-se do fallback até que o caminho nativo seja validado.

## Config e caminhos

- No Windows os caminhos seguem a plataforma (`%APPDATA%` / `%USERPROFILE%`)
  em vez de `~/.config` do Linux; não assuma caminhos hardcoded de unix.
- Use `anima --help` / `anima --list` para conferir os caminhos efetivos da
  sua instalação antes de reportar bug de configuração.
- Os caminhos exatos de config/dados no Windows **ainda não estão congelados
  em teste** — ver a seção abaixo.

## Limites conhecidos

- Sem vision (`--no-default-features --features audio`) no `ateliet`.
- webcanvas só como fallback (descrito acima).
- Nenhum bundle/instalador Windows ainda (sem script de pacote como o
  `bundle-linux.sh` / `bundle-macos.sh`).
- Testes do workspace raiz rodam no CI com `continue-on-error`: parte deles
  pode ter suposições de unix (shell, permissões, sinais).

## O que falta provar em Windows real/CI

- `cargo test --workspace` da raiz passando **sem** `continue-on-error`.
- Caminhos de config/dados e persistência do webcanvas no Windows.
- Abrir o resultado no navegador padrão do sistema a partir do processo.
- `ateliet` com áudio (dispositivo WASAPI) de ponta a ponta, e não só build.
- Vision no Windows (hoje fora de escopo).
- Empacotamento/instalação (.exe/instalador) e smoke pós-instalação.
