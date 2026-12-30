#!/usr/bin/env python3
"""Restaura/salva mtimes de fontes e pastas para o cache do Cargo no CI.

O checkout do GitHub dá mtime atual a todo arquivo e pasta; o Cargo então
recompila crates do workspace mesmo com o target restaurado do cache. O
manifesto guarda sha do blob + mtime_ns de cada arquivo rastreado e o mtime
das pastas que contêm esses arquivos. No build seguinte, os inalterados
recebem o mtime exato do build anterior; os alterados mantêm o mtime do
checkout e suas pastas sobem para o mtime atual (build scripts que observam
diretórios, como os do kelvin/mapsynth, continuam corretos).
"""

from __future__ import annotations

import os
import subprocess
import sys

MANIFEST = os.path.join("target", ".anima-build-files")
OLD_EPOCH = 946684800  # 2000-01-01 UTC: mais antigo que qualquer target
SKIP_DIRS = {".git", "target", "dist", "node_modules"}


def tracked_files() -> dict[str, str]:
    out = subprocess.check_output(["git", "ls-files", "-s", "-z"])
    files: dict[str, str] = {}
    for raw in out.split(b"\0"):
        if not raw:
            continue
        meta, path = raw.split(b"\t", 1)
        files[path.decode()] = meta.split()[1].decode()
    return files


def save() -> None:
    files = tracked_files()
    dirs: set[str] = set()
    rows: list[tuple[str, int, str]] = []
    for p, sha in files.items():
        if not os.path.exists(p):
            continue
        try:
            mt = os.stat(p).st_mtime_ns
        except OSError:
            continue
        rows.append((sha, mt, p))
        d = os.path.dirname(p)
        while d and d != ".":
            dirs.add(d)
            d = os.path.dirname(d)
    os.makedirs("target", exist_ok=True)
    with open(MANIFEST, "w", encoding="utf-8") as f:
        for sha, mt, p in rows:
            f.write(f"F\t{sha}\t{mt}\t{p}\n")
        for d in sorted(dirs):
            if os.path.isdir(d):
                f.write(f"D\t{os.stat(d).st_mtime_ns}\t{d}\n")
    print(f"manifesto salvo: {len(rows)} arquivo(s), {len(dirs)} pasta(s)")


def restore() -> None:
    current = tracked_files()
    old_files: dict[str, tuple[str, int | None]] = {}
    old_dirs: dict[str, int] = {}
    if os.path.exists(MANIFEST):
        with open(MANIFEST, encoding="utf-8", errors="ignore") as f:
            for line in f:
                parts = line.rstrip("\n").split("\t")
                if len(parts) == 3 and parts[0] == "D":
                    try:
                        old_dirs[parts[2]] = int(parts[1])
                    except ValueError:
                        pass
                elif len(parts) == 4 and parts[0] == "F":
                    try:
                        old_files[parts[3]] = (parts[1], int(parts[2]))
                    except ValueError:
                        pass
                elif len(parts) == 3:
                    try:
                        old_files[parts[2]] = (parts[0], int(parts[1]))
                    except ValueError:
                        pass
                elif len(parts) >= 2 and " " in parts[0]:
                    fields = parts[0].split()
                    if len(fields) >= 2:
                        old_files[parts[1]] = (fields[1], None)

    has_mtimes = any(mt is not None for _, mt in old_files.values())
    if not has_mtimes:
        # Cache antigo sem mtime por arquivo: timestamps determinísticos.
        for p in current:
            if os.path.exists(p):
                try:
                    os.utime(p, (OLD_EPOCH, OLD_EPOCH))
                except OSError:
                    pass
        try:
            prev = subprocess.check_output(
                ["git", "rev-parse", "HEAD^"], stderr=subprocess.DEVNULL
            ).decode().strip()
            diff = subprocess.check_output(
                ["git", "diff", "--name-only", "-z", prev, "HEAD"]
            ).split(b"\0")
            for raw in diff:
                if raw:
                    p = raw.decode()
                    if os.path.exists(p):
                        os.utime(p, None)
            print(f"mtimes ajustados pelo commit anterior {prev[:12]}")
        except Exception:
            print("sem manifesto de mtimes; mantendo mtimes atuais")
        _reset_dirs(old_dirs, [])
        return

    changed: list[str] = []
    restored = 0
    for p, (sha, mt) in old_files.items():
        exists = os.path.exists(p)
        same = current.get(p) == sha and exists
        if same and mt is not None:
            try:
                os.utime(p, ns=(mt, mt))
                restored += 1
            except OSError:
                pass
        elif exists:
            changed.append(p)
    for p in current:
        if p not in old_files and os.path.exists(p):
            changed.append(p)

    _reset_dirs(old_dirs, changed)
    print(
        f"mtimes restaurados: {restored} arquivo(s) inalterado(s), "
        f"{len(old_dirs)} pasta(s); {len(changed)} alterado(s)"
    )


def _walk_dirs() -> list[str]:
    found: list[str] = []
    for base, dirs, _ in os.walk("."):
        dirs[:] = [
            d
            for d in dirs
            if d not in SKIP_DIRS and not d.startswith(".")
        ]
        for d in dirs:
            found.append(os.path.normpath(os.path.join(base, d)))
    return found


def _reset_dirs(old_dirs: dict[str, int], changed: list[str]) -> None:
    # Pastas antigas (< target) não disparam rerun-if-changed; as pastas dos
    # arquivos alterados sobem para agora.
    for d in _walk_dirs():
        try:
            os.utime(d, (OLD_EPOCH, OLD_EPOCH))
        except OSError:
            pass
    for d, mt in old_dirs.items():
        if os.path.isdir(d):
            try:
                os.utime(d, ns=(mt, mt))
            except OSError:
                pass
    for p in changed:
        d = os.path.dirname(p)
        while d and d != ".":
            if os.path.isdir(d):
                try:
                    os.utime(d, None)
                except OSError:
                    pass
            d = os.path.dirname(d)


if __name__ == "__main__":
    action = sys.argv[1] if len(sys.argv) > 1 else ""
    if action == "save":
        save()
    elif action == "restore":
        restore()
    else:
        print("uso: ci-mtimes.py restore|save", file=sys.stderr)
        sys.exit(2)
