# anima

> um vault. dois jeitos de trabalhar. nenhuma fricção.

**anima** é a suíte inteira num app só: o lançador e os dois modos —
**ateliet** (pensar e escrever) e **techne** (fazer e produzir) — moram dentro
do mesmo `anima.app`. Escolha o modo, entre no mesmo vault onde tudo mora, e
o lançador lembra o último modo e o último vault e abre a porta certa em uma
tecla. Não há apps separados para instalar.

| escuro | claro |
| --- | --- |
| ![a escolha do modo, tema escuro](docs/evidencia/anima-escuro.png) | ![a escolha do modo, tema claro](docs/evidencia/anima-claro.png) |

## por que existe

O ateliet é o caderno. O techne são os cinco estúdios. Faltava o lugar onde
se escolhe o que fazer sem decidir de novo, toda vez, qual janela abrir.
A anima é esse lugar, feito em rust, nativo, sem conta e sem nuvem.

## rodando

```sh
cargo run --release -p anima
# ou, com atalhos:
make run      # cargo run -p anima
make test     # cargo test --workspace
make check    # fmt + clippy -D warnings
make bundle   # gera dist/anima.app com anima + ateliet + techne
make install  # instala /Applications/anima.app (aposenta os apps separados)
make bundle-linux   # gera dist/anima-<versão>-linux-<arch>.tar.gz
make install-linux  # instala a suíte em ~/.local (bin + menu + ícones)
```

No Linux a suíte inteira roda (X11/Wayland): veja [docs/LINUX.md](docs/LINUX.md)
para dependências, caminhos XDG, anima-clean com timers systemd e os limites
de paridade (vídeo embutido/webcanvas vivo são macOS-only). Para
desenvolver/buildar a versão macOS a partir do Linux, o método suportado é o
workflow GitHub Actions com runner macOS: [docs/MACOS.md](docs/MACOS.md).

`make bundle` compila o lançador e os dois modos e junta os três executáveis
em `anima.app/Contents/MacOS/` (`anima`, `ateliet`, `techne`). O instalador
copia o app único para `/Applications/anima.app` e remove os antigos
`Ateliet.app` e `Techne.app`, que não são mais necessários.

O lançador usa primeiro os binários que estão ao lado dele dentro do
`anima.app` (macOS), depois `~/.local/bin` (Linux) e
`%LOCALAPPDATA%\Programs` (Windows). Variáveis de ambiente `ANIMA_ATELIET` e
`ANIMA_TECHNE` apontam para um binário específico quando preciso.

```sh
anima                       # a escolha do modo
anima --list                # o que está instalado, o último vault e o continuar
anima --open techne         # abre um modo direto
anima --vault ~/notas       # escolhe o vault
anima --open ateliet --vault ~/notas
anima --open ateliet --file ~/notas/nota.md   # abre o arquivo direto
anima --continue            # retoma o último arquivo do modo/vault
anima --file ~/notas/outra.md # abre no último modo (ou no modo do arquivo)
anima --verify-update <pasta> # confere manifesto, assinatura e artefato
anima --update                # atualiza a suíte inteira (anima, ateliet e techne)
anima --update-status         # estado do manifesto assinado (JSON)
```

Atalhos: `1` ateliet, `2` techne, `enter` abrir, `t` tema, `esc` sair. O
cartão do modo mostra `continuar: <arquivo>` quando há um último arquivo
daquele modo no vault atual; `enter` abre esse arquivo.

### atualizações assinadas

A atualização só roda depois de conferir um manifesto (`manifest.json`) e a
assinatura destacada Ed25519 (`manifest.json.sig`, via `ssh-keygen -Y verify`)
contra a chave pública fixada em `anima-core` (`PINNED_UPDATE_KEY`; builds
locais podem fixar outra em `update_key` na config).

A suíte é **uma só**: `anima`, `ateliet` e `techne` vivem juntos no
`anima.app`. Atualizar por qualquer um dos três (ou por `anima --update`)
atualiza **os três em sequência** — nunca só o launcher. O artefato precisa
trazer o `anima.app` completo; pacote parcial é recusado.

