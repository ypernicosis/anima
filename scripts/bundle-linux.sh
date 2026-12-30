#!/bin/sh
# Builds the whole anima suite for Linux and packs it as a relocatable tarball:
#   sh scripts/bundle-linux.sh             -> dist/anima-<versao>-linux-<arch>.tar.gz
#   sh scripts/bundle-linux.sh --install   -> also installs into ~/.local
#   PREFIX=/opt/anima sh scripts/bundle-linux.sh --install
#   sh scripts/bundle-linux.sh --skip-build  (reuse existing release binaries)
#
# Layout inside the tarball (and under PREFIX when installed):
#   bin/{anima,ateliet,techne,anima-clean}
#   share/applications/{anima,ateliet,techne}.desktop
#   share/icons/hicolor/{256x256,512x512}/apps/{anima,ateliet,techne}.png
#   share/anima/systemd/*.service|*.timer   (anima-clean, opt-in)
#   share/doc/anima/{README.md,LINUX.md,MACOS.md}
#   install.sh                              (installs this tarball into PREFIX)
#
# Runtime needs (Debian/Ubuntu names): libasound2, libxkbcommon0,
# libwayland-client0, libx11-6, libegl1, libgl1, libvulkan1 + a Mesa Vulkan
# driver, xdg-desktop-portal + a backend (for the file/folder chooser).
# Build needs: libasound2-dev, libxkbcommon-dev, libwayland-dev, libx11-dev,
# libxcursor-dev, libxi-dev, libxrandr-dev, libxkbcommon-x11-dev, pkg-config.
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

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
ARCH=$(uname -m)
NAME="anima-$VERSION-linux-$ARCH"
DIST="$ROOT/dist/$NAME"
PREFIX="${PREFIX:-$HOME/.local}"

# Release binaries. CARGO_TARGET_DIR, when set, is shared by the three
# workspaces; otherwise each workspace has its own target/.
if [ -n "${CARGO_TARGET_DIR:-}" ]; then
  ANIMA_BIN="$CARGO_TARGET_DIR/release/anima"
  CLEAN_BIN="$CARGO_TARGET_DIR/release/anima-clean"
  ATELIET_BIN="$CARGO_TARGET_DIR/release/ateliet"
  TECHNE_BIN="$CARGO_TARGET_DIR/release/techne"
else
  ANIMA_BIN="$ROOT/target/release/anima"
  CLEAN_BIN="$ROOT/target/release/anima-clean"
  ATELIET_BIN="$ROOT/ateliet/target/release/ateliet"
  TECHNE_BIN="$ROOT/techne/target/release/techne"
fi

if [ "$SKIP_BUILD" -eq 0 ]; then
  cargo build --release --locked -p anima -p anima-clean
  (cd ateliet && cargo build --release --locked)
  (cd techne && cargo build --release --locked --no-default-features --features audio)
fi
for bin in "$ANIMA_BIN" "$CLEAN_BIN" "$ATELIET_BIN" "$TECHNE_BIN"; do
  test -x "$bin" || { echo "anima: não encontrei $bin (rode sem --skip-build)" >&2; exit 1; }
done

rm -rf "$DIST"
mkdir -p "$DIST/bin" "$DIST/share/applications" \
  "$DIST/share/icons/hicolor/256x256/apps" \
  "$DIST/share/icons/hicolor/512x512/apps" \
  "$DIST/share/anima/systemd" "$DIST/share/doc/anima"
printf '%s\n' "$VERSION" > "$DIST/share/anima/version"

cp "$ANIMA_BIN" "$DIST/bin/anima"
cp "$ATELIET_BIN" "$DIST/bin/ateliet"
cp "$TECHNE_BIN" "$DIST/bin/techne"
cp "$CLEAN_BIN" "$DIST/bin/anima-clean"
chmod +x "$DIST/bin/"*

cp packaging/linux/anima.desktop "$DIST/share/applications/anima.desktop"
cp packaging/linux/techne.desktop "$DIST/share/applications/techne.desktop"
sed 's|^Exec=.*|Exec=ateliet %F|' ateliet/packaging/ateliet.desktop \
  > "$DIST/share/applications/ateliet.desktop"

