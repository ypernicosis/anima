import copy
import uuid

from kipy.proto.board import board_types_pb2 as proto

from . import _constants as C
from ._geometry import BOX2I, EDA_ANGLE, VECTOR2I
from ._item_geometry import _poly_set, _vector, ask, poly_set_from
from ._items import BOARD_ITEM, set_vector, vector
from ._layers import layer_from_proto, layer_to_proto
from ._transform import rotate_point

MM = 1000000
MIN_TEXT_SIZE = 1000
MAX_TEXT_SIZE = 250 * MM
EMPTY_SET = {"polygons": []}
KIND_MICRO_QR = 4
KIND_QR = 3
ECC_L = 1
ECC_Q = 3
ECC_H = 4
FLIP_TOP_BOTTOM = 1


def _method(name):
    return f"PCB_BARCODE_{name}"


def _int(value, method, position, kind="int"):
    if isinstance(value, float) or not isinstance(value, int):
        raise TypeError(f"in method '{_method(method)}', argument {position} of type '{kind}'")
    if not -(2**31) <= value < 2**31:
        raise OverflowError(f"in method '{_method(method)}', argument {position} of type '{kind}'")
    return int(value)


def _double(value, method, position):
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise TypeError(f"in method '{_method(method)}', argument {position} of type 'double'")
    return float(value)


def _bool(value, method, position):
    if not isinstance(value, bool):
        raise TypeError(f"in method '{_method(method)}', argument {position} of type 'bool'")
    return value


def _text(value):
    return value.decode("utf-8") if isinstance(value, bytes) else str(value)


def _angle(value, method, position):
    if not isinstance(value, EDA_ANGLE):
        raise TypeError(f"in method '{_method(method)}', argument {position} of type 'EDA_ANGLE const &'")
    return value.AsDegrees()


def _moved(poly_set, dx, dy):
    return {"polygons": [{"outline": [[x + dx, y + dy] for x, y in polygon["outline"]], "holes": [[[x + dx, y + dy] for x, y in hole] for hole in polygon["holes"]]} for polygon in poly_set["polygons"]]}


def _ask(item, name, **arguments):
    position = item._text_proto.text.position
    return ask(item, name, text_x=position.x_nm, text_y=position.y_nm, **arguments)


def _empty_cache():
    return {"poly": EMPTY_SET, "symbol": EMPTY_SET, "text": EMPTY_SET, "bbox": {"valid": False, "x": 0, "y": 0, "width": 0, "height": 0}, "last_error": ""}


def _box_of(bbox):
    if not bbox["valid"]:
        box = BOX2I()
        box.Move(VECTOR2I(bbox["x"], bbox["y"]))
        return box
    return BOX2I(VECTOR2I(bbox["x"], bbox["y"]), VECTOR2I(bbox["width"], bbox["height"]))


def _new_text_proto():
    text = proto.BoardText()
    text.id.value = str(uuid.uuid4())
    text.layer = layer_to_proto(C.F_Cu)
    text.text.position.x_nm = 0
    text.text.position.y_nm = 0
    text.text.attributes.visible = True
    text.text.attributes.size.x_nm = 1270000
    text.text.attributes.size.y_nm = 1270000
    return text


class BARCODE_TEXT_SYNC:
    def _touch(self):
        owner = self._barcode
        owner._proto.text = self._proto.text.text
        owner._proto.show_text = self._proto.text.attributes.visible
        owner._proto.text_height.value_nm = self._proto.text.attributes.size.y_nm
        owner._touch()

    def GetParentFootprint(self):
        return self._barcode.GetParentFootprint()


def _text_class():
    from ._items_text import PCB_TEXT

    return type("PCB_TEXT", (BARCODE_TEXT_SYNC, PCB_TEXT), {})


def _text_view(owner):
    view = _text_class()(owner._text_proto, owner._board)
    view._barcode = owner
    view._parent = owner
    return view


