from . import _constants as C
from ._geometry import BOX2I, VECTOR2I
from ._shape_base import SHAPE, as_shape_view
from ._shape_chain import SHAPE_LINE_CHAIN
from ._shape_engine import S, box, call, collide, convert, encode, install, select, vector
from ._structs import SwigPyObject


class SHAPE_POLY_SET(SHAPE):
    _kind = C.SH_POLY_SET
    _engine_class = "poly"
    _collide_forms = ("point", "seg", "shape")

    def __init__(self, *arguments):
        self._outlines = []
        self._triangulated = None
        if not arguments:
            return
        first = arguments[0]
        if len(arguments) == 1 and isinstance(first, SHAPE_POLY_SET):
            self._load(first._state())
            return
        if len(arguments) == 1 and isinstance(first, SHAPE_LINE_CHAIN):
            self._outlines = [(SHAPE_LINE_CHAIN(first), [])]
            return
        if len(arguments) == 1 and isinstance(first, list) and all(isinstance(item, tuple) and len(item) == 2 for item in first):
            self._outlines = first
            return
        raise TypeError("Wrong number or type of arguments for overloaded function 'new_SHAPE_POLY_SET'.")

    @classmethod
    def _from_message(cls, polygons, keep_closing_point=False):
        from ._shape import _chain

        outlines = []
        for polygon in polygons:
            outline = _chain(polygon.outline, keep_closing_point)
            holes = [_chain(hole, keep_closing_point) for hole in polygon.holes]
            outlines.append((outline, holes))
        return cls(outlines)

    @classmethod
    def _from_state(cls, state):
        poly = cls()
        poly._load(state)
        return poly

    def _state(self):
        return [[outline._state()] + [hole._state() for hole in holes] for outline, holes in self._outlines]

    def _load(self, state):
        outlines = []
        for position, polygon in enumerate(state):
            old = self._outlines[position] if position < len(self._outlines) else None
            if old is not None and len(old[1]) == len(polygon) - 1:
                old[0]._load(polygon[0])
                for hole, hole_state in zip(old[1], polygon[1:]):
                    hole._load(hole_state)
                outlines.append(old)
            else:
                outlines.append((SHAPE_LINE_CHAIN._from_state(polygon[0]), [SHAPE_LINE_CHAIN._from_state(hole) for hole in polygon[1:]]))
        self._outlines = outlines
        self._triangulated = None

    def _append_polygons(self, polygons):
        self._triangulated = None
        for polygon in polygons:
            self._outlines.append((SHAPE_LINE_CHAIN._from_state(polygon[0]), [SHAPE_LINE_CHAIN._from_state(hole) for hole in polygon[1:]]))

    def Clone(self):
        return as_shape_view(SHAPE_POLY_SET(self))

    def IsSolid(self):
        return True

    def OutlineCount(self):
        return len(self._outlines)

    def Outline(self, *arguments):
        select("SHAPE_POLY_SET", "Outline", [("i?",)], arguments)
        return self._outlines[arguments[0] if arguments else 0][0]

    COutline = Outline

    def HoleCount(self, index):
        select("SHAPE_POLY_SET", "HoleCount", [("i",)], (index,))
        return len(self._outlines[index][1])

    def Hole(self, outline, index):
        select("SHAPE_POLY_SET", "Hole", [("i", "i")], (outline, index))
        return self._outlines[outline][1][index]

    CHole = Hole

    def HasHoles(self):
        return any(holes for _, holes in self._outlines)

    def IsEmpty(self):
        return not self._outlines

    def NewOutline(self):
        state, result = call("poly", "NewOutline", self._state())
        self._load(state)
        return result

    def NewHole(self, *arguments):
        select("SHAPE_POLY_SET", "NewHole", [("i?",)], arguments)
        state, result = call("poly", "NewHole", self._state(), arguments[0] if arguments else -1)
        self._load(state)
        return result

    def CollideVertex(self, *arguments):
        select("SHAPE_POLY_SET", "CollideVertex", [("v", "n", "i")], arguments)
        return call("poly", "CollideVertex", self._state(), encode(arguments[0]), arguments[2])[1]

    def CollideEdge(self, *arguments):
        select("SHAPE_POLY_SET", "CollideEdge", [("v", "n", "i")], arguments)
        return call("poly", "CollideEdge", self._state(), encode(arguments[0]), arguments[2])[1]

    def Append(self, *arguments):
        overload = select(
            "SHAPE_POLY_SET",
            "Append",
            [("i", "i", "i?", "i?", "b?"), ("p",), ("v", "i?", "i?"), ("a", "i?", "i?")],
            arguments,
        )
        state = self._state()
        if overload[0] == "i":
            rest = list(arguments[2:]) + [-1, -1, False][len(arguments) - 2 :]
            new_state, result = call("poly", "Append", state, arguments[0], arguments[1], rest[0], rest[1], rest[2])
        elif overload[0] == "p":
            new_state, result = call("poly", "AppendSet", state, encode(arguments[0]))
        elif overload[0] == "v":
            rest = list(arguments[1:]) + [-1, -1][len(arguments) - 1 :]
            new_state, result = call("poly", "AppendPoint", state, encode(arguments[0]), rest[0], rest[1])
        else:
            rest = list(arguments[1:]) + [-1, -1][len(arguments) - 1 :] if len(arguments) < 3 else list(arguments[1:3])
            extra = [arguments[3]] if len(arguments) > 3 and arguments[3] is not None else []
            new_state, result = call("poly", "AppendArc", state, encode(arguments[0]), rest[0], rest[1], *extra)
        self._load(new_state)
        return result

    def CacheTriangulation(self, *arguments):
        select("SHAPE_POLY_SET", "CacheTriangulation", [("b?", "b?")], arguments)
        partition = arguments[0] if arguments else True
        simplify = arguments[1] if len(arguments) > 1 else False
        self._triangulated = call("poly", "CacheTriangulation", self._state(), partition, simplify)[1]["count"]

    def TriangulatedPolyCount(self):
        return self._triangulated or 0

    def IsTriangulationUpToDate(self):
        return self._triangulated is not None

    def UpdateTriangulationDataHash(self):
        return None

    def CloneDropTriangulation(self):
        return SHAPE_POLY_SET(self)

    def DeletePolygonAndTriangulationData(self, *arguments):
        select("SHAPE_POLY_SET", "DeletePolygonAndTriangulationData", [("i", "b?")], arguments)
        state, _ = call("poly", "DeletePolygon", self._state(), arguments[0])
        self._load(state)

    def BuildBBoxCaches(self):
        return None

    def BBoxFromCaches(self):
        return self.BBox(0)

    def GetHash(self):
        return SwigPyObject("HASH_128 *")

    def GetArcs(self, *arguments):
        raise TypeError("in method 'SHAPE_POLY_SET_GetArcs', argument 2 of type 'std::vector< SHAPE_ARC,std::allocator< SHAPE_ARC > > &'")

    def GetNeighbourIndexes(self, *arguments):
        raise TypeError("in method 'SHAPE_POLY_SET_GetNeighbourIndexes', argument 3 of type 'int *'")

    def GetRelativeIndices(self, *arguments):
        raise TypeError("in method 'SHAPE_POLY_SET_GetRelativeIndices', argument 3 of type 'SHAPE_POLY_SET::VERTEX_INDEX *'")

    def GetGlobalIndex(self, *arguments):
        raise TypeError("in method 'SHAPE_POLY_SET_GetGlobalIndex', argument 2 of type 'SHAPE_POLY_SET::VERTEX_INDEX'")

    def TriangulatedPolygon(self, *arguments):
        select("SHAPE_POLY_SET", "TriangulatedPolygon", [("i",)], arguments)
        return SwigPyObject("SHAPE_POLY_SET::TRIANGULATED_POLYGON *")

    def CPolygons(self):
        return SwigPyObject(_POLYGONS)

    def CPolygon(self, *arguments):
        select("SHAPE_POLY_SET", "CPolygon", [("i",)], arguments)
        return SwigPyObject(_POLYGON)

    def Polygon(self, *arguments):
        select("SHAPE_POLY_SET", "Polygon", [("i",)], arguments)
        return SwigPyObject(_POLYGON)

    def SquaredDistanceToPolygon(self, *arguments):
        select("SHAPE_POLY_SET", "SquaredDistanceToPolygon", [("v", "i", "v?"), ("s", "i", "v?")], arguments)
        answer = call("poly", "SquaredDistanceToPolygon", self._state(), encode(arguments[0]), arguments[1])[1]
        if len(arguments) > 2:
            arguments[2].x, arguments[2].y = answer["nearest"]
        return answer["distance"]

    def SquaredDistanceToSeg(self, *arguments):
        select("SHAPE_POLY_SET", "SquaredDistanceToSeg", [("s", "v?")], arguments)
        answer = call("poly", "SquaredDistanceToSeg", self._state(), encode(arguments[0]))[1]
        if len(arguments) > 1:
            arguments[1].x, arguments[1].y = answer["nearest"]
        return answer["distance"]

    def Chamfer(self, *arguments):
        select("SHAPE_POLY_SET", "Chamfer", [("i",)], arguments)
        return SHAPE_POLY_SET._from_state(call("poly", "Chamfer", self._state(), arguments[0])[1])

    def Fillet(self, *arguments):
        select("SHAPE_POLY_SET", "Fillet", [("i", "i")], arguments)
        return SHAPE_POLY_SET._from_state(call("poly", "Fillet", self._state(), arguments[0], arguments[1])[1])

    def ChamferPolygon(self, *arguments):
        select("SHAPE_POLY_SET", "ChamferPolygon", [("u", "i")], arguments)
        call("poly", "ChamferPolygon", self._state(), arguments[0], arguments[1])
        return SwigPyObject(_POLYGON.replace(" const &", " *"))

    def FilletPolygon(self, *arguments):
        select("SHAPE_POLY_SET", "FilletPolygon", [("u", "i", "i")], arguments)
        call("poly", "FilletPolygon", self._state(), arguments[0], arguments[1], arguments[2])
        return SwigPyObject(_POLYGON.replace(" const &", " *"))

    def AddPolygon(self, *arguments):
        raise TypeError("in method 'SHAPE_POLY_SET_AddPolygon', argument 2 of type 'SHAPE_POLY_SET::POLYGON const &'")

    def BuildPolysetFromOrientedPaths(self, *arguments):
        raise TypeError("in method 'SHAPE_POLY_SET_BuildPolysetFromOrientedPaths', argument 2 of type 'std::vector< SHAPE_LINE_CHAIN,std::allocator< SHAPE_LINE_CHAIN > > const &'")

    def GenerateHatchLines(self, *arguments):
        raise TypeError("in method 'SHAPE_POLY_SET_GenerateHatchLines', argument 2 of type 'std::vector< double,std::allocator< double > > const &'")

    def Collide(self, *arguments):
        if arguments and isinstance(arguments[0], SHAPE):
            from . import _shape_ops

            return _shape_ops.collide_call(self, arguments)
        return collide(self, "SHAPE_POLY_SET", "poly", arguments)

    def Rotate(self, aAngle, aCenter=None):
        select("SHAPE_POLY_SET", "Rotate", [("e", "v?")], (aAngle,) if aCenter is None else (aAngle, aCenter))
        state, _ = call("poly", "Rotate", self._state(), encode(aAngle), encode(aCenter if aCenter is not None else VECTOR2I(0, 0)))
        self._load(state)

    def Mirror(self, aRef, aFlip):
        select("SHAPE_POLY_SET", "Mirror", [("v", "i")], (aRef, aFlip))
        state, _ = call("poly", "Mirror", self._state(), encode(aRef), aFlip)
        self._load(state)

    def TransformToPolygon(self, aBuffer, aError, aErrorLoc):
        if not isinstance(aBuffer, SHAPE_POLY_SET):
            raise TypeError("in method 'SHAPE_POLY_SET_TransformToPolygon', argument 2 of type 'SHAPE_POLY_SET &'")
        polygons = call("poly", "TransformToPolygon", self._state(), aError, aErrorLoc)[1]
        aBuffer._append_polygons(polygons)


