# limpeza — anima-clean

> agente de disco para macOS. quando o volume livre chega a **2 GB**, ele
> libera espaço com segurança: lista, mede, registra e só então apaga. o
> padrão é `dry-run`; nada some sem `--now`.

O binário é Rust puro (`crates/anima-clean`). Shell aparece só no instalador,
no LaunchAgent e no atalho `tools/cleanup/clean-dev.sh` — o trabalho de verdade
não depende de script.

## uso

```sh
cargo run -p anima-clean -- --dry-run       # padrão: lista e não apaga
cargo run -p anima-clean -- --now           # executa
cargo run -p anima-clean -- --now --downloads

cargo run -p anima-clean -- --dry-run --dev # lixo do workspace de dev
cargo run -p anima-clean -- --now --dev --work-age-days 5

anima-clean --threshold-mb 2048             # limiar em MiB (padrão 2048 = 2 GB)
anima-clean --root /tmp/teste               # raiz alternativa (testes)
anima-clean --log ~/Library/Logs/anima-clean.log
```

| flag | efeito |
| --- | --- |
| `--dry-run` | calcula, lista por item e total; não apaga nada (padrão) |
| `--now` | executa a limpeza e anexa o resultado ao log |
| `--dev` | inclui lixo do workspace de desenvolvimento e ignora o limiar de disco |
| `--work-age-days <n>` | idade mínima em dias das entradas de `.work` (padrão 5) |
| `--threshold-mb <n>` | só age se o livre for `<= n` MiB (padrão 2048) |
| `--root <dir>` | troca o HOME por uma árvore de teste |
| `--log <path>` | log append; padrão `<root>/Library/Logs/anima-clean.log` |
| `--downloads` | inclui Downloads com mais de 90 dias (opt-in) |

Se o volume livre estiver **acima** do limiar, imprime `nada a fazer: …` e sai
com código 0. O lock file impede duas execuções ao mesmo tempo; a segunda sai
em silêncio (código 0) para não acordar o launchd.

Com `--dev`, o limiar de disco é **ignorado**: o modo é uma limpeza explícita do
workspace de desenvolvimento, não a válvula de emergência do launchd. O
`dry-run` continua sendo o padrão; só `--now` apaga.

## o que apaga

Tudo dentro do HOME do usuário, com idade medida pelo `mtime`. Para árvores
(`dist/`, incrementais, subcaches e entradas de `.work`) a idade é a do **mtime
mais novo da árvore**: atividade recente em qualquer arquivo protege o item.

| origem | condição | como remove |
| --- | --- | --- |
| `~/Library/Caches/<subpasta>` | mtime > **14 dias** | `remove_dir_all` |
| `~/Library/Caches/anima/<subpasta>` | mtime mais novo > **14 dias** | `remove_dir_all` (o pai `anima` fica) |
| `~/Library/Developer/Xcode/DerivedData/<subpasta>` | mtime > **30 dias** | `remove_dir_all` |
| `~/Library/Logs/**` (arquivos) | mtime > **30 dias** | `remove_file` |
| `~/Library/Application Support/CrashReporter/*` | mtime > **30 dias** | arquivo ou diretório |
| `<projeto>/target/<profile>/incremental` em `~/Documents` e `~/Developer` | mtime mais novo > **30 dias** | `remove_dir_all` |
| `~/Downloads/*` | mtime > **90 dias**, só com `--downloads` | arquivo ou diretório |

`target/<profile>/incremental` cobre qualquer profile (`debug`, `release`, …)
e alvos cruzados (`target/<triple>/<profile>/incremental`). O `target` inteiro
**nunca** é apagado, nem com flag; só os diretórios `incremental`.

### modo `--dev` (workspace de desenvolvimento)

Só roda com `--dev`. Varre `~/Documents` e `~/Developer` (pulando `.git`,
`node_modules`, `target` e pastas ocultas comuns; `.work` é tratado à parte):

| origem | condição | como remove |
| --- | --- | --- |
| `<projeto>/dist` (gerado) | mtime mais novo > **7 dias** | `remove_dir_all` |
| `*.tmp` (arquivo ou pasta), `*.rs.bk`, `*.orig`, `*.rej`, `*.swp`, `*.swo`, `*~` | mtime > **7 dias** | `remove_file` / `remove_dir_all` |
| `.DS_Store` em `Documents`/`Developer` e no topo de `.work` | sempre (sem regra de idade) | `remove_file` |
| `<projeto>/.work/<entrada>` (worktree ou scratch) | mtime mais novo > **`--work-age-days`** (padrão **5**) | worktree git: `git worktree remove`; scratch: `remove_dir_all` |

Regras do `.work`:

- o diretório `.work` em si **nunca** é apagado; `l2/` e worktrees ativos
  (recentes) ficam pela regra de idade;
- worktree git (tem `.git`) só é candidato se `git --no-optional-locks status
  --porcelain` estiver **vazio**; a checagem é refeita na hora de apagar;