class PCB_BARCODE(BOARD_ITEM):
    _class_name = "PCB_BARCODE"
    _type = C.PCB_BARCODE_T
    _position_field = "position"

    def __init__(self, message=None, board=None):
        from ._items import FOOTPRINT

        parent = None
        if message is not None and not hasattr(message, "DESCRIPTOR"):
            parent, message = message, None
            board = getattr(parent, "_board", parent)
        super().__init__(message, board)
        if isinstance(parent, FOOTPRINT):
            self._parent = parent
        self._cache = _empty_cache() if message is None else None
        self._text_proto = _new_text_proto() if message is None else self._text_state_from_proto()

    @classmethod
    def _new_message(cls):
        message = proto.Barcode()
        message.id.value = str(uuid.uuid4())
        message.kind = proto.BarcodeKind.BK_QR_CODE
        message.error_correction = proto.BarcodeErrorCorrection.BEC_L
        message.position.x_nm = 0
        message.position.y_nm = 0
        message.orientation.value_degrees = 0.0
        message.layer = layer_to_proto(C.Dwgs_User)
        message.width.value_nm = 40 * MM
        message.height.value_nm = 40 * MM
        message.show_text = True
        message.text_height.value_nm = 1270000
        message.knockout_margin.x_nm = 0
        message.knockout_margin.y_nm = 0
        return message

    def _text_state_from_proto(self):
        text = _new_text_proto()
        text.text.position.x_nm = self._proto.position.x_nm
        text.text.position.y_nm = self._proto.position.y_nm
        text.layer = self._proto.layer
        text.text.text = self._proto.text
        text.text.attributes.visible = self._proto.show_text
        size = self._clamped_size()
        text.text.attributes.size.x_nm = size
        text.text.attributes.size.y_nm = size
        text.text.attributes.stroke_width.value_nm = max(1, round(size / 8.0))
        return text

    def _clamped_size(self):
        size = self._proto.text_height.value_nm if self._proto.HasField("text_height") else 1270000
        return min(max(max(1, size), MIN_TEXT_SIZE), MAX_TEXT_SIZE)

    def _realize(self):
        if self._cache is not None:
            return
        board = self._board
        if board is None or getattr(board, "_session", None) is None:
            self._cache = _empty_cache()
        else:
            self._assemble()

    def _assemble(self):
        answer = _ask(self, "barcode.assemble")
        self._cache = {key: answer[key] for key in ("poly", "symbol", "text", "bbox", "last_error")}
        self._proto.width.value_nm = answer["width"]
        self._proto.height.value_nm = answer["height"]

    def _sync_text(self):
        text = self._text_proto
        text.text.text = self._proto.text
        text.text.attributes.visible = self._proto.show_text

    def _shift(self, dx, dy):
        self._realize()
        position = self.GetPosition()
        set_vector(self._proto.position, VECTOR2I(position.x + dx, position.y + dy))
        cache = self._cache
        for key in ("poly", "symbol", "text"):
            cache[key] = _moved(cache[key], dx, dy)
        cache["bbox"] = dict(cache["bbox"], x=cache["bbox"]["x"] + dx, y=cache["bbox"]["y"] + dy)
        self._text_proto.text.position.x_nm += dx
        self._text_proto.text.position.y_nm += dy
        self._touch()

    def GetClass(self):
        return "BARCODE"

    PyGetClass = GetClass

    def GetFriendlyName(self):
        return "Barcode"

    def Clone(self):
        self._realize()
        clone = PCB_BARCODE(self._proto.__class__(), None)
        clone._proto.CopyFrom(self._proto)
        clone._cache = dict(copy.deepcopy(self._cache), last_error="")
        clone._text_proto = proto.BoardText()
        clone._text_proto.CopyFrom(self._text_proto)
        return clone

    def Duplicate(self, add_to_parent_group=True, commit=None):
        clone = self.Clone()
        clone._board = self._board
        clone._proto.id.value = str(uuid.uuid4())
        clone._text_proto.id.value = str(uuid.uuid4())
        return clone

    def GetPosition(self):
        return vector(self._proto.position)

    def SetPosition(self, aPos):
        _vector(aPos, "SetPosition", 2)
        position = self.GetPosition()
        self._shift(aPos.x - position.x, aPos.y - position.y)

    SetPos = SetPosition

    def Move(self, aMoveVector):
        _vector(aMoveVector, "Move", 2)
        self._shift(aMoveVector.x, aMoveVector.y)

    def GetCenter(self):
        return self.GetPosition()

    def Rotate(self, aRotCentre, aAngle):
        _vector(aRotCentre, "Rotate", 2)
        degrees = _angle(aAngle, "Rotate", 3)
        self._realize()
        position = self.GetPosition()
        x, y = rotate_point(position.x, position.y, aRotCentre.x, aRotCentre.y, degrees)
        set_vector(self._proto.position, VECTOR2I(x, y))
        self._proto.orientation.value_degrees = self._proto.orientation.value_degrees + degrees
        self.AssembleBarcode()

    def Flip(self, aCentre, aFlipDirection):
        _vector(aCentre, "Flip", 2)
        direction = _int(aFlipDirection, "Flip", 3, "FLIP_DIRECTION")
        self._realize()
        position = self.GetPosition()
        if direction == C.FLIP_DIRECTION_LEFT_RIGHT:
            position = VECTOR2I(-(position.x - aCentre.x) + aCentre.x, position.y)
        else:
            position = VECTOR2I(position.x, -(position.y - aCentre.y) + aCentre.y)
        set_vector(self._proto.position, position)
        if direction == FLIP_TOP_BOTTOM:
            self._proto.orientation.value_degrees = self._proto.orientation.value_degrees + 180.0
        self.SetLayer(self._board.FlipLayer(self.GetLayer()))
        self.AssembleBarcode()

    def SetLayer(self, aLayer):
        layer = _int(aLayer, "SetLayer", 2, "PCB_LAYER_ID")
        self._realize()
        self._proto.layer = layer_to_proto(layer)
        self._text_proto.layer = layer_to_proto(layer)
        self.AssembleBarcode()

    def GetLayer(self):
        return layer_from_proto(self._proto.layer)

    def StyleFromSettings(self, settings, aCheckSide):
        self.SetTextSize(settings.GetTextSize(self.GetLayer()).y)

    def AssembleBarcode(self):
        self._realize()
        self._assemble()
        self._touch()

    def ComputeBarcode(self):
        self._realize()
        answer = _ask(self, "barcode.compute")
        self._cache["symbol"] = answer["symbol"]
        self._cache["last_error"] = answer["last_error"]

    def ComputeTextPoly(self):
        self._realize()
        self._cache["text"] = _ask(self, "barcode.text_poly", symbol=self._cache["symbol"])["text"]

    def SetRect(self, aTopLeft, aBotRight):
        _vector(aTopLeft, "SetRect", 2)
        _vector(aBotRight, "SetRect", 3)
        self._realize()
        answer = _ask(self, "barcode.set_rect", symbol=self._cache["symbol"], left=aTopLeft.x, top=aTopLeft.y, right=aBotRight.x, bottom=aBotRight.y)
        position = self.GetPosition()
        self._shift(answer["x"] - position.x, answer["y"] - position.y)
        self._cache["symbol"] = answer["symbol"]
        self._proto.width.value_nm = answer["width"]
        self._proto.height.value_nm = answer["height"]
        self._touch()

    def GetPolyShape(self):
        self._realize()
        return poly_set_from(self._cache["poly"])

    def GetSymbolPoly(self):
        self._realize()
        return poly_set_from(self._cache["symbol"])

    def GetTextPoly(self):
        self._realize()
        return poly_set_from(self._cache["text"])

    def GetBoundingBox(self):
        self._realize()
        return _box_of(self._cache["bbox"])

    def ViewBBox(self):
        return self.GetBoundingBox()

    def ViewGetLayers(self):
        from ._items_view import locked_item

        layers = [int(self.GetLayer())]
        if locked_item(self):
            layers.append(C.LAYER_LOCKED_ITEM_SHADOW)
        return layers

    def ViewGetLOD(self, aLayer, aView):
        _int(aLayer, "ViewGetLOD", 2)
        if aView is not None:
            raise TypeError("in method 'PCB_BARCODE_ViewGetLOD', argument 3 of type 'KIGFX::VIEW const *'")
        return 0.0

    def GetLastError(self):
        self._realize()
        return self._cache["last_error"]

    def GetBoundingHull(self, aBuffer, aLayer, aClearance, aMaxError, aErrorLoc=C.ERROR_INSIDE):
        _poly_set(aBuffer, "PCB_BARCODE_GetBoundingHull", 2)
        layer = _int(aLayer, "GetBoundingHull", 3, "PCB_LAYER_ID")
        clearance = _int(aClearance, "GetBoundingHull", 4)
        _int(aMaxError, "GetBoundingHull", 5)
        _int(aErrorLoc, "GetBoundingHull", 6, "ERROR_LOC")
        self._realize()
        poly_set_from(ask(self, "barcode.hull", symbol=self._cache["symbol"], text=self._cache["text"], clearance=clearance, layer=layer), aBuffer)

    def TransformShapeToPolygon(self, aBuffer, aLayer, aClearance, aMaxError, aErrorLoc=C.ERROR_INSIDE, ignoreLineWidth=False):
        _poly_set(aBuffer, "PCB_BARCODE_TransformShapeToPolygon", 2)
        layer = _int(aLayer, "TransformShapeToPolygon", 3, "PCB_LAYER_ID")
        clearance = _int(aClearance, "TransformShapeToPolygon", 4)
        max_error = _int(aMaxError, "TransformShapeToPolygon", 5)
        error_loc = _int(aErrorLoc, "TransformShapeToPolygon", 6, "ERROR_LOC")
        _bool(ignoreLineWidth, "TransformShapeToPolygon", 7)
        if layer != int(self.GetLayer()) and layer != C.UNDEFINED_LAYER:
            return
        self._realize()
        if clearance == 0:
            poly_set_from(self._cache["poly"], aBuffer)
            return
        poly_set_from(ask(self, "barcode.inflate", poly=self._cache["poly"], clearance=clearance, error=max_error, error_loc=error_loc), aBuffer)

    def GetEffectiveShape(self, aLayer=C.UNDEFINED_LAYER, aFlash=C.FLASHING_DEFAULT):
        from ._shape import SHAPE_POLY_SET
        from ._shape_base import as_shape_view

        _int(aLayer, "GetEffectiveShape", 2, "PCB_LAYER_ID")
        _int(aFlash, "GetEffectiveShape", 3, "FLASHING")
        buffer = SHAPE_POLY_SET()
        self.TransformShapeToPolygon(buffer, aLayer, 0, 0, C.ERROR_INSIDE, True)
        return as_shape_view(buffer)

    def HitTest(self, *arguments):
        count = len(arguments)
        if count in (1, 2) and type(arguments[0]) is VECTOR2I:
            if count == 1:
                raise TypeError("Wrong number or type of arguments for overloaded function 'PCB_BARCODE_HitTest'.")
            accuracy = _int(arguments[1], "HitTest", 3)
            return self._hit_point(arguments[0], accuracy)
        if count in (2, 3) and isinstance(arguments[0], BOX2I):
            contained = _bool(arguments[1], "HitTest", 3)
            accuracy = _int(arguments[2], "HitTest", 4) if count == 3 else 0
            return self._hit_rect(arguments[0], contained, accuracy)
        raise TypeError("Wrong number or type of arguments for overloaded function 'PCB_BARCODE_HitTest'.")

    def _hit_point(self, position, accuracy):
        if not self.GetBoundingBox().Contains(position):
            return False
        self._realize()
        hulls = poly_set_from(ask(self, "barcode.hull", symbol=self._cache["symbol"], text=self._cache["text"], clearance=accuracy, layer=C.UNDEFINED_LAYER))
        return hulls.Collide(position)

    def _hit_rect(self, rect, contained, accuracy):
        arect = copy.deepcopy(rect)
        arect.Inflate(accuracy)
        own = self.GetBoundingBox()
        if accuracy:
            own.Inflate(accuracy)
        return arect.Contains(own) if contained else arect.Intersects(own)

    def SetText(self, aNewText):
        text = _text(aNewText)
        self._realize()
        self._proto.text = text
        self._sync_text()
        self._touch()

    def GetText(self):
        return self._proto.text

    def SetBarcodeText(self, aText):
        self.SetText(aText)
        self.AssembleBarcode()

    def GetShownText(self):
        return ask(self, "barcode.shown_text")["text"]

    def Text(self):
        self._sync_text()
        return _text_view(self)

    def SetShowText(self, aShow):
        self._proto.show_text = _bool(aShow, "SetShowText", 2)
        self._sync_text()
        self.AssembleBarcode()

    def GetShowText(self):
        return self._proto.show_text

    def SetTextSize(self, aTextSize):
        size = min(max(max(1, _int(aTextSize, "SetTextSize", 2)), MIN_TEXT_SIZE), MAX_TEXT_SIZE)
        self._proto.text_height.value_nm = size
        attributes = self._text_proto.text.attributes
        attributes.size.x_nm = size
        attributes.size.y_nm = size
        attributes.stroke_width.value_nm = max(1, round(size / 8.0))
        self.AssembleBarcode()

    def GetTextSize(self):
        return self._clamped_size()

    def SetWidth(self, aWidth):
        width = _int(aWidth, "SetWidth", 2)
        self._realize()
        self._proto.width.value_nm = width
        self._touch()

    def GetWidth(self):
        return self._proto.width.value_nm

    def SetHeight(self, aHeight):
        height = _int(aHeight, "SetHeight", 2)
        self._realize()
        self._proto.height.value_nm = height
        self._touch()

    def GetHeight(self):
        return self._proto.height.value_nm

    def SetBarcodeWidth(self, aWidth):
        width = _int(aWidth, "SetBarcodeWidth", 2)
        self._proto.width.value_nm = width
        if self.KeepSquare():
            self._proto.height.value_nm = width
        self.AssembleBarcode()

    def SetBarcodeHeight(self, aHeight):
        height = _int(aHeight, "SetBarcodeHeight", 2)
        self._proto.height.value_nm = height
        if self.KeepSquare():
            self._proto.width.value_nm = height
        self.AssembleBarcode()

    def SetMargin(self, aMargin):
        _vector(aMargin, "SetMargin", 2)
        self._realize()
        set_vector(self._proto.knockout_margin, aMargin)
        self._touch()

    def GetMargin(self):
        return vector(self._proto.knockout_margin)

    def GetMarginX(self):
        return self._proto.knockout_margin.x_nm

    def GetMarginY(self):
        return self._proto.knockout_margin.y_nm

    def SetMarginX(self, aX):
        self._proto.knockout_margin.x_nm = max(MM, _int(aX, "SetMarginX", 2))
        self.AssembleBarcode()

    def SetMarginY(self, aY):
        self._proto.knockout_margin.y_nm = max(MM, _int(aY, "SetMarginY", 2))
        self.AssembleBarcode()

    def IsKnockout(self):
        return self._proto.knockout

    def SetIsKnockout(self, aKnockout):
        self._proto.knockout = _bool(aKnockout, "SetIsKnockout", 2)
        self.AssembleBarcode()

    def GetKind(self):
        return self._proto.kind - 1 if self._proto.kind else KIND_QR

    def SetKind(self, aKind):
        kind = _int(aKind, "SetKind", 2, "BARCODE_T")
        self._realize()
        self._proto.kind = kind + 1
        if kind == KIND_MICRO_QR and self.GetErrorCorrection() == ECC_H:
            self._proto.error_correction = ECC_Q
        self._touch()

    def SetBarcodeKind(self, aKind):
        self.SetKind(aKind)
        self.AssembleBarcode()

    def KeepSquare(self):
        return self.GetKind() in (2, 3, 4)

    def GetErrorCorrection(self):
        return self._proto.error_correction if self._proto.error_correction else ECC_L

    def SetErrorCorrection(self, aErrorCorrection):
        ecc = _int(aErrorCorrection, "SetErrorCorrection", 2, "BARCODE_ECC_T")
        self._realize()
        self._proto.error_correction = ECC_Q if self.GetKind() == KIND_MICRO_QR and ecc == ECC_H else ecc
        self._touch()

    def SetBarcodeErrorCorrection(self, aErrorCorrection):
        self.SetErrorCorrection(aErrorCorrection)
        self.AssembleBarcode()

    def GetAngle(self):
        return EDA_ANGLE(self._proto.orientation.value_degrees)

    def GetOrientation(self):
        return self._proto.orientation.value_degrees

    def SetOrientation(self, aDegrees):
        new = _double(aDegrees, "SetOrientation", 2)
        old = self._proto.orientation.value_degrees
        if new != old:
            self.Rotate(self.GetPosition(), EDA_ANGLE(new - old))

    def Similarity(self, aItem):
        if aItem is None or not hasattr(aItem, "_proto") or not isinstance(aItem, BOARD_ITEM):
            raise TypeError("in method 'BOARD_ITEM_Similarity', argument 2 of type 'BOARD_ITEM const &'")
        if not isinstance(aItem, PCB_BARCODE):
            return 0.0
        weight = 1.0 / 6.0
        similarity = 0.0
        for equal in (
            self.GetText() == aItem.GetText(),
            self.GetWidth() == aItem.GetWidth(),
            self.GetHeight() == aItem.GetHeight(),
            self.GetTextSize() == aItem.GetTextSize(),
            self.GetPosition() == aItem.GetPosition(),
            self.GetKind() == aItem.GetKind(),
        ):
            if equal:
                similarity += weight
        return similarity

    @staticmethod
    def Compare(aBarcode, aOther):
        for value in (aBarcode, aOther):
            if not isinstance(value, PCB_BARCODE):
                raise TypeError("in method 'PCB_BARCODE_Compare', argument of type 'PCB_BARCODE const *'")
        a, b = aBarcode, aOther
        text_a, text_b = a.GetText(), b.GetText()
        for diff in (
            a.GetPosition().x - b.GetPosition().x,
            a.GetPosition().y - b.GetPosition().y,
            (text_a > text_b) - (text_a < text_b),
            a.GetWidth() - b.GetWidth(),
            a.GetHeight() - b.GetHeight(),
            a.GetTextSize() - b.GetTextSize(),
            a.GetKind() - b.GetKind(),
            a.GetAngle().AsTenthsOfADegree() - b.GetAngle().AsTenthsOfADegree(),
            a.GetErrorCorrection() - b.GetErrorCorrection(),
        ):
            if diff != 0:
                return diff
        return 0

    def swapData(self, aImage):
        if not isinstance(aImage, PCB_BARCODE):
            raise TypeError("in method 'PCB_BARCODE_swapData', argument 2 of type 'BOARD_ITEM *'")
        self._realize()
        aImage._realize()
        own_id, image_id = self._proto.id.value, aImage._proto.id.value
        own = self._proto.__class__()
        own.CopyFrom(self._proto)
        self._proto.CopyFrom(aImage._proto)
        aImage._proto.CopyFrom(own)
        self._proto.id.value, aImage._proto.id.value = own_id, image_id
        self._cache, aImage._cache = aImage._cache, self._cache
        self._text_proto, aImage._text_proto = aImage._text_proto, self._text_proto
        self._touch()
        aImage._touch()

    def Serialize(self, aContainer):
        raise TypeError("in method 'PCB_BARCODE_Serialize', argument 2 of type 'google::protobuf::Any &'")

    def Deserialize(self, aContainer):
        raise TypeError("in method 'PCB_BARCODE_Deserialize', argument 2 of type 'google::protobuf::Any const &'")
