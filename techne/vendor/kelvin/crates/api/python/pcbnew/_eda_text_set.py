from . import _constants as C
from ._geometry import BOX2I, EDA_ANGLE, VECTOR2I, KiROUND
from ._transform import rotate_point

KICAD_FONT_NAME = "KiCad Font"
LOD_SHOW = 0.0


def _wrong(method, position, kind, owner="EDA_TEXT"):
    return TypeError(f"in method '{owner}_{method}', argument {position} of type '{kind}'")


def _is_text(value):
    return hasattr(value, "_text_proto")


def levenshtein(first, second):
    m, n = len(first), len(second)
    if n == 0 or m == 0:
        return 0.0
    distance = [[0] * (n + 1) for _ in range(m + 1)]
    for i in range(m + 1):
        distance[i][0] = i
    for j in range(n + 1):
        distance[0][j] = j
    for i in range(1, m + 1):
        for j in range(1, n + 1):
            if first[i - 1] == second[j - 1]:
                distance[i][j] = distance[i - 1][j - 1]
            else:
                distance[i][j] = min(distance[i - 1][j], distance[i][j - 1], distance[i - 1][j - 1]) + 1
    return 1.0 - float(distance[m][n]) / max(m, n)


def compare_text_attributes(first, second):
    if first.GetFontName() != second.GetFontName():
        return -1 if first.GetFontName() < second.GetFontName() else 1
    for left, right in ((first.GetTextWidth(), second.GetTextWidth()), (first.GetTextHeight(), second.GetTextHeight()), (first.GetTextThickness(), second.GetTextThickness())):
        if left != right:
            return left - right
    angle_a, angle_b = first.GetTextAngle().AsDegrees(), second.GetTextAngle().AsDegrees()
    if angle_a != angle_b:
        return -1 if angle_a < angle_b else 1
    if first.GetLineSpacing() != second.GetLineSpacing():
        return -1 if first.GetLineSpacing() < second.GetLineSpacing() else 1
    for left, right in (
        (first.GetHorizJustify(), second.GetHorizJustify()),
        (first.GetVertJustify(), second.GetVertJustify()),
        (int(first.IsItalic()), int(second.IsItalic())),
        (int(first.IsBold()), int(second.IsBold())),
        (int(first._text_proto.attributes.underlined), int(second._text_proto.attributes.underlined)),
    ):
        if left != right:
            return left - right
    result = first.GetTextColor().Compare(second.GetTextColor())
    if result:
        return result
    for left, right in (
        (int(first.IsMirrored()), int(second.IsMirrored())),
        (int(first.IsMultilineAllowed()), int(second.IsMultilineAllowed())),
        (int(first.IsKeepUpright()), int(second.IsKeepUpright())),
    ):
        if left != right:
            return left - right
    return 0


