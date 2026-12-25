from . import _constants as C
from ._geometry import BOX2I, EDA_ANGLE, VECTOR2I
from ._seg import SEG
from ._shape_base import SHAPE
from ._shape_engine import S, box, call, collide, convert, encode, install, select, vector
from ._structs import SwigPyObject


class SHAPE_ARC(SHAPE):
    _kind = C.SH_ARC
    _engine_class = "arc"
    _collide_forms = ("point", "seg", "shape", "mtv")

    def __init__(self, *arguments):
        raise AttributeError("No constructor defined - class is abstract")

    @classmethod
    def _from_state(cls, state):
        arc = object.__new__(cls)
        arc._values = list(state)
        return arc

    def _state(self):
        return list(self._values)

    def _load(self, state):
        self._values = list(state)

    def Clone(self):
        from ._shape_base import as_shape_view

        return as_shape_view(SHAPE_ARC._from_state(self._values))

    def BBox(self, aClearance=0):
        select("SHAPE_ARC", "BBox", [("i?",)], (aClearance,))
        return box(call("arc", "BBox", self._state(), aClearance)[1])

    def Centre(self):
        return self.BBox(0).GetCenter()

    def IsSolid(self):
        return True

    def GetStart(self):
        return self.GetP0()

    def GetEnd(self):
        return self.GetP1()

    def GetWidth(self):
        return self._values[6]

    @staticmethod
    def DefaultAccuracyForPCB():
        return 5000

    def GetStartAngle(self):
        return EDA_ANGLE(call("arc", "GetStartAngle", self._state())[1])

    def GetEndAngle(self):
        return EDA_ANGLE(call("arc", "GetEndAngle", self._state())[1])

    def GetCentralAngle(self):
        return EDA_ANGLE(call("arc", "GetCentralAngle", self._state())[1])

    def Rotate(self, aAngle, aCenter=None):
        select("SHAPE_ARC", "Rotate", [("e", "v?")], (aAngle,) if aCenter is None else (aAngle, aCenter))
        center = aCenter if aCenter is not None else VECTOR2I(0, 0)
        state, _ = call("arc", "Rotate", self._state(), encode(aAngle), encode(center))
        self._load(state)

    def Mirror(self, *arguments):
        overload = select("SHAPE_ARC", "Mirror", [("v", "i"), ("s",)], arguments)
        if overload == ("s",):
            state, _ = call("arc", "MirrorSeg", self._state(), encode(arguments[0]))
        else:
            state, _ = call("arc", "Mirror", self._state(), encode(arguments[0]), arguments[1])
        self._load(state)

    def ConstructFromStartEndAngle(self, aStart, aEnd, aAngle, aWidth=0.0):
        select("SHAPE_ARC", "ConstructFromStartEndAngle", [("v", "v", "e", "f?")], (aStart, aEnd, aAngle, aWidth))
        state, _ = call("arc", "ConstructFromStartEndAngle", self._state(), encode(aStart), encode(aEnd), encode(aAngle), float(aWidth))
        self._load(state)
        return self

    def ConstructFromStartEndCenter(self, aStart, aEnd, aCenter, aClockwise=False, aWidth=0.0):
        select("SHAPE_ARC", "ConstructFromStartEndCenter", [("v", "v", "v", "b?", "f?")], (aStart, aEnd, aCenter, aClockwise, aWidth))
        state, _ = call("arc", "ConstructFromStartEndCenter", self._state(), encode(aStart), encode(aEnd), encode(aCenter), aClockwise, float(aWidth))
        self._load(state)
        return self

    def ConvertToPolyline(self, aAccuracy=5000, aEffectiveAccuracy=None):
        from ._shape_chain import SHAPE_LINE_CHAIN

        select("SHAPE_ARC", "ConvertToPolyline", [("i?",)], (aAccuracy,))
        if aEffectiveAccuracy is not None:
            raise TypeError("in method 'SHAPE_ARC_ConvertToPolyline', argument 3 of type 'int *'")
        answer = call("arc", "ConvertToPolyline", self._state(), aAccuracy)[1]
        return SHAPE_LINE_CHAIN._from_state(answer["chain"])

    def IntersectLine(self, aSeg, aIpsBuffer):
        from ._vector import VECTOR_VECTOR2I

        select("SHAPE_ARC", "IntersectLine", [("s",)], (aSeg,))
        if not isinstance(aIpsBuffer, VECTOR_VECTOR2I):
            raise TypeError("in method 'SHAPE_ARC_IntersectLine', argument 3 of type 'std::vector< VECTOR2I,std::allocator< VECTOR2I > > *'")
        answer = call("arc", "IntersectLine", self._state(), encode(aSeg))[1]
        for point in answer["points"]:
            aIpsBuffer.append(vector(point))
        return answer["count"]

    def Intersect(self, *arguments):
        from ._vector import VECTOR_VECTOR2I

        if len(arguments) != 2 or not isinstance(arguments[0], SHAPE_ARC) or not isinstance(arguments[1], VECTOR_VECTOR2I):
            raise TypeError("Wrong number or type of arguments for overloaded function 'SHAPE_ARC_Intersect'.")
        answer = call("arc", "IntersectArc", self._state(), encode(arguments[0]))[1]
        for point in answer["points"]:
            arguments[1].append(vector(point))
        return answer["count"]

    def Collide(self, *arguments):
        if arguments and isinstance(arguments[0], SHAPE):
            from . import _shape_ops

            return _shape_ops.collide_call(self, arguments)
        return collide(self, "SHAPE_ARC", "arc", arguments)

    def NearestPoints(self, *arguments):
        raise TypeError("Wrong number or type of arguments for overloaded function 'SHAPE_ARC_NearestPoints'.")

    def TransformToPolygon(self, aBuffer, aError, aErrorLoc):
        from ._shape_poly import SHAPE_POLY_SET

        if not isinstance(aBuffer, SHAPE_POLY_SET):
            raise TypeError("in method 'SHAPE_ARC_TransformToPolygon', argument 2 of type 'SHAPE_POLY_SET &'")
        polygon = call("arc", "TransformToPolygon", self._state(), aError, aErrorLoc)[1]
        aBuffer._append_polygons(polygon)


ARC_TABLE = {
    "GetP0": S([()], "v"),
    "GetP1": S([()], "v"),
    "GetArcMid": S([()], "v"),
    "GetCenter": S([()], "v"),
    "GetRadius": S([()], "f"),
    "GetLength": S([()], "f"),
    "GetChord": S([()], "seg"),
    "IsCCW": S([()], "b"),
    "IsClockwise": S([()], "b"),
    "IsEffectiveLine": S([()], "b"),
    "NearestPoint": S([("v",)], "v"),
    "Reverse": S([()], "n", True),
    "Reversed": S([()], "arc"),
    "Move": S([("v",)], "n", True),
    "SetWidth": S([("i",)], "n", True),
}
install(SHAPE_ARC, "SHAPE_ARC", "arc", ARC_TABLE)
SHAPE_ARC.MIN_PRECISION_IU = 4
