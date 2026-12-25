from . import _constants as C
from ._structs import SwigPyObject

_START = C.GAL_LAYER_ID_START
_COUNT = C.GAL_LAYER_ID_END - C.GAL_LAYER_ID_START
_SEQ_TYPE = "std::vector< enum GAL_LAYER_ID,std::allocator< enum GAL_LAYER_ID > > *"
_PROTOTYPES = (
    "Additional information:\nWrong number or type of arguments for overloaded function 'GAL_SET_set'.\n"
    "  Possible C/C++ prototypes are:\n    GAL_SET::set()\n    GAL_SET::set(int,bool)\n    GAL_SET::set(int)\n"
    "    GAL_SET::set(GAL_LAYER_ID,bool)\n    GAL_SET::set(GAL_LAYER_ID)\n"
)
_DEFAULT_VISIBLE = (
    C.LAYER_VIAS,
    C.LAYER_VIA_MICROVIA,
    C.LAYER_VIA_BLIND,
    C.LAYER_VIA_BURIED,
    C.LAYER_VIA_THROUGH,
    C.LAYER_ANCHOR,
    C.LAYER_RATSNEST,
    C.LAYER_GRID,
    C.LAYER_GRID_AXES,
    C.LAYER_FOOTPRINTS_FR,
    C.LAYER_FOOTPRINTS_BK,
    C.LAYER_FP_TEXT,
    C.LAYER_FP_VALUES,
    C.LAYER_FP_REFERENCES,
    C.LAYER_TRACKS,
    C.LAYER_PAD_PLATEDHOLES,
    C.LAYER_NON_PLATEDHOLES,
    C.LAYER_PAD_HOLEWALLS,
    C.LAYER_VIA_HOLES,
    C.LAYER_VIA_HOLEWALLS,
    C.LAYER_DRC_ERROR,
    C.LAYER_DRC_WARNING,
    C.LAYER_DRC_SHAPES,
    C.LAYER_DRAWINGSHEET,
    C.LAYER_GP_OVERLAY,
    C.LAYER_SELECT_OVERLAY,
    C.LAYER_PCB_BACKGROUND,
    C.LAYER_CURSOR,
    C.LAYER_AUX_ITEMS,
    C.LAYER_DRAW_BITMAPS,
    C.LAYER_PADS,
    C.LAYER_ZONES,
    C.LAYER_FILLED_SHAPES,
    C.LAYER_LOCKED_ITEM_SHADOW,
    C.LAYER_CONFLICTS_SHADOW,
    C.LAYER_POINTS,
)


def _integer(value, method, position):
    if not isinstance(value, int):
        raise TypeError(f"in method 'GAL_SET_{method}', argument {position} of type 'GAL_LAYER_ID'" + (_PROTOTYPES if method == "set" else ""))
    return int(value)


def _position(value):
    if not 0 <= value < _COUNT:
        raise IndexError("bitset::test: __position out of range")
    return value


class GAL_SET:
    thisown = True

    def __init__(self, *arguments):
        if len(arguments) > 1 or (arguments and not isinstance(arguments[0], GAL_SET)):
            raise TypeError("in method 'new_GAL_SET', argument 1 of type 'GAL_SET const &'")
        self._bits = set(arguments[0]._bits) if arguments else set()

    def set(self, *arguments):
        if len(arguments) > 2:
            raise TypeError(f"GAL_SET_set expected at most 3 arguments, got {len(arguments) + 1}\n" + _PROTOTYPES)
        if not arguments:
            self._bits.update(range(_COUNT))
        else:
            value = True
            if len(arguments) == 2:
                if not isinstance(arguments[1], bool):
                    raise TypeError("in method 'GAL_SET_set', argument 3 of type 'bool'\n" + _PROTOTYPES)
                value = arguments[1]
            position = _integer(arguments[0], "set", 2)
            if len(arguments) == 2:
                position -= _START
            position = _position(position)
            if value:
                self._bits.add(position)
            else:
                self._bits.discard(position)
        alias = GAL_SET()
        alias._bits = self._bits
        return alias

    def Contains(self, aPos):
        return _position(_integer(aPos, "Contains", 2) - _START) in self._bits

    def Seq(self):
        return SwigPyObject(_SEQ_TYPE)

    @staticmethod
    def DefaultVisible():
        visible = GAL_SET()
        for layer in _DEFAULT_VISIBLE:
            visible._bits.add(layer - _START)
        return visible

    def __repr__(self):
        return f"<pcbnew.GAL_SET; proxy of <Swig Object of type 'GAL_SET *' at 0x{id(self):x}> >"


class PLOT_PARAMS:
    thisown = True

    def GetDXFPlotMode(self):
        return 1

    def GetTextMode(self):
        return C.PLOT_TEXT_MODE_DEFAULT

    def __repr__(self):
        return f"<pcbnew.PLOT_PARAMS; proxy of <Swig Object of type 'PLOT_PARAMS *' at 0x{id(self):x}> >"
