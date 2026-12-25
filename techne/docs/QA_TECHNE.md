# qa da techne — o que foi testado, com que prova

> rodada a8 (qa), 2026-12-10. máquina: apple m3, macos 15.6.1,
> rustc/cargo 1.99.0. target compartilhado em
> `~/Library/Caches/anima/target-techne` (11 GB, não apagar).
>
> **nota histórica (24/12/2026):** este é o relatório da rodada a8, anterior à
> Engine 3D. O fluxo de jogo 2D (`Dev/jogo.json`, `dev/game.rs`, `dev/game/*`)
> foi aposentado e substituído pelo workspace **Jogo 3D** da área **Engine**
> (`.tanima`/`.tcena`/`.tmat`); as referências a `Dev/jogo.json` e ao modo
> `jogo` abaixo descrevem o estado daquela rodada. O estado atual está em
> `ESTUDIOS.md` e `FORMATOS.md`.
>
> o objetivo desta página é ser conferível: cada número tem o comando ao
> lado, cada screenshot diz o que mostra e o que **não** prova.

## 1. testes

```sh
export CARGO_TARGET_DIR=~/Library/Caches/anima/target-techne

# recorte dos estúdios (o que esta rodada tocou)
cargo test -p techne --features screenshot studios
#   → test result: ok. 46 passed; 0 failed; 0 ignored; 150 filtered out

# suíte inteira da techne
cargo test -p techne --features screenshot
#   → test result: ok. 187 passed; 0 failed; 9 ignored; 196 total
```

notas:

- o recorte tinha **43** testes quando a rodada começou. os **3 novos** são
  os caminhos de dados desta página: `o_pacote_tcinema_leva_camadas_chaves_e_marcadores`
  (cinema), `o_dev_guarda_e_relê_o_jogo_o_esquema_e_a_placa` e
  `os_pacotes_tsch_e_tpcb_vão_e_voltam` (dev).
- os 9 ignorados são benchmarks e geradores manuais de PNG
  (`large_note`, `long_note_*`, `spread_render_cost`, `workspace_previews`,
  `render_layout_preview`), não falhas.
- a suíte inteira compila com **303–333 avisos** no binário. é o baseline:
  não há `-D warnings` no CI por isso (ver `.github/workflows/ci.yml`).
- `cargo fmt --all` não foi rodado: o baseline não é fmt-clean. só os
  arquivos tocados foram formatados à mão no estilo da casa.

## 2. smoke dos estúdios

o binário foi recompilado com `cargo build -p techne --features screenshot`,
copiado para `/tmp/techne-qa`, e cada modo aberto com
`ATELIET_SCREENSHOT=... ATELIET_SCREENSHOT_DELAY=2500`; o app foi morto com
`pkill -f /tmp/techne-qa` depois de cada um.

| # | modo | comando | screenshot | o que mostra |
| --- | --- | --- | --- | --- |
| 1 | hub | `techne <vault>` | `docs/evidencia/qa-hub.png` | a engrenagem sólida no topo, a faixa `continuar` com a obra, os cinco estúdios com contagem e último arquivo, as duas obras com `done/total` |
| 2 | cinema (cofre real) | `--studio=cinema` | `qa-cinema.png` | o estúdio vazio, a linha `curta-de-inverno` no projeto e o erro do `.tcinema` inválido do cofre (bug b1) |
| 3 | cinema (composição) | `--studio=cinema` + `TECHNE_CINEMA_DEMO=1` | `qa-cinema-composicao.png` | três camadas, viewer 1920×1080, chaves na linha do tempo, propriedades e efeitos |
| 4 | visual/modelagem | `--studio=visual` + `TECHNE_VISUAL_TAB=3d` | `qa-visual.png` | workspaces, viewport com grade e gizmo, outliner, propriedades, linha do tempo |
| 5 | dev/jogo | `--studio=dev` + `TECHNE_DEV_MODE=jogo` | `qa-dev-jogo.png` | árvore de cena (7 nós), viewport 2d, inspetor com `abrir script`, painel de saída |
| 6 | dev/código | `--studio=dev` + `TECHNE_DEV_MODE=codigo` | `qa-dev-codigo.png` | árvore do projeto, aba `player.gd`, breadcrumb, números de linha e highlight de GDScript |
| 7 | dev/placa | `--studio=dev` + `TECHNE_DEV_MODE=placa` | `qa-dev-placa.png` | camadas F.Cu/B.Cu/F.Silks/Edge.Cuts, ratsnest, DRC `0 erros · 1 aviso`, zoom |

os screenshots saem em 2x (2940×1838) porque o egui captura o buffer na
densidade da tela; a janela restaurada pelo eframe ficou em 1470×919.

observações do smoke:

- no hub, a engrenagem é desenhada sólida em `studios::home::mark` (12
  dentes, dois rebaixos e o miolo azul não-fotográfico), como em
  `brand/mark.svg`. em 34 px lê como engrenagem; o preenchimento é um
  `convex_polygon` (leque) sobre um polígono côncavo, então acima desse
  tamanho os vãos entre dentes tendem a fechar. cosmético, não bloqueia.
- o cinema do cofre de demonstração abre com erro porque
  `Filmes/curta-de-inverno.tcinema` é um JSON de 39 bytes, não o pacote zip
  do formato (b1). com um pacote válido o caminho funciona (teste novo).
- a primeira tentativa de screenshot do dev travou em
  `[screenshot] waiting`: a janela nasceu atrás de outra instância da techne
  aberta na máquina e o eframe não desenha janela ocluída, então o frame do
  screenshot nunca chegou. rodar de novo com a janela em frente resolveu;
  não é bug do app, é do jeito de capturar.

