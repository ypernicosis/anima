#!/usr/bin/env bash
# Publica os dois APKs e o version.json que o `vaultd` serve para o botão
# atualizar dos apps. Funciona no monorepo (anima/ateliet) e com os repos
# lado a lado.
#
#   ./publish.sh                       # 0.1.0 (código 1)
#   ./publish.sh --version-code 2 --version-name 0.2.0
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
OUT="$ROOT/dist"

CODE=1
NAME="0.1.0"
while [ $# -gt 0 ]; do
  case "$1" in
    --version-code) CODE="$2"; shift 2 ;;
    --version-name) NAME="$2"; shift 2 ;;
    *) echo "argumento desconhecido: $1" >&2; exit 2 ;;
  esac
done

if [ -d "$ROOT/../ateliet/mobile" ]; then
  ATELIET="$ROOT/../ateliet/mobile"
elif [ -d "$ROOT/../../ateliet/mobile" ]; then
  ATELIET="$ROOT/../../ateliet/mobile"
else
  echo "não achei o ateliet/mobile a partir de $ROOT" >&2
  exit 1
fi

mkdir -p "$OUT"

echo "== ateliet =="
"$ATELIET/build.sh" --out "$OUT" --version-code "$CODE" --version-name "$NAME"

echo
echo "== anima =="
"$ROOT/build.sh" --out "$OUT" --version-code "$CODE" --version-name "$NAME"

echo
echo "== version.json =="
python3 - "$OUT" <<'PY'
import json, pathlib, sys
out = pathlib.Path(sys.argv[1])
apps = {}
for name in ("ateliet", "anima"):
    f = out / f"version-{name}.json"
    if f.exists():
        apps[name] = json.loads(f.read_text())
(out / "version.json").write_text(json.dumps(apps, ensure_ascii=False, indent=2) + "\n")
print((out / "version.json").read_text())
PY

echo
echo "publique no Mac com:"
echo "  vaultd --vault <seu vault> --port 7788 --token <segredo> --apps \"$OUT\""
ls -lh "$OUT"/*.apk
