# limpeza — anima-clean

> agente de disco para macOS. quando o volume livre chega a **2 GB**, ele
> libera espaço com segurança: lista, mede, registra e só então apaga. o
> padrão é `dry-run`; nada some sem `--now`.

O binário é Rust puro (`crates/anima-clean`). Shell aparece só no instalador e
no LaunchAgent — o trabalho de verdade não depende de script.

## uso

```sh
cargo run -p anima-clean -- --dry-run       # padrão: lista e não apaga
cargo run -p anima-clean -- --now           # executa
cargo run -p anima-clean -- --now --downloads

anima-clean --threshold-mb 2048             # limiar em MiB (padrão 2048 = 2 GB)
anima-clean --root /tmp/teste               # raiz alternativa (testes)
anima-clean --log ~/Library/Logs/anima-clean.log
```

| flag | efeito |
| --- | --- |
| `--dry-run` | calcula, lista por item e total; não apaga nada (padrão) |
| `--now` | executa a limpeza e anexa o resultado ao log |
| `--threshold-mb <n>` | só age se o livre for `<= n` MiB (padrão 2048) |
| `--root <dir>` | troca o HOME por uma árvore de teste |
| `--log <path>` | log append; padrão `<root>/Library/Logs/anima-clean.log` |
| `--downloads` | inclui Downloads com mais de 90 dias (opt-in) |

Se o volume livre estiver **acima** do limiar, imprime `nada a fazer: …` e sai
com código 0. O lock file impede duas execuções ao mesmo tempo; a segunda sai
em silêncio (código 0) para não acordar o launchd.

## o que apaga

Tudo dentro do HOME do usuário, com idade medida pelo `mtime`:

| origem | condição | como remove |
| --- | --- | --- |
| `~/Library/Caches/<subpasta>` | mtime > **14 dias** | `remove_dir_all` |
| `~/Library/Developer/Xcode/DerivedData/<subpasta>` | mtime > **30 dias** | `remove_dir_all` |
| `~/Library/Logs/**` (arquivos) | mtime > **30 dias** | `remove_file` |
| `~/Library/Application Support/CrashReporter/*` | mtime > **30 dias** | arquivo ou diretório |
| `<projeto>/target/debug/incremental` em `~/Documents` e `~/Developer` | item mais novo > **30 dias** | `remove_dir_all` |
| `~/Downloads/*` | mtime > **90 dias**, só com `--downloads` | arquivo ou diretório |

O incremental usa o **mtime mais novo da árvore**, não só o do diretório: build
recente nunca perde cache por engano. O `target` inteiro **nunca** é apagado,
nem com flag; só `target/debug/incremental`.

## o que nunca apaga

- `/System`, `/Library`, `/Applications` e qualquer caminho fora do HOME —
  a raiz é canonicalizada e cada candidato é conferido contra ela.
- `~/Library/Caches/anima`, `techne`, `ateliet` e `Cargo` (lista branca).
- `~/Library/Caches/rustup` — protegido e **listado** no relatório, para ficar
  claro que foi visto e poupado.
- symlinks: nunca são seguidos nem removidos; um link para fora do HOME é
  ignorado.
- dotfiles na raiz do HOME (`.ssh`, `.config`, `.zshrc`…).
- o próprio log do agente, mesmo com 30 dias.
- arquivos/pastas com menos idade que a regra.
- qualquer coisa quando o volume livre está acima do limiar.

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
7. **log append** com data UTC, modo, total, cada item (tamanho e idade) e o
   resultado. Falha de log não impede a limpeza; vira aviso no stderr.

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

A suíte de testes faz o mesmo com `tempfile`:

```sh
cargo test -p anima-clean
```

Ela cobre cache velho/novo, lista branca, symlink para fora do HOME, log
antigo, incremental antigo, downloads opt-in, limiar acima do livre, lock e a
prova de que `--dry-run` não apaga nada enquanto `--now` apaga só o esperado.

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
