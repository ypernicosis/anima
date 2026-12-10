#!/bin/sh
# Builds Ateliet for Linux.
#   sh scripts/bundle-linux.sh            -> dist/ateliet-<versao>-linux-<arch>.tar.gz
#   sh scripts/bundle-linux.sh --install  -> also installs in ~/.local (PREFIX=... to change)
#
# The tarball is relocatable: bin/ateliet, share/applications and the icon.
# Installing under ~/.local keeps the executable writable by the person, which
# is what the built-in updater needs to replace it.
set -eu
cd "$(dirname "$0")/.."

cargo build -p ateliet --release --locked

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
ARCH=$(uname -m)
NAME="ateliet-$VERSION-linux-$ARCH"
DIST="dist/$NAME"
BIN="target/release/ateliet"

rm -rf "$DIST"
mkdir -p "$DIST/bin" "$DIST/share/applications" "$DIST/share/icons/hicolor/512x512/apps"
cp "$BIN" "$DIST/bin/ateliet"
cp README.md "$DIST/"
cp icons/icon.png "$DIST/share/icons/hicolor/512x512/apps/ateliet.png"
sed 's|^Exec=.*|Exec=ateliet %F|' packaging/ateliet.desktop > "$DIST/share/applications/ateliet.desktop"
tar -C dist -czf "dist/$NAME.tar.gz" "$NAME"
echo "built: dist/$NAME.tar.gz"

if [ "${1:-}" = "--install" ]; then
    if command -v pgrep >/dev/null 2>&1 && pgrep -x ateliet >/dev/null 2>&1; then
        echo "Feche o Ateliet antes de instalar (o executável em uso está aberto)." >&2
        exit 1
    fi
    PREFIX="${PREFIX:-$HOME/.local}"
    install -Dm755 "$BIN" "$PREFIX/bin/ateliet"
    install -Dm644 icons/icon.png "$PREFIX/share/icons/hicolor/512x512/apps/ateliet.png"
    mkdir -p "$PREFIX/share/applications"
    # The desktop file uses the absolute path so it also works when
    # ~/.local/bin is not on the session's PATH.
    sed "s|^Exec=.*|Exec=\"$PREFIX/bin/ateliet\" %F|" packaging/ateliet.desktop > "$PREFIX/share/applications/ateliet.desktop"
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$PREFIX/share/applications" >/dev/null 2>&1 || true
    command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true
    echo "installed: $PREFIX/bin/ateliet"
    echo "the menu entry appears as Ateliet (share/applications/ateliet.desktop)"
fi
