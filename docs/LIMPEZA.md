# limpeza — anima-clean

> agente de disco para macOS. quando o volume livre chega a **2 GB**, ele
> libera espaço com segurança: lista, mede, registra e só então apaga. o
> padrão é `dry-run`; nada some sem `--now`.

O binário é Rust puro (`crates/anima-clean`). Shell aparece só no instalador,
nos LaunchAgents e no atalho `tools/cleanup/clean-dev.sh` — o trabalho de
verdade não depende de script. Além do agente de disco horário (`ai.anima.clean`),
um agente de desenvolvimento (`ai.anima.clean.dev`) roda `--dev --now` a cada
15 minutos para o workspace não encher de novo, e um agente de targets
(`ai.anima.clean.targets`) roda `--targets --now` a cada 5 minutos para apagar
as pastas `target/` do Cargo.

## uso

```sh
cargo run -p anima-clean -- --dry-run       # padrão: lista e não apaga
cargo run -p anima-clean -- --now           # executa
cargo run -p anima-clean -- --now --downloads

cargo run -p anima-clean -- --dry-run --dev # lixo do workspace de dev
cargo run -p anima-clean -- --now --dev --work-age-days 5

cargo run -p anima-clean -- --dry-run --targets # targets do Cargo (só lista)
cargo run -p anima-clean -- --now --targets     # apaga targets do Cargo

anima-clean --threshold-mb 2048             # limiar em MiB (padrão 2048 = 2 GB)
anima-clean --root /tmp/teste               # raiz alternativa (testes)
anima-clean --log ~/Library/Logs/anima-clean.log
```

