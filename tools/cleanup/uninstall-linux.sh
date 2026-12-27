#!/bin/sh
# Desliga os timers systemd do anima-clean no Linux (o binário fica).
set -eu
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
if command -v systemctl >/dev/null 2>&1; then
  systemctl --user disable --now \
    anima-clean.timer anima-clean-dev.timer anima-clean-targets.timer 2>/dev/null || true
fi
rm -f "$UNIT_DIR"/anima-clean.service "$UNIT_DIR"/anima-clean.timer \
  "$UNIT_DIR"/anima-clean-dev.service "$UNIT_DIR"/anima-clean-dev.timer \
  "$UNIT_DIR"/anima-clean-targets.service "$UNIT_DIR"/anima-clean-targets.timer
command -v systemctl >/dev/null 2>&1 && systemctl --user daemon-reload || true
echo "anima-clean: timers desligados e unidades removidas."
