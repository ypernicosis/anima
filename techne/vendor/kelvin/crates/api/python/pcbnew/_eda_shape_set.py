import copy

from . import _constants as C
from ._arc import calc_arc_center, vector_angle_degrees
from ._geometry import EDA_ANGLE, VECTOR2I, KiROUND
from ._shape_base import rotate_point
from ._swig import _swig_int

FILL_NO_FILL = 1
FILL_FILLED_SHAPE = 2
FILL_FILLED_WITH_BG_BODYCOLOR = 3
FILL_FILLED_WITH_COLOR = 4
FILL_HATCH = 5
FILL_REVERSE_HATCH = 6
FILL_CROSS_HATCH = 7
SOLID_FILLS = (FILL_FILLED_SHAPE, FILL_FILLED_WITH_BG_BODYCOLOR, FILL_FILLED_WITH_COLOR)
UI_NONE, UI_SOLID, UI_HATCH, UI_REVERSE_HATCH, UI_CROSS_HATCH = range(5)
GEOMETRY_NAMES = {
    C.SHAPE_T_SEGMENT: "segment",
    C.SHAPE_T_RECT: "rectangle",
    C.SHAPE_T_ARC: "arc",
    C.SHAPE_T_CIRCLE: "circle",
    C.SHAPE_T_POLY: "polygon",
    C.SHAPE_T_BEZIER: "bezier",
}
STYLE_TO_PROTO = {-1: 1, 0: 2, 1: 3, 2: 4, 3: 5, 4: 6}
STYLE_FROM_PROTO = {value: key for key, value in STYLE_TO_PROTO.items()}


def _wrong(method, position, kind):
    return TypeError(f"in method 'EDA_SHAPE_{method}', argument {position} of type '{kind}'")


def _int(value, method, position=2):
    if isinstance(value, bool) or not isinstance(value, int):
        raise _wrong(method, position, "int")
    return value


def _point(value, method, position=2):
    if not isinstance(value, VECTOR2I):
        raise _wrong(method, position, "VECTOR2I const &")
    return VECTOR2I(value.x, value.y)


def _copy(point):
    return VECTOR2I(point.x, point.y)


def _angle(value, method):
    if not isinstance(value, EDA_ANGLE):
        raise _wrong(method, 2, "EDA_ANGLE const &")
    return EDA_ANGLE(value)


def _same(a, b):
    return a.x == b.x and a.y == b.y


def longest_common_subset(a, b):
    table = [[0] * (len(b) + 1) for _ in range(len(a) + 1)]
    longest = 0
    for i in range(1, len(a) + 1):
        for j in range(1, len(b) + 1):
            if a[i - 1] == b[j - 1]:
                table[i][j] = table[i - 1][j - 1] + 1
                longest = max(longest, table[i][j])
    return longest