class EDA_TEXT_SET:
    @property
    def _text_proto(self):
        return self._proto.text

    def _text_message(self):
        message = self._proto.text.__class__()
        message.CopyFrom(self._proto.text)
        return message

    def Serialize(self, aContainer):
        raise TypeError(f"invalid null reference in method '{self._class_name}_Serialize', argument 2 of type 'google::protobuf::Any &'")

    def Deserialize(self, aContainer):
        raise TypeError(f"invalid null reference in method '{self._class_name}_Deserialize', argument 2 of type 'google::protobuf::Any const &'")

    def Replace(self, aSearchData):
        raise TypeError(f"invalid null reference in method 'EDA_TEXT_Replace', argument 2 of type 'EDA_SEARCH_DATA const &'")

    def Empty(self):
        self._text_proto.text = ""
        self._touch()

    def CopyText(self, aSrc):
        if not _is_text(aSrc):
            raise _wrong("CopyText", 2, "EDA_TEXT const &")
        self.SetText(aSrc.GetText())

    def SwapText(self, aTradingPartner):
        if not _is_text(aTradingPartner):
            raise _wrong("SwapText", 2, "EDA_TEXT &")
        mine, theirs = self.GetText(), aTradingPartner.GetText()
        self.SetText(theirs)
        aTradingPartner.SetText(mine)

    def SwapAttributes(self, aTradingPartner):
        if not _is_text(aTradingPartner):
            raise _wrong("SwapAttributes", 2, "EDA_TEXT &")
        own, other = self._text_proto.SerializeToString(), aTradingPartner._text_proto.SerializeToString()
        own_text, other_text = self._text_proto.text, aTradingPartner._text_proto.text
        self._text_proto.ParseFromString(other)
        aTradingPartner._text_proto.ParseFromString(own)
        self._text_proto.text, aTradingPartner._text_proto.text = own_text, other_text
        self._touch()
        aTradingPartner._touch()

    def FlipHJustify(self):
        current = self.GetHorizJustify()
        if current == C.GR_TEXT_H_ALIGN_RIGHT:
            self.SetHorizJustify(C.GR_TEXT_H_ALIGN_LEFT)
        elif current == C.GR_TEXT_H_ALIGN_LEFT:
            self.SetHorizJustify(C.GR_TEXT_H_ALIGN_RIGHT)

    def SetAutoThickness(self, aAuto):
        aAuto = bool(aAuto)
        if self.GetAutoThickness() != aAuto:
            self.SetTextThickness(0 if aAuto else self.GetEffectiveTextPenWidth())

    def GetFont(self):
        from ._board_extra import pointer

        return pointer("KIFONT::FONT *") if self._text_proto.attributes.font_name else None

    def SetFont(self, aFont):
        if aFont is not None:
            raise _wrong("SetFont", 2, "KIFONT::FONT *")

    def SetFontProp(self, aFontName):
        name = str(aFontName)
        if name == KICAD_FONT_NAME:
            name = ""
        elif name == "" or name.startswith(KICAD_FONT_NAME):
            name = KICAD_FONT_NAME
        self._text_proto.attributes.font_name = name
        self._touch()

    def SetUnresolvedFontName(self, aFontName):
        return None

    def ResolveFont(self, aEmbeddedFonts):
        if aEmbeddedFonts is not None:
            raise _wrong("ResolveFont", 2, "std::vector< wxString,std::allocator< wxString > > const *")
        return False

    def GetDrawFont(self, aSettings):
        from ._board_extra import pointer

        if aSettings is not None:
            raise _wrong("GetDrawFont", 2, "RENDER_SETTINGS const *")
        return pointer("KIFONT::FONT *")

    def SetTextColor(self, aColor):
        from ._color import COLOR4D

        if not isinstance(aColor, COLOR4D):
            raise _wrong("SetTextColor", 2, "COLOR4D const &")
        self.__dict__["_text_color"] = COLOR4D(aColor.r, aColor.g, aColor.b, aColor.a)

    def GetTextColor(self):
        from ._color import COLOR4D

        color = self.__dict__.get("_text_color")
        return COLOR4D(color.r, color.g, color.b, color.a) if color is not None else COLOR4D.UNSPECIFIED

    def SetHyperlink(self, aLink):
        self._text_proto.hyperlink = str(aLink)
        self._touch()

    def RemoveHyperlink(self):
        self._text_proto.hyperlink = ""
        self._touch()

    def SetActiveUrl(self, aUrl):
        return None

    @staticmethod
    def ValidateHyperlink(aURL):
        import re

        if aURL == "" or aURL.startswith("#"):
            return True
        return re.match(r"^[A-Za-z][A-Za-z0-9+.-]*:", aURL) is not None

    def Compare(self, aOther):
        if not _is_text(aOther):
            raise _wrong("Compare", 2, "EDA_TEXT const *")
        result = compare_text_attributes(self, aOther)
        if result:
            return result
        mine, theirs = self.GetTextPos(), aOther.GetTextPos()
        if mine.x != theirs.x:
            return mine.x - theirs.x
        if mine.y != theirs.y:
            return mine.y - theirs.y
        if self.GetFontName() != aOther.GetFontName():
            return -1 if self.GetFontName() < aOther.GetFontName() else 1
        first, second = self.GetText(), aOther.GetText()
        return 0 if first == second else (-1 if first < second else 1)

    def Similarity(self, aOther):
        if not hasattr(aOther, "_proto"):
            raise _wrong("Similarity", 2, "BOARD_ITEM const &", "BOARD_ITEM")
        if not _is_text(aOther) or type(aOther)._class_name != type(self)._class_name:
            return 0.0
        retval = 1.0
        if compare_text_attributes(self, aOther) != 0:
            retval *= 0.9
        if self.GetTextPos() != aOther.GetTextPos():
            retval *= 0.9
        return retval * levenshtein(self.GetText(), aOther.GetText())

    def GetInterline(self, aSettings):
        if aSettings is not None:
            raise _wrong("GetInterline", 2, "RENDER_SETTINGS const *")
        return self._item_query("font.interline", "GetInterline", font=self.GetFontName(), bold=bool(self.IsBold()), italic=bool(self.IsItalic()), height=self.GetTextHeight())["interline"]

    def GetLinePositions(self, aSettings, aPosition, aLineCount):
        raise _wrong("GetLinePositions", 2, "RENDER_SETTINGS const *")

    def GetRenderCache(self, *arguments):
        raise TypeError("Wrong number or type of arguments for overloaded function 'EDA_TEXT_GetRenderCache'.")

    def AddRenderCacheGlyph(self, aPoly):
        raise _wrong("AddRenderCacheGlyph", 2, "SHAPE_POLY_SET const &")

    def SetupRenderCache(self, *arguments):
        return None

    def ClearRenderCache(self):
        return None

    def ClearBoundingBoxCache(self):
        return None

    def Print(self, aSettings, aOffset, aColor, aDisplay_mode=None):
        raise _wrong("Print", 4, "COLOR4D const &")

    def Format(self, aFormatter, aControlBits):
        from ._color import COLOR4D
        from ._formatter import OUTPUTFORMATTER
        from ._plot import format_double_2_str
        from ._units import FormatInternalUnits, pcbIUScale

        if not isinstance(aFormatter, OUTPUTFORMATTER):
            raise _wrong("Format", 2, "OUTPUTFORMATTER *")
        if isinstance(aControlBits, bool) or not isinstance(aControlBits, int):
            raise _wrong("Format", 3, "int")
        out = []
        out.append("(effects(font")
        font_name = self.GetFontName()
        if font_name:
            out.append(f"(face {aFormatter.Quotew(font_name)})")
        out.append(f"(size {FormatInternalUnits(pcbIUScale, self.GetTextHeight())} {FormatInternalUnits(pcbIUScale, self.GetTextWidth())})")
        if self.GetLineSpacing() != 1.0:
            out.append(f"(line_spacing {format_double_2_str(self.GetLineSpacing())})")
        if not self.GetAutoThickness():
            out.append(f"(thickness {FormatInternalUnits(pcbIUScale, self.GetTextThickness())})")
        if self.IsBold():
            out.append("(bold yes)")
        if self.IsItalic():
            out.append("(italic yes)")
        color = self.GetTextColor()
        if not aControlBits & (1 << 11) and color != COLOR4D.UNSPECIFIED:
            out.append(f"(color {KiROUND(color.r * 255.0)} {KiROUND(color.g * 255.0)} {KiROUND(color.b * 255.0)} {format_double_2_str(color.a)})")
        out.append(")")
        horizontal, vertical = self.GetHorizJustify(), self.GetVertJustify()
        if self.IsMirrored() or horizontal != C.GR_TEXT_H_ALIGN_CENTER or vertical != C.GR_TEXT_V_ALIGN_CENTER:
            out.append("(justify")
            if horizontal != C.GR_TEXT_H_ALIGN_CENTER:
                out.append(" left" if horizontal == C.GR_TEXT_H_ALIGN_LEFT else " right")
            if vertical != C.GR_TEXT_V_ALIGN_CENTER:
                out.append(" top" if vertical == C.GR_TEXT_V_ALIGN_TOP else " bottom")
            if self.IsMirrored():
                out.append(" mirror")
            out.append(")")
        if not aControlBits & (1 << 12) and self.HasHyperlink():
            out.append(f"(href {aFormatter.Quotew(self.GetHyperlink())})")
        out.append(")")
        aFormatter.Print("".join(out).replace("%", "%%"))

    def EvaluateText(self, aText):
        return aText

    def GetTextBox(self, aSettings, aLine=-1):
        if aSettings is not None:
            raise _wrong("GetTextBox", 2, "RENDER_SETTINGS const *")
        return self._text_box(aLine)

    def _text_box(self, line=-1):
        line = int(line)
        if self._class_name == "PCB_FIELD" and line == -1:
            return self._field_text_box()
        if self._class_name != "PCB_TEXT":
            if not self.GetDrawRotation().IsZero():
                raise NotImplementedError(f"{self._class_name}.GetTextBox for rotated text")
            if line == -1 or not hasattr(self, "_item_query"):
                return self.GetBoundingBox()
        x, y, width, height = self._item_query("item.text_line_box", "GetTextBox", line=line)["box"]
        return BOX2I(VECTOR2I(x, y), VECTOR2I(width, height))

    def _field_text_box(self):
        from kipy.proto.common.commands import base_commands_pb2
        from kipy.proto.common.types import base_types_pb2

        from ._textvars import _restore, unescape_string

        board = self._query_board()
        if board is None or board._session is None:
            raise NotImplementedError("PCB_FIELD.GetTextBox needs a field of a board")
        footprint, name = self.GetParentFootprint(), self.GetName()
        variant = footprint.GetVariant(board.GetCurrentVariant()) if footprint is not None else None
        text = variant.GetFieldValue(name) if variant is not None and variant.HasFieldValue(name) else self.GetText()
        if "${" in text or "@{" in text or _restore(unescape_string(text)) != text:
            raise NotImplementedError("PCB_FIELD.GetTextBox for text variables or escape sequences")
        command = base_commands_pb2.GetTextExtents()
        command.text.CopyFrom(self._text_message())
        command.text.text = text
        command.text.attributes.angle.value_degrees = 0.0
        box = board._session.send(command, base_types_pb2.Box2)
        return BOX2I(VECTOR2I(box.position.x_nm, box.position.y_nm), VECTOR2I(box.size.x_nm, box.size.y_nm))

    def TextHitTest(self, aPoint, *arguments):
        textbox = self._class_name == "PCB_TEXTBOX"
        if isinstance(aPoint, BOX2I):
            contains = bool(arguments[0]) if arguments else False
            accuracy = int(arguments[1]) if len(arguments) > 1 else 0
            target = self._text_box() if textbox else self.GetBoundingBox()
            box = BOX2I(VECTOR2I(aPoint.GetX() - accuracy, aPoint.GetY() - accuracy), VECTOR2I(aPoint.GetWidth() + 2 * accuracy, aPoint.GetHeight() + 2 * accuracy))
            return box.Contains(target) if contains else box.Intersects(target)
        if not isinstance(aPoint, VECTOR2I):
            raise _wrong("TextHitTest", 2, "VECTOR2I const &", "PCB_TEXT")
        accuracy = int(arguments[0]) if arguments else 0
        rotation = self.GetDrawRotation()
        knockout = not textbox and self.__dict__.get("_knockout", getattr(self._proto, "knockout", False))
        if knockout:
            accuracy += max(KiROUND(self.GetEffectiveTextPenWidth() / 2.0), KiROUND(self.GetTextSize().y / 9.0))
        box = self._text_box() if knockout or not rotation.IsZero() else self.GetBoundingBox()
        if not rotation.IsZero():
            origin = self.GetTextPos()
            aPoint = VECTOR2I(*rotate_point(aPoint.x, aPoint.y, origin.x, origin.y, -rotation.AsDegrees()))
        return box.GetInflated(accuracy).Contains(aPoint)

    def TransformTextToPolySet(self, aBuffer, aClearance, aError, aErrorLoc):
        from ._shape import SHAPE_POLY_SET
        from ._shape_json import polygons_to_outlines

        if not isinstance(aBuffer, SHAPE_POLY_SET):
            raise _wrong("TransformTextToPolySet", 2, "SHAPE_POLY_SET &", "PCB_TEXT")
        answer = self._item_query("item.text_polygons", "TransformTextToPolySet", clearance=int(aClearance), error=int(aError), error_loc=int(aErrorLoc))
        aBuffer._outlines.extend(polygons_to_outlines(answer["polygons"]))
        return None

    def KeepUpright(self):
        if not self.IsKeepUpright():
            return None
        angle = EDA_ANGLE(self.GetTextAngle())
        angle.Normalize()
        if angle.AsDegrees() >= 180.0:
            self.SetHorizJustify(-self.GetHorizJustify())
            self.SetVertJustify(-self.GetVertJustify())
            angle = EDA_ANGLE(angle.AsDegrees() + 180.0)
            angle.Normalize()
            self.SetTextAngle(angle)
        return None

    def ShowSyntaxHelp(self, aParentWindow):
        raise _wrong("ShowSyntaxHelp", 2, "wxWindow *", "PCB_TEXT")

    def GetKnockoutCache(self, aFont, aText, aLine):
        from ._shape import SHAPE_POLY_SET

        return SHAPE_POLY_SET()
