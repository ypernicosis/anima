#!/bin/sh
# Assina o manifesto de atualização da anima com Ed25519 via ssh-keygen.
#
#   scripts/sign-update.sh keygen <prefixo-da-chave>
#   scripts/sign-update.sh --key <chave-privada> --version <x.y.z> \
#       --artifact <arquivo> [--url <https://...>] [--notes <texto>] \
#       [--issued-at <data>] [--out <pasta>]
#   scripts/sign-update.sh --key ... --version ... --dev ...  (manifesto sem artefato, só desenvolvimento)
#
# Gera <out>/manifest.json e <out>/manifest.json.sig (assinatura destacada no
# namespace anima-update). O artefato é obrigatório em todo release: o arquivo
# é copiado para <out> e o sha256 entra no manifesto. --url (https) permite
# que o anima baixe o pacote quando ele não estiver em <out>; o sha256
# assinado continua sendo conferido antes de extrair/instalar. A chave privada
# nunca entra no repositório; a pública vai para Config::update_key ou para
# PINNED_UPDATE_KEY em crates/anima-core/src/signed.rs.
#
# O artefato precisa conter a suíte inteira (anima, ateliet e techne); o
# updater recusa pacotes parciais. Use `scripts/release-update.sh` para gerar
# o pacote e assinar de uma vez. No macOS: sh scripts/bundle-macos.sh --zip
# dist/anima-0.2.0.zip; no Linux use o .tar.gz do bundle-linux.sh.
set -eu

usage() {
  sed -n '2,21p' "$0" | sed 's/^# \{0,1\}//'
}

die() {
  echo "sign-update: $*" >&2
  exit 2
}

command -v ssh-keygen >/dev/null 2>&1 || die "ssh-keygen não encontrado"

sha256_of() {
  if command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  elif command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    openssl dgst -sha256 "$1" | awk '{print $NF}'
  fi
}

if [ "${1:-}" = "keygen" ]; then
  [ $# -eq 2 ] || die "uso: scripts/sign-update.sh keygen <prefixo-da-chave>"
  prefix=$2
  [ ! -e "$prefix" ] || die "já existe $prefix; escolha outro prefixo"
  ssh-keygen -q -t ed25519 -N "" -C "anima-release" -f "$prefix"
  echo "chave privada: $prefix (guarde fora do repositório)"
  echo "chave pública (cole em Config::update_key ou PINNED_UPDATE_KEY):"
  cat "$prefix.pub"
  exit 0
fi

KEY=""
VERSION=""
ARTIFACT=""
URL=""
NOTES=""
ISSUED_AT=""
OUT="."
DEV=0

while [ $# -gt 0 ]; do
  case "$1" in
    --key) KEY=${2:?--key precisa de um caminho}; shift 2 ;;
    --version) VERSION=${2:?--version precisa de x.y.z}; shift 2 ;;
    --artifact) ARTIFACT=${2:?--artifact precisa de um arquivo}; shift 2 ;;
    --url) URL=${2:?--url precisa de um endereço https}; shift 2 ;;
    --notes) NOTES=${2:-}; shift 2 ;;
    --issued-at) ISSUED_AT=${2:?--issued-at precisa de uma data}; shift 2 ;;
    --out) OUT=${2:?--out precisa de uma pasta}; shift 2 ;;
    --dev) DEV=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) die "argumento desconhecido: $1 (use --help)" ;;
  esac
done

[ -n "$KEY" ] || die "falta --key <chave-privada>"
[ -f "$KEY" ] || die "chave privada não encontrada: $KEY"
[ -n "$VERSION" ] || die "falta --version <x.y.z>"
printf '%s' "$VERSION" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$' \
  || die "versão inválida: $VERSION (use x.y.z)"
if [ -n "$URL" ]; then
  [ -n "$ARTIFACT" ] || die "--url só faz sentido com --artifact"
  printf '%s' "$URL" | grep -Eq '^https://[^[:space:]]+$' \
    || die "url inválida: $URL (use https://... sem espaços)"
fi
if [ -z "$ARTIFACT" ] && [ "$DEV" -ne 1 ]; then
  die "falta --artifact <arquivo>: toda versão publicada precisa do pacote assinado da suíte inteira (use --dev só para manifesto local de desenvolvimento)"
fi
if [ -n "$ARTIFACT" ] && [ "$DEV" -eq 1 ]; then
  die "--dev e --artifact são exclusivos"
fi
[ -n "$ISSUED_AT" ] || ISSUED_AT=$(date -u +%Y-%m-%dT%H:%M:%SZ)

mkdir -p "$OUT"

escape() {
  printf '%s' "$1" | tr '\n\t' '  ' | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g'
}

if [ -n "$ARTIFACT" ]; then
  [ -f "$ARTIFACT" ] || die "artefato não encontrado: $ARTIFACT"
  [ -s "$ARTIFACT" ] || die "artefato vazio: $ARTIFACT"
  NAME=$(basename "$ARTIFACT")
  DEST="$OUT/$NAME"
  if [ "$(cd "$(dirname "$ARTIFACT")" && pwd)/$NAME" != "$(cd "$OUT" && pwd)/$NAME" ]; then
    cp "$ARTIFACT" "$DEST"
  fi
  DIGEST=$(sha256_of "$DEST")
  if [ -n "$URL" ]; then
    ARTIFACT_JSON=$(printf '{\n    "name": "%s",\n    "sha256": "%s",\n    "url": "%s"\n  }' \
      "$(escape "$NAME")" "$DIGEST" "$(escape "$URL")")
  else
    ARTIFACT_JSON=$(printf '{\n    "name": "%s",\n    "sha256": "%s"\n  }' "$(escape "$NAME")" "$DIGEST")
  fi
else
  ARTIFACT_JSON="null"
fi

if [ -n "$NOTES" ]; then
  NOTES_JSON=$(printf '"%s"' "$(escape "$NOTES")")
else
  NOTES_JSON="null"
fi

MANIFEST="$OUT/manifest.json"
cat > "$MANIFEST" <<JSON
{
  "schema": 1,
  "version": "$(escape "$VERSION")",
  "channel": "stable",
  "artifact": $ARTIFACT_JSON,
  "notes": $NOTES_JSON,
  "issued_at": "$(escape "$ISSUED_AT")"
}
JSON

rm -f "$MANIFEST.sig"
ssh-keygen -Y sign -q -f "$KEY" -n anima-update "$MANIFEST"
[ -s "$MANIFEST.sig" ] || die "ssh-keygen não gerou a assinatura"

echo "manifesto:  $MANIFEST"
echo "assinatura: $MANIFEST.sig"
if [ -n "$ARTIFACT" ]; then
  echo "artefato:   $OUT/$NAME (sha256 $DIGEST)"
fi
