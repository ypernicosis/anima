import os
import shutil
import sys
import time

import pcbnew

SOURCE_ROOT = sys.argv[1]
WORK_ROOT = sys.argv[2]
SES_DIR = sys.argv[3]
OUT_DIR = sys.argv[4]

os.makedirs(WORK_ROOT, exist_ok=True)
os.makedirs(OUT_DIR, exist_ok=True)

for relative in sys.argv[5:]:
    board_path = os.path.join(SOURCE_ROOT, relative)
    stem = relative.replace("/", "__")[: -len(".kicad_pcb")].replace(" ", "_")
    out_path = os.path.join(OUT_DIR, stem + ".kicad_pcb")
    if os.path.exists(out_path):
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
        imported = pcbnew.ImportSpecctraSES(board, os.path.join(SES_DIR, stem + ".ses"))
        saved = pcbnew.SaveBoard(out_path, board, True)
        print("%s imported=%s saved=%s %.1fs" % (stem, imported, saved, time.time() - started), flush=True)
    except Exception as error:
        print("%s FAILED %s" % (stem, error), flush=True)
