#!/bin/sh
# Roda Cargo com trava de disco e memória para este Mac (16 GB).
#
# - chama disk-guard.sh --guard: se o disco estiver abaixo de ANIMA_MIN_FREE_MB
#   (padrão 8192 MB) limpa os target/ do repo antes de começar;
# - recusa iniciar se ainda faltar espaço mínimo para compilar
#   (ANIMA_MIN_FREE_COMPILE_MB, padrão 4096 MB);
# - força CARGO_BUILD_JOBS=2 (limite de RAM/swap; os configs do repo também
#   pedem 2, isto garante mesmo se o config não for lido);
# - desliga incremental por padrão (CARGO_INCREMENTAL=0; use
#   ANIMA_INCREMENTAL=1 para religar) para o target/ não inflar;
# - ao terminar, roda disk-guard.sh --after-build: se o target/ passou de
#   ANIMA_AUTO_CLEAN_MB (8 GB) ou o disco livre caiu abaixo de
#   ANIMA_AUTO_CLEAN_FREE_MB (12 GB), faz a faxina imediatamente em vez de
#   deixar o disco encher até o fim da sessão.
#
# Uso:
#   scripts/cargo-safe.sh <diretório-do-workspace> <argumentos do cargo...>
# Ex.:
#   scripts/cargo-safe.sh techne test -p techne_core --lib peel
#   scripts/cargo-safe.sh . check --workspace
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
DIR=${1:?uso: scripts/cargo-safe.sh <diretorio> <cargo args...>}
shift
MIN_FREE_COMPILE_MB=${ANIMA_MIN_FREE_COMPILE_MB:-4096}
JOBS=${ANIMA_CARGO_JOBS:-2}

case "$DIR" in
    /*) ;;
    *) DIR="$ROOT/$DIR" ;;
esac
if [ ! -d "$DIR" ]; then
    echo "cargo-safe: diretório inexistente: $DIR" >&2
    exit 2
fi

if ! "$ROOT/scripts/disk-guard.sh" --guard; then
    echo "cargo-safe: abortado (disco apertado ou build ativo)." >&2
    exit 75
fi

free=$(df -Pm "$ROOT" | awk 'NR==2 {print $4}')
if [ "$free" -lt "$MIN_FREE_COMPILE_MB" ]; then
    echo "cargo-safe: abortado: só ${free} MB livres (< ${MIN_FREE_COMPILE_MB} MB)." >&2
    exit 75
fi

INCREMENTAL=${ANIMA_INCREMENTAL:-0}
cd "$DIR"
set +e
CARGO_BUILD_JOBS="$JOBS" CARGO_INCREMENTAL="$INCREMENTAL" cargo "$@"
status=$?
set -e

"$ROOT/scripts/disk-guard.sh" --report >&2 || true
"$ROOT/scripts/disk-guard.sh" --after-build >&2 || true
exit "$status"
