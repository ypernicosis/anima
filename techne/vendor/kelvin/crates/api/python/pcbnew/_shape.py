from . import _constants as C
from ._arc import arc_polyline_points
from ._geometry import BOX2I, VECTOR2I
from ._shape_base import SHAPE, as_shape_view, check_bool, check_int
from ._structs import SwigPyObject
from ._shape_simple import SHAPE_CIRCLE, SHAPE_RECT, SHAPE_SEGMENT
from ._shape_arc import SHAPE_ARC
from ._shape_chain import SHAPE_LINE_CHAIN, SHAPE_LINE_CHAIN_BASE, SHAPE_SIMPLE
from ._shape_poly import SHAPE_POLY_SET


class SHAPE_COMPOUND(SHAPE):
    _kind = C.SH_COMPOUND
    _collide_forms = ("seg", "shape", "mtv")

    def __init__(self, *arguments):
        if arguments:
            raise TypeError("Wrong number or type of arguments for overloaded function 'new_SHAPE_COMPOUND'.")
        self._shapes = []

    @classmethod
    def _from(cls, shapes):
        compound = cls()
        for shape in shapes:
            compound._append(shape)
        return compound

    def _append(self, shape):
        if shape.Type() == C.SH_COMPOUND:
            for sub in shape._shapes:
                self._shapes.append(sub.Clone())
        else:
            self._shapes.append(shape)

    def AddShape(self, aShape):
        if aShape is None:
            return None
        if not isinstance(aShape, SHAPE):
            raise TypeError("Wrong number or type of arguments for overloaded function 'SHAPE_COMPOUND_AddShape'.")
        self._append(aShape.Clone())

    def Empty(self):
        return not self._shapes

    def Size(self):
        return len(self._shapes)

    def Shapes(self):
        return SwigPyObject("std::vector< SHAPE *,std::allocator< SHAPE * > > const &")

    def GetSubshapes(self):
        return list(self._shapes)

    def UniqueSubshape(self):
        return as_shape_view(self._shapes[0]) if len(self._shapes) == 1 else None

    def HasIndexableSubshapes(self):
        return True

    def GetIndexableSubshapeCount(self):
        return len(self._shapes)

    def Clone(self):
        return SHAPE_COMPOUND._from(shape.Clone() for shape in self._shapes)

    def Format(self, aCplusPlus=True):
        check_bool(aCplusPlus, "SHAPE_COMPOUND_Format", 2)
        return "compound( " + "".join(shape.Format() + " " for shape in self._shapes)

    def BBox(self, aClearance=0):
        check_int(aClearance, "SHAPE_COMPOUND_BBox", 2)
        if not self._shapes:
            return BOX2I()
        box = self._shapes[0].BBox()
        for shape in self._shapes[1:]:
            box.Merge(shape.BBox())
        return box

    def Move(self, aVector):
        for shape in self._shapes:
            shape.Move(aVector)

    def Rotate(self, aAngle, aCenter=None):
        for shape in self._shapes:
            shape.Rotate(aAngle, aCenter) if aCenter is not None else shape.Rotate(aAngle)

    def IsSolid(self):
        return True

    def TransformToPolygon(self, aBuffer, aError, aErrorLoc):
        for shape in self._shapes:
            shape.TransformToPolygon(aBuffer, aError, aErrorLoc)


def _chain(message, keep_closing_point=False):
    points = []
    for node in message.nodes:
        which = node.WhichOneof("geometry")
        if which == "point":
            points.append(VECTOR2I(node.point.x_nm, node.point.y_nm))
        elif which == "arc":
            arc = node.arc
            polyline = arc_polyline_points(
                (arc.start.x_nm, arc.start.y_nm), (arc.mid.x_nm, arc.mid.y_nm), (arc.end.x_nm, arc.end.y_nm)
            )
            if points and (points[-1].x, points[-1].y) == polyline[0]:
                polyline = polyline[1:]
            points.extend(VECTOR2I(x, y) for x, y in polyline)
    if not keep_closing_point and message.closed and len(points) > 1 and (points[0].x, points[0].y) == (points[-1].x, points[-1].y):
        points.pop()
    return SHAPE_LINE_CHAIN(points, message.closed)
