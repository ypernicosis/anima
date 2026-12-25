from . import _constants as C
from ._geometry import BOX2I, EDA_ANGLE, VECTOR2I
from ._seg import SEG
from ._shape_base import SHAPE, as_shape_view
from ._shape_engine import S, box, call, collide, convert, encode, install, select, vector
from ._structs import SwigPyObject


def _copy_points(points):
    return [VECTOR2I(point.x, point.y) for point in points]


class SHAPE_LINE_CHAIN_BASE(SHAPE):
    _kind = C.SH_LINE_CHAIN
    _engine_class = "chain"

    def __init__(self, *arguments):
        raise AttributeError("No constructor defined - class is abstract")

    def Collide(self, *arguments):
        return collide(self, type(self).__name__, self._engine_class, arguments)

    def IsSolid(self):
        return False

    def GetStart(self):
        return VECTOR2I(0, 0)

    def GetEnd(self):
        return VECTOR2I(0, 0)

    def GetWidth(self):
        return 0

    def Rotate(self, aAngle, aCenter=None):
        select(type(self).__name__, "Rotate", [("e", "v?")], (aAngle,) if aCenter is None else (aAngle, aCenter))
        state, _ = call(self._engine_class, "Rotate", self._state(), encode(aAngle), encode(aCenter if aCenter is not None else VECTOR2I(0, 0)))
        self._load(state)

    def TransformToPolygon(self, aBuffer, aError, aErrorLoc):
        from ._shape_poly import SHAPE_POLY_SET

        if not isinstance(aBuffer, SHAPE_POLY_SET):
            raise TypeError(f"in method '{type(self).__name__}_TransformToPolygon', argument 2 of type 'SHAPE_POLY_SET &'")
        polygon = call(self._engine_class, "TransformToPolygon", self._state(), aError, aErrorLoc)[1]
        aBuffer._append_polygons(polygon)

    def Parse(self, aStream):
        raise TypeError(f"invalid null reference in method '{type(self).__name__}_Parse', argument 2 of type 'std::stringstream &'")


BASE_TABLE = {
    "BBox": S([("i?",)], "box", defaults={0: 0}),
    "GetCachedBBox": S([()], "box"),
    "Distance": S([("v",)], "i"),
    "EdgeContainingPoint": S([("v", "i?")], "i", defaults={1: 0}),
    "PointInside": S([("v", "i?", "b?")], "b", defaults={1: 0, 2: False}),
    "PointOnEdge": S([("v", "i?")], "b", defaults={1: 0}),
    "SquaredDistance": S([("v", "b?")], "i", defaults={1: False}),
    "GetPoint": S([("i",)], "v", engine="CPoint"),
    "GetPointCount": S([()], "i", engine="PointCount"),
    "GetSegment": S([("i",)], "seg", engine="CSegment"),
    "GetSegmentCount": S([()], "i", engine="SegmentCount"),
    "IsClosed": S([()], "b"),
    "Move": S([("v",)], "n", True),
    "SetWidth": S([("i",)], "n", True),
}
install(SHAPE_LINE_CHAIN_BASE, "SHAPE_LINE_CHAIN_BASE", None, BASE_TABLE)


