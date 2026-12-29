# atualizações assinadas, config v2 e "continuar"

> item 8 da próxima onda (l2). tudo aqui tem teste em `cargo test --workspace`.

## 1. atualização assinada

O botão "atualizar" da anima não roda mais nenhum passo antes de conferir a
assinatura do manifesto de atualização e o hash do artefato (quando há um).

### formato

`manifest.json` (schema 1):

```json
{
  "schema": 1,
  "version": "0.2.0",
  "channel": "stable",
  "artifact": { "name": "anima-0.2.0.zip", "sha256": "<64 hex>" },
  "notes": "opcional",
  "issued_at": "2026-12-16T05:10:35Z"
}
```

- `schema` precisa ser `1`; schema desconhecido é recusado.
- `version` é `x.y.z` com sufixo `-pre` opcional.
- `artifact` é **obrigatório em toda versão publicada**: arquivo com nome
  simples (sem `/`, `\`, `.`/`..` ou começo com `.`), sha256 de 64 hex e,
  opcionalmente, `url` de download (`https://`, sem espaços/controle).
  `null` existe só para desenvolvimento local: em build release
  `prepare_verified`/`check_signed_update` recusam com
  `"manifesto sem artefato..."` (o override de dev é `ANIMA_DEV_UPDATE=1`), e
  `scripts/sign-update.sh` só gera manifesto sem artefato com `--dev`.
- `manifest.json.sig` é a assinatura destacada do OpenSSH:
  `ssh-keygen -Y sign -f <chave> -n anima-update manifest.json`, sobre os
  bytes exatos do arquivo.

### por que antes era lento (e o que mudou)

O botão "atualizar" não aplicava o pacote: `update::prepare_verified`
conferia o sha256 do artefato e depois **o ignorava**, devolvendo sempre
`git pull` + `cargo build --release` nos três workspaces + `bundle --install`
(que rodava `cargo build --release --locked` de novo nos três). Eram três
workspaces Cargo separados (dependências recompiladas em cada `target/`,
juntos ~10 GB), perfis de release caros (o launcher tinha thin LTO + 1 CGU,
sem incremental) e builds sequenciais. Nada disso é "o Rust ser lento em
execução": era um buildador de fonte no lugar de um instalador de binário.
O caminho por artefato agora é o normal; o fallback por fonte ficou para
desenvolvimento (`artifact: null`) e ganhou incremental no launcher,
`--locked` e `--skip-build` no bundle (sem segunda passada de cargo).

### instalando o artefato

- `prepare_verified(root: Option<&Path>, pasta, chave, verificador)` escolhe
  `UpdateMethod::Artifact` quando o manifesto tem artefato (local verificado
  ou com `url` para baixar) e `UpdateMethod::Source` só quando `artifact` é
  `null`. O caminho por artefato **não exige o repositório** no disco; o
  caminho por código exige e explica se a suíte não foi encontrada.
- `update::execute(prepared, linha)` executa o método escolhido. No artefato:
  1. se o arquivo falta e há `url`, baixa com `curl -fL --proto =https` para
     um temporário na pasta de atualização, confere o sha256 assinado e só
     então renomeia para o nome final (`caixa "baixar artefato"`);
  2. extrai num diretório temporário **ao lado do destino** (mesmo filesystem)
     com `ditto -x -k` no macOS, ou `tar -xzf`/`unzip` no Linux
     (`caixa "extrair artefato"`);
  3. valida o bundle (`Contents/Info.plist` + `anima`, `ateliet`, `techne`
     executáveis) e troca com `rename` atômico, guardando o antigo como
     backup até a troca dar certo; se falhar, restaura o antigo
     (`caixa "instalar anima.app"`). No Linux roda o `install.sh` extraído com
     `PREFIX` apontando para `~/.local`.
- **Feed remoto automático**: `sync_remote_manifest` baixa
  `manifest.json` e `manifest.json.sig` de
  `https://github.com/ypernicosis/anima/releases/latest/download/manifest.json`
  (override `ANIMA_UPDATE_MANIFEST_URL`), verifica a assinatura com a chave
  efetiva e só então substitui os arquivos locais; offline, mantém o
  manifesto local. O feed é consultado pelo botão do lançador, por
  `anima --update`/`--update-status` com `ANIMA_UPDATE_FETCH=1` (o Ateliet
  liga isso) e diretamente pelo Techne. `ANIMA_UPDATE_OFFLINE=1` desliga a
  consulta remota.
- **Release automática**: `.github/workflows/release.yml` roda a cada push na
  `main`; se a versão do `Cargo.toml` ainda não tem release `vX.Y.Z`, o runner
  macOS compila o `anima.app` completo, assina o manifesto com o secret
  `ANIMA_UPDATE_KEY` e publica `anima-X.Y.Z.zip`, `manifest.json` e
  `manifest.json.sig` na release `vX.Y.Z` (marcada como latest). Para
  publicar uma versão nova basta subir `version` no `Cargo.toml` e dar push na
  `main` (ou rodar o workflow à mão). A chave privada correspondente à pública
  em `PINNED_UPDATE_KEY` deve estar cadastrada no secret.
- O destino padrão no macOS é o próprio `.app` de onde o launcher está rodando
  (ou `/Applications/anima.app` se veio do `target/release`), com override
  `ANIMA_INSTALL_APP`; no Linux é `~/.local`, com override
  `ANIMA_INSTALL_PREFIX`.
- O artefato é um zip com `anima.app` na raiz
  (`sh scripts/bundle-macos.sh --skip-build --zip dist/anima-0.2.0.zip`) ou
  zip/tar com o layout do `bundle-linux.sh`. `--skip-build` reutiliza os
  binários do release; o updater por código usa `--install --skip-build`
  depois de compilar os três de uma vez.

### atualização única da suíte (`anima`, `ateliet`, `techne`)

- A suíte é um produto só: qualquer ponto de atualização (launcher Anima,
  janela de atualização do Ateliet ou do Techne) atualiza **os três apps
  juntos**, trocando o `anima.app` completo (macOS) ou o prefixo `~/.local`
  (Linux). Não existe atualizar só um deles quando estão dentro da suíte.
- `anima-core::update::SUITE_BINS = ["anima", "ateliet", "techne"]`;
  `validate_app_bundle` e `validate_linux_package` recusam artefato parcial
  (ex.: zip só com o launcher) sem tocar na instalação atual.
- `anima --update` aplica o plano verificado (usado pelo Ateliet, que chama o
  `anima` irmão) e `anima --update-status` devolve um JSON de uma linha com o
  estado do manifesto assinado (usado pelo Ateliet e pelo Techne).
- O Techne chama o mesmo motor diretamente (`prepare_suite_update` +
  `execute`) quando está dentro da suíte; fora dela, mantém o self-update
  antigo. A chave efetiva é `update_key` de
  `<config_dir>/anima/config.json` ou `PINNED_UPDATE_KEY`.
- `check_signed_update` compara a versão do manifesto com
  `anima_core::VERSION`; o release precisa subir juntos a versão do workspace
  e a do manifesto.
- `scripts/bundle-macos.sh --zip <arquivo>` empacota o `anima.app` inteiro
  depois de assinar com `codesign`. No Linux o `install.sh` do tarball faz
  staging em `<prefixo>/bin/.anima-install.$$` e renomeia os quatro binários
  em sequência, sem `Text file busy` e sem suíte parcial.

### chave fixada (pinned)

- `anima_core::signed::PINNED_UPDATE_KEY` é a chave pública Ed25519 da suíte
  (linha `ssh-ed25519 ...`). A chave privada não vive no repositório.
- `Config::update_key` permite fixar outra chave pública em builds locais; se
  for `null`, vale a constante.
- Só `ssh-ed25519` é aceito. A chave tem formato e prefixo validados.

### verificação

- `anima_core::signed::verify_manifest_text(manifesto, assinatura, chave,
  verificador)` é pura em relação ao disco e recebe o verificador injetado
  (`Verifier`); `ssh-keygen` só é chamado pelo `SshKeygenVerifier` real.
- `verify_update_dir` lê `manifest.json` e `manifest.json.sig` de uma pasta e
  confere o sha256 do artefato listado (sha256 implementado em Rust puro). Se
  o artefato tem `url` e ainda não está na pasta, a assinatura é aceita com
  `artifact_verified = false` e o download é conferido contra o sha256
  assinado antes de qualquer extração.
- `update::prepare_verified(Option<&Path>, pasta, chave, verificador)` é a
  porta usada pelo botão "atualizar": sem manifesto, sem assinatura, com
  assinatura inválida ou artefato divergente devolve
  `atualização recusada: <motivo>` e nenhum passo é montado/executado. Com
  artefato, o plano é `UpdateMethod::Artifact` (não exige a raiz do repo);
  sem artefato, `UpdateMethod::Source` exige a raiz para `plan(root)`.
- `anima --verify-update <pasta>` expõe a mesma conferência no CLI (exit 0 se
  aceita; exit 1 com `anima: atualização recusada: ...` se não).
- A pasta padrão do manifesto é `<config_dir>/anima/update`
  (`~/Library/Application Support/anima/update` no macOS), sobrescrevível por
  `ANIMA_UPDATE_DIR`.

### assinando

O caminho normal é `scripts/release-update.sh`, que lê a versão do
`Cargo.toml`, gera o pacote completo (`bundle-macos.sh --zip` ou
`bundle-linux.sh`) e assina o manifesto com o artefato — versão do binário e
do manifesto sempre juntas:

```sh
scripts/release-update.sh --key /fora/do/repo/release \
  --url https://exemplo.com/anima-0.2.0.zip \
  --notes "notas da versão" --out dist/update
```

Para assinar um pacote já gerado (`--skip-build` reutiliza os binários):

```sh
scripts/sign-update.sh keygen /fora/do/repo/release
# cole a linha impressa (release.pub) em Config::update_key ou PINNED_UPDATE_KEY
scripts/sign-update.sh --key /fora/do/repo/release \
  --version 0.2.0 --artifact dist/anima-0.2.0.zip \
  --url https://exemplo.com/anima-0.2.0.zip \
  --notes "notas da versão" --out dist/update
```

O `sign-update.sh` copia o artefato para a pasta de saída, calcula o sha256
(`shasum`/`sha256sum`/`openssl`), grava `url` se `--url` for passada, escreve
`manifest.json` e assina com `ssh-keygen -Y sign -n anima-update`; sem
`--artifact` ele recusa, a não ser com `--dev` (manifesto local sem artefato).
O `bundle-macos.sh` grava a versão do `Cargo.toml` no `Info.plist` do app.

## 2. config v2 e migração

`config.json` passou da versão 1 para a 2.

| campo | v1 | v2 |
| --- | --- | --- |
| `version` | 1 | 2 |
| `last_vault`, `last_mode`, `theme`, `stay_open`, `vaults` | sim | preservados |
| `last_file` | — | último arquivo aberto (qualquer modo) |
| `recent_files` | — | `[{path, mode, vault, opened_ms}]`, até 8, mais recente primeiro |
| `update_key` | — | chave pública Ed25519 opcional (override da fixada) |

- `migrate_config(&Value) -> (Value, changed)` é pura e idempotente: v1 (ou
  sem `version`) vira v2 com os campos novos default; v2 volta idêntica com
  `changed = false`; versão futura (`> 2`) é erro claro e o arquivo não é
  tocado.
- `Config::load_from` migra ao ler: antes de regravar, copia o texto original
  para `config.json.v1.bak` (não sobrescreve backup existente) e grava a v2
  atomicamente (temporário único ao lado + `sync_all` + rename; ver §7).
- JSON corrompido continua sendo erro em `load_from` (com o caminho no erro);
  `Config::load_checked()` agora preserva o original em `config.json.bak`,
  avisa em pt-BR e abre com os padrões; `Config::load()` delega para ele e
  ignora o aviso (ver §7).
- `Config::save_to` grava por arquivo temporário único + `sync_all` + rename,
  com o caminho no erro (ver §7).

## 3. "continuar" com último arquivo

- `Config::remember_file(path, mode, vault)` atualiza `last_file`, sobe a
  entrada para o topo de `recent_files` (sem duplicar por caminho+modo) e
  limita a 8.
- `Config::last_file_for(mode, vault)` percorre `recent_files` no par exato
  (modo, vault) e devolve a primeira entrada cujo arquivo ainda existe
  (`is_file()`); `Config::continue_file(mode, vault)` devolve esse caminho, ou
  `None` se nenhum existir (arquivo apagado não bloqueia o anterior — ver §7);
  `Config::mode_for_file(path)` diz em que modo o arquivo foi aberto.
- **UI**: o cartão do modo mostra `continuar: <arquivo>` quando há último
  arquivo daquele modo no vault atual; `enter`, duplo clique ou "abrir"
  passam o arquivo como argumento posicional do modo (no lugar do vault),
  porque ateliet e techne aceitam `<vault>` ou `<nota>` no primeiro argumento.
  Ao abrir com arquivo, a config grava o arquivo e o modo.
- **CLI**:
  - `anima --open ateliet --file nota.md` abre o arquivo no ateliet;
    `--file` sem `--open` usa o modo em que o arquivo foi aberto por último
    (ou `last_mode`, ou ateliet).
  - `anima --open ateliet --continue` e `anima --continue` retomam o último
    arquivo do modo no vault atual que ainda existe (pulando os apagados);
    só saem com código 2 quando nenhum recente do par (modo, vault) existe
    mais; sem nenhuma entrada, a mensagem é "nenhum arquivo recente".
  - `--file` e `--continue` juntos = erro de uso; `--file` inexistente = erro
    de uso; `--list` imprime a linha `continuar <modo> <caminho>` quando há.
- **LaunchSpec**: `Install::launch_spec_with_file(vault, file, extra)` usa
  `file.or(vault)` como argumento posicional (bundle macOS via `open ...
  --args` ou binário direto); sem arquivo o comportamento antigo não muda.

## 5. erro `cargo: No such file or directory (os error 2)` no botão atualizar

Um app aberto pelo Finder/LaunchServices herda só
`/usr/bin:/bin:/usr/sbin:/sbin`; o `cargo` e o `rustc` do rustup ficam em
`~/.cargo/bin`, fora desse PATH. `ProcessRunner` (em
`crates/anima-core/src/update.rs`) agora monta o PATH com `~/.cargo/bin`,
`/opt/homebrew/bin`, `/usr/local/bin`, o PATH herdado e os diretórios do
sistema, resolve o executável (`find_program`) antes do `spawn` e repassa esse
PATH aos filhos (inclusive ao `sh` do `bundle-macos.sh`). Se a ferramenta não
existir mesmo, o erro diz qual comando faltou em vez de `os error 2`. Coberto
pelos testes `tool_path_inclui_cargo_do_rustup_mesmo_com_path_do_finder`,
`process_runner_encontra_cargo_fora_do_path_do_finder`,
`cargo_real_e_encontrado_com_o_path_minimo_do_finder` e
`ferramenta_ausente_gera_erro_claro_em_vez_de_enoent`.

## 6. entrada tolerante no CLI e lançador (leis de UX)

- **Entrada tolerante (`crates/anima-core/src/input.rs`)**: `split_input` é
  puro (trim, tira um par de aspas externas, troca `\ ` por espaço, expande
  `~`/`~/…` com o home, junta relativo com o cwd). `normalize_vault_input` e
  `normalize_file_input` conferem o disco (pasta/arquivo) e canonicalizam,
  devolvendo `InputError` com texto claro; `parse_theme_input` aceita
  `dark|escuro|light|claro` em qualquer caixa.
- **CLI (`crates/anima/src/main.rs`)**: `--open`, `--vault`, `--file`,
  `--studio`, `--theme` e `--verify-update` aceitam `--flag=valor`; `--vault` e
  `--file` usam os normalizadores (erro com causa + dica, exit 2); `--theme`
  usa `parse_theme_input`; `--studio` é validado contra
  `letter, visual, cinema, audio, dev` (valor inválido lista os aceitos, exit 2).
  `--history --vault` usa o mesmo normalizador.
- **Lançador**: alvos com pelo menos 32 px de altura (links do cabeçalho com
  `expand2(10, 10)`, "manter aberto", chips de recentes, "escolher…" 96×32,
  "revelar" 80×32, botão do cartão 32, botões do modal 32) e
  `style.spacing.interact_size = (36, 30)`; pressionado imediato via
  `is_pointer_button_down_on()` (`press_mix` ~20% mais escuro); botão do cartão
  só é preenchido no cartão selecionado; `continuar: <arquivo>` fica 8 px acima
  do botão ("continuar  ↵" vs "abrir  ↵") e o caminho do app desce para o
  rodapé do cartão; cofre e recentes agora são um único painel de 104 px com
  hairline interna; sumiram o eyebrow "o lugar de escolher", o parágrafo de
  moldura, "a suíte" e "rust · local-first" do rodapé (foi para o cabeçalho ao
  lado da versão); atalhos em dois blocos (`1 ateliet · 2 techne` e
  `enter abrir · t tema · esc sair`); `←`/`→` alternam o modo destacado como
  `1`/`2` (enter abre).
- **Escolher pasta assíncrono**: `pick_vault` roda `choose_folder()` numa
  thread com canal e `poll_vault_pick` drena no início de `ui()`; o botão vira
  "escolhendo…" e fica desabilitado enquanto o seletor está aberto.
- **Atualizar a suíte**: `UpdateState` guarda `total`, `version`,
  `details_open` e `last: Option<Report>`. Barra de progresso determinada pelo
  log (`$ ` conta passos iniciados; `done = iniciados - 1` rodando, `total` no
  sucesso): "passo N de M · faltam K" ou "concluída · M de M". O log técnico
  fica atrás do toggle "detalhes técnicos";uma linha de status curta mostra a
  última linha. No sucesso: bloco com ✓, "suíte atualizada · versão {v}",
  "reinstalados: anima, ateliet, techne", "abrir ateliet"/"abrir techne"
  (desabilitados com dica se não instalados) e "fechar" como único preenchido.
  No erro: mensagem, "tentar de novo" (preenchido, sem fechar o modal),
  "copiar log" (toast "log copiado") e "fechar" discreto. Enquanto roda,
  fechar fica desabilitado e `esc` não fecha.
- **Atualizar otimista (Doherty, §7)**: `start_update` só marca `running =
  true`, abre o modal e escreve "conferindo assinatura…" no log; `find_suite`
  e `prepare_verified` (ssh-keygen + sha256) rodam na thread. A thread manda
  `UpdateMsg::Plano { suite, total, version }` quando o plano está conferido
  (consumido em `poll_update` antes das linhas) e `UpdateMsg::Fim(Report)` no
  sucesso ou em qualquer falha de preparo.

## 7. segunda onda das leis de UX

- **Config à prova de bala (Postel/Tesler/Murphy)** em
  `crates/anima-core/src/lib.rs`:
  - `Config::load_checked() -> (Config, Option<String>)`: arquivo ausente ou
    válido → config normal e `None`; arquivo presente que `load_from` não
    entendeu (JSON inválido, versão futura, campo com tipo errado) → o
    original é preservado em `<config>.bak` (`config.json.bak`; um `.bak`
    anterior só é sobrescrito se o conteúdo mudou) e volta
    `(Config::default(), Some(aviso em pt-BR))`, sem panic. `Config::load()`
    chama `load_checked().0` e continua existindo para os demais chamadores.
  - `crates/anima/src/main.rs` usa `load_checked()`: `Anima.config_warning`
    vira toast de erro no primeiro quadro da janela e os caminhos CLI
    (`--open`, `--file`, `--continue`, `--studio`, `--verify-update`,
    `--list`, `--history`) imprimem `anima: aviso: …` no stderr.
  - `migrate_config` normaliza `theme` em qualquer caixa/alias (`"Dark"`,
    `"ESCURO"`, `"claro"`, `"light"`) para `"dark"`/`"light"` antes de
    desserializar, em v1 e v2, sem descartar `last_vault`/`recent_files`;
    valor desconhecido continua sendo erro (não vira default calado).
  - `Config::save_to`: temporário único ao lado do destino
    (`.<arquivo>.tmp.<pid>.<n>`), `sync_all` no arquivo, `rename` por cima e
    `sync_all` da pasta; falha remove o temporário, mantém o arquivo antigo e
    devolve erro com o caminho.
- **Tesler — continuar e arquivo fora do cofre**:
  - `anima_core::vault_of(path)`: sobe pelos ancestrais da pasta do arquivo
    até achar `.anima` (mesma regra do ateliet; o cofre é o pai dessa
    pasta); sem `.anima`, a pasta do arquivo é o cofre.
  - `last_file_for`/`continue_file` percorrem `recent_files` e devolvem a
    primeira entrada do par (modo, vault) cujo `is_file()` ainda é true;
    `--continue` só falha quando nenhum existe (e ainda nomeia o mais recente
    sumido).
  - `--file` deriva o cofre do arquivo com `vault_of`, lembra o arquivo nesse
    cofre (`remember_file(f, Some(mode), Some(&vault))` + `remember` do cofre)
    e lança o modo com ele quando o arquivo está fora do último vault.
  - `--studio <nome>` sem `--open` passa a implicar `Mode::Techne` (continua
    erro com `--open ateliet --studio …`; a lista `letter, visual, cinema,
    audio, dev` continua validada no parsing). `--help` e testes atualizados.
