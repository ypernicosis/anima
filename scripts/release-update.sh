#!/bin/sh
# Gera o pacote completo da suíte (anima, ateliet e techne), assina o manifesto
# e coloca o artefato + assinatura em <out>. É o caminho normal de release:
# toda versão sai com artefato assinado, na mesma versão do Cargo.toml.
#
#   scripts/release-update.sh --key /fora/do/repo/release \
#       [--url https://.../anima-<versao>.zip] [--notes "notas"] \
#       [--out dist/update] [--skip-build]
#
# --skip-build reutiliza os binários release já compilados.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

die() {
  echo "release-update: $*" >&2
  exit 2
}

KEY=""
URL=""
NOTES=""
OUT="dist/update"
SKIP_BUILD=0

while [ $# -gt 0 ]; do
  case "$1" in
    --key) KEY=${2:?--key precisa de um caminho}; shift 2 ;;
    --url) URL=${2:?--url precisa de um endereço https}; shift 2 ;;
    --notes) NOTES=${2:-}; shift 2 ;;
    --out) OUT=${2:?--out precisa de uma pasta}; shift 2 ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    -h|--help) sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) die "argumento desconhecido: $1 (use --help)" ;;
  esac
done

[ -n "$KEY" ] || die "falta --key <chave-privada>"
[ -f "$KEY" ] || die "chave privada não encontrada: $KEY"

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
[ -n "$VERSION" ] || die "não consegui ler a versão do Cargo.toml"

OS=$(uname -s)
case "$OS" in
  Darwin)
    ARTIFACT="dist/anima-$VERSION.zip"
    if [ "$SKIP_BUILD" -eq 1 ]; then
      sh scripts/bundle-macos.sh --skip-build --zip "$ARTIFACT"
    else
      sh scripts/bundle-macos.sh --zip "$ARTIFACT"
    fi
    ;;
  Linux)
    if [ "$SKIP_BUILD" -eq 1 ]; then
      sh scripts/bundle-linux.sh --skip-build
    else
      sh scripts/bundle-linux.sh
    fi
    ARCH=$(uname -m)
    ARTIFACT="dist/anima-$VERSION-linux-$ARCH.tar.gz"
    ;;
  *)
    die "sistema não suportado por este script: $OS"
    ;;
esac

[ -s "$ARTIFACT" ] || die "pacote não foi gerado: $ARTIFACT"

set -- --key "$KEY" --version "$VERSION" --artifact "$ARTIFACT" --out "$OUT"
if [ -n "$URL" ]; then
  set -- "$@" --url "$URL"
fi
if [ -n "$NOTES" ]; then
  set -- "$@" --notes "$NOTES"
fi
sh scripts/sign-update.sh "$@"
echo "release-update: versão $VERSION assinada em $OUT (pacote completo da suíte)"
