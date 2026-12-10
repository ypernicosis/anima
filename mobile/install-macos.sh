#!/usr/bin/env bash
# Instala o vaultd como serviço do macOS: sobe no login, fica de pé, e publica
# os APKs para o botão atualizar dos apps.
#
#   ./install-macos.sh [--vault <pasta>] [--port 7788] [--apps <pasta>]
#
# Sem argumentos usa o último vault do anima (~/Library/Application Support/anima/config.json)
# e a pasta dist/ ao lado deste script.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
SUPPORT="$HOME/Library/Application Support/anima"
BIN="$SUPPORT/bin/vaultd"
APPS="$SUPPORT/apps"
CONF="$SUPPORT/vaultd.json"
PLIST="$HOME/Library/LaunchAgents/ai.anima.vaultd.plist"
LOG="$HOME/Library/Logs/anima"
LABEL="ai.anima.vaultd"

VAULT=""
PORT=7788
SRC_APPS=""

while [ $# -gt 0 ]; do
  case "$1" in
    --vault) VAULT="$2"; shift 2 ;;
    --port) PORT="$2"; shift 2 ;;
    --apps) SRC_APPS="$2"; shift 2 ;;
    *) echo "argumento desconhecido: $1" >&2; exit 2 ;;
  esac
done

if [ -z "$VAULT" ] && [ -f "$SUPPORT/config.json" ]; then
  VAULT="$(python3 -c "import json,sys;print(json.load(open(sys.argv[1])).get('last_vault',''))" "$SUPPORT/config.json")"
fi
[ -n "$VAULT" ] && [ -d "$VAULT" ] || { echo "vault inválido: ${VAULT:-nenhum}" >&2; exit 1; }

# o binário sai do repo (ou de um vaultd já compilado)
if [ -x "$ROOT/../ateliet/mobile/vaultd/target/release/vaultd" ]; then
  SRC_BIN="$ROOT/../ateliet/mobile/vaultd/target/release/vaultd"
elif [ -x "$ROOT/../../ateliet/mobile/vaultd/target/release/vaultd" ]; then
  SRC_BIN="$ROOT/../../ateliet/mobile/vaultd/target/release/vaultd"
else
  echo "compile o vaultd primeiro: (cd ateliet/mobile/vaultd && cargo build --release)" >&2
  exit 1
fi

mkdir -p "$SUPPORT/bin" "$APPS" "$LOG"
cp "$SRC_BIN" "$BIN"
chmod +x "$BIN"

# token: gerado uma vez e guardado só para o seu usuário
TOKEN=""
if [ -f "$CONF" ]; then
  TOKEN="$(python3 -c "import json,sys;print(json.load(open(sys.argv[1])).get('token',''))" "$CONF" 2>/dev/null || true)"
fi
if [ -z "$TOKEN" ]; then
  TOKEN="$(openssl rand -hex 12)"
fi
python3 - "$CONF" "$VAULT" "$PORT" "$TOKEN" <<'PY'
import json, os, sys
path, vault, port, token = sys.argv[1:5]
json.dump({"vault": vault, "port": int(port), "token": token}, open(path, "w"), indent=2)
os.chmod(path, 0o600)
PY

# APKs publicados
if [ -n "$SRC_APPS" ] && [ -d "$SRC_APPS" ]; then
  cp "$SRC_APPS"/*.apk "$SRC_APPS"/version*.json "$APPS"/ 2>/dev/null || true
elif [ -d "$ROOT/dist" ]; then
  cp "$ROOT/dist"/*.apk "$ROOT/dist"/version*.json "$APPS"/ 2>/dev/null || true
fi

cat > "$PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$LABEL</string>
  <key>ProgramArguments</key>
  <array>
    <string>$BIN</string>
    <string>--vault</string><string>$VAULT</string>
    <string>--port</string><string>$PORT</string>
    <string>--token</string><string>$TOKEN</string>
    <string>--apps</string><string>$APPS</string>
  </array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ProcessType</key><string>Background</string>
  <key>StandardOutPath</key><string>$LOG/vaultd.log</string>
  <key>StandardErrorPath</key><string>$LOG/vaultd.log</string>
</dict>
</plist>
EOF

launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
launchctl bootstrap "gui/$(id -u)" "$PLIST"
launchctl kickstart -k "gui/$(id -u)/$LABEL"

sleep 1
HOSTNAME_LOCAL="$(scutil --get LocalHostName 2>/dev/null || hostname).local"
echo
echo "vaultd instalado e rodando"
echo "  vault  $VAULT"
echo "  no Mac http://127.0.0.1:$PORT"
echo "  celular $HOSTNAME_LOCAL  porta $PORT"
echo "  token  $TOKEN"
echo "  apps   $APPS"
echo
curl -s -H "X-Token: $TOKEN" "http://127.0.0.1:$PORT/health" || echo "(ainda subindo — veja $LOG/vaultd.log)"
echo
