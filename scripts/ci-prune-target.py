#!/usr/bin/env python3
"""Remove incremental compilation de crates de terceiros antes do cache.

As sessões incrementais do Cargo ocupam vários GB no target, mas só os crates
do próprio workspace precisam delas: dependências de terceiros não mudam
entre releases. Os rlibs/fingerprints continuam no cache normalmente.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess


def workspace_names(path: str) -> set[str]:
    try:
        out = subprocess.check_output(
            ["cargo", "metadata", "--no-deps", "--format-version", "1"],
            cwd=path,
            stderr=subprocess.DEVNULL,
        )
    except (OSError, subprocess.CalledProcessError):
        return set()
    data = json.loads(out)
    names: set[str] = set()
    for pkg in data.get("packages", []):
        name = pkg.get("name", "")
        if name:
            names.add(name)
            names.add(name.replace("-", "_"))
    return names


def main() -> None:
    keep: set[str] = set()
    for ws in (".", "ateliet", "techne"):
        if os.path.isdir(ws):
            keep |= workspace_names(ws)
    kept = removed = 0
    for ws in (".", "ateliet", "techne"):
        target = os.path.join(os.getcwd(), ws, "target")
        if not os.path.isdir(target):
            continue
        for base, dirs, _ in os.walk(target):
            if os.path.basename(base) != "incremental":
                continue
            for entry in list(dirs):
                full = os.path.join(base, entry)
                crate = entry.rsplit("-", 1)[0]
                if crate in keep:
                    kept += 1
                else:
                    shutil.rmtree(full, ignore_errors=True)
                    removed += 1
            dirs[:] = []
    print(f"incremental: {kept} do workspace mantidos, {removed} de terceiros removidos")


if __name__ == "__main__":
    main()
