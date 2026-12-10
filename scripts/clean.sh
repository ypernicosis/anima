#!/bin/sh
# Cleans the build leftovers that source installs and updates create.
#
#   sh scripts/clean.sh          incremental sessions + app artifacts (keeps deps)
#   sh scripts/clean.sh --all    removes target/ entirely; the next build is slow
set -eu
cd "$(dirname "$0")/.."

before=$(du -sk target 2>/dev/null | cut -f1 || true)
before=${before:-0}

if [ "${1:-}" = "--all" ]; then
  rm -rf target
else
  # Cargo never deletes old incremental sessions; they are the bulk of target/.
  rm -rf target/release/incremental target/debug/incremental
  rm -rf target/release/Ateliet.app target/debug/Ateliet.app
  # The package's own artifacts. Third-party dependency artifacts stay, so the
  # next build only has to recompile the app.
  cargo clean -p ateliet --release 2>/dev/null || true
fi

# Half-finished swaps left next to the installed executable.
app="${ATELIET_APP:-/Applications/Ateliet.app}"
rm -f "$app/Contents/MacOS/.ateliet-update" "$app/Contents/MacOS/.ateliet-old" 2>/dev/null || true
# Linux/Windows installed builds (Windows paths work under Git Bash).
exe="${ATELIET_EXE:-$HOME/.local/bin/ateliet}"
for leftover in .ateliet-update .ateliet-old .ateliet-swap.cmd .ateliet-restart; do
    rm -f "$(dirname "$exe")/$leftover" 2>/dev/null || true
done

after=$(du -sk target 2>/dev/null | cut -f1 || true)
after=${after:-0}
freed=$((before - after))
echo "target: $((after / 1024)) MB (was $((before / 1024)) MB); freed $((freed / 1024)) MB"