| flag | efeito |
| --- | --- |
| `--dry-run` | calcula, lista por item e total; não apaga nada (padrão) |
| `--now` | executa a limpeza e anexa o resultado ao log |
| `--dev` | inclui lixo do workspace de desenvolvimento e ignora o limiar de disco |
| `--targets` | apaga as pastas `target/` do Cargo (quietude ≥ 120 s, sem build ativo, respeita hold) e ignora o limiar de disco |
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
`dry-run` continua sendo o padrão; só `--now` apaga. Com `--targets` vale o
mesmo (limiar ignorado, `dry-run` padrão); as regras estão na seção
[modo `--targets`](#modo---targets-pastas-target-do-cargo).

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
e alvos cruzados (`target/<triple>/<profile>/incremental`). No modo padrão e no
`--dev`, o `target` inteiro **nunca** é apagado; só os diretórios `incremental`.
O `target` inteiro só sai no modo explícito `--targets` (abaixo).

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

- o diretório `.work` em si **nunca** é apagado; `.work/l2` (worktrees da onda
  atual, removidos só pelo orquestrador) e `.work/venv` (usado pelo
  `scripts/bundle-macos.sh` para gerar o ícone) são **lista branca** e ficam
  mesmo antigos; worktrees ativos recentes ficam pela regra de idade;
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

### modo `--targets` (pastas `target/` do Cargo)

Só roda com `--targets`; ignora o limiar de disco (como `--dev`), usa
`dry-run` como padrão e só apaga com `--now`:

- varre `~/Documents` e `~/Developer` até ~6 níveis, sem seguir symlinks,
  pulando `.git`, `node_modules` e pastas ocultas;
- só considera diretórios chamados `target` que sejam **de Cargo**:
  `CACHEDIR.TAG` com "cargo" no conteúdo, `.rustc_info.json`, ou subpasta
  `debug`/`release` com um desses marcadores. Um `target` de dados (sem
  marcador Cargo) é ignorado;
- **quietude mínima**: só é candidato o `target` cujo mtime mais novo da árvore
  tem pelo menos `TARGET_QUIET_SECS` = **120 s**. Target recém-compilado ou
  recém-usado não some na cara de quem acabou de compilar;
- **nunca apaga durante build**: se houver processo `cargo`, `rustc`,
  `clippy-driver` ou `rust-analyzer` ativo, `--now` não apaga nada e o log
  registra `build em andamento; adiado`. A checagem é refeita antes de apagar;
- **pausa manual (hold)**: se existir
  `~/Library/Application Support/anima/clean-targets.hold` (ou
  `<root>/Library/Application Support/anima/clean-targets.hold` com `--root`),
  o modo `--targets` não apaga nada e registra `pausa manual ativa`. Para
  pausar: `touch "$HOME/Library/Application Support/anima/clean-targets.hold"`;
  para retomar: apague o arquivo. O lock não interfere;
- a remoção usa `remove_dir_all` com as mesmas validações dos outros
  candidatos: canonicalização dentro da raiz, symlink recusado e reconferência
  de que ainda é um `target` Cargo;
- no relatório e no log o tipo aparece como `target do cargo`.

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
- `target/` inteiro no modo padrão e no `--dev` (só `.../incremental`); no
  `--targets`, um `target` que não é Cargo, symlinks, target com menos de 120 s
  de quietude, e qualquer coisa quando há build ativo ou `clean-targets.hold`.
- `.work` inteiro, `.work/l2`, `.work/venv` e worktrees git com alterações não
  commitadas.
- caches vazios/ilegíveis (0 bytes), para não repetir falha de permissão no
  log.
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
9. **agente dev constante**: roda o mesmo binário com `--dev --now` a cada
   900 s; as idades mínimas (5 dias para `.work`, 7 para `dist`/temporários,
   14/30 para caches) e o mtime mais novo da árvore fazem com que artefato em
   uso ou recém-gerado nunca entre; `.work/l2` e `.work/venv` são whitelist.
   O lock compartilhado com o agente horário evita duas execuções simultâneas
   (se colidirem, a segunda sai em silêncio e a próxima tentativa pega).

## limpeza constante no macOS

Três LaunchAgents de usuário compartilham o mesmo binário instalado em
`~/Library/Application Support/anima/bin/anima-clean` e o mesmo lock:

| agente | quando | comando | log |
| --- | --- | --- | --- |
| `ai.anima.clean` | a cada 3600 s (`RunAtLoad`) | `--now --threshold-mb 2048` | `~/Library/Logs/anima-clean.log` |
| `ai.anima.clean.dev` | a cada 900 s / 15 min (`RunAtLoad`) | `--dev --now --log ~/Library/Logs/anima-clean-dev.log` | `~/Library/Logs/anima-clean-dev.log` |
| `ai.anima.clean.targets` | a cada 300 s / 5 min (`RunAtLoad`) | `--targets --now --log ~/Library/Logs/anima-clean-targets.log` | `~/Library/Logs/anima-clean-targets.log` |

Todos usam `LowPriorityIO` e `Nice 10`. O agente dev é a limpeza constante do
workspace: a cada 15 minutos ele varre `~/Documents` e `~/Developer`, remove
`dist/` e temporários antigos, `.DS_Store`, entradas antigas de `.work` que
passam pela regra de idade (worktree git só se estiver limpo) e caches antigos
do agente de disco. Ele não toca em `.work/l2`, `.work/venv`, worktrees sujos,
worktrees recentes, `target/` inteiro nem nos targets compartilhados
(`~/Library/Caches/anima/target-*` em uso ficam protegidos pelo mtime mais novo
e pela whitelist).

O agente de targets roda `--targets --now` a cada 5 minutos e apaga as pastas
`target/` do Cargo em `~/Documents` e `~/Developer` que estejam há pelo menos
120 s sem atividade, desde que não haja build ativo (`cargo`, `rustc`,
`clippy-driver`, `rust-analyzer`) nem o arquivo de pausa
`~/Library/Application Support/anima/clean-targets.hold`. Com hold ou build
ativo ele apenas registra `pausa manual ativa` ou `build em andamento; adiado`
no log e sai sem apagar nada. O `install.sh` escreve os três plists, valida
com `plutil -lint` e faz `launchctl bootout`/`bootstrap`/`enable` de cada um.

Para conferir:

```sh
launchctl print gui/$UID/ai.anima.clean | head -30
launchctl print gui/$UID/ai.anima.clean.dev | head -30
launchctl print gui/$UID/ai.anima.clean.targets | head -30
tail -n 20 ~/Library/Logs/anima-clean-dev.log
tail -n 20 ~/Library/Logs/anima-clean-targets.log
```

Para desligar **só** o agente dev ou só o de targets:

```sh
launchctl bootout gui/$UID/ai.anima.clean.dev
launchctl bootout gui/$UID/ai.anima.clean.targets
# opcional: rm ~/Library/LaunchAgents/ai.anima.clean.dev.plist
```

## auditoria e passada real (2026-12-16)

Antes (somente leitura): `df -h /` mostrava **8.5 GB livres**. A primeira
passada real foi `anima-clean --dev --dry-run` (160 candidatos, 264.0 MB) e
depois `anima-clean --dev --now` com o binário release; em seguida o
`install.sh` instalou/recarregou os agentes. Nada dos worktrees `l2`, dos
targets compartilhados, do checkout principal nem de trabalho não commitado
foi tocado.

| caminho | tamanho | situação |
| --- | --- | --- |
| `~/Library/Caches/anima/target-techne` | ~10 GB | em uso pelos agentes/builds; **não tocar** |
| `~/Library/Caches/anima/target-anima` | ~1.7 GB | em uso; **não tocar** |
| `~/Library/Caches/anima/target-clean` | ~68 MB | build/testes deste agente; preservado |
| `.work/l2/*` (10 worktrees `agent/l2-*`) | 698 MB | whitelist do `--dev`; preservado (remoção só quando o orquestrador avisar) |
| `.work/venv` | 71 MB | whitelist; usado pelo `scripts/bundle-macos.sh` para o ícone |
| `.work/wt-cinema2` (sujo, 2 alterações) | 49 MB | ignorado pelo agente; revisar à mão |
| `.work/wt-dev` (sujo, 2 alterações) | 37 MB | ignorado pelo agente; revisar à mão |
| `.work/wt-ateliet-ux` (sujo, 3 alterações) | 14 MB | ignorado pelo agente; revisar à mão |
| `anima/dist` | 114 MB | gerado e gitignored; binários frescos (15/12) < 7 dias, protegido pela idade |
| `anima/mobile/dist` | 276 KB | gerado e gitignored; recente (5 dias) < 7 dias |
| `T/opencode` | ~248 MB | temp do harness; em uso pela sessão; fora do escopo Documents/Developer |
| `~/Library/Logs/anima-clean.log` / `anima-clean-dev.log` | ~37 KB / ~42 KB | logs vivos dos agentes; preservados |

**Removido na passada real (154 itens, 264.0 MB, `freed=276785144`):**

| item | tamanho | prova |
| --- | --- | --- |
| 7 worktrees antigos limpos (`wt-chrome`, `wt-cinema`, `wt-dedup`, `wt-dev2`, `wt-home`, `wt-visual`, `wt-visual2`) | ~227 MB | `git worktree remove`; saíram de `git worktree list` de `ateliet` e `techne` |
| scratch antigo descartável (`refs` 38.8 MB, `brand-check` 2.7 MB, `insp` 1.2 MB, `vault` 253 B, `vault-home` 2 KB) | ~42.7 MB | conferidos antes (referência EffectCraft sem trabalho próprio, PNGs de estudo e vaults de teste) |
| 142 arquivos `.DS_Store` em `Documents`/`Developer` | ~1.4 MB | lista no log; sem regra de idade |
| 6 caches vazios protegidos (`CloudKit`, `HomeKit`, `Safari`, …) | 0 B | falha `Operation not permitted` registrada; depois o agente passou a pular cache vazio/ilegível |

Depois: **8.8–9.0 GB livres** (`df -h /`), cerca de **+0.3–0.5 GB** (o valor
exato oscila com builds em andamento). Verificação do agente: `launchctl
kickstart -k gui/$UID/ai.anima.clean.dev` → `runs = 3`, `last exit code = 0`,
log com `mode=now dev=true ... candidates=0 bytes=0`, `keep` para `l2`, `venv`
e os três worktrees sujos.

## instalação

```sh
tools/cleanup/install.sh
```

O instalador compila `--release`, copia o binário para
`~/Library/Application Support/anima/bin/anima-clean`, roda os `--dry-run` de
conferência (disco, dev e targets) e escreve os três plists:

`~/Library/LaunchAgents/ai.anima.clean.plist` (disco):

- `ProgramArguments`: binário + `--now --threshold-mb 2048`
- `StartInterval`: 3600 (uma vez por hora)
- `RunAtLoad`: true; `LowPriorityIO`: true; `Nice`: 10
- `StandardOutPath` / `StandardErrorPath`: `~/Library/Logs/anima-clean.log`

`~/Library/LaunchAgents/ai.anima.clean.dev.plist` (workspace dev):

- `ProgramArguments`: binário + `--dev --now --log
  ~/Library/Logs/anima-clean-dev.log`
- `StartInterval`: 900 (a cada 15 minutos)
- `RunAtLoad`: true; `LowPriorityIO`: true; `Nice`: 10
- `StandardOutPath` / `StandardErrorPath`: `~/Library/Logs/anima-clean-dev.log`

`~/Library/LaunchAgents/ai.anima.clean.targets.plist` (targets do Cargo):

- `ProgramArguments`: binário + `--targets --now --log
  ~/Library/Logs/anima-clean-targets.log`
- `StartInterval`: 300 (a cada 5 minutos)
- `RunAtLoad`: true; `LowPriorityIO`: true; `Nice`: 10
- `StandardOutPath` / `StandardErrorPath`: `~/Library/Logs/anima-clean-targets.log`

Os três agentes são carregados com `launchctl bootstrap gui/$UID`. Para
conferir:

```sh
launchctl print gui/$UID/ai.anima.clean | head -30
launchctl print gui/$UID/ai.anima.clean.dev | head -30
launchctl print gui/$UID/ai.anima.clean.targets | head -30
tail -n 20 ~/Library/Logs/anima-clean-targets.log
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

Para o modo targets, use `--targets` com uma raiz temporária (o hold, quando
usado com `--root`, fica em `<root>/Library/Application Support/anima/`):

```sh
cargo run -p anima-clean -- --targets --dry-run --root "$TMP" --log "$TMP/targets.log"
cargo run -p anima-clean -- --targets --now     --root "$TMP" --log "$TMP/targets.log"
```

A suíte de testes faz o mesmo com `tempfile`:

```sh
cargo test -p anima-clean
```

Ela cobre cache velho/novo, cache vazio ignorado, lista branca, symlink para
fora do HOME, log antigo, incremental antigo (debug e outros profiles),
downloads opt-in, limiar acima do livre, lock, subcache antigo de
`Caches/anima` (poupando o pai), `dist/` antigo vs. recente, temporários,
`.DS_Store`, `.work` antigo vs. recente, whitelist `.work/l2` e `.work/venv`,
worktree git limpo apagado e worktree git sujo recusado, `--dev` ignorando o
limiar, `--work-age-days`, o modo `--targets` (só target Cargo, quietude de
120 s, dry-run não apaga, `--now` apaga, build ativo e hold adiam, symlinks e
fora da raiz intactos) e a prova de que `--dry-run` não apaga nada enquanto
`--now` apaga só o esperado (unidade e binário).

## como desligar

```sh
tools/cleanup/uninstall.sh           # remove os três agentes, mantém o binário
tools/cleanup/uninstall.sh --purge   # remove os três agentes e o binário
```

Os logs em `~/Library/Logs/anima-clean.log`,
`~/Library/Logs/anima-clean-dev.log` e
`~/Library/Logs/anima-clean-targets.log` são preservados nos dois casos. O
`clean-targets.hold` também é preservado. Para desligar sem desinstalar (os três
agentes, ou só o dev / só o de targets):

```sh
launchctl bootout gui/$UID/ai.anima.clean
launchctl bootout gui/$UID/ai.anima.clean.dev
launchctl bootout gui/$UID/ai.anima.clean.targets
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
- O `--targets` só varre `Documents` e `Developer` (não mexe em
  `~/Library/Caches/anima/target-*`); ele desiste de tudo enquanto houver
  qualquer processo `cargo`/`rustc`/`clippy-driver`/`rust-analyzer` ativo ou o
  arquivo `clean-targets.hold` presente.
- `git worktree remove` exige git no PATH; sem git o worktree antigo é listado
  como ignorado (`worktree não verificado`), nunca apagado no escuro.
- O agente dev não remove `~/Library/Caches/anima/target-*` em uso nem
  `.work/l2`/`.work/venv` (whitelist); worktrees sujos ficam até revisão.
- Caches vazios ou ilegíveis (0 bytes, alguns protegidos pelo macOS) são
  pulados; os 6 primeiros apareceram como falha antes do ajuste.
