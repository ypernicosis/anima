#!/bin/sh
# Limpa o que o autoatualizador do Ateliet deixa no checkout.
#
#   sh scripts/clean.sh          apaga as sessões incrementais antigas e os
#                                restos de uma troca de executável interrompida
#   sh scripts/clean.sh --all    apaga target/ inteiro; a próxima atualização
#                                recompila tudo (leva bem mais tempo)
#
# O app também faz a limpeza leve sozinho depois de cada atualização.
set -eu
cd "$(dirname "$0")/.."

size_kb() { du -sk "$1" 2>/dev/null | cut -f1 || true; }

before=$(size_kb target)
before=${before:-0}
if [ "${1:-}" = "--all" ]; then
    rm -rf target
else
    # O Cargo cria uma sessão por compilação e não apaga as antigas. Mantém a
    # mais nova de cada configuração e remove as anteriores.
    for config in target/*/incremental/*; do
        [ -d "$config" ] || continue
        newest=1
        for session in $(ls -1dt "$config"/s-* 2>/dev/null); do
            if [ "$newest" = 1 ]; then
                newest=0
                continue
            fi
            rm -rf "$session"
        done
        rmdir "$config" 2>/dev/null || true
    done
fi

# Restos de uma atualização interrompida ao lado do executável instalado.
app="${ATELIET_APP:-/Applications/Ateliet.app}"
rm -f "$app/Contents/MacOS/.ateliet-update" "$app/Contents/MacOS/.ateliet-old" 2>/dev/null || true
# Linux/Windows installed builds (Windows paths work under Git Bash).
exe="${ATELIET_EXE:-$HOME/.local/bin/ateliet}"
for leftover in .ateliet-update .ateliet-old .ateliet-swap.cmd .ateliet-restart; do
    rm -f "$(dirname "$exe")/$leftover" 2>/dev/null || true
done

after=$(size_kb target)
after=${after:-0}
echo "build do Ateliet: $((after / 1024)) MB (antes: $((before / 1024)) MB); liberado: $(((before - after) / 1024)) MB"