class SHAPE_LINE_CHAIN(SHAPE_LINE_CHAIN_BASE):
    _engine_class = "chain"

    def __init__(self, *arguments):
        self._points, self._shapes, self._arcs = [], None, []
        self._closed, self._width, self._bbox = False, 0, None
        if not arguments:
            return
        first = arguments[0]
        if len(arguments) == 1 and isinstance(first, SHAPE_LINE_CHAIN):
            self._load(first._state())
            self._shapes = None if first._shapes is None else [list(pair) for pair in first._shapes]
            return
        from ._shape_arc import SHAPE_ARC
        from ._vector import VECTOR_VECTOR2I, intVector

        if isinstance(first, SHAPE_ARC) and len(arguments) <= 2:
            closed = arguments[1] if len(arguments) > 1 else False
            if not isinstance(closed, bool):
                raise TypeError("Wrong number or type of arguments for overloaded function 'new_SHAPE_LINE_CHAIN'.")
            state, _ = call("chain", "NewFromArc", None, encode(first), closed)
            self._load(state)
            return
        if len(arguments) <= 2 and isinstance(first, (list, tuple, VECTOR_VECTOR2I)) and all(isinstance(point, VECTOR2I) for point in first):
            closed = arguments[1] if len(arguments) > 1 else False
            if not isinstance(closed, bool):
                raise TypeError("Wrong number or type of arguments for overloaded function 'new_SHAPE_LINE_CHAIN'.")
            self._points = _copy_points(first)
            self._closed = closed
            return
        if len(arguments) == 1 and isinstance(first, intVector):
            state, _ = call("chain", "NewFromCoords", None, [int(value) for value in first])
            self._load(state)
            return
        raise TypeError("Wrong number or type of arguments for overloaded function 'new_SHAPE_LINE_CHAIN'.")

    @classmethod
    def _from_state(cls, state):
        chain = cls()
        chain._load(state)
        return chain

    def _state(self):
        state = {"p": [[point.x, point.y] for point in self._points], "a": self._arcs, "c": self._closed, "w": self._width, "b": self._bbox}
        if self._shapes is not None and len(self._shapes) == len(self._points):
            state["s"] = self._shapes
        return state

    def _load(self, state):
        self._points = [VECTOR2I(x, y) for x, y in state["p"]]
        self._shapes = [list(pair) for pair in state["s"]] if "s" in state else None
        self._arcs = [list(arc) for arc in state["a"]]
        self._closed, self._width, self._bbox = state["c"], state["w"], state["b"]

    def Clone(self):
        return as_shape_view(SHAPE_LINE_CHAIN(self))

    def Centre(self):
        return self.BBox(0).GetCenter()

    def GetWidth(self):
        return 0

    def Width(self):
        return self._width

    def IsClosed(self):
        return self._closed

    def PointCount(self):
        return len(self._points)

    def CPoint(self, index):
        select("SHAPE_LINE_CHAIN", "CPoint", [("i",)], (index,))
        if 0 <= index < len(self._points):
            point = self._points[index]
            return VECTOR2I(point.x, point.y)
        return vector(call("chain", "CPoint", self._state(), index)[1])

    def CPoints(self):
        return tuple(VECTOR2I(point.x, point.y) for point in self._points)

    def CArcs(self):
        return SwigPyObject("std::vector< SHAPE_ARC,std::allocator< SHAPE_ARC > > const &")

    def CShapes(self):
        return SwigPyObject("std::vector< std::pair< ssize_t,ssize_t >,std::allocator< std::pair< ssize_t,ssize_t > > > const &")

    def ArcIndex(self, aSegment):
        select("SHAPE_LINE_CHAIN", "ArcIndex", [("u",)], (aSegment,))
        return SwigPyObject("ssize_t *")

    def ReservePoints(self, aSize):
        select("SHAPE_LINE_CHAIN", "ReservePoints", [("u",)], (aSize,))

    def SelfIntersecting(self):
        return SwigPyObject("std::optional< SHAPE_LINE_CHAIN_BASE::INTERSECTION > *")

    def SelfIntersectingWithArcs(self):
        return SwigPyObject("std::optional< SHAPE_LINE_CHAIN_BASE::INTERSECTION > *")

    def Append(self, *arguments):
        overload = select("SHAPE_LINE_CHAIN", "Append", [("i", "i", "b?"), ("v", "b?"), ("c",), ("a",), ("a", "i")], arguments)
        if overload[0] == "i":
            rest = arguments[2:]
            state, _ = call("chain", "Append", self._state(), [arguments[0], arguments[1]], rest[0] if rest else False)
        elif overload[0] == "v":
            rest = arguments[1:]
            state, _ = call("chain", "Append", self._state(), encode(arguments[0]), rest[0] if rest else False)
        elif overload[0] == "c":
            state, _ = call("chain", "AppendChain", self._state(), encode(arguments[0]))
        elif len(arguments) == 1:
            state, _ = call("chain", "AppendArc", self._state(), encode(arguments[0]))
        else:
            state, _ = call("chain", "AppendArcWithError", self._state(), encode(arguments[0]), arguments[1])
        self._load(state)

    def Insert(self, *arguments):
        overload = select("SHAPE_LINE_CHAIN", "Insert", [("u", "v"), ("u", "a"), ("u", "a", "i")], arguments)
        names = {("u", "v"): "Insert", ("u", "a"): "InsertArc", ("u", "a", "i"): "InsertArcWithError"}
        state, _ = call("chain", names[overload], self._state(), *[encode(argument) for argument in arguments])
        self._load(state)

    def Mirror(self, *arguments):
        overload = select("SHAPE_LINE_CHAIN", "Mirror", [("v", "i"), ("s",)], arguments)
        name = "MirrorSeg" if overload == ("s",) else "Mirror"
        state, _ = call("chain", name, self._state(), *[encode(argument) for argument in arguments])
        self._load(state)

    def NearestPoint(self, *arguments):
        overload = select("SHAPE_LINE_CHAIN", "NearestPoint", [("v", "b?"), ("s", "i")], arguments)
        if overload[0] == "v":
            return vector(call("chain", "NearestPoint", self._state(), encode(arguments[0]), arguments[1] if len(arguments) > 1 else True)[1])
        raise TypeError("in method 'SHAPE_LINE_CHAIN_NearestPoint', argument 3 of type 'int &'")

    def Distance(self, *arguments):
        select("SHAPE_LINE_CHAIN", "Distance", [("v", "b?")], arguments)
        outline_only = arguments[1] if len(arguments) > 1 else False
        return call("chain", "Distance", self._state(), encode(arguments[0]), outline_only)[1]

    def Split(self, *arguments):
        overload = select("SHAPE_LINE_CHAIN", "Split", [("v", "b?"), ("v", "v", "c", "c", "c")], arguments)
        if len(overload) == 5:
            state, answer = call("chain", "Split3", self._state(), encode(arguments[0]), encode(arguments[1]))
            for target, value in zip(arguments[2:], answer):
                target._load(value)
            return None
        exact = arguments[1] if len(arguments) > 1 else False
        state, result = call("chain", "Split", self._state(), encode(arguments[0]), exact)
        self._load(state)
        return result

    def Intersect(self, *arguments):
        from ._vector import VECTOR_VECTOR2I

        raise TypeError("Wrong number or type of arguments for overloaded function 'SHAPE_LINE_CHAIN_Intersect'.")

    def ClosestPoints(self, *arguments):
        raise TypeError("Wrong number or type of arguments for overloaded function 'SHAPE_LINE_CHAIN_ClosestPoints'.")

    def ClosestSegments(self, *arguments):
        raise TypeError("Wrong number or type of arguments for overloaded function 'SHAPE_LINE_CHAIN_ClosestSegments'.")

    def Simplify2(self, *arguments):
        select("SHAPE_LINE_CHAIN", "Simplify2", [("b?",)], arguments)
        state, _ = call("chain", "Simplify2", self._state(), arguments[0] if arguments else True)
        self._load(state)
        return self

    def ClosestSegmentsFast(self, *arguments):
        select("SHAPE_LINE_CHAIN", "ClosestSegmentsFast", [("c", "v", "v")], arguments)
        answer = call("chain", "ClosestSegmentsFast", self._state(), encode(arguments[0]))[1]
        if answer["found"]:
            for target, value in zip(arguments[1:], (answer["a"], answer["b"])):
                target.x, target.y = value
        return answer["found"]

    def OffsetLine(self, *arguments):
        select("SHAPE_LINE_CHAIN", "OffsetLine", [("i", "i", "i", "c", "c", "b?")], arguments)
        outline_simplify = arguments[5] if len(arguments) > 5 else False
        answer = call("chain", "OffsetLine", self._state(), arguments[0], arguments[1], arguments[2], outline_simplify)[1]
        arguments[3]._load(answer["left"])
        arguments[4]._load(answer["right"])
        return answer["found"]

    def Clear(self):
        self._load(call("chain", "Clear", self._state())[0])

    def TransformToPolygon(self, aBuffer, aError, aErrorLoc):
        super().TransformToPolygon(aBuffer, aError, aErrorLoc)


