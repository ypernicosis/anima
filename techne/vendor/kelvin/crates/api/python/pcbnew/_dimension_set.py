import math

from kipy.proto.board import board_types_pb2 as proto
from kipy.proto.common.types import base_types_pb2 as base

from . import _constants as C
from ._geometry import VECTOR2I
from ._layers import layer_to_proto

ARROW_LENGTH = 1270000
ARROW_ANGLE_DEGREES = 27.5
LINE_THICKNESS = 200000
UNIT_FORMAT_BARE_SUFFIX = 1
UNIT_FORMAT_NO_SUFFIX = 0
ALIGNMENT_X_AXIS = base.AxisAlignment.AA_X_AXIS
ALIGNMENT_Y_AXIS = base.AxisAlignment.AA_Y_AXIS
STYLE_UNITS = {C.DIM_UNITS_MODE_INCH: C.EDA_UNITS_INCH, C.DIM_UNITS_MODE_MILS: C.EDA_UNITS_MILS, C.DIM_UNITS_MODE_MM: C.EDA_UNITS_MM}
UNITS_MODE = {C.EDA_UNITS_MILS: C.DIM_UNITS_MODE_MILS, C.EDA_UNITS_MM: C.DIM_UNITS_MODE_MM}


def _wrong(owner, method, position, kind):
    return TypeError(f"in method '{owner}_{method}', argument {position} of type '{kind}'")


def _integer(value):
    return isinstance(value, int)


def _number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def extension_height():
    return int(ARROW_LENGTH * math.sin(math.radians(ARROW_ANGLE_DEGREES)))


def new_dimension_message(style):
    message = proto.Dimension()
    message.layer = layer_to_proto(C.Dwgs_User)
    attributes = message.text.attributes
    attributes.size.x_nm = attributes.size.y_nm = 1270000
    attributes.line_spacing = 1.0
    attributes.visible = True
    message.unit = C.DIM_UNITS_MODE_INCH + 1
    message.unit_format = (UNIT_FORMAT_NO_SUFFIX if style in ("leader", "radial", "center") else UNIT_FORMAT_BARE_SUFFIX) + 1
    message.arrow_direction = proto.DimensionArrowDirection.DAD_OUTWARD
    message.precision = C.DIM_PRECISION_X_XXXX + 1
    message.line_thickness.value_nm = LINE_THICKNESS
    message.arrow_length.value_nm = ARROW_LENGTH
    message.extension_offset.value_nm = 0
    message.text_position = 1
    message.keep_text_aligned = style != "leader"
    if style == "aligned":
        message.aligned.height.value_nm = 0
        message.aligned.extension_height.value_nm = extension_height()
    elif style == "orthogonal":
        message.orthogonal.height.value_nm = 0
        message.orthogonal.extension_height.value_nm = extension_height()
        message.orthogonal.alignment = ALIGNMENT_X_AXIS
    elif style == "radial":
        message.radial.leader_length.value_nm = ARROW_LENGTH * 3
        message.prefix = "R "
    elif style == "leader":
        message.leader.border_style = C.DIM_TEXT_BORDER_NONE + 1
        message.override_text_enabled = True
        message.override_text = "Leader"
    else:
        message.center.end.SetInParent()
        message.override_text_enabled = True
    return message


