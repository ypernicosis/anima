#!/bin/sh
# Mede o que dá para medir sem instrumentar: tamanho, cli e RSS de repouso.
# Uso: sh scripts/bench.sh [vault]
set -eu
VAULT=${1:-"$HOME/Documents/drive/ocean"}
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)

echo "== binários =="
ls -lh /Applications/anima.app/Contents/MacOS/anima \
       /Applications/Techne.app/Contents/MacOS/techne \
       /Applications/Ateliet.app/Contents/MacOS/ateliet 2>/dev/null | awk '{print $5, $9}'

echo "== cli (10x) =="
i=0
while [ $i -lt 10 ]; do
  /usr/bin/time -p /Applications/anima.app/Contents/MacOS/anima --list >/dev/null 2>>/tmp/anima-bench.time
  i=$((i + 1))
done
awk '/real/ {sum += $2} END {printf "média: %.3f s\n", sum / 10}' /tmp/anima-bench.time
rm -f /tmp/anima-bench.time

rss() {
  name=$1
  shift
  ("$@" >/dev/null 2>&1 &)
  sleep 3
  pid=$(pgrep -f "$name" | head -1)
  if [ -n "$pid" ]; then
    ps -o rss= -p "$pid" | awk '{printf "%.1f MB\n", $1/1024}'
    kill "$pid" 2>/dev/null || true
  else
    echo "não abriu"
  fi
}

echo "== RSS =="
printf 'anima:   '; rss "/Applications/anima.app/Contents/MacOS/anima" /Applications/anima.app/Contents/MacOS/anima
printf 'techne:  '; rss "/Applications/Techne.app/Contents/MacOS/techne" /Applications/Techne.app/Contents/MacOS/techne "$VAULT"
printf 'ateliet: '; rss "/Applications/Ateliet.app/Contents/MacOS/ateliet" /Applications/Ateliet.app/Contents/MacOS/ateliet "$VAULT"
