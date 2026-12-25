import math

from . import _constants as C
from ._geometry import BOX2I, EDA_ANGLE, VECTOR2I, KiROUND
from ._seg import SEG
from ._shape_base import SHAPE, as_shape_view, check_angle, check_bool, check_int, check_vector, rotate_point, truncating_division


def _own_vector(value):
    return VECTOR2I(value.x, value.y)


class SHAPE_RECT(SHAPE):
    _kind = C.SH_RECT
    _collide_forms = ("shape", "seg", "mtv")

    def __init__(self, *arguments):
        owner = "new_SHAPE_RECT"
        self._p0 = VECTOR2I(0, 0)
        self._w = 0
        self._h = 0
        self._radius = 0
        if len(arguments) == 0:
            return
        first = arguments[0]
        if len(arguments) == 1 and isinstance(first, BOX2I):
            self._p0 = first.GetPosition()
            self._w = first.GetWidth()
            self._h = first.GetHeight()
        elif len(arguments) == 1 and isinstance(first, SHAPE_RECT):
            self._p0 = _own_vector(first._p0)
            self._w, self._h, self._radius = first._w, first._h, first._radius
        elif len(arguments) == 4:
            values = [check_int(value, owner, position) for position, value in enumerate(arguments, 1)]
            self._p0 = VECTOR2I(values[0], values[1])
            self._w, self._h = values[2], values[3]
        elif len(arguments) == 3:
            self._p0 = check_vector(first, owner, 1)
            self._w = check_int(arguments[1], owner, 2)
            self._h = check_int(arguments[2], owner, 3)
        elif len(arguments) == 2:
            self._p0 = check_vector(first, owner, 1)
            far = check_vector(arguments[1], owner, 2)
            self._w = far.x - self._p0.x
            self._h = far.y - self._p0.y
        else:
            raise TypeError(f"Wrong number or type of arguments for overloaded function '{owner}'.")

    def Clone(self):
        return as_shape_view(SHAPE_RECT(self))

    def BBox(self, aClearance=0):
        clearance = check_int(aClearance, "SHAPE_RECT_BBox", 2)
        return BOX2I(VECTOR2I(self._p0.x - clearance, self._p0.y - clearance), VECTOR2I(self._w + 2 * clearance, self._h + 2 * clearance))

    def GetInflated(self, aOffset):
        offset = check_int(aOffset, "SHAPE_RECT_GetInflated", 2)
        inflated = SHAPE_RECT(VECTOR2I(self._p0.x - offset, self._p0.y - offset), self._w + 2 * offset, self._h + 2 * offset)
        inflated.SetRadius(self._radius + offset)
        return inflated

    def Diagonal(self):
        return VECTOR2I(self._w, self._h).EuclideanNorm()

    def MajorDimension(self):
        return max(self._w, self._h)

    def MinorDimension(self):
        return min(self._w, self._h)

    def GetPosition(self):
        return _own_vector(self._p0)

    def GetSize(self):
        return VECTOR2I(self._w, self._h)

    def GetWidth(self):
        return self._w

    def GetHeight(self):
        return self._h

    def GetRadius(self):
        return self._radius

    def SetRadius(self, aRadius):
        self._radius = check_int(aRadius, "SHAPE_RECT_SetRadius", 2)

    def Move(self, aVector):
        vector = check_vector(aVector, "SHAPE_RECT_Move", 2)
        self._p0 = VECTOR2I(self._p0.x + vector.x, self._p0.y + vector.y)

    def Rotate(self, aAngle, aCenter=None):
        angle = check_angle(aAngle, "SHAPE_RECT_Rotate", 2)
        center = VECTOR2I(0, 0) if aCenter is None else check_vector(aCenter, "SHAPE_RECT_Rotate", 3)
        c1 = rotate_point(self._p0, center, angle)
        c2 = rotate_point(VECTOR2I(self._p0.x + self._w, self._p0.y + self._h), center, angle)
        self._p0 = VECTOR2I(min(c1.x, c2.x), min(c1.y, c2.y))
        self._w = abs(c2.x - c1.x)
        self._h = abs(c2.y - c1.y)

    def IsSolid(self):
        return True

    def Outline(self):
        from ._shape_ops import rect_outline

        return rect_outline(self)

    def Format(self, aCplusPlus=True):
        check_bool(aCplusPlus, "SHAPE_RECT_Format", 2)
        return f"SHAPE_RECT( {self._p0.x}, {self._p0.y}, {self._w}, {self._h}, {self._radius});"

    def TransformToPolygon(self, aBuffer, aError, aErrorLoc):
        from ._shape_engine import engine_transform_to_polygon

        engine_transform_to_polygon(self, aBuffer, aError, aErrorLoc)

    def Normalize(self):
        if self._w < 0:
            self._w = -self._w
            self._p0 = VECTOR2I(self._p0.x - self._w, self._p0.y)
        if self._h < 0:
            self._h = -self._h
            self._p0 = VECTOR2I(self._p0.x, self._p0.y - self._h)