class EDA_SHAPE_SET:
    def _slots(self):
        shape = self._proto.shape
        signature = shape.SerializeToString(deterministic=True)
        state = self.__dict__.get("_ks")
        if state is not None and state["signature"] == signature:
            return state
        kept = state or {}
        kind = self._proto_kind()
        solid = self._proto_solid()
        kept_fill = kept.get("fill")
        fill = kept_fill if kept_fill is not None and (kept_fill in SOLID_FILLS) == solid else self._engine_fill(solid)
        proto_style = shape.attributes.stroke.style
        kept_style = kept.get("style")
        style = kept_style if kept_style is not None and STYLE_TO_PROTO.get(kept_style, 0) == proto_style else STYLE_FROM_PROTO.get(proto_style, -1)
        state = {
            "signature": signature,
            "kind": kind,
            "start": self._proto_start(),
            "end": self._proto_end(),
            "center": self._arc_center_kept(kept, shape) if kind == C.SHAPE_T_ARC else kept.get("center", VECTOR2I(0, 0)),
            "c1": kept.get("c1", VECTOR2I(0, 0)),
            "c2": kept.get("c2", VECTOR2I(0, 0)),
            "poly": self._proto_poly() if kind == C.SHAPE_T_POLY else kept.get("poly") or self._proto_poly(),
            "corner": shape.rectangle.corner_radius.value_nm if kind == C.SHAPE_T_RECT else kept.get("corner", 0),
            "fill": fill,
            "style": style,
            "swapped": False,
            "proxy": kept.get("proxy", False),
            "mid_cache": None,
            "bezier_points": kept.get("bezier_points", []),
        }
        if kind == C.SHAPE_T_BEZIER:
            state["c1"], state["c2"] = self._proto_bezier_controls()
        if kind == C.SHAPE_T_ARC:
            arc = shape.arc
            state["mid_cache"] = (_copy(state["start"]), _copy(state["end"]), _copy(state["center"]), VECTOR2I(arc.mid.x_nm, arc.mid.y_nm))
        self.__dict__["_ks"] = state
        if kind == C.SHAPE_T_BEZIER and "bezier_points" not in kept:
            self.RebuildBezierToSegmentsPointsList(self.GetMaxError())
        return state

    def _arc_center_kept(self, kept, shape):
        cache = kept.get("mid_cache")
        arc = shape.arc
        if cache is not None and kept.get("kind") == C.SHAPE_T_ARC:
            start, end, center, mid = cache
            if (start.x, start.y, end.x, end.y, mid.x, mid.y) == (arc.start.x_nm, arc.start.y_nm, arc.end.x_nm, arc.end.y_nm, arc.mid.x_nm, arc.mid.y_nm):
                return _copy(center)
        return self._proto_center()

    def _engine_fill(self, solid):
        default = FILL_FILLED_SHAPE if solid else FILL_NO_FILL
        board = self._board
        if board is None or getattr(board, "_session", None) is None or not self._proto.id.value or self.__dict__.get("_fill_query"):
            return default
        self.__dict__["_fill_query"] = True
        try:
            fill = self._item_query("item.shape_fill", "GetFillMode")["fill"]
        except NotImplementedError:
            return default
        finally:
            self.__dict__["_fill_query"] = False
        return fill if (fill in SOLID_FILLS) == solid else default

    def _proto_kind(self):
        return {
            "segment": C.SHAPE_T_SEGMENT,
            "rectangle": C.SHAPE_T_RECT,
            "arc": C.SHAPE_T_ARC,
            "circle": C.SHAPE_T_CIRCLE,
            "polygon": C.SHAPE_T_POLY,
            "bezier": C.SHAPE_T_BEZIER,
        }.get(self._proto.shape.WhichOneof("geometry"), C.SHAPE_T_UNDEFINED)

    def _proto_solid(self):
        return self._proto.shape.attributes.fill.fill_type == 2

    def _proto_bezier_controls(self):
        bezier = self._proto.shape.bezier
        return VECTOR2I(bezier.control1.x_nm, bezier.control1.y_nm), VECTOR2I(bezier.control2.x_nm, bezier.control2.y_nm)

    def _proto_center(self):
        board = self._board
        stored = board._stored_arc_center(self) if board is not None else None
        arc = self._proto.shape.arc
        hint = self.__dict__.get("_center_hint")
        if hint is not None and hint[0] == (arc.start.x_nm, arc.start.y_nm, arc.mid.x_nm, arc.mid.y_nm, arc.end.x_nm, arc.end.y_nm):
            return VECTOR2I(*hint[1])
        return VECTOR2I(*(stored or calc_arc_center((arc.start.x_nm, arc.start.y_nm), (arc.mid.x_nm, arc.mid.y_nm), (arc.end.x_nm, arc.end.y_nm))))

    def _ks_peek(self):
        state = self.__dict__.get("_ks")
        if state is not None and state["signature"] == self._proto.shape.SerializeToString(deterministic=True):
            return state
        return None

    def _state_center(self, state):
        kind = state["kind"]
        if kind == C.SHAPE_T_ARC:
            return state["center"]
        if kind == C.SHAPE_T_CIRCLE:
            return state["start"]
        if kind == C.SHAPE_T_SEGMENT:
            return VECTOR2I(int((state["start"].x + state["end"].x) / 2), int((state["start"].y + state["end"].y) / 2))
        if kind == C.SHAPE_T_RECT:
            return self._points_center([state["start"], state["end"]])
        if kind == C.SHAPE_T_POLY:
            return self._points_center(_vertices(state["poly"]))
        if kind == C.SHAPE_T_BEZIER:
            return self._points_center(state["bezier_points"])
        return VECTOR2I(0, 0)

    def _arc_angles(self, state):
        center = self._state_center(state)
        start = vector_angle_degrees(state["start"].x - center.x, state["start"].y - center.y)
        end = vector_angle_degrees(state["end"].x - center.x, state["end"].y - center.y)
        if end == start:
            end = start + 360.0
        while end < start:
            end += 360.0
        return start, end

    def _arc_mid(self, state):
        cache = state["mid_cache"]
        if cache is not None and _same(cache[0], state["start"]) and _same(cache[1], state["end"]) and _same(cache[2], state["center"]):
            return cache[3]
        start, end = self._arc_angles(state)
        return rotate_point(state["start"], state["center"], EDA_ANGLE(-(end - start) / 2.0))

    def _commit(self, state):
        from ._shape import SHAPE_POLY_SET
        from ._items import set_vector

        shape = self._proto.shape
        kind = state["kind"]
        name = GEOMETRY_NAMES.get(kind)
        if name != shape.WhichOneof("geometry"):
            shape.ClearField("geometry")
        if kind == C.SHAPE_T_SEGMENT:
            set_vector(shape.segment.start, state["start"])
            set_vector(shape.segment.end, state["end"])
        elif kind == C.SHAPE_T_RECT:
            set_vector(shape.rectangle.top_left, state["start"])
            set_vector(shape.rectangle.bottom_right, state["end"])
            shape.rectangle.corner_radius.value_nm = state["corner"]
        elif kind == C.SHAPE_T_ARC:
            mid = self._arc_mid(state)
            set_vector(shape.arc.start, state["start"])
            set_vector(shape.arc.mid, mid)
            set_vector(shape.arc.end, state["end"])
        elif kind == C.SHAPE_T_CIRCLE:
            set_vector(shape.circle.center, state["start"])
            set_vector(shape.circle.radius_point, state["end"])
        elif kind == C.SHAPE_T_POLY:
            shape.polygon.ClearField("polygons")
            poly = state["poly"]
            for index in range(poly.OutlineCount()):
                message = shape.polygon.polygons.add()
                for chain, target in [(poly.Outline(index), message.outline)] + [(poly.Hole(index, hole), message.holes.add()) for hole in range(poly.HoleCount(index))]:
                    target.closed = chain.IsClosed()
                    for point_index in range(chain.PointCount()):
                        point = chain.CPoint(point_index)
                        node = target.nodes.add().point
                        node.x_nm, node.y_nm = point.x, point.y
        elif kind == C.SHAPE_T_BEZIER:
            set_vector(shape.bezier.start, state["start"])
            set_vector(shape.bezier.end, state["end"])
            set_vector(shape.bezier.control1, state["c1"])
            set_vector(shape.bezier.control2, state["c2"])
        shape.attributes.fill.fill_type = 2 if state["fill"] in SOLID_FILLS else 3
        shape.attributes.stroke.style = STYLE_TO_PROTO.get(state["style"], 0)
        if not isinstance(state["poly"], SHAPE_POLY_SET):
            state["poly"] = SHAPE_POLY_SET()
        self._touch()
        state["signature"] = shape.SerializeToString(deterministic=True)

    def _edit(self, change):
        state = self._slots()
        change(state)
        self._commit(state)

    def SetShape(self, aShape):
        kind = _int(aShape, "SetShape")
        state = self._slots()
        state["kind"] = kind
        if kind in GEOMETRY_NAMES:
            self._commit(state)

    def SetStart(self, aStart):
        point = _point(aStart, "SetStart")

        def change(state):
            state["start"] = point
            state["swapped"] = False

        self._edit(change)

    def SetEnd(self, aEnd):
        point = _point(aEnd, "SetEnd")

        def change(state):
            state["end"] = point
            state["swapped"] = False

        self._edit(change)

    def _axis(self, name, axis, value, method):
        value = _int(value, method, 2)

        def change(state):
            setattr(state[name], axis, value)
            state["swapped"] = False

        self._edit(change)

    def SetStartX(self, x):
        self._axis("start", "x", x, "SetStartX")

    def SetStartY(self, y):
        self._axis("start", "y", y, "SetStartY")

    def SetEndX(self, x):
        self._axis("end", "x", x, "SetEndX")

    def SetEndY(self, y):
        self._axis("end", "y", y, "SetEndY")

    def SetTop(self, val):
        self.SetStartY(val)

    def SetLeft(self, val):
        self.SetStartX(val)

    def SetRight(self, val):
        self.SetEndX(val)

    def SetBottom(self, val):
        self.SetEndY(val)

    def SetCenterX(self, x):
        x = _int(x, "SetCenterX")

        def change(state):
            state["end"].x += x - state["start"].x
            state["start"].x = x

        self._edit(change)

    def SetCenterY(self, y):
        y = _int(y, "SetCenterY")

        def change(state):
            state["end"].y += y - state["start"].y
            state["start"].y = y

        self._edit(change)

    def SetCenter(self, aCenter):
        point = _point(aCenter, "SetCenter")

        def change(state):
            if state["kind"] == C.SHAPE_T_ARC:
                state["center"] = point
            elif state["kind"] == C.SHAPE_T_CIRCLE:
                state["start"] = point

        self._edit(change)

    def SetRadius(self, aX):
        x = _int(aX, "SetRadius")

        def change(state):
            state["end"] = VECTOR2I(state["start"].x + x, state["start"].y)

        self._edit(change)

    def SetBezierC1(self, aPt):
        point = _point(aPt, "SetBezierC1")

        def change(state):
            state["c1"] = point

        self._edit(change)

    def SetBezierC2(self, aPt):
        point = _point(aPt, "SetBezierC2")

        def change(state):
            state["c2"] = point

        self._edit(change)

    def GetBezierC1(self):
        state = self._ks_peek()
        return _copy(state["c1"]) if state is not None else self._proto_bezier_controls()[0]

    def GetBezierC2(self):
        state = self._ks_peek()
        return _copy(state["c2"]) if state is not None else self._proto_bezier_controls()[1]

    def SetCornerRadius(self, aRadius):
        radius = _int(aRadius, "SetCornerRadius")

        def change(state):
            if state["kind"] == C.SHAPE_T_RECT:
                width = abs(state["end"].x - state["start"].x)
                height = abs(state["end"].y - state["start"].y)
                state["corner"] = min(max(radius, 0), min(width, height) // 2)
            else:
                state["corner"] = radius

        self._edit(change)

    def GetCornerRadius(self):
        state = self._ks_peek()
        if state is not None:
            return state["corner"]
        return self._proto.shape.rectangle.corner_radius.value_nm

    def SetRectangleHeight(self, aHeight):
        height = _int(aHeight, "SetRectangleHeight")
        if self._slots()["kind"] == C.SHAPE_T_RECT:
            self.SetEndY(self.GetStartY() + height)

    def SetRectangleWidth(self, aWidth):
        width = _int(aWidth, "SetRectangleWidth")
        if self._slots()["kind"] == C.SHAPE_T_RECT:
            self.SetEndX(self.GetStartX() + width)

    def SetRectangle(self, aHeight, aWidth):
        _int(aHeight, "SetRectangle", 2)
        _int(aWidth, "SetRectangle", 3)

    def SetWidth(self, aWidth):
        width = _int(aWidth, "SetWidth")
        self._proto.shape.attributes.stroke.width.value_nm = width
        self._touch()

    def SetFilled(self, aFlag):
        flag = bool(aFlag)
        self.SetFillMode(FILL_FILLED_SHAPE if flag else FILL_NO_FILL)

    def SetFillMode(self, aFill):
        fill = _int(aFill, "SetFillMode")

        def change(state):
            state["fill"] = fill

        self._edit(change)

    def GetFillMode(self):
        return self._slots()["fill"]

    def IsSolidFill(self):
        return self.GetFillMode() in SOLID_FILLS

    def IsAnyFill(self):
        return self.GetFillMode() != FILL_NO_FILL

    def IsHatchedFill(self):
        return self.GetFillMode() in (FILL_HATCH, FILL_REVERSE_HATCH, FILL_CROSS_HATCH)

    def SetFillModeProp(self, aFill):
        fill = _int(aFill, "SetFillModeProp")
        mapping = {UI_NONE: FILL_NO_FILL, UI_HATCH: FILL_HATCH, UI_REVERSE_HATCH: FILL_REVERSE_HATCH, UI_CROSS_HATCH: FILL_CROSS_HATCH}
        if fill in mapping:
            self.SetFillMode(mapping[fill])
        else:
            self.SetFilled(True)

    def GetFillModeProp(self):
        return {FILL_NO_FILL: UI_NONE, FILL_HATCH: UI_HATCH, FILL_REVERSE_HATCH: UI_REVERSE_HATCH, FILL_CROSS_HATCH: UI_CROSS_HATCH}.get(self.GetFillMode(), UI_SOLID)

    def SetHatchingDirty(self):
        return None

    def SetFillColor(self, aColor):
        from ._color import COLOR4D

        if not isinstance(aColor, COLOR4D):
            raise _wrong("SetFillColor", 2, "COLOR4D const &")
        self._write_color(self._proto.shape.attributes.fill, aColor)

    def SetLineColor(self, aColor):
        from ._color import COLOR4D

        if not isinstance(aColor, COLOR4D):
            raise _wrong("SetLineColor", 2, "COLOR4D const &")
        self._write_color(self._proto.shape.attributes.stroke, aColor)

    def _write_color(self, target, color):
        if color == type(color).UNSPECIFIED:
            target.ClearField("color")
        else:
            target.color.r, target.color.g, target.color.b, target.color.a = color.r, color.g, color.b, color.a
        self._touch()

    def SetLineStyle(self, aStyle):
        raise _wrong("SetLineStyle", 2, "LINE_STYLE const")

    def GetLineStyle(self):
        from ._board_extra import pointer

        return pointer("LINE_STYLE")

    def GetStroke(self):
        from ._board_extra import pointer

        return pointer("STROKE_PARAMS *")

    def SetIsProxyItem(self, aIsProxy=True):
        state = self._slots()
        state["proxy"] = bool(aIsProxy)

    def IsProxyItem(self):
        state = self._ks_peek()
        return bool(state and state["proxy"])

    def EndsSwapped(self):
        state = self._ks_peek()
        return bool(state and state["swapped"])

    def SetPolyShape(self, aShape):
        from ._shape import SHAPE_POLY_SET

        if not isinstance(aShape, SHAPE_POLY_SET):
            raise _wrong("SetPolyShape", 2, "SHAPE_POLY_SET const &")

        def change(state):
            poly = SHAPE_POLY_SET(copy.deepcopy(aShape._outlines))
            for outline, _ in poly._outlines:
                outline.SetClosed(True)
            state["poly"] = poly

        self._edit(change)

    def SetPolyPoints(self, aPoints):
        from ._shape import SHAPE_POLY_SET

        points = [_point(point, "SetPolyPoints") for point in aPoints]

        def change(state):
            poly = SHAPE_POLY_SET()
            poly.NewOutline()
            for point in points:
                poly.Append(point.x, point.y)
            state["poly"] = poly

        self._edit(change)

    def SetArcGeometry(self, aStart, aMid, aEnd):
        start, mid, end = _point(aStart, "SetArcGeometry"), _point(aMid, "SetArcGeometry", 3), _point(aEnd, "SetArcGeometry", 4)

        def change(state):
            state["mid_cache"] = None
            state["start"], state["end"] = start, end
            state["center"] = VECTOR2I(*calc_arc_center((start.x, start.y), (mid.x, mid.y), (end.x, end.y)))
            new_mid = self._arc_mid(state)
            state["mid_cache"] = (_copy(start), _copy(end), _copy(state["center"]), _copy(mid))
            distance = float(new_mid.x - mid.x) ** 2 + float(new_mid.y - mid.y) ** 2
            radial = float(new_mid.x - state["center"].x) ** 2 + float(new_mid.y - state["center"].y) ** 2
            state["swapped"] = False
            if distance > radial:
                state["start"], state["end"] = state["end"], state["start"]
                state["swapped"] = True

        self._edit(change)

    def SetCachedArcData(self, aStart, aMid, aEnd, aCenter):
        start, mid, end, center = (_point(aStart, "SetCachedArcData"), _point(aMid, "SetCachedArcData", 3), _point(aEnd, "SetCachedArcData", 4), _point(aCenter, "SetCachedArcData", 5))
        state = self._slots()
        state["mid_cache"] = (start, end, center, mid)
        self._commit(state)

    def SetArcAngleAndEnd(self, aAngle, aCheckNegativeAngle=False):
        angle = _angle(aAngle, "SetArcAngleAndEnd")

        def change(state):
            normalized = EDA_ANGLE(angle)
            normalized.Normalize720()
            state["end"] = rotate_point(state["start"], state["center"], EDA_ANGLE(-normalized.AsDegrees()))
            if aCheckNegativeAngle and angle.AsDegrees() < 0.0:
                state["start"], state["end"] = state["end"], state["start"]
                state["swapped"] = True

        self._edit(change)

    def SetArcAngle(self, aAngle):
        self.SetArcAngleAndEnd(aAngle, True)

    def GetPolyShape(self):
        state = self._ks_peek()
        return state["poly"] if state is not None else self._proto_poly()

    def GetStart(self):
        state = self._ks_peek()
        if state is None and "_stale_corners" in self.__dict__ and self._proto.shape.WhichOneof("geometry") == "polygon":
            return _copy(self.__dict__["_stale_corners"][0])
        return _copy(state["start"]) if state is not None else self._proto_start()

    def GetEnd(self):
        state = self._ks_peek()
        if state is None and "_stale_corners" in self.__dict__ and self._proto.shape.WhichOneof("geometry") == "polygon":
            return _copy(self.__dict__["_stale_corners"][1])
        return _copy(state["end"]) if state is not None else self._proto_end()

    def GetArcMid(self):
        return _copy(self._arc_mid(self._slots()))

    def CalcArcAngles(self, aStartAngle, aEndAngle):
        if not isinstance(aStartAngle, EDA_ANGLE):
            raise _wrong("CalcArcAngles", 2, "EDA_ANGLE &")
        if not isinstance(aEndAngle, EDA_ANGLE):
            raise _wrong("CalcArcAngles", 3, "EDA_ANGLE &")
        start, end = self._arc_angles(self._slots())
        aStartAngle._degrees, aEndAngle._degrees = start, end
        return None

    def GetHatching(self):
        from ._shape import SHAPE_POLY_SET

        return SHAPE_POLY_SET()

    def GetHatchLines(self):
        from ._board_extra import pointer

        return pointer("std::vector< SEG,std::allocator< SEG > > *")

    def UpdateHatching(self):
        return None

    def _effective_shapes(self, *arguments):
        from ._board_extra import pointer

        return pointer("std::vector< SHAPE *,std::allocator< SHAPE * > > *")

    def MakeEffectiveShapes(self, aEdgeOnly=False):
        return self._effective_shapes(aEdgeOnly)

    def MakeEffectiveShapesForHitTesting(self):
        return self._effective_shapes()

    def MakeEffectiveShapesForStroking(self):
        return self._effective_shapes()

    def ShapeGetMsgPanelInfo(self, aFrame, aList):
        raise _wrong("ShapeGetMsgPanelInfo", 3, "std::vector< MSG_PANEL_ITEM,std::allocator< MSG_PANEL_ITEM > > &")

    def GetCenter(self):
        state = self._ks_peek()
        if state is not None and state["kind"] == C.SHAPE_T_ARC:
            return _copy(state["center"])
        if state is not None and state["kind"] == C.SHAPE_T_BEZIER:
            return self._points_center(state["bezier_points"])
        return self._geometry_center()

    def _points_center(self, points):
        if not points:
            return VECTOR2I(0, 0)
        inflate = max(0, self.GetWidth()) // 2
        low_x, high_x = min(p.x for p in points) - inflate, max(p.x for p in points) + inflate
        low_y, high_y = min(p.y for p in points) - inflate, max(p.y for p in points) + inflate
        return VECTOR2I(low_x + (high_x - low_x) // 2, low_y + (high_y - low_y) // 2)

    def RebuildBezierToSegmentsPointsList(self, aMaxError):
        error = _int(aMaxError, "RebuildBezierToSegmentsPointsList")
        state = self._slots()
        if state["kind"] != C.SHAPE_T_BEZIER:
            return None
        coordinates = [state["start"].x, state["start"].y, state["c1"].x, state["c1"].y, state["c2"].x, state["c2"].y, state["end"].x, state["end"].y]
        from ._shape_engine import session

        answer = session().query("shape.bezier_points", points=coordinates, max_error=error)
        state["bezier_points"] = [VECTOR2I(x, y) for x, y in answer["points"]]

    def SetPosition(self, aPos):
        point = _point(aPos, "SetPosition")
        current = self.GetPosition()
        self.Move(VECTOR2I(point.x - current.x, point.y - current.y))

    SetPos = SetPosition

    def Serialize(self, aContainer):
        raise TypeError(f"invalid null reference in method '{self._class_name}_Serialize', argument 2 of type 'google::protobuf::Any &'")

    def Deserialize(self, aContainer):
        raise TypeError(f"invalid null reference in method '{self._class_name}_Deserialize', argument 2 of type 'google::protobuf::Any const &'")

    def TransformShapeToPolygon(self, aBuffer, aClearance, aError, aErrorLoc, ignoreLineWidth=False, includeFill=False):
        from ._shape import SHAPE_POLY_SET
        from ._shape_json import polygons_to_outlines

        if not isinstance(aBuffer, SHAPE_POLY_SET):
            raise TypeError("in method 'EDA_SHAPE_TransformShapeToPolygon', argument 2 of type 'SHAPE_POLY_SET &'")
        aClearance = _swig_int(aClearance, "EDA_SHAPE_TransformShapeToPolygon", 3)
        aError = _swig_int(aError, "EDA_SHAPE_TransformShapeToPolygon", 4)
        aErrorLoc = _swig_int(aErrorLoc, "EDA_SHAPE_TransformShapeToPolygon", 5, "ERROR_LOC")
        answer = self._item_query(
            "shape.polygon",
            "TransformShapeToPolygon",
            clearance=aClearance,
            error=aError,
            error_loc=aErrorLoc,
            ignore_line_width=bool(ignoreLineWidth),
            include_fill=bool(includeFill),
            proxy=bool(self._slots()["proxy"]),
        )
        aBuffer._outlines.extend(polygons_to_outlines(answer["polygons"]))

    def GetCorners(self):
        kind = self._slots()["kind"]
        if kind == C.SHAPE_T_RECT:
            corners = list(self.GetRectCorners())
        elif kind == C.SHAPE_T_POLY:
            corners = [_copy(point) for point in self.GetPolyPoints()]
        else:
            raise NotImplementedError(f"PCB_SHAPE::GetCorners: unimplemented for {GEOMETRY_NAMES.get(kind, 'UNDEFINED')}")
        while len(corners) < 4:
            corners.append(VECTOR2I(corners[-1].x + 10, corners[-1].y + 10))
        return tuple(corners)

    def Scale(self, aScale):
        if isinstance(aScale, bool) or not isinstance(aScale, (int, float)):
            raise TypeError("in method 'PCB_SHAPE_Scale', argument 2 of type 'double'")
        factor = float(aScale)

        def scaled(point):
            return VECTOR2I(KiROUND(point.x * factor), KiROUND(point.y * factor))

        def change(state):
            from ._shape import SHAPE_POLY_SET

            kind = state["kind"]
            if kind == C.SHAPE_T_ARC:
                state["center"] = scaled(state["center"])
            if kind in (C.SHAPE_T_ARC, C.SHAPE_T_SEGMENT, C.SHAPE_T_RECT, C.SHAPE_T_CIRCLE, C.SHAPE_T_BEZIER):
                state["start"] = scaled(state["start"])
                state["end"] = scaled(state["end"])
            if kind == C.SHAPE_T_BEZIER:
                state["c1"] = scaled(state["c1"])
                state["c2"] = scaled(state["c2"])
            elif kind == C.SHAPE_T_POLY:
                poly = SHAPE_POLY_SET()
                poly.NewOutline()
                for point in self.GetPolyPoints():
                    moved = scaled(point)
                    poly.Append(moved.x, moved.y)
                state["poly"] = poly

        self._edit(change)
        if self.GetShape() == C.SHAPE_T_BEZIER:
            self.RebuildBezierToSegmentsPointsList(self.GetMaxError())

    def Move(self, aMoveVector):
        offset = _point(aMoveVector, "Move")
        if offset.x == 0 and offset.y == 0:
            return
        if self._on_server(lambda session, kiid: session.move_items([kiid], offset.x, offset.y).moved_items[0].item):
            return

        def shifted(point):
            return VECTOR2I(point.x + offset.x, point.y + offset.y)

        def change(state):
            from ._shape import SHAPE_POLY_SET

            kind = state["kind"]
            if kind == C.SHAPE_T_ARC:
                state["center"] = shifted(state["center"])
            if kind in (C.SHAPE_T_ARC, C.SHAPE_T_SEGMENT, C.SHAPE_T_RECT, C.SHAPE_T_CIRCLE, C.SHAPE_T_BEZIER):
                state["start"] = shifted(state["start"])
                state["end"] = shifted(state["end"])
            if kind == C.SHAPE_T_BEZIER:
                state["c1"] = shifted(state["c1"])
                state["c2"] = shifted(state["c2"])
                state["bezier_points"] = [shifted(point) for point in state["bezier_points"]]
            elif kind == C.SHAPE_T_POLY:
                poly = SHAPE_POLY_SET()
                poly.NewOutline()
                for point in self.GetPolyPoints():
                    moved = shifted(point)
                    poly.Append(moved.x, moved.y)
                state["poly"] = poly

        self._edit(change)

    def Rotate(self, aRotCentre, aAngle):
        centre = _point(aRotCentre, "Rotate")
        if not hasattr(aAngle, "AsDegrees"):
            raise _wrong("Rotate", 3, "EDA_ANGLE const &")
        degrees = aAngle.AsDegrees()
        if degrees == 0:
            return
        was_rectangle = self._proto.shape.WhichOneof("geometry") == "rectangle" and degrees % 90 != 0
        corners = (self.GetStart(), self.GetEnd()) if was_rectangle else None
        if self._on_server(lambda session, kiid: session.rotate_items([kiid], (centre.x, centre.y), degrees).moved_items[0].item):
            if corners is not None:
                self.__dict__["_stale_corners"] = corners
            return
        from ._transform import rotate_point

        def turned(point):
            x, y = rotate_point(point.x, point.y, centre.x, centre.y, degrees)
            return VECTOR2I(x, y)

        def change(state):
            from ._shape import SHAPE_POLY_SET

            kind = state["kind"]
            if kind == C.SHAPE_T_RECT and not aAngle.IsCardinal():
                from ._shape_engine import call

                start, end = state["start"], state["end"]
                rounded = call("shape", "RoundRectToPolygon", None, [start.x, start.y], end.x - start.x, end.y - start.y, state["corner"], self.GetMaxError())[1]
                poly = SHAPE_POLY_SET._from_state(rounded)
                poly.Rotate(aAngle, centre)
                state["kind"] = C.SHAPE_T_POLY
                state["poly"] = poly
                return
            if kind == C.SHAPE_T_ARC:
                state["center"] = turned(state["center"])
            if kind in (C.SHAPE_T_ARC, C.SHAPE_T_SEGMENT, C.SHAPE_T_RECT, C.SHAPE_T_CIRCLE, C.SHAPE_T_BEZIER):
                state["start"] = turned(state["start"])
                state["end"] = turned(state["end"])
            if kind == C.SHAPE_T_BEZIER:
                state["c1"] = turned(state["c1"])
                state["c2"] = turned(state["c2"])
                state["bezier_points"] = [turned(point) for point in state["bezier_points"]]
            elif kind == C.SHAPE_T_POLY:
                state["poly"].Rotate(aAngle, centre)

        self._edit(change)

    def GetBezierPoints(self):
        return tuple(_copy(point) for point in self._slots()["bezier_points"])

    def SwapShape(self, aImage):
        if not isinstance(aImage, EDA_SHAPE_SET):
            raise _wrong("SwapShape", 2, "EDA_SHAPE *")
        mine, theirs = self._slots(), aImage._slots()
        own, other = self._proto.shape.SerializeToString(), aImage._proto.shape.SerializeToString()
        self._proto.shape.ParseFromString(other)
        aImage._proto.shape.ParseFromString(own)
        mine["proxy"], theirs["proxy"] = theirs["proxy"], mine["proxy"]
        self.__dict__["_ks"], aImage.__dict__["_ks"] = theirs, mine
        theirs["signature"] = self._proto.shape.SerializeToString(deterministic=True)
        mine["signature"] = aImage._proto.shape.SerializeToString(deterministic=True)
        self._touch()
        aImage._touch()

    def Compare(self, aOther):
        if not isinstance(aOther, EDA_SHAPE_SET):
            raise _wrong("Compare", 2, "EDA_SHAPE const *")
        a, b = self._slots(), aOther._slots()
        epsilon = 2

        def test(x, y):
            return x - y if x != y else 0

        def test_e(x, y):
            return x - y if abs(x - y) > epsilon else 0

        for left, right in ((a["start"], b["start"]), (a["end"], b["end"])):
            for axis in ("x", "y"):
                result = test_e(getattr(left, axis), getattr(right, axis))
                if result:
                    return result
        result = test(a["kind"], b["kind"])
        if result:
            return result
        kind = a["kind"]
        extra = []
        if kind == C.SHAPE_T_RECT:
            result = test(a["corner"], b["corner"])
            if result:
                return result
        elif kind == C.SHAPE_T_ARC:
            extra = [(self._arc_mid(a), aOther._arc_mid(b))]
        elif kind == C.SHAPE_T_BEZIER:
            extra = [(a["c1"], b["c1"]), (a["c2"], b["c2"])]
        elif kind == C.SHAPE_T_POLY:
            result = test(_vertices(a["poly"]).__len__(), _vertices(b["poly"]).__len__())
            if result:
                return result
        for left, right in extra:
            for axis in ("x", "y"):
                result = test_e(getattr(left, axis), getattr(right, axis))
                if result:
                    return result
        first, second = _vertices(a["poly"]), _vertices(b["poly"])
        for left, right in zip(first, second):
            for axis in ("x", "y"):
                result = test_e(getattr(left, axis), getattr(right, axis))
                if result:
                    return result
        for left, right in ((self.GetWidth(), aOther.GetWidth()),):
            result = test_e(left, right)
            if result:
                return result
        result = test(self._stroke_style(a), aOther._stroke_style(b))
        if result:
            return result
        return test(a["fill"], b["fill"])

    def _stroke_style(self, state):
        return state["style"]

    def Similarity(self, aOther):
        if not hasattr(aOther, "_proto"):
            raise _wrong("Similarity", 2, "BOARD_ITEM const &")
        if not isinstance(aOther, EDA_SHAPE_SET) or self.GetShape() != aOther.GetShape():
            return 0.0
        a, b = self._slots(), aOther._slots()
        similarity = 1.0
        checks = (
            a["fill"] != b["fill"],
            self.GetWidth() != aOther.GetWidth(),
            a["style"] != b["style"],
            self.GetFillColor() != aOther.GetFillColor(),
            not _same(a["start"], b["start"]),
            not _same(a["end"], b["end"]),
            not _same(a["center"], b["center"]),
            not _same(a["c1"], b["c1"]),
            not _same(a["c2"], b["c2"]),
        )
        for differs in checks:
            if differs:
                similarity *= 0.9
        first, second = _vertices(a["poly"]), _vertices(b["poly"])
        steps_a, steps_b = _steps(first), _steps(second)
        longest = longest_common_subset(steps_a, steps_b)
        return similarity * 0.9 ** (len(first) + len(second) - 2 * longest)


def _vertices(poly):
    return [point for outline, holes in poly._outlines for chain in [outline, *holes] for point in chain._points]


def _steps(points):
    last = VECTOR2I(0, 0)
    result = []
    for point in points:
        result.append((last.x - point.x, last.y - point.y))
        last = point
    return result