## 3. caminhos de dados

| caminho | prova | resultado |
| --- | --- | --- |
| `.tcinema` abrir/salvar | teste novo `o_pacote_tcinema_leva_camadas_chaves_e_marcadores` | camadas, duas chaves com `EaseCurve` e três marcadores atravessam o zip; `probe` lê 1920×1080 e 6 s |
| `.tmodel` abrir/salvar | `core/src/model/io.rs::o_tmodel_ida_e_volta_preserva_a_malha` | malha, modificador e transform preservados |
| `Dev/jogo.json` | teste novo `o_dev_guarda_e_relê_o_jogo_o_esquema_e_a_placa` | cena com nó novo, esquema, placa e modo `placa` voltam iguais; `Dev/esquema.json`, `Dev/placa.json` e `.anima/techne/dev.json` são escritos |
| `.tsch` / `.tpcb` | teste novo `os_pacotes_tsch_e_tpcb_vão_e_voltam` | manifesto + conteúdo, netlist (`to_csv`) e pegadas/trilhas idênticas |
| `.ejogo` | `grep -rn "ejogo"` = 0 | não existe; o contrato real é `Dev/jogo.json` (b7) |
| undo | `o_transform_de_teclado_move_e_o_esc_restaura_o_snapshot` (modelo) | modelo desfaz/restaura; cinema e dev não têm undo (b3) |
| troca de estúdio | `a_troca_de_modo_fica_na_sessao_do_estudio`, `os_numeros_abrem_os_estudios_na_ordem_da_casa` | modo persiste em `dev.json`; `1..5` abre na ordem da casa; `1/2/3` desligados no editor de modelo |
| render MP4 | `core/src/compositor.rs::exporta_um_mp4_do_compositor` | rodou de verdade (ffmpeg 9.1 do homebrew): 160×90, duração > 0.3 s |

uma checagem fora da suíte pegou um bug **alto**: `git archive HEAD` num
diretório limpo (o que o `actions/checkout` faz) não carregava o workspace,
porque `character-cli` estava em `members` e é ignorado pelo git. a correção
está em `Cargo.toml` (`members` + `exclude`) e o clone volta a responder
`cargo metadata --no-deps --offline` (bug b8).

`docs/BUGS_TECHNE.md` lista o que ficou aberto com severidade e reprodução —
em resumo: sem undo no cinema/dev, modelagem e buffers de código sem aviso de
saída, saves não atômicos, e as mensagens dos pacotes `.t*`.

## 4. ci

`.github/workflows/ci.yml`: um job em `macos-latest` (objc2/AVKit), cache
`Swatinem/rust-cache@v2`, `cargo test -p techne --features screenshot` e
`cargo build --release -p techne`. sem clippy `-D warnings` de propósito: o
baseline tem centenas de avisos e o objetivo é build verde, não limpeza de
lint. o build de release também foi rodado nesta máquina para o job não
estrear no github; o cache é um só (`key: macos`), compartilhado entre os dois
perfis. antes do job, o repositório precisou voltar a carregar num clone
limpo (b8).

## 5. o que ainda não é testado

- **windows e linux.** o cromo é egui, mas o job só cobre macOS. no linux o
  áudio pede ALSA; no windows o ícone/DPI passam por `winres`. nada disso foi
  compilado nesta rodada.
- **notarização, assinatura e instalador.** o `.app`/`.dmg` não é gerado
  nem assinado pelo CI.
- **multiplayer/colaboração, LSP e terminal integrado** — não existem no
  dev (estão nas lacunas de `docs/evidencia/dev-paridade.md`).
- **física/colisão no play** — o play roda o comando do projeto; não há
  simulação embutida para testar.
- **render de produção do cinema** (fila com vários trabalhos, cancelar,
  progresso) — o teste cobre um MP4 curto, não a fila de ponta a ponta.
- **áudio** (VST/AU, gravação, mix) não foi exercitado nesta rodada; a suíte
  tem testes de sessão, mas nenhum abre um plugin de verdade na máquina.
- **escultura, UV, animação por chaves, booleanas** na modelagem: não
  existem por decisão (lacunas em `visual-paridade.md`).
- **telas estreitas e temas** (claro/escuro) não foram varridos em
  screenshot; o teste de layout é manual.
- **`.tmodel`/`.tcinema` com assets embutidos** — o pacote suporta
  `assets/`, mas o cinema não adiciona imagens a ele; a ida e volta de
  imagem referenciada por caminho não foi testada.

## 6. como repetir

```sh
cd techne
export CARGO_TARGET_DIR=~/Library/Caches/anima/target-techne
cargo test -p techne --features screenshot studios
cargo test -p techne --features screenshot
cargo build -p techne --features screenshot
cp target/debug/techne /tmp/techne-qa

VAULT="/Users/omena/Documents/Projeto Padrão/.work/vault-home"
ATELIET_SCREENSHOT="$PWD/docs/evidencia/qa-hub.png" ATELIET_SCREENSHOT_DELAY=2500 \
  /tmp/techne-qa "$VAULT" &
sleep 10; pkill -f /tmp/techne-qa

# os outros modos trocam --studio e as variáveis:
#   --studio=cinema            (TECHNE_CINEMA_DEMO=1 para a composição)
#   --studio=visual            (TECHNE_VISUAL_TAB=3d)
#   --studio=dev               (TECHNE_DEV_MODE=jogo|codigo|placa)
```