class SHAPE_CIRCLE(SHAPE):
    _kind = C.SH_CIRCLE
    _collide_forms = ("seg",)

    def __init__(self, *arguments):
        owner = "new_SHAPE_CIRCLE"
        self._center = VECTOR2I(0, 0)
        self._radius = 0
        if len(arguments) == 0:
            return
        if len(arguments) == 1 and isinstance(arguments[0], SHAPE_CIRCLE):
            self._center = _own_vector(arguments[0]._center)
            self._radius = arguments[0]._radius
        elif len(arguments) == 2:
            self._center = check_vector(arguments[0], owner, 1)
            self._radius = check_int(arguments[1], owner, 2)
        else:
            raise TypeError(f"Wrong number or type of arguments for overloaded function '{owner}'.")

    def Clone(self):
        return as_shape_view(SHAPE_CIRCLE(self))

    def BBox(self, aClearance=0):
        clearance = check_int(aClearance, "SHAPE_CIRCLE_BBox", 2)
        extent = self._radius + clearance
        return BOX2I(VECTOR2I(self._center.x - extent, self._center.y - extent), VECTOR2I(2 * extent, 2 * extent))

    def SetRadius(self, aRadius):
        self._radius = check_int(aRadius, "SHAPE_CIRCLE_SetRadius", 2)

    def SetCenter(self, aCenter):
        self._center = check_vector(aCenter, "SHAPE_CIRCLE_SetCenter", 2)

    def GetRadius(self):
        return self._radius

    def GetCenter(self):
        return _own_vector(self._center)

    def GetCircle(self):
        from ._structs import SwigPyObject

        return SwigPyObject("CIRCLE *")

    def Move(self, aVector):
        vector = check_vector(aVector, "SHAPE_CIRCLE_Move", 2)
        self._center = VECTOR2I(self._center.x + vector.x, self._center.y + vector.y)

    def Rotate(self, aAngle, aCenter=None):
        angle = check_angle(aAngle, "SHAPE_CIRCLE_Rotate", 2)
        center = VECTOR2I(0, 0) if aCenter is None else check_vector(aCenter, "SHAPE_CIRCLE_Rotate", 3)
        self._center = rotate_point(self._center, center, angle)

    def IsSolid(self):
        return True

    def Format(self, aCplusPlus=True):
        check_bool(aCplusPlus, "SHAPE_CIRCLE_Format", 2)
        if aCplusPlus:
            return f"SHAPE_CIRCLE( VECTOR2I( {self._center.x}, {self._center.y}), {self._radius}); "
        return f"{SHAPE.Format(self, aCplusPlus)} {self._center.x} {self._center.y} {self._radius}"

    def TransformToPolygon(self, aBuffer, aError, aErrorLoc):
        from ._shape_ops import transform_circle_to_polygon

        transform_circle_to_polygon(aBuffer, self._center, self._radius, aError, aErrorLoc)


