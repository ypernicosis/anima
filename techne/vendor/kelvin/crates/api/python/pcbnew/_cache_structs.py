from ._data_structs import _ObjectField, _Plain
from ._geometry import BOX2I, EDA_ANGLE, VECTOR2I
from ._shape import SHAPE_POLY_SET
from ._structs import _bool, _int, _text


def _size_t(owner, field):
    def convert(value):
        if not isinstance(value, int):
            raise TypeError(f"in method '{owner}_{field}_set', argument 2 of type 'std::size_t'")
        if not 0 <= value < 2**64:
            raise OverflowError(f"in method '{owner}_{field}_set', argument 2 of type 'std::size_t'")
        return int(value)

    return convert


class _ItemPointer:
    def __init__(self, owner, field, type_text):
        self._owner = owner
        self._field = field
        self._type_text = type_text

    def __set_name__(self, owner, name):
        self._slot = "_" + name

    def __get__(self, instance, owner=None):
        if instance is None:
            return self
        return instance.__dict__.get(self._slot)

    def __set__(self, instance, value):
        from ._items import BOARD_ITEM

        if value is not None and not isinstance(value, BOARD_ITEM):
            raise TypeError(f"in method '{self._owner}_{self._field}_set', argument 2 of type '{self._type_text}'")
        instance.__dict__[self._slot] = value


class _OptionalInt:
    def __init__(self, owner, field):
        self._message = f"in method '{owner}_{field}_set', argument 2 of type 'std::optional< int >'"

    def __set_name__(self, owner, name):
        self._slot = "_" + name

    def __get__(self, instance, owner=None):
        if instance is None:
            return self
        return instance.__dict__.get(self._slot)

    def __set__(self, instance, value):
        if value is not None:
            if not isinstance(value, int):
                raise TypeError("Need an int or None")
            if not -(2**31) <= value < 2**31:
                raise SystemError(f"<built-in function {self._message}> returned a result with an exception set")
            value = int(value)
        instance.__dict__[self._slot] = value


class _CacheKey(_Plain):
    _key_fields = ()

    def _key(self):
        return tuple(getattr(self, name) for name in self._key_fields)

    def __eq__(self, other):
        if type(other) is not type(self):
            return NotImplemented
        return all(left is right or left == right for left, right in zip(self._key(), other._key()))

    def __ne__(self, other):
        result = self.__eq__(other)
        return result if result is NotImplemented else not result

    __hash__ = None


class PTR_LAYER_CACHE_KEY(_CacheKey):
    _converters = {"Layer": _int("PTR_LAYER_CACHE_KEY", "Layer", "PCB_LAYER_ID")}
    _defaults = {"Layer": 0}
    _key_fields = ("A", "Layer")
    A = _ItemPointer("PTR_LAYER_CACHE_KEY", "A", "BOARD_ITEM *")


class PTR_PTR_CACHE_KEY(_CacheKey):
    _key_fields = ("A", "B")
    A = _ItemPointer("PTR_PTR_CACHE_KEY", "A", "BOARD_ITEM *")
    B = _ItemPointer("PTR_PTR_CACHE_KEY", "B", "BOARD_ITEM *")


class PTR_PTR_LAYER_CACHE_KEY(_CacheKey):
    _converters = {"Layer": _int("PTR_PTR_LAYER_CACHE_KEY", "Layer", "PCB_LAYER_ID")}
    _defaults = {"Layer": 0}
    _key_fields = ("A", "B", "Layer")
    A = _ItemPointer("PTR_PTR_LAYER_CACHE_KEY", "A", "BOARD_ITEM *")
    B = _ItemPointer("PTR_PTR_LAYER_CACHE_KEY", "B", "BOARD_ITEM *")


class ITEM_FIELD_CACHE_KEY(_CacheKey):
    _converters = {"FieldHash": _size_t("ITEM_FIELD_CACHE_KEY", "FieldHash")}
    _defaults = {"FieldHash": 0}
    _key_fields = ("A", "FieldHash")
    A = _ItemPointer("ITEM_FIELD_CACHE_KEY", "A", "BOARD_ITEM const *")


