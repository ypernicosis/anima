#!/bin/bash
# Limpa targets Cargo ociosos DENTRO do workspace (nunca fora dele).
# Pensado para rodar a cada 5 minutos pelo agente de automação:
#   - só age quando o volume tem menos de THRESHOLD_GB livres;
#   - pula enquanto cargo/rustc estiver rodando (build ativo);
#   - só apaga diretórios `target/` que contenham CACHEDIR.TAG de Cargo;
#   - exige 180 s de quietude (mtime mais novo da árvore);
#   - valida o caminho real com prefixo do workspace antes de remover.
set -euo pipefail

ROOT="${ANIMA_WORKSPACE:-/Users/omena/anima}"
THRESHOLD_GB="${ANIMA_CLEAN_THRESHOLD_GB:-25}"
QUIET_SECS="${ANIMA_CLEAN_QUIET_SECS:-180}"
LOG="${ANIMA_CLEAN_LOG:-${TMPDIR%/}/opencode/anima-clean-targets.log}"

mkdir -p "$(dirname "$LOG")"
ROOT_REAL="$(cd "$ROOT" && pwd -P)"
log() { printf '%s %s\n' "$(date '+%Y-%m-%d %H:%M:%S')" "$*" >> "$LOG" 2>/dev/null || true; }

if [ ! -d "$ROOT_REAL" ]; then
  log "workspace inexistente: $ROOT_REAL"
  exit 0
fi

# espaço livre em GiB inteiros (disponível para não-root no macOS/Linux)
FREE_KB="$(df -Pk "$ROOT_REAL" | awk 'NR==2 {print $4}')"
FREE_GB=$(( FREE_KB / 1024 / 1024 ))
if [ "$FREE_GB" -ge "$THRESHOLD_GB" ]; then
  log "ok: ${FREE_GB}G livres (limiar ${THRESHOLD_GB}G); nada a fazer"
  exit 0
fi

if pgrep -x cargo >/dev/null 2>&1 || pgrep -x rustc >/dev/null 2>&1; then
  log "adiado: build ativo (cargo/rustc), ${FREE_GB}G livres"
  exit 0
fi

removed=""
for p in "$ROOT_REAL/techne/target" "$ROOT_REAL/ateliet/target" "$ROOT_REAL/target"; do
  [ -d "$p" ] || continue
  real="$(cd "$p" && pwd -P)"
  case "$real" in
    "$ROOT_REAL/target"|"$ROOT_REAL/techne/target"|"$ROOT_REAL/ateliet/target") ;;
    *) log "recusado (fora dos alvos do workspace): $real"; continue ;;
  esac
  # só targets de Cargo (marcador oficial)
  if [ ! -f "$real/CACHEDIR.TAG" ] || ! grep -q "cargo" "$real/CACHEDIR.TAG" 2>/dev/null; then
    log "recusado (não é target de Cargo): $real"
    continue
  fi
  # quietude mínima
  if find "$real" -newermt "-${QUIET_SECS} seconds" -print -quit 2>/dev/null | grep -q .; then
    log "adiado (quietude < ${QUIET_SECS}s): $real"
    continue
  fi
  # build que tenha começado entre o pgrep e agora
  if pgrep -x cargo >/dev/null 2>&1 || pgrep -x rustc >/dev/null 2>&1; then
    log "adiado: build ativo durante a checagem"
    break
  fi
  before="$(du -sk "$real" 2>/dev/null | awk '{print $1}')"
  rm -rf -- "$real"
  removed="${removed}${real} (${before}K) "
done

FREE_AFTER_KB="$(df -Pk "$ROOT_REAL" | awk 'NR==2 {print $4}')"
FREE_AFTER_GB=$(( FREE_AFTER_KB / 1024 / 1024 ))
if [ -n "$removed" ]; then
  log "limpo: ${removed}· livres agora ${FREE_AFTER_GB}G"
else
  log "nada removido · livres agora ${FREE_AFTER_GB}G"
fi