_POLYGON = "std::vector< SHAPE_LINE_CHAIN,std::allocator< SHAPE_LINE_CHAIN > > const &"
_POLYGONS = "std::vector< std::vector< SHAPE_LINE_CHAIN,std::allocator< SHAPE_LINE_CHAIN > >,std::allocator< std::vector< SHAPE_LINE_CHAIN,std::allocator< SHAPE_LINE_CHAIN > > > > const &"
_ITERATOR = "SHAPE_POLY_SET::ITERATOR_TEMPLATE< VECTOR2< int > > *"
_CITERATOR = "SHAPE_POLY_SET::ITERATOR_TEMPLATE< VECTOR2< int > const > *"
_SEGMENTS = "SHAPE_POLY_SET::SEGMENT_ITERATOR_TEMPLATE< SEG > *"
_CSEGMENTS = "SHAPE_POLY_SET::SEGMENT_ITERATOR_TEMPLATE< SEG const > *"


def _opaque(name, overloads, type_name):
    def function(self, *arguments):
        select("SHAPE_POLY_SET", name, overloads, arguments)
        return SwigPyObject(type_name)

    function.__name__ = name
    return function


for _name, _overloads, _type in (
    ("Iterate", [("i", "i", "b?"), ("i",), ()], _ITERATOR),
    ("CIterate", [("i", "i", "b?"), ("i",), ()], _CITERATOR),
    ("IterateWithHoles", [("i",), ()], _ITERATOR),
    ("CIterateWithHoles", [("i",), ()], _CITERATOR),
    ("IterateSegments", [("i", "i", "b?"), ("i",), ()], _SEGMENTS),
    ("CIterateSegments", [("i", "i", "b?"), ("i",), ()], _CSEGMENTS),
    ("IterateSegmentsWithHoles", [(), ("i",)], _SEGMENTS),
    ("CIterateSegmentsWithHoles", [(), ("i",)], _CSEGMENTS),
    ("IterateFromVertexWithHoles", [("i",)], _ITERATOR),
):
    setattr(SHAPE_POLY_SET, _name, _opaque(_name, _overloads, _type))

