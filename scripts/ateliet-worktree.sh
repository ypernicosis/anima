#!/bin/sh
# Alterna entre o app principal e o worktree da migração 0.38/wgpu.
# Uso: scripts/ateliet-worktree.sh [main|wgpu]
set -e
case "${1:-}" in
  main) dir="$HOME/Developer/ateliet" ;;
  wgpu) dir="$HOME/Developer/ateliet-wgpu" ;;
  *) echo "uso: $0 [main|wgpu]"; exit 1 ;;
esac
echo "Ateliet: $dir"
cd "$dir"
exec "${SHELL:-/bin/zsh}"
