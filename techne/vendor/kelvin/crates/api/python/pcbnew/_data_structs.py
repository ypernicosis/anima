import copy

from ._geometry import BOX2I, EDA_ANGLE, VECTOR2I
from ._lset import LSET
from ._shape import SHAPE_POLY_SET
from ._structs import SwigPyObject, _bool, _int, _Struct, _text
from ._vector import base_seqVect, intVector

_SIZE_MAX = 2**64 - 1


def _size_t(owner, field):
    def convert(value):
        if isinstance(value, bool) or not isinstance(value, int):
            raise TypeError(f"in method '{owner}_{field}_set', argument 2 of type 'std::size_t'")
        if not 0 <= value <= _SIZE_MAX:
            raise OverflowError(f"in method '{owner}_{field}_set', argument 2 of type 'std::size_t'")
        return int(value)

    return convert


class _ObjectField:
    def __init__(self, owner, field, factory, kind, type_text):
        self._owner = owner
        self._field = field
        self._factory = factory
        self._kind = kind
        self._type_text = type_text

    def __set_name__(self, owner, name):
        self._slot = "_" + name

    def __get__(self, instance, owner=None):
        if instance is None:
            return self
        if self._slot not in instance.__dict__:
            instance.__dict__[self._slot] = self._factory()
        return instance.__dict__[self._slot]

    def __set__(self, instance, value):
        if not isinstance(value, self._kind) or (self._kind is VECTOR2I and type(value) is not VECTOR2I):
            raise TypeError(f"in method '{self._owner}_{self._field}_set', argument 2 of type '{self._type_text}'")
        instance.__dict__[self._slot] = self._copy(value)

    def _copy(self, value):
        if isinstance(value, VECTOR2I):
            return VECTOR2I(value.x, value.y)
        if isinstance(value, (BOX2I, EDA_ANGLE, SHAPE_POLY_SET)):
            return copy.deepcopy(value)
        if isinstance(value, LSET):
            return LSET(value)
        if isinstance(value, (intVector, base_seqVect)):
            return type(value)(list(value))
        return value


class _OpaqueField:
    def __init__(self, type_name):
        self._type_name = type_name

    def __set_name__(self, owner, name):
        self._name = name

    def __get__(self, instance, owner=None):
        if instance is None:
            return self
        return SwigPyObject(self._type_name)

    def __set__(self, instance, value):
        raise TypeError(f"in method '{type(instance).__name__}_{self._name}_set', argument 2 of type '{self._type_name}'")


class _Plain(_Struct):
    def __init__(self):
        for name, default in self._defaults.items():
            setattr(self, name, default)

    _defaults = {}

    def __repr__(self):
        return f"<pcbnew.{type(self).__name__}; proxy of <Swig Object of type '{type(self).__name__} *' at 0x{id(self):x}> >"


class ARC_MID(_Plain):
    center = _ObjectField("ARC_MID", "center", lambda: VECTOR2I(0, 0), VECTOR2I, "VECTOR2I *")
    end = _ObjectField("ARC_MID", "end", lambda: VECTOR2I(0, 0), VECTOR2I, "VECTOR2I *")
    mid = _ObjectField("ARC_MID", "mid", lambda: VECTOR2I(0, 0), VECTOR2I, "VECTOR2I *")
    start = _ObjectField("ARC_MID", "start", lambda: VECTOR2I(0, 0), VECTOR2I, "VECTOR2I *")


class CLIPPER_Z_VALUE(_Plain):
    m_FirstArcIdx = _OpaqueField("ssize_t")
    m_SecondArcIdx = _OpaqueField("ssize_t")


class ISOLATED_ISLANDS(_Plain):
    m_IsolatedOutlines = _ObjectField("ISOLATED_ISLANDS", "m_IsolatedOutlines", intVector, intVector, "std::vector< int,std::allocator< int > > *")
    m_SingleConnectionOutlines = _ObjectField("ISOLATED_ISLANDS", "m_SingleConnectionOutlines", intVector, intVector, "std::vector< int,std::allocator< int > > *")


class ZONE_LAYER_PROPERTIES(_Plain):
    hatching_offset = _OpaqueField("std::optional< VECTOR2I > *")

    def __eq__(self, other):
        return isinstance(other, ZONE_LAYER_PROPERTIES)

    def __ne__(self, other):
        return not isinstance(other, ZONE_LAYER_PROPERTIES)

    __hash__ = object.__hash__