- worktree com alteração não commitada, arquivo não rastreado ou git que não
  respondeu vira `ignorado (worktree com alterações não commitadas)` e fica;
- worktree limpo sai por `git worktree remove`, limpando também o registro em
  `.git/worktrees` do repositório principal;
- entradas sem `.git` (venv, scratch, vault de teste, refs) são tratadas como
  diretório comum e saem só pela idade;
- symlinks dentro ou no lugar de qualquer candidato nunca são seguidos e não
  viram candidatos.

### script do workspace

```sh
tools/cleanup/clean-dev.sh                # dry-run (padrão): só lista
tools/cleanup/clean-dev.sh --now          # remove os candidatos seguros
tools/cleanup/clean-dev.sh --now --work-age-days 5
tools/cleanup/clean-dev.sh --root /tmp/teste --log /tmp/clean.log
```

O script é um atalho fino: adiciona `--dev`, usa `--dry-run` quando nenhum modo
foi passado e repassa as demais flags para o `anima-clean` via `cargo run`.
Quem recusa worktree sujo é o próprio binário; o script nunca apaga worktree
com alterações não commitadas.

## o que nunca apaga

- `/System`, `/Library`, `/Applications` e qualquer caminho fora do HOME —
  a raiz é canonicalizada e cada candidato é conferido contra ela.
- `~/Library/Caches/anima`, `techne`, `ateliet` e `Cargo` inteiros (lista
  branca). `anima` e `techne`/`ateliet`/`Cargo` ficam; só subpastas antigas de
  `Caches/anima` saem.
- `~/Library/Caches/rustup` — protegido e **listado** no relatório, para ficar
  claro que foi visto e poupado.
- symlinks: nunca são seguidos nem removidos; um link para fora do HOME é
  ignorado.
- dotfiles na raiz do HOME (`.ssh`, `.config`, `.zshrc`…).
- o próprio log do agente, mesmo com 30 dias.
- `target/` inteiro de qualquer projeto; só `.../incremental`.
- `.work` inteiro e worktrees git com alterações não commitadas.
- arquivos/pastas com menos idade que a regra.
- qualquer coisa quando o volume livre está acima do limiar fora do `--dev`.

## segurança

1. **dry-run é o padrão.** `--now` é a única porta para remoção.
2. **canonicalização**: a raiz é resolvida com `canonicalize`; cada candidato
   também. Se o caminho real escapar da raiz, a remoção é recusada.
3. **`symlink_metadata`**: a decisão usa o link, não o alvo; symlink é pulado
   no scan e recusado na hora de apagar.
4. **tipos conferidos**: diretório só sai com `remove_dir_all` se ainda for
   diretório; arquivo só sai com `remove_file` se ainda for arquivo.
5. **lock**: `<root>/Library/Application Support/anima/clean.lock`, criado com
   `create_new`. Lock com mais de 12 h é considerado órfão e reciclado.
6. **caminho sumiu**: entre o scan e a remoção, se o item não existe mais, é
   ignorado (não é erro).
7. **log append** com data UTC, modo, `dev`, total, cada item (tamanho e
   idade) e o resultado. Falha de log não impede a limpeza; vira aviso no
   stderr.
8. **`--dev` é opt-in** e ignora o limiar de disco de propósito; worktree git
   é conferido duas vezes (scan e remoção) antes de sair.

## auditoria do workspace (2026-12-16, somente leitura)

Medido com `du -sh` antes de qualquer limpeza desta rodada. Nada foi apagado
na fase 1.

| caminho | tamanho | situação |
| --- | --- | --- |
| `anima/target` (checkout principal) | 2.7 GB (debug 2.0 GB + release 680 MB) | gerado; não apagar na fase 1 (regra do agente: `target` inteiro nunca sai; avaliar na fase 2) |
| `~/Library/Caches/anima/target-techne` | 770 MB (crescendo) | em uso pelos outros agentes (`rustc`/`cargo test`); não tocar |
| `anima/dist` | 114 MB | gerado e gitignored; binários frescos (15/12), protegido pela idade de 7 dias do `--dev`; regenerável |
| `anima/mobile/dist` | 276 KB | gerado e gitignored; recente (5 dias); sai quando passar de 7 dias |
| `.work/l2/*` (10 worktrees ativos) | 697 MB (~70 MB cada) | em uso na fase 1; não tocar |
| `.work` antigo (wt-*, venv, refs, brand-check, insp, vault*) | ~444 MB | idade 6–7 dias; candidato do `--dev` na fase 2 |
| ├ worktrees limpos (wt-chrome, wt-cinema, wt-dedup, wt-dev2, wt-home, wt-visual, wt-visual2) | ~227 MB | seguros (worktree git limpo; sai por `git worktree remove`) |
| ├ worktrees sujos (wt-ateliet-ux, wt-cinema2, wt-dev) | ~100 MB | **recusados** pelo agente (3, 2 e 2 alterações não commitadas); revisar à mão |
| └ scratch (venv 71 MB, refs 42 MB, brand-check 3 MB, insp 1.3 MB, vault* 64 KB) | ~117 MB | antigos; `venv` é usado como opcional pelo `scripts/bundle-macos.sh` para gerar ícone (recriável) |
| `T/opencode` (`/private/var/folders/.../T/opencode`) | 235 MB | temporário do harness; em uso pela sessão atual; não é alvo do agente (fora do escopo Documents/Developer); só limpar arquivos antigos na fase 2 |
| `.DS_Store` no `Projeto Padrão` (49 arquivos) | 444 KB | seguros; saem com `--dev` (sem idade) |
| `~/Library/Logs/anima-clean.log` | 37 KB | log vivo do agente; preservado |
| `~/Library/LaunchAgents/ai.anima.clean.plist` | — | agente carregado (`StartInterval` 3600, `--now --threshold-mb 2048`); não desinstalar |

