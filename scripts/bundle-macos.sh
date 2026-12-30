#!/bin/sh
# Builds the single anima.app: the launcher and both modes (ateliet and techne)
# inside Contents/MacOS/. The icon comes from brand/icon.svg, outlined by the
# same geometry as the mark; if cairosvg is unavailable the app still builds,
# just without the custom icon.
#
#   sh scripts/bundle-macos.sh [--install] [--skip-build] [--zip <arquivo>]
#
# --skip-build reuses the release binaries already compiled (used by the
# updater after it ran the three cargo builds itself, so they don't run twice).
# --zip packs the signed dist/anima.app (anima + ateliet + techne) with
# `ditto -c -k --keepParent`; relative paths are relative to the repo root.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

INSTALL=0
SKIP_BUILD=0
ZIP=""
while [ $# -gt 0 ]; do
  case "$1" in
    --install) INSTALL=1; shift ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    --zip)
      [ $# -ge 2 ] || { echo "anima: --zip precisa de um arquivo" >&2; exit 2; }
      ZIP=$2
      shift 2
      ;;
    --zip=*)
      ZIP=${1#--zip=}
      [ -n "$ZIP" ] || { echo "anima: --zip precisa de um arquivo" >&2; exit 2; }
      shift
      ;;
    *) echo "anima: opção desconhecida: $1" >&2; exit 2 ;;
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
TARGET_TRIPLE=${ANIMA_CARGO_TARGET:-}
OUT_REL="release"
if [ -n "$TARGET_TRIPLE" ]; then
  # Cross-compilação (ex.: runner Intel gerando o app arm64 para Apple Silicon).
  OUT_REL="$TARGET_TRIPLE/release"
fi
APP="$ROOT/dist/anima.app"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)
[ -n "$VERSION" ] || VERSION="0.1.0"

if [ "$SKIP_BUILD" -eq 0 ]; then
  if [ -n "$TARGET_TRIPLE" ]; then
    cargo build --release --locked --target "$TARGET_TRIPLE" -p anima
    (cd "$ATELIET_DIR" && cargo build --release --locked --target "$TARGET_TRIPLE")
    (cd "$TECHNE_DIR" && cargo build --release --locked --target "$TARGET_TRIPLE")
  else
    cargo build --release --locked -p anima
    (cd "$ATELIET_DIR" && cargo build --release --locked)
    (cd "$TECHNE_DIR" && cargo build --release --locked)
  fi
fi

if [ -n "${CARGO_TARGET_DIR:-}" ]; then
  ANIMA_BIN="$CARGO_TARGET_DIR/$OUT_REL/anima"
  ATELIET_BIN="$CARGO_TARGET_DIR/$OUT_REL/ateliet"
  TECHNE_BIN="$CARGO_TARGET_DIR/$OUT_REL/techne"
else
  ANIMA_BIN="$TARGET_DIR/$OUT_REL/anima"
  ATELIET_BIN="$ATELIET_DIR/target/$OUT_REL/ateliet"
  TECHNE_BIN="$TECHNE_DIR/target/$OUT_REL/techne"
fi
for bin in "$ANIMA_BIN" "$ATELIET_BIN" "$TECHNE_BIN"; do
  test -x "$bin" || { echo "anima: não encontrei $bin" >&2; exit 1; }
done

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$ANIMA_BIN" "$APP/Contents/MacOS/anima"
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
  <key>CFBundleVersion</key><string>__VERSION__</string>
  <key>CFBundleShortVersionString</key><string>__VERSION__</string>
  <key>CFBundleExecutable</key><string>anima</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>13.4</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
</dict>
</plist>
PLIST
sed -i '' "s/__VERSION__/$VERSION/g" "$APP/Contents/Info.plist"
printf '%s\n' "$VERSION" > "$APP/Contents/Resources/anima.version"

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

if [ -n "$ZIP" ]; then
  case "$ZIP" in
    /*) ZIP_PATH="$ZIP" ;;
    *) ZIP_PATH="$ROOT/$ZIP" ;;
  esac
  mkdir -p "$(dirname -- "$ZIP_PATH")"
  rm -f "$ZIP_PATH"
  ditto -c -k --keepParent "$APP" "$ZIP_PATH"
  test -s "$ZIP_PATH" || { echo "anima: não consegui gerar $ZIP_PATH" >&2; exit 1; }
  echo "pacote: $ZIP_PATH (anima.app com anima, ateliet e techne)"
fi

if [ "$INSTALL" -eq 1 ]; then
  rm -rf "/Applications/anima.app"
  ditto "$APP" "/Applications/anima.app"
  # The old standalone bundles are retired: the suite is one app now.
  rm -rf "/Applications/Ateliet.app" "/Applications/Techne.app"
  echo "anima instalada em /Applications/anima.app (anima, ateliet e techne)"
else
  echo "anima em $APP (use --install para copiar para /Applications)"
fi
