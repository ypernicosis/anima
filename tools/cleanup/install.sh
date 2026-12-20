#!/bin/bash
# Instala o anima-clean, o LaunchAgent horário, o agente dev (a cada 15 min)
# e o agente de targets do Cargo (a cada 5 min).
# Uso: tools/cleanup/install.sh
set -euo pipefail

LABEL="ai.anima.clean"
LABEL_DEV="ai.anima.clean.dev"
LABEL_TARGETS="ai.anima.clean.targets"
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
PLIST_DEV="$HOME/Library/LaunchAgents/$LABEL_DEV.plist"
PLIST_TARGETS="$HOME/Library/LaunchAgents/$LABEL_TARGETS.plist"
LOG="$HOME/Library/Logs/anima-clean.log"
LOG_DEV="$HOME/Library/Logs/anima-clean-dev.log"
LOG_TARGETS="$HOME/Library/Logs/anima-clean-targets.log"

if ! command -v cargo >/dev/null 2>&1; then
  echo "anima-clean: cargo não encontrado no PATH." >&2
  exit 1
fi

mkdir -p "$BIN_DIR" "$HOME/Library/LaunchAgents" "$HOME/Library/Logs"

echo "anima-clean: compilando release…"
cargo build --release --manifest-path "$REPO/Cargo.toml" -p anima-clean
install -m 0755 "$TARGET_DIR/release/anima-clean" "$BIN"

# Mostra o que faria hoje, sem apagar nada. Falha de medição não impede instalar.
echo "anima-clean: dry-run de conferência (agente de disco)…"
"$BIN" --dry-run --threshold-mb 2048 || true
echo "anima-clean: dry-run de conferência (workspace dev)…"
"$BIN" --dev --dry-run --log "$LOG_DEV" || true
echo "anima-clean: dry-run de conferência (targets do Cargo)…"
"$BIN" --targets --dry-run --log "$LOG_TARGETS" || true

xml_escape() {
  sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' <<<"$1"
}
BIN_XML="$(xml_escape "$BIN")"
LOG_XML="$(xml_escape "$LOG")"
LOG_DEV_XML="$(xml_escape "$LOG_DEV")"
LOG_TARGETS_XML="$(xml_escape "$LOG_TARGETS")"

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

echo "anima-clean: escrevendo $PLIST_DEV"
cat > "$PLIST_DEV" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>$LABEL_DEV</string>
  <key>ProgramArguments</key>
  <array>
    <string>$BIN_XML</string>
    <string>--dev</string>
    <string>--now</string>
    <string>--log</string>
    <string>$LOG_DEV_XML</string>
  </array>
  <key>StartInterval</key>
  <integer>900</integer>
  <key>RunAtLoad</key>
  <true/>
  <key>LowPriorityIO</key>
  <true/>
  <key>Nice</key>
  <integer>10</integer>
  <key>StandardOutPath</key>
  <string>$LOG_DEV_XML</string>
  <key>StandardErrorPath</key>
  <string>$LOG_DEV_XML</string>
  <key>EnvironmentVariables</key>
  <dict>
    <key>PATH</key>
    <string>/usr/bin:/bin:/usr/sbin:/sbin</string>
  </dict>
</dict>
</plist>
PLIST

echo "anima-clean: escrevendo $PLIST_TARGETS"
cat > "$PLIST_TARGETS" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>$LABEL_TARGETS</string>
  <key>ProgramArguments</key>
  <array>
    <string>$BIN_XML</string>
    <string>--targets</string>
    <string>--now</string>
    <string>--log</string>
    <string>$LOG_TARGETS_XML</string>
  </array>
  <key>StartInterval</key>
  <integer>300</integer>
  <key>RunAtLoad</key>
  <true/>
  <key>LowPriorityIO</key>
  <true/>
  <key>Nice</key>
  <integer>10</integer>
  <key>StandardOutPath</key>
  <string>$LOG_TARGETS_XML</string>
  <key>StandardErrorPath</key>
  <string>$LOG_TARGETS_XML</string>
  <key>EnvironmentVariables</key>
  <dict>
    <key>PATH</key>
    <string>/usr/bin:/bin:/usr/sbin:/sbin</string>
  </dict>
</dict>
</plist>
PLIST

plutil -lint "$PLIST"
plutil -lint "$PLIST_DEV"
plutil -lint "$PLIST_TARGETS"

# Recarrega os agentes: bootout é opcional (pode não estar carregado).
for pair in "$LABEL:$PLIST" "$LABEL_DEV:$PLIST_DEV" "$LABEL_TARGETS:$PLIST_TARGETS"; do
  label="${pair%%:*}"
  plist="${pair#*:}"
  launchctl bootout "$DOMAIN/$label" 2>/dev/null || true
  launchctl bootstrap "$DOMAIN" "$plist"
  launchctl enable "$DOMAIN/$label"
done

echo "anima-clean: instalado."
echo "  binário:          $BIN"
echo "  agente de disco:  $PLIST (a cada 3600 s, RunAtLoad, LowPriorityIO)"
echo "  agente dev:       $PLIST_DEV (a cada 900 s, --dev --now, RunAtLoad, LowPriorityIO)"
echo "  agente targets:   $PLIST_TARGETS (a cada 300 s, --targets --now, RunAtLoad, LowPriorityIO)"
echo "  logs:             $LOG"
echo "                    $LOG_DEV"
echo "                    $LOG_TARGETS"
echo "  desligar:         tools/cleanup/uninstall.sh"
