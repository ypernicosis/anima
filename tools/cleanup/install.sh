#!/bin/bash
# Instala o anima-clean e o LaunchAgent horário.
# Uso: tools/cleanup/install.sh
set -euo pipefail

LABEL="ai.anima.clean"
DOMAIN="gui/$(id -u)"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "anima-clean: este instalador é para macOS." >&2
  exit 1
fi

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BIN_DIR="$HOME/Library/Application Support/anima/bin"
BIN="$BIN_DIR/anima-clean"
TARGET_DIR="${CARGO_TARGET_DIR:-$REPO/target}"
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"
LOG="$HOME/Library/Logs/anima-clean.log"

if ! command -v cargo >/dev/null 2>&1; then
  echo "anima-clean: cargo não encontrado no PATH." >&2
  exit 1
fi

mkdir -p "$BIN_DIR" "$HOME/Library/LaunchAgents" "$HOME/Library/Logs"

echo "anima-clean: compilando release…"
cargo build --release --manifest-path "$REPO/Cargo.toml" -p anima-clean
install -m 0755 "$TARGET_DIR/release/anima-clean" "$BIN"

# Mostra o que faria hoje, sem apagar nada. Falha de medição não impede instalar.
echo "anima-clean: dry-run de conferência…"
"$BIN" --dry-run --threshold-mb 2048 || true

xml_escape() {
  sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' <<<"$1"
}
BIN_XML="$(xml_escape "$BIN")"
LOG_XML="$(xml_escape "$LOG")"

echo "anima-clean: escrevendo $PLIST"
cat > "$PLIST" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>$LABEL</string>
  <key>ProgramArguments</key>
  <array>
    <string>$BIN_XML</string>
    <string>--now</string>
    <string>--threshold-mb</string>
    <string>2048</string>
  </array>
  <key>StartInterval</key>
  <integer>3600</integer>
  <key>RunAtLoad</key>
  <true/>
  <key>LowPriorityIO</key>
  <true/>
  <key>Nice</key>
  <integer>10</integer>
  <key>StandardOutPath</key>
  <string>$LOG_XML</string>
  <key>StandardErrorPath</key>
  <string>$LOG_XML</string>
  <key>EnvironmentVariables</key>
  <dict>
    <key>PATH</key>
    <string>/usr/bin:/bin:/usr/sbin:/sbin</string>
  </dict>
</dict>
</plist>
PLIST

plutil -lint "$PLIST"

# Recarrega o agente: bootout é opcional (pode não estar carregado).
launchctl bootout "$DOMAIN/$LABEL" 2>/dev/null || true
launchctl bootstrap "$DOMAIN" "$PLIST"
launchctl enable "$DOMAIN/$LABEL"

echo "anima-clean: instalado."
echo "  binário: $BIN"
echo "  agente:  $PLIST (a cada 3600 s, RunAtLoad, LowPriorityIO)"
echo "  log:     $LOG"
echo "  desligar: tools/cleanup/uninstall.sh"
