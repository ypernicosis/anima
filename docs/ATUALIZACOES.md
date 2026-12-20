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
- `artifact` pode ser `null` (atualização por git) ou um arquivo com nome
  simples (sem `/`, `\`, `.`/`..` ou começo com `.`) e sha256 de 64 hex.
- `manifest.json.sig` é a assinatura destacada do OpenSSH:
  `ssh-keygen -Y sign -f <chave> -n anima-update manifest.json`, sobre os
  bytes exatos do arquivo.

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
  confere o sha256 do artefato listado (sha256 implementado em Rust puro).
- `update::prepare_verified(root, pasta, chave, verificador)` é a porta usada
  pelo botão "atualizar": sem manifesto, sem assinatura, com assinatura
  inválida ou artefato divergente devolve `atualização recusada: <motivo>` e
  nenhum passo é montado/executado.
- `anima --verify-update <pasta>` expõe a mesma conferência no CLI (exit 0 se
  aceita; exit 1 com `anima: atualização recusada: ...` se não).
- A pasta padrão do manifesto é `<config_dir>/anima/update`
  (`~/Library/Application Support/anima/update` no macOS), sobrescrevível por
  `ANIMA_UPDATE_DIR`.

### assinando

```sh
scripts/sign-update.sh keygen /fora/do/repo/release
# cole a linha impressa (release.pub) em Config::update_key ou PINNED_UPDATE_KEY
scripts/sign-update.sh --key /fora/do/repo/release \
  --version 0.2.0 --artifact dist/anima-0.2.0.zip \
  --notes "notas da versão" --out dist/update
```

O script copia o artefato para a pasta de saída, calcula o sha256
(`shasum`/`sha256sum`/`openssl`), escreve `manifest.json` e assina com
`ssh-keygen -Y sign -n anima-update`.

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
  atomicamente (`config.json.tmp` + rename).
- JSON corrompido continua sendo erro em `load_from` (com o caminho no erro)
  e `Config::load` cai no default, sem panic e sem mexer no arquivo.
- `Config::save_to` agora grava por arquivo temporário + rename.

## 3. "continuar" com último arquivo

- `Config::remember_file(path, mode, vault)` atualiza `last_file`, sobe a
  entrada para o topo de `recent_files` (sem duplicar por caminho+modo) e
  limita a 8.
- `Config::last_file_for(mode, vault)` casa o par exato (modo, vault);
  `Config::continue_file(mode, vault)` só devolve caminho que ainda existe no
  disco; `Config::mode_for_file(path)` diz em que modo o arquivo foi aberto.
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
    arquivo do modo no vault atual; sem arquivo recente ou com arquivo
    apagado, saem com código 2 e mensagem clara.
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
