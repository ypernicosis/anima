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
```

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
anima --list                # o que está instalado e o último vault
anima --open techne         # abre um modo direto
anima --vault ~/notas       # escolhe o vault
anima --open ateliet --vault ~/notas
```

Atalhos: `1` ateliet, `2` techne, `enter` abrir, `t` tema, `esc` sair.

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
`~/Library/Application Support/anima/config.json` (macOS) e guarda o último
modo, o último vault, os recentes e o tema.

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

## limpeza e instalação

O `anima-clean` roda por LaunchAgent horário e só age quando o volume livre
chega a 2 GB; o padrão é `--dry-run` e o log fica em
`~/Library/Logs/anima-clean.log`.

```sh
sh tools/cleanup/install.sh     # instala binário + agente
sh tools/cleanup/uninstall.sh   # desliga
```

O app único fica em `/Applications/anima.app` depois de `make install`.

## licença

O código da anima é da casa. As fontes embutidas são Inter (SIL OFL 1.1) e
Newsreader (SIL OFL 1.1); as licenças estão em
`crates/anima/assets/fonts/`.