class DIMENSION_SET:
    def _dim_slots(self):
        slots = self.__dict__.get("_slots")
        if slots is None:
            slots = self.__dict__["_slots"] = {"measured": 0, "crossbar": (VECTOR2I(0, 0), VECTOR2I(0, 0)), "shapes": ()}
            self._absorb(self._item_query("dimension.update", "Update"), keep_text=True)
        return slots

    def _absorb(self, answer, keep_text=False):
        slots = self.__dict__["_slots"]
        if answer["measured"] is not None:
            slots["measured"] = answer["measured"]
        if answer["crossbar"] is not None:
            sx, sy, ex, ey = answer["crossbar"]
            slots["crossbar"] = (VECTOR2I(sx, sy), VECTOR2I(ex, ey))
        from ._shape_simple import SHAPE_CIRCLE, SHAPE_SEGMENT

        shapes = []
        for shape in answer["shapes"]:
            if shape["kind"] == "segment":
                shapes.append(SHAPE_SEGMENT(VECTOR2I(*shape["a"]), VECTOR2I(*shape["b"])))
            else:
                shapes.append(SHAPE_CIRCLE(VECTOR2I(*shape["center"]), shape["radius"]))
        slots["shapes"] = tuple(shapes)
        if not keep_text:
            self._text_proto.position.x_nm = answer["text_x"]
            self._text_proto.position.y_nm = answer["text_y"]
            self.SetTextAngleDegrees(answer["text_angle"])

    def _fresh_slots(self):
        self.__dict__["_slots"] = {"measured": 0, "crossbar": (VECTOR2I(0, 0), VECTOR2I(0, 0)), "shapes": ()}

    def Update(self):
        if "_slots" not in self.__dict__:
            self._fresh_slots()
        answer = self._item_query("dimension.update", "Update")
        self._absorb(answer)
        self._shown = self._full_text()
        self._text_proto.text = self._shown
        self._touch()
        return None

    def GetMeasuredValue(self):
        return self._dim_slots()["measured"]

    def SetMeasuredValue(self, aValue):
        if not _integer(aValue):
            raise _wrong("PCB_DIMENSION_BASE", "SetMeasuredValue", 2, "int")
        self._dim_slots()["measured"] = aValue

    def GetShapes(self):
        return self._dim_slots()["shapes"]

    def GetTextAngleDegreesProp(self):
        return self.GetTextAngleDegrees()

    def ChangeTextAngleDegrees(self, aDegrees):
        if not _number(aDegrees):
            raise _wrong("PCB_DIMENSION_BASE", "ChangeTextAngleDegrees", 2, "double")
        self.SetTextAngleDegrees(aDegrees)
        self.Update()

    def _units_state(self):
        state = self.__dict__.get("_units")
        if state is None or state[2] != self._proto.unit:
            mode = self._proto.unit - 1 if self._proto.unit else C.DIM_UNITS_MODE_AUTOMATIC
            auto = mode == C.DIM_UNITS_MODE_AUTOMATIC
            if auto:
                units = self._automatic_units()
            else:
                units = STYLE_UNITS[mode]
            state = self.__dict__["_units"] = [units, auto, self._proto.unit]
        return state

    def _automatic_units(self):
        board = self._query_board()
        if self._proto.id.value and self._board is not None and self._board._session is not None:
            return self._item_query("dimension.update", "GetUnits")["units"]
        return board.GetUserUnits() if board is not None else C.EDA_UNITS_MM

    def _write_units(self, state):
        mode = C.DIM_UNITS_MODE_AUTOMATIC if state[1] else UNITS_MODE.get(state[0], C.DIM_UNITS_MODE_INCH)
        self._proto.unit = mode + 1
        state[2] = self._proto.unit
        self._touch()

    def _take_settings(self, created):
        if "_units" not in self.__dict__ and created:
            return None
        state = self._units_state()
        return {"dimension_units": state[0]} if state[1] else None

    def GetUnits(self):
        return self._units_state()[0]

    def SetUnits(self, aUnits):
        if not _integer(aUnits):
            raise _wrong("PCB_DIMENSION_BASE", "SetUnits", 2, "EDA_UNITS")
        state = self._units_state()
        state[0] = aUnits
        self._write_units(state)

    def SetAutoUnits(self, aAuto=True):
        state = self._units_state()
        state[1] = bool(aAuto)
        self._write_units(state)

    def GetUnitsMode(self):
        state = self._units_state()
        if state[1]:
            return C.DIM_UNITS_MODE_AUTOMATIC
        return UNITS_MODE.get(state[0], C.DIM_UNITS_MODE_INCH)

    def SetUnitsMode(self, aMode):
        state = self._units_state()
        if aMode == C.DIM_UNITS_MODE_AUTOMATIC:
            state[1] = True
            board = self._query_board()
            state[0] = board.GetUserUnits() if board is not None else C.EDA_UNITS_MM
        else:
            state[1] = False
            state[0] = STYLE_UNITS.get(aMode, state[0])
        self._write_units(state)

    def UpdateUnits(self):
        self.SetUnitsMode(self.GetUnitsMode())
        self.Update()


