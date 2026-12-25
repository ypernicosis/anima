# bugs da techne — o que quebrou, como reproduzir, o que ficou

> rodada a8 (qa), 2026-12-10. severidade: **alta** = perde dado ou impede o
> fluxo documentado; **média** = fluxo errado ou trabalho em risco com
> contorno; **baixa** = cosmético, mensagem ruim ou observação.
>
> regra: bug sem prova (teste, comando ou screenshot) não entra. o que é
> decisão de projeto aparece como "não é bug" com o motivo.

## resumo

| id | bug | severidade | estado |
| --- | --- | --- | --- |
| b1 | `.tcinema` que não é pacote abre com erro em inglês (`not a storyboard file`) | baixa | documentado (arquivo de teste inválido; não é regressão) |
| b2 | "salvar `.tcinema`/`.tpcb`/`.tsch`" exporta um instantâneo; o documento vivo continua o JSON e o próximo `⌘S` grava outro arquivo | baixa | documentado (padrão consistente nos três estúdios; confirmar como decisão) |
| b3 | cinema e dev não têm desfazer (`⌘Z`) | média | aberto (fora do limite desta rodada) |
| b4 | modelagem não tem flag de sujo nem salvamento ao sair; fechar o app perde o modelo não salvo | média | corrigido (dirty + diálogo salvar/descartar/cancelar) |
| b5 | buffers do editor de código não são salvos ao sair e não avisam | baixa | aberto (o buffer tem `dirty`, ninguém o consulta na saída) |
| b6 | os saves dos estúdios não são atômicos (`fs::write` direto) | média | corrigido na modelagem (`.tmodel`/OBJ/STL); cinema/dev seguem abertos |
| b7 | `.ejogo` não existe no código; o contrato do jogo é `Dev/jogo.json` | baixa | documentado |
| b8 | clone novo não carrega o workspace: `members` lista `character-cli`, que é ignorado pelo git | **alta** | corrigido |

---

## corrigidos

### b8 — clone novo não carrega o workspace

**sintoma.** num clone limpo (e no `actions/checkout` do CI), qualquer
comando do cargo falha antes de compilar:

```text
$ git clone ... && cd Techne && cargo metadata --no-deps
error: failed to load manifest for workspace member `.../character-cli`
referenced by workspace at `.../Cargo.toml`
Caused by: failed to read `.../character-cli/Cargo.toml` (os error 2)
```

