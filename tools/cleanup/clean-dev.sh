#!/bin/bash
# Limpeza segura do lixo de desenvolvimento (workspace).
#
# Uso: tools/cleanup/clean-dev.sh [--now] [opções do anima-clean]
#
# Sem --now é dry-run (padrão): só lista e mede, não apaga nada.
# Com --now remove os candidatos seguros via `anima-clean --dev --now`:
#   dist/ antigo, *.tmp/*.rs.bk/... antigos, .DS_Store e entradas antigas
#   de .work (worktrees git com alterações não commitadas são recusadas).
# Repassa --root, --log, --work-age-days etc. para o binário.
set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

if ! command -v cargo >/dev/null 2>&1; then
  echo "clean-dev: cargo não encontrado no PATH." >&2
  exit 1
fi

has_mode=0
for arg in "$@"; do
  case "$arg" in
    --now | --dry-run) has_mode=1 ;;
  esac
done

args=(--dev)
if [[ "$has_mode" == "0" ]]; then
  args+=(--dry-run)
fi
args+=("$@")

exec cargo run --quiet --manifest-path "$REPO/Cargo.toml" -p anima-clean -- "${args[@]}"