class ITEM_SELECTOR_LAYER_CACHE_KEY(_CacheKey):
    _converters = {
        "Selector": _text,
        "Constraint": _int("ITEM_SELECTOR_LAYER_CACHE_KEY", "Constraint"),
        "Layer": _int("ITEM_SELECTOR_LAYER_CACHE_KEY", "Layer", "PCB_LAYER_ID"),
    }
    _defaults = {"Selector": "", "Constraint": 0, "Layer": 0}
    _key_fields = ("A", "Selector", "Constraint", "Layer")
    A = _ItemPointer("ITEM_SELECTOR_LAYER_CACHE_KEY", "A", "BOARD_ITEM const *")


class FOOTPRINT_GEOMETRY_CACHE_DATA(_Plain):
    _converters = {
        "bounding_box_timestamp": _int("FOOTPRINT_GEOMETRY_CACHE_DATA", "bounding_box_timestamp"),
        "hull_timestamp": _int("FOOTPRINT_GEOMETRY_CACHE_DATA", "hull_timestamp"),
        "text_excluded_bbox_timestamp": _int("FOOTPRINT_GEOMETRY_CACHE_DATA", "text_excluded_bbox_timestamp"),
    }
    _defaults = {"bounding_box_timestamp": 0, "hull_timestamp": 0, "text_excluded_bbox_timestamp": 0}
    bounding_box = _ObjectField("FOOTPRINT_GEOMETRY_CACHE_DATA", "bounding_box", BOX2I, BOX2I, "BOX2I *")
    hull = _ObjectField("FOOTPRINT_GEOMETRY_CACHE_DATA", "hull", SHAPE_POLY_SET, SHAPE_POLY_SET, "SHAPE_POLY_SET *")
    text_excluded_bbox = _ObjectField("FOOTPRINT_GEOMETRY_CACHE_DATA", "text_excluded_bbox", BOX2I, BOX2I, "BOX2I *")
    __hash__ = object.__hash__


_HOLE_INTS = (
    "m_BackPostMachining",
    "m_BackPostMachiningAngle",
    "m_BackPostMachiningDepth",
    "m_BackPostMachiningSize",
    "m_FrontPostMachining",
    "m_FrontPostMachiningAngle",
    "m_FrontPostMachiningDepth",
    "m_FrontPostMachiningSize",
    "m_HoleAttribute",
    "m_Hole_Diameter",
    "m_Hole_Shape",
    "m_Hole_Top_Layer",
    "m_Tool_Reference",
)
_HOLE_LAYERS = ("m_Hole_Top_Layer", "m_Hole_Bottom_Layer", "m_DrillStart", "m_DrillEnd")
_HOLE_BOOLS = (
    "m_Hole_Bot_Covered",
    "m_Hole_Bot_Plugged",
    "m_Hole_Bot_Tented",
    "m_Hole_Capped",
    "m_Hole_Filled",
    "m_Hole_NotPlated",
    "m_Hole_Top_Covered",
    "m_Hole_Top_Plugged",
    "m_Hole_Top_Tented",
    "m_IsBackdrill",
)


class HOLE_INFO(_Plain):
    _converters = {
        **{name: _int("HOLE_INFO", name) for name in _HOLE_INTS},
        **{name: _int("HOLE_INFO", name, "PCB_LAYER_ID") for name in ("m_Hole_Bottom_Layer", "m_DrillStart", "m_DrillEnd")},
        **{name: _bool("HOLE_INFO", name) for name in _HOLE_BOOLS},
    }
    _defaults = {
        **{name: 0 for name in _HOLE_INTS},
        "m_Hole_Bottom_Layer": 2,
        "m_DrillStart": -1,
        "m_DrillEnd": -1,
        **{name: False for name in _HOLE_BOOLS},
    }
    m_Hole_Orient = _ObjectField("HOLE_INFO", "m_Hole_Orient", lambda: EDA_ANGLE(0), EDA_ANGLE, "EDA_ANGLE *")
    m_Hole_Pos = _ObjectField("HOLE_INFO", "m_Hole_Pos", lambda: VECTOR2I(0, 0), VECTOR2I, "VECTOR2I *")
    m_Hole_Size = _ObjectField("HOLE_INFO", "m_Hole_Size", lambda: VECTOR2I(0, 0), VECTOR2I, "VECTOR2I *")
    m_ItemParent = _ItemPointer("HOLE_INFO", "m_ItemParent", "BOARD_ITEM *")
    m_StubLength = _OptionalInt("HOLE_INFO", "m_StubLength")
    __hash__ = object.__hash__
