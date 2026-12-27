#!/bin/sh
# Instala o anima-clean no Linux com timers systemd de usuário:
#   disco   a cada 1 h   (só age com <= 2 GB livres)
#   dev     a cada 15 min
#   targets a cada 5 min
# Uso: sh tools/cleanup/install-linux.sh [--dry-run]
# PREFIX muda onde o binário mora (padrão ~/.local). Sem systemd, o script
# instala só o binário e explica como agendar à mão (cron).
set -eu

REPO=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
PREFIX="${PREFIX:-$HOME/.local}"
BIN="$PREFIX/bin/anima-clean"
STATE="${XDG_STATE_HOME:-$HOME/.local/state}/anima"
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
DRY_RUN=0
[ "${1:-}" = "--dry-run" ] && DRY_RUN=1

if [ "$(uname -s)" != "Linux" ]; then
  echo "anima-clean: este instalador é para Linux (macOS: tools/cleanup/install.sh)." >&2
  exit 1
fi

# Binário: usa o já instalado pelo bundle; senão compila do repo.
if [ ! -x "$BIN" ]; then
  command -v cargo >/dev/null 2>&1 || {
    echo "anima-clean: $BIN não existe e cargo não está no PATH." >&2
    echo "Instale o bundle Linux (scripts/bundle-linux.sh --install) ou o Rust." >&2
    exit 1
  }
  echo "anima-clean: compilando release…"
  (cd "$REPO" && cargo build --release --locked -p anima-clean)
  TARGET_DIR="${CARGO_TARGET_DIR:-$REPO/target}"
  mkdir -p "$PREFIX/bin"
  install -m 0755 "$TARGET_DIR/release/anima-clean" "$BIN"
fi

mkdir -p "$STATE"
echo "anima-clean: dry-run de conferência (nada é apagado)…"
"$BIN" --dry-run --threshold-mb 2048 --log "$STATE/anima-clean.log" || true
"$BIN" --dev --dry-run --log "$STATE/anima-clean-dev.log" || true
"$BIN" --targets --dry-run --log "$STATE/anima-clean-targets.log" || true

if [ "$DRY_RUN" -eq 1 ]; then
  echo "anima-clean: --dry-run, timers não instalados."
  exit 0
fi

if ! command -v systemctl >/dev/null 2>&1; then
  echo "anima-clean: systemd não encontrado; binário em $BIN."
  echo "Agende à mão, ex. no crontab:"
  echo "  0 * * * * $BIN --now --threshold-mb 2048 --log $STATE/anima-clean.log"
  echo "  */15 * * * * $BIN --dev --now --log $STATE/anima-clean-dev.log"
  echo "  */5 * * * * $BIN --targets --now --log $STATE/anima-clean-targets.log"
  exit 0
fi

mkdir -p "$UNIT_DIR"
for unit in anima-clean anima-clean-dev anima-clean-targets; do
  # As unidades do repo assumem ~/.local; reescreve para o PREFIX real.
  sed "s|%h/.local/bin/anima-clean|$BIN|; s|%h/.local/state/anima|$STATE|" \
    "$REPO/tools/cleanup/systemd/$unit.service" > "$UNIT_DIR/$unit.service"
  cp "$REPO/tools/cleanup/systemd/$unit.timer" "$UNIT_DIR/$unit.timer"
done

systemctl --user daemon-reload
systemctl --user enable --now \
  anima-clean.timer anima-clean-dev.timer anima-clean-targets.timer

echo "anima-clean: instalado."
echo "  binário: $BIN"
echo "  timers:  systemctl --user list-timers 'anima-clean*'"
echo "  logs:    $STATE/anima-clean*.log"
echo "  pausa do targets: ${XDG_CONFIG_HOME:-$HOME/.config}/anima/clean-targets.hold"
echo "  desligar: sh tools/cleanup/uninstall-linux.sh"