## instalação

```sh
tools/cleanup/install.sh
```

O instalador compila `--release`, copia o binário para
`~/Library/Application Support/anima/bin/anima-clean`, roda um `--dry-run` de
conferência e escreve:

`~/Library/LaunchAgents/ai.anima.clean.plist`

- `ProgramArguments`: binário + `--now --threshold-mb 2048`
- `StartInterval`: 3600 (uma vez por hora)
- `RunAtLoad`: true
- `LowPriorityIO`: true
- `Nice`: 10
- `StandardOutPath` / `StandardErrorPath`: `~/Library/Logs/anima-clean.log`

O agente é carregado com `launchctl bootstrap gui/$UID`. Para conferir:

```sh
launchctl print gui/$UID/ai.anima.clean | head -30
tail -n 20 ~/Library/Logs/anima-clean.log
```

## como testar sem tocar no HOME

`--root` troca a raiz de todos os candidatos. O volume medido é o da raiz.

```sh
TMP="$(mktemp -d)"
mkdir -p "$TMP/Library/Caches/velho" "$TMP/Library/Logs" "$TMP/Downloads"
dd if=/dev/zero of="$TMP/Library/Caches/velho/lixo.bin" bs=1024 count=64
touch -t 202001010000 "$TMP/Library/Caches/velho/lixo.bin" "$TMP/Library/Caches/velho"
echo velho > "$TMP/Library/Logs/antigo.log"
touch -t 202001010000 "$TMP/Library/Logs/antigo.log"

# force o gatilho com um limiar maior que o disco, só para ver a lista
cargo run -p anima-clean -- --dry-run --root "$TMP" --threshold-mb 999999999
cargo run -p anima-clean -- --now    --root "$TMP" --threshold-mb 999999999

rm -rf "$TMP"
```

Para o modo dev, o mesmo vale com `--dev` (o limiar é ignorado):

```sh
tools/cleanup/clean-dev.sh --root "$TMP" --log "$TMP/clean.log"
tools/cleanup/clean-dev.sh --root "$TMP" --log "$TMP/clean.log" --now
```

A suíte de testes faz o mesmo com `tempfile`:

```sh
cargo test -p anima-clean
```

Ela cobre cache velho/novo, lista branca, symlink para fora do HOME, log
antigo, incremental antigo (debug e outros profiles), downloads opt-in, limiar
acima do livre, lock, subcache antigo de `Caches/anima` (poupando o pai),
`dist/` antigo vs. recente, temporários, `.DS_Store`, `.work` antigo vs.
recente, worktree git limpo apagado e worktree git sujo recusado, `--dev`
ignorando o limiar, `--work-age-days` e a prova de que `--dry-run` não apaga
nada enquanto `--now` apaga só o esperado (unidade e binário).

## como desligar

```sh
tools/cleanup/uninstall.sh           # remove o agente, mantém o binário
tools/cleanup/uninstall.sh --purge   # remove o agente e o binário
```

O log em `~/Library/Logs/anima-clean.log` é preservado nos dois casos. Para
desligar sem desinstalar:

```sh
launchctl bootout gui/$UID/ai.anima.clean
```

## limites conhecidos

- Espaço "purgeable" do APFS não entra no `df`; o agente mede o livre real,
  que é o número que interessa para o gatilho.
- `~/Library/Caches` de apps em execução pode ser recriado logo depois; isso é
  normal e inofensivo.
- O log do agente cresce sem rotação. Ele é pequeno; para limpar, apague à mão
  (o próprio agente nunca o toca).
- Não há varredura de Trash, snapshots do Time Machine nem caches de sistema —
  ficam fora do HOME e fora do contrato.
- O `--dev` não varre `T/opencode` (fora de Documents/Developer) nem apaga
  `target/` inteiro; o worktree sujo é poupado e precisa de decisão manual.
- `git worktree remove` exige git no PATH; sem git o worktree antigo é listado
  como ignorado (`worktree não verificado`), nunca apagado no escuro.