class LAYERS_CHECKED(_Plain):
    _converters = {"has_error": _bool("LAYERS_CHECKED", "has_error")}
    layers = _ObjectField("LAYERS_CHECKED", "layers", LSET, LSET, "LSET *")
    _defaults = {"has_error": False}
    _prototypes = "Additional information:\nWrong number or type of arguments for overloaded function 'new_LAYERS_CHECKED'.\n  Possible C/C++ prototypes are:\n    LAYERS_CHECKED::LAYERS_CHECKED()\n    LAYERS_CHECKED::LAYERS_CHECKED(PCB_LAYER_ID)\n"

    def __init__(self, *arguments):
        if len(arguments) > 1:
            raise TypeError(f"new_LAYERS_CHECKED expected at most 1 arguments, got {len(arguments)}\n" + self._prototypes)
        if arguments and (isinstance(arguments[0], bool) or not isinstance(arguments[0], int)):
            raise TypeError("in method 'new_LAYERS_CHECKED', argument 1 of type 'PCB_LAYER_ID'\n" + self._prototypes)
        super().__init__()
        if arguments:
            self.layers.AddLayer(arguments[0])


class FP_UNIT_INFO(_Plain):
    _converters = {"m_unitName": _text}
    m_pins = _OpaqueField("std::vector< wxString,std::allocator< wxString > > *")
    _defaults = {"m_unitName": ""}


class EDA_SHAPE_HATCH_CACHE_DATA(_Plain):
    hatchLines = _OpaqueField("std::vector< SEG,std::allocator< SEG > > *")
    hatching = _ObjectField("EDA_SHAPE_HATCH_CACHE_DATA", "hatching", SHAPE_POLY_SET, SHAPE_POLY_SET, "SHAPE_POLY_SET *")


class JOBFILE_PARAMS(_Plain):
    m_LayerId = _ObjectField("JOBFILE_PARAMS", "m_LayerId", base_seqVect, base_seqVect, "std::vector< enum PCB_LAYER_ID,std::allocator< enum PCB_LAYER_ID > > *")

    @property
    def m_GerberFileList(self):
        return []

    @m_GerberFileList.setter
    def m_GerberFileList(self, value):
        raise TypeError("in method 'JOBFILE_PARAMS_m_GerberFileList_set', argument 2 of type 'wxArrayString'")


class RN_DYNAMIC_LINE(_Plain):
    _converters = {"netCode": _int("RN_DYNAMIC_LINE", "netCode")}
    a = _ObjectField("RN_DYNAMIC_LINE", "a", lambda: VECTOR2I(0, 0), VECTOR2I, "VECTOR2I *")
    b = _ObjectField("RN_DYNAMIC_LINE", "b", lambda: VECTOR2I(0, 0), VECTOR2I, "VECTOR2I *")
    _defaults = {"netCode": 0}


class FOOTPRINT_COURTYARD_CACHE_DATA(_Plain):
    back = _ObjectField("FOOTPRINT_COURTYARD_CACHE_DATA", "back", SHAPE_POLY_SET, SHAPE_POLY_SET, "SHAPE_POLY_SET *")
    front = _ObjectField("FOOTPRINT_COURTYARD_CACHE_DATA", "front", SHAPE_POLY_SET, SHAPE_POLY_SET, "SHAPE_POLY_SET *")
    back_hash = _OpaqueField("MD5_HASH *")
    front_hash = _OpaqueField("MD5_HASH *")


_D356_INTS = ("access", "drill", "end_layer", "rotation", "soldermask", "start_layer", "x_location", "x_size", "y_location", "y_size")
_D356_BOOLS = ("hole", "mechanical", "midpoint", "smd")
_D356_STRINGS = ("netname", "pin", "refdes")


class D356_RECORD(_Plain):
    _converters = {
        **{name: _int("D356_RECORD", name) for name in _D356_INTS},
        **{name: _bool("D356_RECORD", name) for name in _D356_BOOLS},
        **{name: _text for name in _D356_STRINGS},
    }
    _defaults = {**{name: 0 for name in _D356_INTS}, **{name: False for name in _D356_BOOLS}, **{name: "" for name in _D356_STRINGS}}