class SHAPE_SEGMENT(SHAPE):
    _kind = C.SH_SEGMENT
    _collide_forms = ("shape", "seg", "point", "mtv")

    def __init__(self, *arguments):
        owner = "new_SHAPE_SEGMENT"
        self._seg = SEG()
        self._width = 0
        if len(arguments) == 0:
            return
        first = arguments[0]
        if isinstance(first, SEG) and len(arguments) <= 2:
            self._seg = SEG(first)
            if len(arguments) == 2:
                self._width = check_int(arguments[1], owner, 2)
        elif isinstance(first, VECTOR2I) and len(arguments) in (2, 3):
            self._seg = SEG(check_vector(first, owner, 1), check_vector(arguments[1], owner, 2))
            if len(arguments) == 3:
                self._width = check_int(arguments[2], owner, 3)
        else:
            raise TypeError(f"Wrong number or type of arguments for overloaded function '{owner}'.")

    @staticmethod
    def BySizeAndCenter(aSize, aCenter, aRotation):
        owner = "SHAPE_SEGMENT_BySizeAndCenter"
        size = check_vector(aSize, owner, 1)
        center = check_vector(aCenter, owner, 2)
        rotation = check_angle(aRotation, owner, 3)
        vector = VECTOR2I(0, 0)
        if size.x > size.y:
            width = size.y
            vector.x = size.x - width
        else:
            width = size.x
            vector.y = size.y - width
        vector = rotate_point(vector, VECTOR2I(0, 0), rotation)
        half = VECTOR2I(KiROUND(vector.x / 2), KiROUND(vector.y / 2))
        return SHAPE_SEGMENT(center - half, center + half, width)

    def Clone(self):
        return as_shape_view(SHAPE_SEGMENT(self._seg, self._width))

    def BBox(self, aClearance=0):
        clearance = check_int(aClearance, "SHAPE_SEGMENT_BBox", 2)
        box = BOX2I(VECTOR2I(self._seg.A.x, self._seg.A.y), VECTOR2I(self._seg.B.x - self._seg.A.x, self._seg.B.y - self._seg.A.y))
        return box.Inflate(clearance + truncating_division(self._width + 1, 2))

    def SetSeg(self, aSeg):
        if not isinstance(aSeg, SEG):
            raise TypeError("in method 'SHAPE_SEGMENT_SetSeg', argument 2 of type 'SEG const &'")
        self._seg = SEG(aSeg)

    def GetSeg(self):
        return self._seg

    def GetStart(self):
        return _own_vector(self._seg.A)

    def GetEnd(self):
        return _own_vector(self._seg.B)

    def SetWidth(self, aWidth):
        self._width = check_int(aWidth, "SHAPE_SEGMENT_SetWidth", 2)

    def GetWidth(self):
        return self._width

    def GetTotalLength(self):
        return self._seg.Length() + self._width

    def GetCenter(self):
        return self._seg.Center()

    def GetAngle(self):
        return EDA_ANGLE(VECTOR2I(self._seg.B.x - self._seg.A.x, self._seg.B.y - self._seg.A.y))

    def IsSolid(self):
        return True

    def Rotate(self, aAngle, aCenter=None):
        angle = check_angle(aAngle, "SHAPE_SEGMENT_Rotate", 2)
        center = VECTOR2I(0, 0) if aCenter is None else check_vector(aCenter, "SHAPE_SEGMENT_Rotate", 3)
        self._seg.A = rotate_point(self._seg.A, center, angle)
        self._seg.B = rotate_point(self._seg.B, center, angle)

    def Move(self, aVector):
        vector = check_vector(aVector, "SHAPE_SEGMENT_Move", 2)
        self._seg.A = VECTOR2I(self._seg.A.x + vector.x, self._seg.A.y + vector.y)
        self._seg.B = VECTOR2I(self._seg.B.x + vector.x, self._seg.B.y + vector.y)

    def Is45Degree(self, aTollerance=None):
        tolerance = EDA_ANGLE(1.0) if aTollerance is None else check_angle(aTollerance, "SHAPE_SEGMENT_Is45Degree", 2)
        magnitude = EDA_ANGLE(VECTOR2I(self._seg.A.x - self._seg.B.x, self._seg.A.y - self._seg.B.y)).Normalize180()
        remainder = math.fmod(magnitude.AsDegrees(), 45.0)
        delta = tolerance.AsDegrees()
        return remainder >= 45.0 - delta or remainder <= delta

    def Format(self, aCplusPlus=True):
        check_bool(aCplusPlus, "SHAPE_SEGMENT_Format", 2)
        a, b = self._seg.A, self._seg.B
        if aCplusPlus:
            return f"SHAPE_SEGMENT( VECTOR2I( {a.x}, {a.y}), VECTOR2I( {b.x}, {b.y}), {self._width}); "
        return f"{SHAPE.Format(self, aCplusPlus)} {a.x} {a.y} {b.x} {b.y} {self._width}"

    def TransformToPolygon(self, aBuffer, aError, aErrorLoc):
        from ._shape_engine import engine_transform_to_polygon

        engine_transform_to_polygon(self, aBuffer, aError, aErrorLoc)
