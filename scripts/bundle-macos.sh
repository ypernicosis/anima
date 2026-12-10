#!/bin/sh
# Builds Ateliet and wraps it as "Ateliet.app".
#   sh scripts/bundle-macos.sh              → target/release/Ateliet.app
#   sh scripts/bundle-macos.sh --install    → also replaces /Applications/Ateliet.app
#   sh scripts/bundle-macos.sh --install --keep-build  → keep target/ after installing
#   sh scripts/bundle-macos.sh --install --clean-all   → remove all of target/ after installing
set -e
cd "$(dirname "$0")/.."

INSTALL=0
KEEP=0
ALL=0
for arg in "$@"; do
  case "$arg" in
    --install) INSTALL=1 ;;
    --keep-build) KEEP=1 ;;
    --clean-all) ALL=1 ;;
    *) echo "opção desconhecida: $arg" >&2; exit 2 ;;
  esac
done

if [ "$INSTALL" = 1 ] && command -v pgrep >/dev/null 2>&1 && pgrep -x ateliet >/dev/null 2>&1; then
  echo "Feche o Ateliet antes de instalar (o executável em uso está aberto)." >&2
  exit 1
fi

# Incremental sessions are the bulk of target/ (hundreds of MB per build) and
# Cargo never deletes them. The dependency cache is what makes the next build
# fast, so it stays.
CARGO_INCREMENTAL=0 cargo build -p ateliet --release --locked
APP="target/release/Ateliet.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/ateliet "$APP/Contents/MacOS/ateliet"
cp icons/icon.icns "$APP/Contents/Resources/icon.icns"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Ateliet</string>
  <key>CFBundleDisplayName</key><string>Ateliet</string>
  <key>CFBundleIdentifier</key><string>md.ateliet.app</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleExecutable</key><string>ateliet</string>
  <key>CFBundleIconFile</key><string>icon.icns</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>13.4</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
codesign --force --deep --sign - "$APP" 2>/dev/null || true
echo "built: $APP"
if [ "$INSTALL" = 1 ]; then
  rm -rf "/Applications/Ateliet.app"
  cp -R "$APP" /Applications/
  echo "installed: /Applications/Ateliet.app"
  if [ "$KEEP" = 0 ]; then
    # The installed app is the copy that matters. Drop the build's own .app,
    # the incremental sessions and the app artifacts; keep third-party deps.
    rm -rf "$APP" target/release/incremental
    cargo clean -p ateliet --release 2>/dev/null || true
    echo "cleaned: target/release (deps kept)"
  fi
fi
if [ "$ALL" = 1 ]; then
  rm -rf target
  echo "cleaned: target"
fi