**causa.** o `Cargo.toml` da raiz lista `character-cli` em
`[workspace] members`, mas `.gitignore` ignora `/character-cli/` ("trabalho
local que não vai para o repositório"). o diretório existe nesta máquina e
não existe num clone.

**reprodução.** (foi assim que o bug apareceu)

```sh
git archive HEAD | tar -x -C /tmp/techne-clone
cd /tmp/techne-clone && cargo metadata --no-deps --offline
# error: failed to load manifest for workspace member .../character-cli
```

**correção.** `character-cli` sai de `members` e entra em `exclude`, junto de
`character-test`. o crate continua isolado na pasta local — quem o usa roda
`cargo build` dentro de `character-cli/`, como antes.

**prova.** `cargo metadata --no-deps --offline` no clone de
`git archive HEAD` passa; `cargo test -p techne --features screenshot`
continua verde neste checkout (o target compartilhado não muda).

### b4 — modelagem avisa sobre trabalho não salvo

**correção.** `Model` ganhou `dirty`, marcado por `Model::edit` (todo
snapshot de operação) e pelos caminhos que não empilham undo (primitiva,
câmera, luz, modificador, material). O título mostra `modelo *`; ir para o
techne, para as notas, trocar de estúdio/cofre ou fechar a janela abre um
diálogo **salvar e sair / descartar / cancelar** (`visual.rs`,
`model_exit_dialog`). Cancelar (ou Esc) mantém o trabalho; não há auto-save.
O fechar da janela é interceptado em `app.rs` (`ViewportCommand::CancelClose`)
porque `on_exit` não pode perguntar.

**prova.** `studios::model::tests::o_dialogo_de_saida_nao_deixa_sair_sem_decisao`,
`salvar_no_dialogo_grava_e_limpa_o_sujo` e
`docs/evidencia/visual-sair.png`.

### b6 — saves da modelagem são atômicos

**correção.** `core/src/model/io.rs::write_atomic` grava num temporário na
mesma pasta e faz `persist` (rename) sobre o destino; `.tmodel`, OBJ e STL
usam esse caminho. Falha no meio deixa o arquivo anterior intacto e não sobra
`.techne-*.tmp`.

**prova.** `model::io::tests::o_save_atomico_troca_o_arquivo_e_nao_deixa_temporario`,
`o_obj_e_o_stl_sobrescritos_saem_de_uma_vez` e
`falha_no_save_atomico_preserva_o_arquivo_antigo` (diretório sem permissão).

**resta.** `Comp::save`, `Dev::save` e `Package::save` continuam com
`fs::write` (b6 aberto fora da modelagem).

## documentados e abertos

### b1 — `.tcinema` inválido abre com erro em inglês

**sintoma.** no cofre de demonstração, abrir o cinema mostra na barra de
status:

```text
erro · not a storyboard file (no zip directory)
```

e a linha do projeto diz `curta-de-inverno · tcinema · — · 0.0s`.

**causa.** `Filmes/curta-de-inverno.tcinema` desse cofre tem 39 bytes de JSON
(`{"name":"curta de inverno","layers":[]}`), não o pacote zip que o formato
define (`manifest.json` + `content.json`). O leitor de pacote
(`core/src/board/zip.rs::read`) devolve a mensagem em inglês e fala de
"storyboard" porque o mesmo leitor serve o storyboard.

**reprodução.**

```sh
xxd "/Users/omena/Documents/Projeto Padrão/.work/vault-home/Filmes/curta-de-inverno.tcinema" | head -2
# 00000000: 7b22 6e61 6d65 223a 2263 7572 7461 2064  {"name":"curta d
cargo test -p techne --features screenshot studios   # o pacote válido passa:
# o_pacote_tcinema_leva_camadas_chaves_e_marcadores
```

**estado.** documentado. não é regressão: `git log -S tcinema` mostra que o
`.tcinema` sempre foi pacote (`Package::from_bytes`), e o arquivo do cofre não
tem nem `width`/`height`, então não é um `Comp` antigo. correção sugerida
(uma linha, sem mexer em UI): traduzir o erro no `Cinema::open`
(`src/studios/cinema.rs`, ramo `.tcinema`) para
`não é um pacote techne (.tcinema)`.

**prova.** `docs/evidencia/qa-cinema.png` (barra de status e linha do
projeto).

### b2 — salvar `.t*` é exportar um instantâneo, não salvar o documento

**sintoma.** abrir `Filmes/x.tcinema`, editar e salvar grava
`Filmes/<nome-interno>.comp.json`; `x.tcinema` nunca é atualizado. o mesmo
vale para a placa: `salvar .tpcb` grava `Dev/placa.tpcb`, mas o documento vivo
continua `Dev/placa.json`.

**causa.**

- `Cinema::save_native` grava o pacote e em seguida faz
  `self.rel = Some(Comp::rel(&self.comp.name))` — o alvo volta a ser o
  `.comp.json` (`src/studios/cinema.rs`, `save_native`).
- `Cinema::open` de um `.tcinema`/`.ecproj` também aponta `rel` para
  `Filmes/<slug>.comp.json` (e marca `dirty = true`, então sair já cria o
  sidecar).
- `Dev::board` grava `Dev/placa.tpcb` sem tocar em `self.pcb_rel`
  (`src/studios/dev.rs`), e `Dev` grava `Dev/esquema.tsch` sem mudar o
  esquema vivo (`Dev/esquema.json`).

**reprodução.** `cargo test -p techne --features screenshot studios` +
leitura dos três trechos; abrir um `.tcinema` e salvar cria um
`.comp.json`.

**estado.** documentado. é consistente entre cinema, placa e esquema: o
pacote é o formato de troca, o JSON é o documento vivo. não há perda de dado,
mas a mensagem `salvo em ...tcinema` sugere o contrário. decidir: (a) manter
e documentar como exportação, ou (b) fazer o `rel` acompanhar o pacote e
`save` saber gravar pacote (exige preservar assets).

### b3 — cinema e dev não têm desfazer

**sintoma.** apagar uma camada no cinema (ou um nó no dev) e apertar `⌘Z` não
faz nada. o `⌘Z` do app age no editor de notas, não no estúdio.

**causa.** não existe pilha de undo em `src/studios/cinema.rs` nem em
`src/studios/dev.rs`. modelagem (`Model::scene.main`) e áudio têm a sua.

**reprodução.** abrir o cinema, criar duas camadas, apagar uma com a lixeira
da linha do tempo, `⌘Z`; a camada não volta. leitura: `grep -n "undo"` nos
dois arquivos não encontra nada além do teste do dev.

**estado.** aberto. o `docs/UX.md` põe "undo em tudo" na prioridade 3; isto é
uma lacuna de paridade, não um bug de código. a correção pede uma pilha de
snapshots do `Comp`/`GameScene` e não cabe na rodada de QA.

### b4 — modelagem não avisa sobre trabalho não salvo

**sintoma.** mover o cubo com `G`, fechar o app (ou trocar de cofre) e abrir
de novo: o `.tmodel` em disco está como antes. não há asterisco, aviso ou
salvamento automático.

**causa.** `Model` não tem flag de sujo; `Studio::save`
(`src/studios/mod.rs`) salva `visual`, `cinema`, `audio` e `dev`, mas não
`model`. `Model::save` só é chamado pelo diálogo de arquivo.

**reprodução.** `cargo test -p techne --features screenshot studios` passa;
o caminho de saída é só leitura: `Studio::save` não referencia `self.model`.

**estado.** corrigido (ver “b4 — modelagem avisa sobre trabalho não salvo”):
`Model::dirty`, `model_exit_dialog` e o guarda de `CancelClose`.

### b5 — buffers do editor de código não são salvos ao sair

**sintoma.** editar `Dev/jogo/scripts/player.gd` e fechar o app sem `⌘S`
perde a edição, sem aviso. o buffer sabe que está sujo
(`Buffer::dirty()`), mas nada consulta isso ao sair.

**causa.** `Dev::save` grava `dev.json`, `esquema.json`, `circuito.json`,
`jogo.json` e `placa.json`; nunca os buffers abertos.

**reprodução.** leitura de `src/studios/dev.rs::save` e
`src/app.rs::on_exit`; o teste `o_buffer_do_editor_abre_edita_e_salva` cobre
o salvamento explícito, não a saída.

**estado.** aberto. é o preço de um editor sem prompt; a decisão de
auto-salvar código é de UX.

### b6 — os saves dos estúdios não são atômicos

**sintoma.** se o processo morrer no meio de um `⌘S`, o `.comp.json`,
`.tmodel`, `Dev/*.json` ou `.t*` fica truncado. as notas do ateliet não têm
esse risco.

**causa.** `Comp::save`, `model::io::save`, os `std::fs::write` de `Dev::save`
e `Package::save` escrevem direto no destino. o cofre já tem
`techne_core::vault::write_atomic` (tempfile + `persist`), usado pelas notas e
pelo journal.

**reprodução.** leitura: `grep -rn "fs::write" core/src/compositor.rs
core/src/model/io.rs src/studios/dev.rs core/src/native.rs`.

**estado.** corrigido na modelagem (`.tmodel`/OBJ/STL via `write_atomic`; ver
“b6 — saves da modelagem são atômicos”). Cinema (`Comp::save`), dev
(`Dev::save`) e `Package::save` continuam com `fs::write`.

### b7 — `.ejogo` não existe

**sintoma.** o contrato desta rodada fala em `.ejogo`; o código não conhece
essa extensão (`grep -rn "ejogo"` = 0).

**estado.** documentado. na época o projeto do jogo era `Dev/jogo.json` (cena
2D) e o código em `Dev/jogo/` (`main.rs`, `scripts/*.gd`); o dev também lê
`Dev/esquema.json`, `Dev/placa.json`, `Dev/circuito.json` e o
`.anima/techne/dev.json` (modo e comando). **Hoje (24/12/2026)** o fluxo 2D
foi aposentado: a área **Engine** usa a Engine 3D própria com arquivos
`.tanima` (projeto), `.tcena` (`anima.cena`), `.tmat` (material) e bundle
`anima.game` v2; `Dev/jogo.json` antigo fica preservado no disco mas não é
mais carregado. Ver `ESTUDIOS.md` e `FORMATOS.md`.

---

## o que foi verificado e está de pé

- **`.tcinema`** — pacote com camadas, curvas de chave e marcadores vai e
  volta (teste novo `o_pacote_tcinema_leva_camadas_chaves_e_marcadores`); a
  lista de projetos lê tamanho e duração do pacote.
- **`.tmodel`** — ida e volta preserva malha, modificador e transform
  (`core/src/model/io.rs::o_tmodel_ida_e_volta_preserva_a_malha`).
- **`Dev/jogo.json`** — (histórico da rodada a8; aposentado) cena 2D, esquema,
  placa e modo iam e voltavam; hoje o projeto de jogo é `.tanima` + `.tcena` +
  `.tmat` (ver `ESTUDIOS.md`).
- **`.tsch` / `.tpcb`** — pacotes com manifesto e conteúdo
  (`os_pacotes_tsch_e_tpcb_vão_e_voltam`).
- **undo** — existe no modelo (`o_transform_de_teclado_move_e_o_esc_restaura_o_snapshot`)
  e no áudio; falta no cinema e no dev (b3).
- **troca de estúdio** — `a_troca_de_modo_fica_na_sessao_do_estudio` e
  `os_numeros_abrem_os_estudios_na_ordem_da_casa`; o estado de cada estúdio
  fica em memória e a troca não perde buffer/propriedade.
- **render MP4** — `exporta_um_mp4_do_compositor` rodou de verdade nesta
  máquina (ffmpeg 9.1 em `/opt/homebrew/bin/ffmpeg`), não caiu no `return`
  silencioso.
