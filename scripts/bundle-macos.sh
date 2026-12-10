#!/bin/sh
# Builds anima.app. The icon comes from brand/icon.svg, outlined by the same
# geometry as the mark; if cairosvg is unavailable the app still builds, just
# without the custom icon.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

TARGET_DIR=${CARGO_TARGET_DIR:-"$ROOT/target"}
cargo build --release -p anima
APP="$ROOT/dist/anima.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$TARGET_DIR/release/anima" "$APP/Contents/MacOS/anima"
chmod +x "$APP/Contents/MacOS/anima"

cat > "$APP/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>anima</string>
  <key>CFBundleDisplayName</key><string>anima</string>
  <key>CFBundleIdentifier</key><string>ai.anima.launcher</string>
  <key>CFBundleVersion</key><string>0.1.0</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundleExecutable</key><string>anima</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
</dict>
</plist>
PLIST

ICON_SVG="$ROOT/brand/icon.svg"
PY="$ROOT/../.work/venv/bin/python"
if [ -f "$ICON_SVG" ] && [ -x "$PY" ]; then
  TMP=$(mktemp -d)
  trap 'rm -rf "$TMP"' EXIT
  "$PY" - "$ICON_SVG" "$TMP/1024.png" <<'PY'
import sys, cairosvg
cairosvg.svg2png(url=sys.argv[1], write_to=sys.argv[2], output_width=1024, output_height=1024)
PY
  ICONSET="$TMP/icon.iconset"
  mkdir -p "$ICONSET"
  for size in 16 32 64 128 256 512; do
    sips -z "$size" "$size" "$TMP/1024.png" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" "$TMP/1024.png" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/icon.icns"
fi

codesign --force --deep -s - "$APP" >/dev/null 2>&1 || true

if [ "${1:-}" = "--install" ]; then
  rm -rf "/Applications/anima.app"
  ditto "$APP" "/Applications/anima.app"
  echo "anima instalada em /Applications/anima.app"
else
  echo "anima em $APP (use --install para copiar para /Applications)"
fi
