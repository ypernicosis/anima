#!/bin/sh
# Builds the single anima.app: the launcher and both modes (ateliet and techne)
# inside Contents/MacOS/. The icon comes from brand/icon.svg, outlined by the
# same geometry as the mark; if cairosvg is unavailable the app still builds,
# just without the custom icon.
#
#   sh scripts/bundle-macos.sh [--install] [--skip-build]
#
# --skip-build reuses the release binaries already compiled (used by the
# updater after it ran the three cargo builds itself, so they don't run twice).
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

INSTALL=0
SKIP_BUILD=0
for arg in "$@"; do
  case "$arg" in
    --install) INSTALL=1 ;;
    --skip-build) SKIP_BUILD=1 ;;
    *) echo "anima: opção desconhecida: $arg" >&2; exit 2 ;;
  esac
done

# One repository (ateliet/ and techne/ inside the anima monorepo) or sibling
# checkouts (../ateliet and ../techne next to anima/).
if [ -f "$ROOT/ateliet/Cargo.toml" ]; then
  ATELIET_DIR="$ROOT/ateliet"
else
  ATELIET_DIR="$ROOT/../ateliet"
fi
if [ -f "$ROOT/techne/Cargo.toml" ]; then
  TECHNE_DIR="$ROOT/techne"
else
  TECHNE_DIR="$ROOT/../techne"
fi
if [ ! -f "$ATELIET_DIR/Cargo.toml" ] || [ ! -f "$TECHNE_DIR/Cargo.toml" ]; then
  echo "anima: preciso de ateliet/ e techne/ no repositório (ou ao lado de anima/)" >&2
  exit 1
fi

TARGET_DIR=${CARGO_TARGET_DIR:-"$ROOT/target"}
APP="$ROOT/dist/anima.app"

if [ "$SKIP_BUILD" -eq 0 ]; then
  cargo build --release --locked -p anima
  (cd "$ATELIET_DIR" && cargo build --release --locked)
  (cd "$TECHNE_DIR" && cargo build --release --locked)
fi

if [ -n "${CARGO_TARGET_DIR:-}" ]; then
  ATELIET_BIN="$CARGO_TARGET_DIR/release/ateliet"
  TECHNE_BIN="$CARGO_TARGET_DIR/release/techne"
else
  ATELIET_BIN="$ATELIET_DIR/target/release/ateliet"
  TECHNE_BIN="$TECHNE_DIR/target/release/techne"
fi
for bin in "$TARGET_DIR/release/anima" "$ATELIET_BIN" "$TECHNE_BIN"; do
  test -x "$bin" || { echo "anima: não encontrei $bin" >&2; exit 1; }
done

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$TARGET_DIR/release/anima" "$APP/Contents/MacOS/anima"
cp "$ATELIET_BIN" "$APP/Contents/MacOS/ateliet"
cp "$TECHNE_BIN" "$APP/Contents/MacOS/techne"
chmod +x "$APP/Contents/MacOS/anima" "$APP/Contents/MacOS/ateliet" "$APP/Contents/MacOS/techne"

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
  <key>LSMinimumSystemVersion</key><string>13.4</string>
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

codesign --force --deep -s - "$APP" >/dev/null 2>&1 || exit 1
codesign --verify --deep --strict "$APP" || exit 1

if [ "$INSTALL" -eq 1 ]; then
  rm -rf "/Applications/anima.app"
  ditto "$APP" "/Applications/anima.app"
  # The old standalone bundles are retired: the suite is one app now.
  rm -rf "/Applications/Ateliet.app" "/Applications/Techne.app"
  echo "anima instalada em /Applications/anima.app (anima, ateliet e techne)"
else
  echo "anima em $APP (use --install para copiar para /Applications)"
fi
