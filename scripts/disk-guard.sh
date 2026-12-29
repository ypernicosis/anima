#!/bin/sh
# Proteção contra disco cheio neste Mac: mede o espaço livre e o tamanho dos
# target/ do próprio repositório. Só apaga target/ do anima (nunca toca em
# outro projeto), nunca durante cargo/rustc rodando e nunca sem --clean/--guard.
#
# Uso:
#   scripts/disk-guard.sh --report   # só informa (padrão)
#   scripts/disk-guard.sh --guard    # limpa os targets do repo se o disco
#                                    # estiver abaixo de ANIMA_MIN_FREE_MB
#                                    # (padrão 8192 MB); sai 75 se não der
#   scripts/disk-guard.sh --clean    # apaga os targets do repo (fora de build)
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
MIN_FREE_MB=${ANIMA_MIN_FREE_MB:-8192}
MAX_TARGET_MB=${ANIMA_MAX_TARGET_MB:-14336}
# Limpeza frequente durante a sessão: depois de cada comando de build o
# wrapper chama --after-build, que apaga os targets quando passam deste teto
# ou quando o disco livre cai abaixo de AUTO_CLEAN_FREE_MB.
AUTO_CLEAN_MB=${ANIMA_AUTO_CLEAN_MB:-8192}
AUTO_CLEAN_FREE_MB=${ANIMA_AUTO_CLEAN_FREE_MB:-12288}
TARGET_RAIZ="$ROOT/target"
TARGET_TECHNE="$ROOT/techne/target"
TARGET_ATELIET="$ROOT/ateliet/target"

free_mb() {
    df -Pm "$ROOT" | awk 'NR==2 {print $4}'
}

target_mb() {
    total=0
    for t in "$TARGET_RAIZ" "$TARGET_TECHNE" "$TARGET_ATELIET"; do
        [ -d "$t" ] || continue
        kb=$(du -sk "$t" 2>/dev/null | awk '{print $1}')
        total=$((total + kb / 1024))
    done
    echo "$total"
}

limpar_targets() {
    for t in "$TARGET_RAIZ" "$TARGET_TECHNE" "$TARGET_ATELIET"; do
        if [ -d "$t" ]; then
            rm -rf "$t"
            echo "removido: $t" >&2
        fi
    done
}

build_running() {
    pgrep -x cargo >/dev/null 2>&1 \
        || pgrep -x rustc >/dev/null 2>&1 \
        || pgrep -x clippy-driver >/dev/null 2>&1 \
        || pgrep -x rust-analyzer >/dev/null 2>&1
}

mode=${1:---report}
free=$(free_mb)
size=$(target_mb)
echo "disco livre: ${free} MB · target(s) do repo: ${size} MB" >&2

case "$mode" in
    --report)
        exit 0
        ;;
    --clean)
        if build_running; then
            echo "cargo/rustc rodando: não removo target agora." >&2
            exit 75
        fi
        limpar_targets
        echo "disco livre agora: $(free_mb) MB" >&2
        ;;
    --guard)
        if [ "$free" -ge "$MIN_FREE_MB" ] && [ "$size" -le "$MAX_TARGET_MB" ]; then
            exit 0
        fi
        echo "disco livre ${free} MB (mínimo ${MIN_FREE_MB}) · targets ${size} MB (máximo ${MAX_TARGET_MB}): limpando os targets do repo." >&2
        if build_running; then
            echo "há cargo/rustc rodando e o disco/target está apertado: não inicio outro build." >&2
            exit 75
        fi
        limpar_targets
        free=$(free_mb)
        echo "disco livre agora: ${free} MB" >&2
        if [ "$free" -lt "$MIN_FREE_MB" ]; then
            exit 75
        fi
        ;;
    --after-build)
        # Chamado pelo cargo-safe.sh ao fim de CADA comando de compilação.
        # Não falha o build; apenas devolve o espaço quando o target cresceu
        # demais ou o disco ficou apertado. Se outro cargo/rustc estiver
        # rodando, adia a limpeza para não puxar o tapete de outro processo.
        if [ "$size" -lt "$AUTO_CLEAN_MB" ] && [ "$free" -ge "$AUTO_CLEAN_FREE_MB" ]; then
            exit 0
        fi
        if build_running; then
            echo "limpeza pós-build adiada: há cargo/rustc rodando (targets ${size} MB, livre ${free} MB)." >&2
            exit 0
        fi
        echo "limpeza pós-build: targets ${size} MB (teto ${AUTO_CLEAN_MB}) · livre ${free} MB (piso ${AUTO_CLEAN_FREE_MB})." >&2
        limpar_targets
        echo "disco livre agora: $(free_mb) MB" >&2
        ;;
    *)
        echo "uso: $0 [--report|--guard|--clean|--after-build]" >&2
        exit 2
        ;;
esac