POLY_TABLE = {
    "VertexCount": S([("i?", "i?")], "i", defaults={0: -1, 1: -1}),
    "FullPointCount": S([()], "i"),
    "TotalVertices": S([()], "i"),
    "ArcCount": S([()], "i"),
    "HasTouchingHoles": S([()], "b"),
    "IsSelfIntersecting": S([()], "b"),
    "IsPolygonSelfIntersecting": S([("i",)], "b"),
    "Area": S([()], "f"),
    "BBox": S([("i?",)], "box", defaults={0: 0}),
    "Format": S([("b?",)], "s", defaults={0: True}),
    "CVertex": S([("i", "i", "i"), ("i",)], "v", variants=["CVertex", "CVertexGlobal"]),
    "AddOutline": S([("c",)], "i", True),
    "AddHole": S([("c", "i?")], "i", True, defaults={1: -1}),
    "RemoveAllContours": S([()], "n", True),
    "RemoveContour": S([("i", "i")], "n", True),
    "RemoveOutline": S([("i",)], "n", True),
    "RemoveNullSegments": S([()], "i", True),
    "DeletePolygon": S([("i",)], "n", True),
    "RemoveVertex": S([("i",)], "n", True),
    "SetVertex": S([("i", "v")], "n", True),
    "InsertVertex": S([("i", "v")], "n", True),
    "ClearArcs": S([()], "n", True),
    "RebuildHolesFromContours": S([()], "n", True),
    "SimplifyOutlines": S([("i?",)], "n", True, defaults={0: 0}),
    "Simplify": S([()], "n", True),
    "Fracture": S([("b?",)], "n", True, defaults={0: True}),
    "Unfracture": S([()], "n", True),
    "NormalizeAreaOutlines": S([()], "i", True),
    "BooleanAdd": S([("p",), ("p", "p")], "n", True, variants=["BooleanAdd", "BooleanAddFrom"]),
    "BooleanSubtract": S([("p",), ("p", "p")], "n", True, variants=["BooleanSubtract", "BooleanSubtractFrom"]),
    "BooleanIntersection": S([("p",), ("p", "p")], "n", True, variants=["BooleanIntersection", "BooleanIntersectionFrom"]),
    "BooleanXor": S([("p",), ("p", "p")], "n", True, variants=["BooleanXor", "BooleanXorFrom"]),
    "Inflate": S([("i", "i", "i", "b?")], "n", True, defaults={3: False}),
    "Deflate": S([("i", "i", "i")], "n", True),
    "InflateWithLinkedHoles": S([("i", "i", "i")], "n", True),
    "OffsetLineChain": S([("c", "i", "i", "i", "b")], "n", True),
    "Move": S([("v",)], "n", True),
    "Scale": S([("f", "f", "v")], "n", True),
    "Contains": S([("v", "i?", "i?", "b?")], "b", defaults={1: -1, 2: 0, 3: False}),
    "PointInside": S([("v", "i?", "b?")], "b", defaults={1: 0, 2: False}),
    "PointOnEdge": S([("v", "i?")], "b", defaults={1: 0}),
    "Distance": S([("v",)], "i"),
    "SquaredDistance": S([("v", "b?")], "i", defaults={1: False}),
    "UnitSet": S([("i",)], "poly"),
    "Subset": S([("i", "i")], "poly"),
    "IsVertexInHole": S([("i",)], "b"),
}
install(SHAPE_POLY_SET, "SHAPE_POLY_SET", "poly", POLY_TABLE)


def _set_width(self, aWidth):
    select("SHAPE_POLY_SET", "SetWidth", [("i",)], (aWidth,))


SHAPE_POLY_SET.SetWidth = _set_width


def _keep_triangulation(name):
    base = getattr(SHAPE_POLY_SET, name)

    def wrapper(self, *arguments):
        triangulated = self._triangulated
        result = base(self, *arguments)
        if triangulated is not None:
            if name == "Move":
                self._triangulated = triangulated
            else:
                self.CacheTriangulation()
        return result

    wrapper.__name__ = name
    setattr(SHAPE_POLY_SET, name, wrapper)


for _name in ("Move", "Rotate", "Mirror"):
    _keep_triangulation(_name)
