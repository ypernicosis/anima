import math

from . import _constants as C
from ._geometry import EDA_ANGLE, VECTOR2I, KiROUND
from ._seg import SEG

INT_MAX = (1 << 31) - 1
INT_MIN = -(1 << 31)


def check_int(value, owner, position):
    if isinstance(value, bool):
        value = int(value)
    if not isinstance(value, int):
        raise TypeError(f"in method '{owner}', argument {position} of type 'int'")
    if not INT_MIN <= value <= INT_MAX:
        raise OverflowError(f"in method '{owner}', argument {position} of type 'int'")
    return value


def check_bool(value, owner, position):
    if not isinstance(value, bool):
        raise TypeError(f"in method '{owner}', argument {position} of type 'bool'")
    return value


def check_vector(value, owner, position):
    if not isinstance(value, VECTOR2I):
        raise TypeError(f"in method '{owner}', argument {position} of type 'VECTOR2I const &'")
    return VECTOR2I(value.x, value.y)


def check_angle(value, owner, position):
    if not isinstance(value, EDA_ANGLE):
        raise TypeError(f"in method '{owner}', argument {position} of type 'EDA_ANGLE const &'")
    return value


def truncating_division(numerator, denominator):
    quotient = abs(numerator) // abs(denominator)
    return quotient if (numerator < 0) == (denominator < 0) else -quotient


def rotate_point(point, center, angle):
    angle = EDA_ANGLE(angle).Normalize()
    x, y = point.x - center.x, point.y - center.y
    degrees = angle.AsDegrees()
    if degrees == 0.0:
        rotated = (x, y)
    elif degrees == 90.0:
        rotated = (y, -x)
    elif degrees == 180.0:
        rotated = (-x, -y)
    elif degrees == 270.0:
        rotated = (-y, x)
    else:
        sinus, cosinus = angle.Sin(), angle.Cos()
        rotated = (KiROUND(y * sinus + x * cosinus), KiROUND(y * cosinus - x * sinus))
    return VECTOR2I(rotated[0] + center.x, rotated[1] + center.y)


class SHAPE_BASE:
    thisown = True

    def __init__(self, aType):
        self._kind = check_int(aType, "new_SHAPE_BASE", 1)

    def __repr__(self):
        name = type(self).__name__
        return f"<pcbnew.{name}; proxy of <Swig Object of type 'std::shared_ptr< {name} > *' at 0x{id(self):x}> >"

    def Type(self):
        return self._kind

    def TypeName(self):
        from ._functions import SHAPE_TYPE_asString

        return SHAPE_TYPE_asString(self._kind)

    def HasIndexableSubshapes(self):
        return False

    def GetIndexableSubshapeCount(self):
        return 0

    def GetIndexableSubshapes(self, aSubshapes):
        raise TypeError("in method 'SHAPE_BASE_GetIndexableSubshapes', argument 2 of type 'std::vector< SHAPE const *,std::allocator< SHAPE const * > > &'")


class SHAPE(SHAPE_BASE):
    MIN_PRECISION_IU = 4
    _kind = C.SH_NULL
    _collide_forms = ("point", "shape", "seg", "mtv")

    def __init__(self, *arguments):
        raise AttributeError("No constructor defined - class is abstract")

    def Cast(self):
        return self

    def Clone(self):
        raise NotImplementedError("SHAPE.Clone is not ported for this shape type")

    def BBox(self, aClearance=0):
        raise NotImplementedError("SHAPE.BBox is not ported for this shape type")

    def Move(self, aVector):
        raise NotImplementedError("SHAPE.Move is not ported for this shape type")

    def Rotate(self, aAngle, aCenter=None):
        raise NotImplementedError("SHAPE.Rotate is not ported for this shape type")

    def IsSolid(self):
        raise NotImplementedError("SHAPE.IsSolid is not ported for this shape type")

    def TransformToPolygon(self, aBuffer, aError, aErrorLoc):
        raise NotImplementedError("SHAPE.TransformToPolygon is not ported for this shape type")

    def IsNull(self):
        return self._kind == C.SH_NULL

    def GetStart(self):
        return VECTOR2I(0, 0)

    def GetEnd(self):
        return VECTOR2I(0, 0)

    def GetWidth(self):
        return 0

    def SetWidth(self, aWidth):
        check_int(aWidth, f"{type(self).__name__}_SetWidth", 2)

    def Centre(self):
        return self.BBox(0).GetCenter()

    def Format(self, aCplusPlus=True):
        check_bool(aCplusPlus, f"{type(self).__name__}_Format", 2)
        return f"shape {self._kind}"

    def Parse(self, aStream):
        raise TypeError("invalid null reference in method 'SHAPE_Parse', argument 2 of type 'std::stringstream &'")

    def Collide(self, *arguments):
        from . import _shape_ops

        return _shape_ops.collide_call(self, arguments)

    def GetClearance(self, aOther):
        from . import _shape_ops

        return _shape_ops.get_clearance(self, aOther)

    def NearestPoints(self, aOther, aPtThis, aPtOther):
        from . import _shape_ops

        return _shape_ops.nearest_points_call(self, aOther, aPtThis, aPtOther)

    def SquaredDistance(self, aP, aOutlineOnly=False):
        from . import _shape_ops

        check_bool(aOutlineOnly, f"{type(self).__name__}_SquaredDistance", 3)
        return _shape_ops.squared_distance(self, aP, aOutlineOnly)

    def Distance(self, aP):
        value = math.sqrt(float(self.SquaredDistance(aP, False)))
        return int(value) if INT_MIN <= value <= INT_MAX else INT_MIN

    def PointInside(self, aPt, aAccuracy=0, aUseBBoxCache=False):
        from . import _shape_ops

        check_bool(aUseBBoxCache, f"{type(self).__name__}_PointInside", 4)
        return _shape_ops.point_inside(self, aPt, aAccuracy, aUseBBoxCache)


_VIEW_NAMES = frozenset(name for cls in (SHAPE, SHAPE_BASE) for name in vars(cls) if not name.startswith("_")) | {"MIN_PRECISION_IU"}


class _ShapeView(SHAPE):
    def __init__(self, impl):
        object.__setattr__(self, "_impl", impl)

    def __getattribute__(self, name):
        if name in _VIEW_NAMES:
            return getattr(object.__getattribute__(self, "_impl"), name)
        return object.__getattribute__(self, name)

    def __repr__(self):
        return f"<pcbnew.SHAPE; proxy of <Swig Object of type 'std::shared_ptr< SHAPE > *' at 0x{id(self):x}> >"


_ShapeView.__name__ = "SHAPE"
_ShapeView.__qualname__ = "SHAPE"


def as_shape_view(impl):
    return _ShapeView(impl)


def seg_argument(value, owner, position):
    if not isinstance(value, SEG):
        raise TypeError(f"in method '{owner}', argument {position} of type 'SEG const &'")
    return value