Quando o manifesto lista um **artefato** (`.zip` com `anima.app` no macOS;
`.tar.gz`/`.zip` no Linux), o botão "atualizar" **não compila nada**: baixa o
pacote (`https://` opcional), confere o sha256 assinado, extrai num diretório
temporário ao lado do destino e troca o `anima.app` instalado de forma atômica
(com backup/rollback), validando `Contents/MacOS/{anima,ateliet,techne}` antes
de trocar. O repositório local não é necessário. Sem artefato
(`"artifact": null`), o fallback por código-fonte faz `git pull --ff-only`,
`cargo build --release --locked` nos três workspaces e empacota com
`bundle-macos.sh --install --skip-build`; é o caminho lento, só de
desenvolvimento.

A pasta procurada é `~/Library/Application Support/anima/update` no macOS e
`~/.config/anima/update` no Linux (sobrescrevível por `ANIMA_UPDATE_DIR`).
**Toda versão publicada precisa de artefato**: em builds release o updater
recusa `artifact: null` com mensagem clara em vez de recompilar; o fallback
por código só existe em desenvolvimento (`ANIMA_DEV_UPDATE=1` ou
`sign-update.sh --dev`).

O app busca automaticamente o `manifest.json` + `manifest.json.sig` assinados
da **release mais recente** em
`https://github.com/ypernicosis/anima/releases/latest/download/manifest.json`
(sobrescrevível por `ANIMA_UPDATE_MANIFEST_URL`), valida com a chave fixada e
só então baixa o `artifact.url`; se estiver offline, usa o manifesto local.
O workflow `.github/workflows/release.yml` constrói o `anima.app` inteiro no
runner macOS, assina o manifesto com o secret `ANIMA_UPDATE_KEY` e publica
`anima-<versão>.zip`, `manifest.json` e `manifest.json.sig` na release
`v<versão>` a cada push na `main` cuja versão do `Cargo.toml` ainda não tenha
release. Configure o secret uma vez com a chave privada correspondente à
pública em `PINNED_UPDATE_KEY`.

Para gerar o pacote inteiro na versão do `Cargo.toml`, assinar e deixar o
manifesto prontos numa única etapa (localmente):

```sh
scripts/release-update.sh --key /caminho/fora/do/repo/release \
  --url https://exemplo.com/anima-0.2.0.zip --out dist/update
# ou, depois de make bundle: adiciona --skip-build
```

O script usa `scripts/bundle-macos.sh --zip` (ou `bundle-linux.sh`), lê a
versão do workspace e chama `scripts/sign-update.sh` com `--artifact`; o
manifesto e a versão do binário saem sempre alinhados.

### config v2 e migração

A config (`config.json`) está na versão 2: além de `last_vault`, `last_mode`,
`theme`, `stay_open` e `vaults`, guarda `last_file`, `recent_files` (por modo e
vault) e `update_key`. Uma config v1 é migrada automaticamente ao carregar: o
original fica em `config.json.v1.bak`, os campos antigos são preservados e a
migração é idempotente. JSON corrompido continua caindo no default sem panic.
Detalhes em `docs/ATUALIZACOES.md`.

## arquitetura

```
crates/anima        lançador egui (a porta)
crates/anima-core   contrato: modos, descoberta, config, launch (testável)
ateliet/            o modo pensar: notas, journal, leitor, tracker
techne/             o modo fazer: letter, visual, cinema, audio, dev
brand/              identidade, gerada por código
docs/               plano, pesquisa, agentes, qa, limpeza
```

A anima não reimplementa os motores. Ela é o contrato entre o vault e os dois
modos, e o pacote único que leva os três juntos. A configuração fica em
`~/Library/Application Support/anima/config.json` (macOS) ou
`~/.config/anima/config.json` (Linux) e guarda o último modo, o último vault,
os recentes e o tema.

