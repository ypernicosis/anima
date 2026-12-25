import os
import shutil
import sys
import time

import pcbnew

SOURCE_ROOT = sys.argv[1]
WORK_ROOT = sys.argv[2]
OUT_DIR = sys.argv[3]

os.makedirs(WORK_ROOT, exist_ok=True)
os.makedirs(OUT_DIR, exist_ok=True)

boards = []
for directory, _, files in os.walk(SOURCE_ROOT):
    for name in files:
        if name.endswith(".kicad_pcb"):
            boards.append(os.path.join(directory, name))
boards.sort()

for board_path in boards:
    relative = os.path.relpath(board_path, SOURCE_ROOT).replace(os.sep, "/")
    if len(sys.argv) > 4 and relative not in sys.argv[4:]:
        continue
    stem = relative.replace("/", "__")[: -len(".kicad_pcb")].replace(" ", "_")
    dsn_path = os.path.join(OUT_DIR, stem + ".dsn")
    if os.path.exists(dsn_path):
        continue
    private = os.path.join(WORK_ROOT, stem)
    os.makedirs(private, exist_ok=True)
    source_dir = os.path.dirname(board_path)
    board_stem = os.path.basename(board_path)[: -len(".kicad_pcb")]
    for name in os.listdir(source_dir):
        source_file = os.path.join(source_dir, name)
        if os.environ.get("SPECCTRA_STEM_ONLY") and not name.startswith(board_stem + "."):
            continue
        if os.path.isfile(source_file):
            shutil.copy(source_file, os.path.join(private, name))
    started = time.time()
    try:
        board = pcbnew.LoadBoard(os.path.join(private, os.path.basename(board_path)))
        ok = pcbnew.ExportSpecctraDSN(board, dsn_path)
        print("%s ok=%s %.1fs" % (stem, ok, time.time() - started), flush=True)
    except Exception as error:
        print("%s FAILED %s" % (stem, error), flush=True)
