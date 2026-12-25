from . import _board, _containers, _items, _table, _shape, _shape_arc, _shape_simple

CAST_TARGETS = (
    "BOARD_ITEM", "FOOTPRINT", "PAD", "PCB_ARC", "PCB_BARCODE", "PCB_DIM_ALIGNED", "PCB_DIM_CENTER", "PCB_DIM_LEADER",
    "PCB_DIM_ORTHOGONAL", "PCB_DIM_RADIAL", "PCB_GROUP", "PCB_MARKER", "PCB_REFERENCE_IMAGE", "PCB_SHAPE", "PCB_TABLE",
    "PCB_TARGET", "PCB_TEXT", "PCB_TEXTBOX", "PCB_TRACK", "PCB_VIA", "ZONE",
)
SHAPE_TARGETS = ("SHAPE_ARC", "SHAPE_CIRCLE", "SHAPE_COMPOUND", "SHAPE_LINE_CHAIN", "SHAPE_POLY_SET", "SHAPE_RECT", "SHAPE_SEGMENT", "SHAPE_SIMPLE")


def _caster(cls):
    def cast(item):
        item = getattr(item, "_target", item)
        return item if cls is not None and isinstance(item, cls) else None

    return cast


for _name in CAST_TARGETS:
    globals()["Cast_to_" + _name] = _caster(getattr(_items, _name, None) or getattr(_containers, _name, None) or getattr(_table, _name, None))
globals()["Cast_to_BOARD"] = _caster(getattr(_board, "BOARD", None))
for _name in SHAPE_TARGETS:
    globals()["Cast_to_" + _name] = _caster(getattr(_shape, _name, None) or getattr(_shape_simple, _name, None) or getattr(_shape_arc, _name, None))