## os modos

| modo | o que faz | onde |
| --- | --- | --- |
| **ateliet** | notas, journal, leitor, tracker, mundo | `ateliet/` neste repositório |
| **techne** | letter, visual, cinema, audio, dev | `techne/` neste repositório |

Os antigos repositórios `ypernicosis/ateliet` e `ypernicosis/Techne` foram
incorporados aqui com o histórico inteiro e estão arquivados; o
desenvolvimento acontece só neste repositório.

## estado

- [x] lançador com descoberta de apps, vault, recentes, tema e atalhos
- [x] contrato testado (`cargo test`)
- [x] screenshot de evidência reproduzível (`ANIMA_SCREENSHOT=…`)
- [x] app único: `anima.app` com o lançador e os modos ateliet e techne
- [x] instalador `.app` e ícone (script em `scripts/bundle-macos.sh`)
- [x] Linux inteiro: bundle tarball + instalação em `~/.local`, entradas de
  menu/ícones, XDG, anima-clean com timers systemd (`docs/LINUX.md`)
- [x] build macOS a partir do Linux via GitHub Actions (`docs/MACOS.md`)
- [x] atualizações assinadas (Ed25519 via `ssh-keygen`, chave fixada, sha256 do artefato)
- [x] migração de config v1 → v2 com backup (`config.json.v1.bak`)
- [x] "continuar" com o último arquivo por modo/vault (UI e `--file`/`--continue`)
- [ ] dock compartilhado entre modos (L2)
- [ ] assinatura notarizada (quando houver conta de desenvolvedor)

## documentos

- `docs/PRIMEIROS_PRINCIPIOS.md` — como este projeto pensa.
- `docs/PLANO_MESTRE.md` — as ondas de trabalho e os critérios de prova.
- `docs/PESQUISA.md` — as interfaces de referência e o que é clean-room.
- `docs/PARIDADE.md` — o que existe de verdade em cada estúdio.
- `docs/DECISOES.md` — as escolhas que doem se forem refeitas.
- `docs/AGENTES.md` — as carteiras de cada frente.
- `docs/ROADMAP.md` — o que vem depois e as dívidas conhecidas.
- `docs/INTEGRACAO.md` — como as branches viram main.
- `docs/RELATORIO.md` — o balanço da rodada, com provas e lacunas.
- `docs/L2_DELEGACOES.md` — a onda l2: próximos passos, agentes, provas e lacunas.
- `docs/ATUALIZACOES.md` — manifesto assinado, chave fixada, migração de config e "continuar".
- `docs/UX/LEIS.md` — as 20 leis de ux: estudo de cada uma em `docs/UX/leis/` e o que foi aplicado no lançador, no ateliet e no techne.

## limpeza e instalação

O `anima-clean` roda por três LaunchAgents: o horário de disco (só age quando o
volume livre chega a 2 GB, log em `~/Library/Logs/anima-clean.log`), o `dev`
a cada 15 min (dist/tmp/.DS_Store/.work antigos, log em
`~/Library/Logs/anima-clean-dev.log`) e o **`targets`** a cada 5 min
(`anima-clean --targets --now`, apaga pastas `target/` do Cargo validadas,
log em `~/Library/Logs/anima-clean-targets.log`). O `--targets` adia enquanto
há `cargo`/`rustc` rodando, exige 120 s de quietude, só aceita `target` de
Cargo e respeita o arquivo de pausa
`~/Library/Application Support/anima/clean-targets.hold`. O padrão de todos é
`--dry-run`; nada é apagado sem `--now`.

```sh
sh tools/cleanup/install.sh     # instala binário + agentes (disco, dev e targets)
sh tools/cleanup/uninstall.sh   # desliga
```

O app único fica em `/Applications/anima.app` depois de `make install`.

## licença

O código da anima é da casa. As fontes embutidas são Inter (SIL OFL 1.1) e
Newsreader (SIL OFL 1.1); as licenças estão em
`crates/anima/assets/fonts/`.
