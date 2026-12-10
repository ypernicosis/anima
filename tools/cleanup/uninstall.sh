#!/bin/bash
# Desinstala o LaunchAgent do anima-clean.
# Uso: tools/cleanup/uninstall.sh [--purge]
#   --purge  remove também o binário instalado (o log é preservado).
set -euo pipefail

LABEL="ai.anima.clean"
DOMAIN="gui/$(id -u)"
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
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

launchctl bootout "$DOMAIN/$LABEL" 2>/dev/null || true
rm -f "$PLIST"
rm -f "$LOCK"

echo "anima-clean: agente removido ($PLIST)."
if [[ "$PURGE" == "1" ]]; then
  rm -f "$BIN"
  rmdir "$BIN_DIR" 2>/dev/null || true
  echo "anima-clean: binário removido ($BIN)."
else
  echo "anima-clean: binário mantido em $BIN (use --purge para remover)."
fi