CHAIN_TABLE = {
    "Arc": S([("u",)], "arc"),
    "ArcCount": S([()], "i"),
    "Area": S([("b?",)], "f", defaults={0: True}),
    "CLastPoint": S([()], "v"),
    "CSegment": S([("i",)], "seg"),
    "CheckClearance": S([("v", "i")], "b"),
    "ClearArcs": S([()], "n", True),
    "CompareGeometry": S([("c", "b?", "i?")], "b", defaults={1: False, 2: 0}),
    "Find": S([("v", "i?")], "i", defaults={1: 0}),
    "FindSegment": S([("v", "i?")], "i", defaults={1: 1}),
    "GenerateBBoxCache": S([()], "n", True),
    "IsArcEnd": S([("u",)], "b"),
    "IsArcSegment": S([("u",)], "b"),
    "IsArcStart": S([("u",)], "b"),
    "IsPtOnArc": S([("u",)], "b"),
    "IsSharedPt": S([("u",)], "b"),
    "Length": S([()], "i"),
    "NearestSegment": S([("v",)], "i"),
    "NextShape": S([("i",)], "i"),
    "PathLength": S([("v", "i?")], "i", defaults={1: -1}),
    "PointAlong": S([("i",)], "v"),
    "Remove": S([("i", "i"), ("i",)], "n", True, variants=["Remove", "RemoveOne"]),
    "RemoveDuplicatePoints": S([()], "n", True),
    "RemoveShape": S([("i",)], "n", True),
    "Replace": S([("i", "i", "v"), ("i", "i", "c")], "n", True, variants=["ReplaceWithPoint", "Replace"]),
    "Reverse": S([()], "chain"),
    "Segment": S([("i",)], "seg"),
    "SegmentCount": S([()], "i"),
    "SetClosed": S([("b",)], "n", True),
    "SetPoint": S([("i", "v")], "n", True),
    "ShapeCount": S([()], "i"),
    "Simplify": S([("i?",)], "n", True, defaults={0: 0}),
    "Slice": S([("i", "i"), ("i", "i", "i")], "chain", variants=["Slice", "SliceWithError"]),
    "Intersects": S([("s",), ("c",)], "b", variants=["IntersectsSeg", "IntersectsChain"]),
    "Format": S([("b?",)], "s", defaults={0: True}),
}
install(SHAPE_LINE_CHAIN, "SHAPE_LINE_CHAIN", "chain", CHAIN_TABLE)


