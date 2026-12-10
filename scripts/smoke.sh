#!/bin/sh
# Smoke test da anima: contrato, testes e as duas telas. Não abre os motores.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

echo "== testes =="
cargo test --workspace

echo "== modos =="
cargo run --quiet -p anima -- --list

echo "== ajuda =="
cargo run --quiet -p anima -- --help | head -5

echo "== evidência =="
for f in docs/evidencia/anima-escuro.png docs/evidencia/anima-claro.png; do
  test -s "$f" || { echo "falta $f"; exit 1; }
  echo "ok $f"
done

echo "anima: smoke verde"
