# desenvolver/buildar o anima para macOS a partir do Linux

## o caminho legítimo: GitHub Actions com runner macOS

O repositório tem o workflow **macos** (`.github/workflows/macos.yml`),
acionável manualmente (aba Actions → "macos" → Run workflow, ou
`gh workflow run macos.yml`). Ele roda num Mac de verdade da infraestrutura
do GitHub (`macos-15`, Apple Silicon) e faz, nessa ordem:

1. `cargo fmt --check` + clippy + testes dos três workspaces (raiz, ateliet,
   techne);
2. `sh scripts/bundle-macos.sh` — builds release e monta `dist/anima.app`
   com `anima`, `ateliet` e `techne` lado a lado;
3. publica `anima.app` como artefato do run (`anima-macos`), para baixar e
   testar no Mac.

Isso é compilar **e** rodar os testes num macOS real. O que continua sem
prova automática: a GUI em si (AppKit, WKWebView do webcanvas, AVFoundation
do vídeo) — nenhum runner headless prova janela abrindo; isso pede abrir o
artefato num Mac. O bundle sai com assinatura ad-hoc (o
`bundle-macos.sh` já faz best-effort); **assinatura Developer ID e
notarização exigem conta Apple Developer paga** e os segredos do certificado
configurados no repositório — o workflow não promete isso sem eles, e um
`.app` ad-hoc baixado da internet pode pedir "abrir mesmo assim" no
Gatekeeper.

## o que não fazer

- **Não baixar o SDK do macOS** de fontes não oficiais nem usar osxcross com
  SDK extraído: a licença do Xcode/SDK restringe o uso a hardware Apple, e o
  resultado nem prova execução.
- **Não montar Hackintosh/VM de macOS** fora de hardware Apple: viola o
  EULA do macOS. (Virtualizar macOS em Mac Apple Silicon é outra história —
  e exige um Mac.)
- Cross-compile local com `cargo-zigbuild --target aarch64-apple-darwin`
  existe como técnica, mas sem SDK legítimo ela não fecha o link de um app
  AppKit/WKWebView de forma suportada; por isso não há script disso aqui —
  o workflow acima é o método suportado.

## no Mac (quando houver um)

```sh
make bundle     # dist/anima.app
make install    # /Applications/anima.app
```

Detalhes do bundle em `scripts/bundle-macos.sh`; atualizações assinadas em
`docs/ATUALIZACOES.md`.