class SHAPE_SIMPLE(SHAPE_LINE_CHAIN_BASE):
    _kind = C.SH_SIMPLE
    _engine_class = "simple"

    def __init__(self, *arguments):
        self._chain = SHAPE_LINE_CHAIN()
        self._chain._closed = True
        if not arguments:
            return
        if len(arguments) == 1 and isinstance(arguments[0], SHAPE_SIMPLE):
            self._chain = SHAPE_LINE_CHAIN(arguments[0]._chain)
            return
        if len(arguments) == 1 and isinstance(arguments[0], SHAPE_LINE_CHAIN):
            self._chain = SHAPE_LINE_CHAIN(arguments[0])
            self._chain._closed = True
            return
        raise TypeError("Wrong number or type of arguments for overloaded function 'new_SHAPE_SIMPLE'.")

    def IsSolid(self):
        return True

    def SetWidth(self, aWidth):
        select("SHAPE_SIMPLE", "SetWidth", [("i",)], (aWidth,))

    def GetCachedBBox(self):
        return None

    def CDPoint(self, aIndex):
        select("SHAPE_SIMPLE", "CDPoint", [("i",)], (aIndex,))
        point = SwigPyObject("VECTOR2< double > *")
        point._xy = tuple(self._chain.CPoint(aIndex))
        return point

    Distance = SHAPE.Distance

    def _state(self):
        return self._chain._state()

    def _load(self, state):
        self._chain._load(state)

    def Clone(self):
        return as_shape_view(SHAPE_SIMPLE(self))

    def Centre(self):
        return self.BBox(0).GetCenter()

    def GetWidth(self):
        return 0

    def Vertices(self):
        return SHAPE_LINE_CHAIN(self._chain)

    def PointCount(self):
        return len(self._chain._points)

    def Append(self, *arguments):
        overload = select("SHAPE_SIMPLE", "Append", [("i", "i"), ("v",)], arguments)
        point = [arguments[0], arguments[1]] if overload == ("i", "i") else encode(arguments[0])
        state, _ = call("simple", "Append", self._state(), point)
        self._load(state)

    def Clear(self):
        self._load(call("simple", "Clear", self._state())[0])

    def Collide(self, *arguments):
        if arguments and isinstance(arguments[0], VECTOR2I):
            raise TypeError("in method 'SHAPE_SIMPLE_Collide', argument 2 of type 'SEG const &'")
        return collide(self, "SHAPE_SIMPLE", "simple", arguments, forms=("seg",))


SIMPLE_TABLE = {
    "CPoint": S([("i",)], "v"),
    "BBox": S([("i?",)], "box", defaults={0: 0}),
}
install(SHAPE_SIMPLE, "SHAPE_SIMPLE", "simple", SIMPLE_TABLE)