cp brand/preview/icon-256.png "$DIST/share/icons/hicolor/256x256/apps/anima.png"
cp ateliet/icons/icon.png "$DIST/share/icons/hicolor/512x512/apps/ateliet.png"
cp techne/icons/icon.png "$DIST/share/icons/hicolor/512x512/apps/techne.png"

cp tools/cleanup/systemd/*.service tools/cleanup/systemd/*.timer \
  "$DIST/share/anima/systemd/" 2>/dev/null || true
cp README.md "$DIST/share/doc/anima/README.md"
cp docs/LINUX.md "$DIST/share/doc/anima/LINUX.md"
cp docs/MACOS.md "$DIST/share/doc/anima/MACOS.md"

# The tarball installs itself: unpack anywhere and run ./install.sh.
cat > "$DIST/install.sh" <<'INSTALLER'
#!/bin/sh
# Installs this anima Linux bundle into PREFIX (default ~/.local).
set -eu
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PREFIX="${PREFIX:-$HOME/.local}"
mkdir -p "$PREFIX/bin" "$PREFIX/share/applications" \
  "$PREFIX/share/icons/hicolor/256x256/apps" \
  "$PREFIX/share/icons/hicolor/512x512/apps" \
  "$PREFIX/share/anima/systemd" "$PREFIX/share/doc/anima"
# Stage all four first, then rename each into place: rename works even while
# the app is running (no "Text file busy") and never leaves the suite with
# only part of its binaries replaced.
STAGE="$PREFIX/bin/.anima-install.$$"
trap 'rm -rf "$STAGE"' EXIT HUP INT TERM
rm -rf "$STAGE"
mkdir -p "$STAGE"
for bin in anima ateliet techne anima-clean; do
  [ -f "$HERE/bin/$bin" ] || continue
  install -m 0755 "$HERE/bin/$bin" "$STAGE/$bin"
done
for bin in anima ateliet techne anima-clean; do
  [ -f "$STAGE/$bin" ] || continue
  mv -f "$STAGE/$bin" "$PREFIX/bin/$bin"
done
rmdir "$STAGE" 2>/dev/null || true
trap - EXIT HUP INT TERM
for app in anima ateliet techne; do
  # Absolute Exec so the menu entry works even when ~/.local/bin is not on PATH.
  sed "s|^Exec=\([^ ]*\)|Exec=\"$PREFIX/bin/\1\"|" \
    "$HERE/share/applications/$app.desktop" > "$PREFIX/share/applications/$app.desktop"
done
install -m 0644 "$HERE/share/icons/hicolor/256x256/apps/anima.png" \
  "$PREFIX/share/icons/hicolor/256x256/apps/anima.png"
install -m 0644 "$HERE/share/icons/hicolor/512x512/apps/ateliet.png" \
  "$PREFIX/share/icons/hicolor/512x512/apps/ateliet.png"
install -m 0644 "$HERE/share/icons/hicolor/512x512/apps/techne.png" \
  "$PREFIX/share/icons/hicolor/512x512/apps/techne.png"
cp "$HERE"/share/anima/systemd/* "$PREFIX/share/anima/systemd/" 2>/dev/null || true
install -m 0644 "$HERE/share/anima/version" "$PREFIX/share/anima/version"
cp "$HERE"/share/doc/anima/* "$PREFIX/share/doc/anima/" 2>/dev/null || true
command -v update-desktop-database >/dev/null 2>&1 && \
  update-desktop-database "$PREFIX/share/applications" >/dev/null 2>&1 || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && \
  gtk-update-icon-cache -q "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true
echo "anima instalada em $PREFIX (anima, ateliet, techne, anima-clean)"
echo "abra pelo menu (anima) ou rode: $PREFIX/bin/anima"
INSTALLER
chmod +x "$DIST/install.sh"

tar -C "$ROOT/dist" -czf "$ROOT/dist/$NAME.tar.gz" "$NAME"
echo "built: dist/$NAME.tar.gz"

if [ "$INSTALL" -eq 1 ]; then
  PREFIX="$PREFIX" sh "$DIST/install.sh"
fi
