from kipy.proto.common.types import base_types_pb2 as base

from ._geometry import KiROUND, VECTOR2I

DEFAULT_BORDER_WIDTH = 100000


def _wrong(method, position, kind):
    return TypeError(f"in method 'PCB_TEXTBOX_{method}', argument {position} of type '{kind}'")


def _integer(value):
    return isinstance(value, int)


class TextBoxText:
    def __init__(self, item):
        self._item = item

    @property
    def _box(self):
        return self._item._proto.textbox

    @property
    def attributes(self):
        return self._box.attributes

    @property
    def text(self):
        return self._box.text

    @text.setter
    def text(self, value):
        self._box.text = value

    @property
    def position(self):
        return self._box.top_left

    @property
    def hyperlink(self):
        return self._item.__dict__.get("_hyperlink", "")

    @hyperlink.setter
    def hyperlink(self, value):
        self._item.__dict__["_hyperlink"] = value

    def SerializeToString(self, **arguments):
        message = base.Text()
        message.attributes.CopyFrom(self._box.attributes)
        message.text = self._box.text
        message.position.CopyFrom(self._box.top_left)
        return message.SerializeToString(**arguments)

    def ParseFromString(self, data):
        message = base.Text()
        message.ParseFromString(data)
        self._box.attributes.CopyFrom(message.attributes)

    def to_message(self):
        message = base.Text()
        message.attributes.CopyFrom(self._box.attributes)
        message.text = self._box.text
        message.position.CopyFrom(self._box.top_left)
        return message


class TEXTBOX_SET:
    @property
    def _text_proto(self):
        return TextBoxText(self)

    def _text_message(self):
        return self._text_proto.to_message()

    def _box_slots(self):
        slots = self.__dict__.get("_slots")
        if slots is None:
            answer = self._item_query("textbox.attributes", "GetMarginLeft")
            slots = self.__dict__["_slots"] = {"border": answer["border_enabled"], "width": answer["width"], "margins": list(answer["margins"])}
        return slots

    def _fresh_slots(self):
        size = self._proto.textbox.attributes.size.y_nm
        margin = KiROUND(DEFAULT_BORDER_WIDTH / 2.0) + KiROUND(size * 0.75)
        self.__dict__["_slots"] = {"border": True, "width": DEFAULT_BORDER_WIDTH, "margins": [margin] * 4}

    def _take_settings(self, created):
        if "_slots" not in self.__dict__ and created:
            return None
        return {"text_box": self._box_slots()}

    def Clone(self):
        copy = super().Clone()
        slots = self._box_slots()
        copy.__dict__["_slots"] = {"border": slots["border"], "width": slots["width"], "margins": list(slots["margins"])}
        return copy

    def SetStart(self, aPoint):
        if not isinstance(aPoint, VECTOR2I):
            raise _wrong("SetStart", 2, "VECTOR2I const &")
        self._proto.textbox.top_left.x_nm = int(aPoint.x)
        self._proto.textbox.top_left.y_nm = int(aPoint.y)
        self._touch()

    def SetEnd(self, aPoint):
        if not isinstance(aPoint, VECTOR2I):
            raise _wrong("SetEnd", 2, "VECTOR2I const &")
        self._proto.textbox.bottom_right.x_nm = int(aPoint.x)
        self._proto.textbox.bottom_right.y_nm = int(aPoint.y)
        self._touch()

    def GetWidth(self):
        return self._box_slots()["width"]

    def SetWidth(self, aWidth):
        self.SetBorderWidth(aWidth)

    def GetLegacyTextMargin(self):
        return KiROUND(self._box_slots()["width"] / 2.0) + KiROUND(self.GetTextSize().y * 0.75)

    def GetMarginLeft(self):
        return self._box_slots()["margins"][0]

    def GetMarginTop(self):
        return self._box_slots()["margins"][1]

    def GetMarginRight(self):
        return self._box_slots()["margins"][2]

    def GetMarginBottom(self):
        return self._box_slots()["margins"][3]

    def _set_margin(self, index, method, value):
        if not _integer(value):
            raise _wrong(method, 2, "int")
        self._box_slots()["margins"][index] = value
        self._touch()

    def SetMarginLeft(self, aLeft):
        self._set_margin(0, "SetMarginLeft", aLeft)

    def SetMarginTop(self, aTop):
        self._set_margin(1, "SetMarginTop", aTop)

    def SetMarginRight(self, aRight):
        self._set_margin(2, "SetMarginRight", aRight)

    def SetMarginBottom(self, aBottom):
        self._set_margin(3, "SetMarginBottom", aBottom)

    def IsBorderEnabled(self):
        return self._box_slots()["border"]

    def SetBorderEnabled(self, enabled):
        self._box_slots()["border"] = bool(enabled)
        self._touch()

    def GetBorderWidth(self):
        return self._box_slots()["width"]

    def SetBorderWidth(self, aSize):
        if not _integer(aSize):
            raise _wrong("SetBorderWidth", 2, "int")
        self._box_slots()["width"] = aSize
        self._touch()

    def GetMinSize(self):
        answer = self._item_query("textbox.attributes", "GetMinSize", margins=list(self._box_slots()["margins"]))
        return VECTOR2I(*answer["min_size"])
