#!/bin/bash
# Desinstala os LaunchAgents do anima-clean (disco, dev e targets).
# Uso: tools/cleanup/uninstall.sh [--purge]
#   --purge  remove também o binário instalado (os logs são preservados).
set -euo pipefail

DOMAIN="gui/$(id -u)"
BIN_DIR="$HOME/Library/Application Support/anima/bin"
BIN="$BIN_DIR/anima-clean"
LOCK="$HOME/Library/Application Support/anima/clean.lock"

PURGE=0
if [[ "${1:-}" == "--purge" ]]; then
  PURGE=1
elif [[ $# -gt 0 ]]; then
  echo "uso: $0 [--purge]" >&2
  exit 2
fi

for pair in \
  "ai.anima.clean:$HOME/Library/LaunchAgents/ai.anima.clean.plist" \
  "ai.anima.clean.dev:$HOME/Library/LaunchAgents/ai.anima.clean.dev.plist" \
  "ai.anima.clean.targets:$HOME/Library/LaunchAgents/ai.anima.clean.targets.plist"; do
  label="${pair%%:*}"
  plist="${pair#*:}"
  launchctl bootout "$DOMAIN/$label" 2>/dev/null || true
  rm -f "$plist"
done
rm -f "$LOCK"

echo "anima-clean: agentes removidos (ai.anima.clean, ai.anima.clean.dev e ai.anima.clean.targets)."
# O arquivo de pausa clean-targets.hold é preservado de propósito.
if [[ "$PURGE" == "1" ]]; then
  rm -f "$BIN"
  rmdir "$BIN_DIR" 2>/dev/null || true
  echo "anima-clean: binário removido ($BIN)."
else
  echo "anima-clean: binário mantido em $BIN (use --purge para remover)."
fi