class ALIGNED_SET:
    def GetAngle(self):
        end, start = self.GetEnd(), self.GetStart()
        return math.atan2(float(end.y - start.y), float(end.x - start.x))

    def GetCrossbarStart(self):
        return VECTOR2I(self._dim_slots()["crossbar"][0])

    def GetCrossbarEnd(self):
        return VECTOR2I(self._dim_slots()["crossbar"][1])

    def ChangeHeight(self, aHeight):
        if not _integer(aHeight):
            raise _wrong("PCB_DIM_ALIGNED", "ChangeHeight", 2, "int")
        self.SetHeight(aHeight)
        self.Update()

    def ChangeExtensionHeight(self, aHeight):
        if not _integer(aHeight):
            raise _wrong("PCB_DIM_ALIGNED", "ChangeExtensionHeight", 2, "int")
        self.SetExtensionHeight(aHeight)
        self.Update()

    def UpdateHeight(self, aCrossbarStart, aCrossbarEnd):
        if not isinstance(aCrossbarStart, VECTOR2I):
            raise _wrong("PCB_DIM_ALIGNED", "UpdateHeight", 2, "VECTOR2I const &")
        if not isinstance(aCrossbarEnd, VECTOR2I):
            raise _wrong("PCB_DIM_ALIGNED", "UpdateHeight", 3, "VECTOR2I const &")
        start = self.GetStart()
        height_x, height_y = float(aCrossbarStart.x - start.x), float(aCrossbarStart.y - start.y)
        cross_x, cross_y = float(aCrossbarEnd.x - aCrossbarStart.x), float(aCrossbarEnd.y - aCrossbarStart.y)
        norm = math.hypot(height_x, height_y)
        self.SetHeight(int(-norm) if height_x * cross_y - height_y * cross_x > 0 else int(norm))
        self.Update()


class ORTHOGONAL_SET:
    DIR_HORIZONTAL = 0
    DIR_VERTICAL = 1

    def GetOrientation(self):
        return self.DIR_VERTICAL if self._proto.orthogonal.alignment == ALIGNMENT_Y_AXIS else self.DIR_HORIZONTAL

    def SetOrientation(self, aOrientation):
        if not _integer(aOrientation):
            raise _wrong("PCB_DIM_ORTHOGONAL", "SetOrientation", 2, "PCB_DIM_ORTHOGONAL::DIR")
        self._proto.orthogonal.alignment = ALIGNMENT_Y_AXIS if aOrientation == self.DIR_VERTICAL else ALIGNMENT_X_AXIS
        self._touch()


class LEADER_SET:
    def GetTextBorder(self):
        return max(self._proto.leader.border_style - 1, C.DIM_TEXT_BORDER_NONE)

    def SetTextBorder(self, aBorder):
        if not _integer(aBorder):
            raise _wrong("PCB_DIM_LEADER", "SetTextBorder", 2, "DIM_TEXT_BORDER")
        self._proto.leader.border_style = aBorder + 1
        self._touch()

    def ChangeTextBorder(self, aBorder):
        if not _integer(aBorder):
            raise _wrong("PCB_DIM_LEADER", "ChangeTextBorder", 2, "DIM_TEXT_BORDER")
        self.SetTextBorder(aBorder)
        self.Update()


class RADIAL_SET:
    def GetLeaderLength(self):
        return self._proto.radial.leader_length.value_nm

    def SetLeaderLength(self, aLength):
        if not _integer(aLength):
            raise _wrong("PCB_DIM_RADIAL", "SetLeaderLength", 2, "int")
        self._proto.radial.leader_length.value_nm = aLength
        self._touch()

    def ChangeLeaderLength(self, aLength):
        if not _integer(aLength):
            raise _wrong("PCB_DIM_RADIAL", "ChangeLeaderLength", 2, "int")
        self.SetLeaderLength(aLength)
        self.Update()

    def GetKnee(self):
        start, end = self.GetStart(), self.GetEnd()
        return end + VECTOR2I(end.x - start.x, end.y - start.y).Resize(self.GetLeaderLength())
