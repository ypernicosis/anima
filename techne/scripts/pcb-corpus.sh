#!/bin/sh
# Baixa os projetos de exemplo do KiCad (checkout esparso) para uma pasta
# temporária e aponta o teste de corpus do importador para ela.
# Uso:
#   sh techne/scripts/pcb-corpus.sh [pasta]
#   TECHNE_PCB_CORPUS=<pasta> cargo test -p techne_core \
#     eda::kicad::tests::teste_opcional_corpus -- --nocapture
set -eu

DIR="${1:-${TMPDIR:-/tmp}/techne-pcb-corpus}"
mkdir -p "$DIR"
REPO="$DIR/kicad"
if [ ! -d "$REPO/.git" ]; then
    git clone --depth 1 --filter=blob:none --sparse \
        https://github.com/KiCad/kicad-source-mirror "$REPO"
fi
git -C "$REPO" sparse-checkout set demos/pic_programmer demos/royalblue54L_feather
mkdir -p "$DIR/pic_programmer"
cp "$REPO/demos/pic_programmer/"*.kicad_* "$DIR/pic_programmer/" 2>/dev/null || true
echo "corpus em $DIR"
echo "rode: TECHNE_PCB_CORPUS=\"$DIR\" cargo test -p techne_core eda::kicad::tests::teste_opcional_corpus -- --nocapture"
