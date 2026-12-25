import re

from . import _constants as C
from . import _host
from ._items import DRAWINGS, KIID
from ._layer_ids import IsCopperLayer, IsViaPadLayer
from ._layer_tables import LAYER_NAMES, LEGACY_LAYERS, MAP_3D_TO_PCB, MAP_PCB_TO_3D
from ._swig import _swig_int

_BASE_TYPES = {
    **dict.fromkeys((C.SCH_FIELD_LOCATE_REFERENCE_T, C.SCH_FIELD_LOCATE_VALUE_T, C.SCH_FIELD_LOCATE_FOOTPRINT_T, C.SCH_FIELD_LOCATE_DATASHEET_T), C.SCH_FIELD_T),
    **dict.fromkeys((C.SCH_ITEM_LOCATE_WIRE_T, C.SCH_ITEM_LOCATE_BUS_T, C.SCH_ITEM_LOCATE_GRAPHIC_LINE_T), C.SCH_LINE_T),
    **dict.fromkeys((C.SCH_LABEL_LOCATE_ANY_T, C.SCH_LABEL_LOCATE_WIRE_T, C.SCH_LABEL_LOCATE_BUS_T), C.SCH_LABEL_T),
    C.SCH_SYMBOL_LOCATE_POWER_T: C.SCH_SYMBOL_T,
    **dict.fromkeys((C.PCB_FIELD_LOCATE_REFERENCE_T, C.PCB_FIELD_LOCATE_VALUE_T, C.PCB_FIELD_LOCATE_FOOTPRINT_T, C.PCB_FIELD_LOCATE_DATASHEET_T), C.PCB_FIELD_T),
    **dict.fromkeys((C.PCB_LOCATE_HOLE_T, C.PCB_LOCATE_PTH_T, C.PCB_LOCATE_NPTH_T), C.PCB_LOCATE_HOLE_T),
    **dict.fromkeys(
        (C.PCB_SHAPE_LOCATE_SEGMENT_T, C.PCB_SHAPE_LOCATE_RECT_T, C.PCB_SHAPE_LOCATE_CIRCLE_T, C.PCB_SHAPE_LOCATE_ARC_T, C.PCB_SHAPE_LOCATE_POLY_T, C.PCB_SHAPE_LOCATE_BEZIER_T),
        C.PCB_SHAPE_T,
    ),
    **dict.fromkeys((C.PCB_DIM_ALIGNED_T, C.PCB_DIM_CENTER_T, C.PCB_DIM_RADIAL_T, C.PCB_DIM_ORTHOGONAL_T, C.PCB_DIM_LEADER_T), C.PCB_DIMENSION_T),
}

_NOT_INSTANTIABLE = frozenset(
    (
        C.SCH_LOCATE_ANY_T,
        C.SCH_FIELD_LOCATE_REFERENCE_T,
        C.SCH_FIELD_LOCATE_VALUE_T,
        C.SCH_FIELD_LOCATE_FOOTPRINT_T,
        C.SCH_FIELD_LOCATE_DATASHEET_T,
        C.SCH_ITEM_LOCATE_WIRE_T,
        C.SCH_ITEM_LOCATE_BUS_T,
        C.SCH_ITEM_LOCATE_GRAPHIC_LINE_T,
        C.SCH_LABEL_LOCATE_ANY_T,
        C.SCH_LABEL_LOCATE_WIRE_T,
        C.SCH_LABEL_LOCATE_BUS_T,
        C.SCH_SYMBOL_LOCATE_POWER_T,
        C.PCB_FIELD_LOCATE_REFERENCE_T,
        C.PCB_FIELD_LOCATE_VALUE_T,
        C.PCB_FIELD_LOCATE_FOOTPRINT_T,
        C.PCB_FIELD_LOCATE_DATASHEET_T,
        C.PCB_LOCATE_STDVIA_T,
        C.PCB_LOCATE_UVIA_T,
        C.PCB_LOCATE_BLINDVIA_T,
        C.PCB_LOCATE_BURIEDVIA_T,
        C.PCB_LOCATE_TEXT_T,
        C.PCB_LOCATE_HOLE_T,
        C.PCB_LOCATE_PTH_T,
        C.PCB_LOCATE_NPTH_T,
        C.PCB_LOCATE_BOARD_EDGE_T,
        C.PCB_SHAPE_LOCATE_SEGMENT_T,
        C.PCB_SHAPE_LOCATE_RECT_T,
        C.PCB_SHAPE_LOCATE_CIRCLE_T,
        C.PCB_SHAPE_LOCATE_ARC_T,
        C.PCB_SHAPE_LOCATE_POLY_T,
        C.PCB_SHAPE_LOCATE_BEZIER_T,
        C.PCB_DIMENSION_T,
        C.SCH_SCREEN_T,
        C.PCB_ITEM_LIST_T,
    )
)

_EESCHEMA_TYPES = frozenset(
    (
        C.SCH_MARKER_T,
        C.SCH_JUNCTION_T,
        C.SCH_NO_CONNECT_T,
        C.SCH_BUS_WIRE_ENTRY_T,
        C.SCH_BUS_BUS_ENTRY_T,
        C.SCH_LINE_T,
        C.SCH_SHAPE_T,
        C.SCH_RULE_AREA_T,
        C.SCH_BITMAP_T,
        C.SCH_TEXT_T,
        C.SCH_TEXTBOX_T,
        C.SCH_TABLE_T,
        C.SCH_TABLECELL_T,
        C.SCH_LABEL_T,
        C.SCH_DIRECTIVE_LABEL_T,
        C.SCH_GLOBAL_LABEL_T,
        C.SCH_HIER_LABEL_T,
        C.SCH_FIELD_T,
        C.SCH_SYMBOL_T,
        C.SCH_SHEET_PIN_T,
        C.SCH_GROUP_T,
        C.SCH_SHEET_T,
        C.SCH_PIN_T,
        C.SCH_FIELD_LOCATE_REFERENCE_T,
        C.SCH_FIELD_LOCATE_VALUE_T,
        C.SCH_FIELD_LOCATE_FOOTPRINT_T,
        C.SCH_FIELD_LOCATE_DATASHEET_T,
        C.SCH_ITEM_LOCATE_WIRE_T,
        C.SCH_ITEM_LOCATE_BUS_T,
        C.SCH_ITEM_LOCATE_GRAPHIC_LINE_T,
        C.SCH_LABEL_LOCATE_ANY_T,
        C.SCH_LABEL_LOCATE_WIRE_T,
        C.SCH_LABEL_LOCATE_BUS_T,
        C.SCH_SYMBOL_LOCATE_POWER_T,
        C.SCH_LOCATE_ANY_T,
        C.SCH_SCREEN_T,
        C.SCHEMATIC_T,
        C.LIB_SYMBOL_T,
    )
)

_PCBNEW_TYPES = frozenset(
    (
        C.PCB_T,
        C.PCB_FOOTPRINT_T,
        C.PCB_PAD_T,
        C.PCB_SHAPE_T,
        C.PCB_REFERENCE_IMAGE_T,
        C.PCB_FIELD_T,
        C.PCB_TEXT_T,
        C.PCB_TEXTBOX_T,
        C.PCB_BARCODE_T,
        C.PCB_TABLE_T,
        C.PCB_TABLECELL_T,
        C.PCB_TRACE_T,
        C.PCB_VIA_T,
        C.PCB_ARC_T,
        C.PCB_MARKER_T,
        C.PCB_DIMENSION_T,
        C.PCB_DIM_ALIGNED_T,
        C.PCB_DIM_LEADER_T,
        C.PCB_DIM_CENTER_T,
        C.PCB_DIM_RADIAL_T,
        C.PCB_DIM_ORTHOGONAL_T,
        C.PCB_TARGET_T,
        C.PCB_POINT_T,
        C.PCB_ZONE_T,
        C.PCB_ITEM_LIST_T,
        C.PCB_NETINFO_T,
        C.PCB_GROUP_T,
        C.PCB_GENERATOR_T,
        C.PCB_FIELD_LOCATE_REFERENCE_T,
        C.PCB_FIELD_LOCATE_VALUE_T,
        C.PCB_FIELD_LOCATE_FOOTPRINT_T,
        C.PCB_FIELD_LOCATE_DATASHEET_T,
        C.PCB_LOCATE_STDVIA_T,
        C.PCB_LOCATE_UVIA_T,
        C.PCB_LOCATE_BLINDVIA_T,
        C.PCB_LOCATE_BURIEDVIA_T,
        C.PCB_LOCATE_TEXT_T,
        C.PCB_LOCATE_HOLE_T,
        C.PCB_LOCATE_PTH_T,
        C.PCB_LOCATE_NPTH_T,
        C.PCB_LOCATE_BOARD_EDGE_T,
        C.PCB_SHAPE_LOCATE_SEGMENT_T,
        C.PCB_SHAPE_LOCATE_RECT_T,
        C.PCB_SHAPE_LOCATE_CIRCLE_T,
        C.PCB_SHAPE_LOCATE_ARC_T,
        C.PCB_SHAPE_LOCATE_POLY_T,
        C.PCB_SHAPE_LOCATE_BEZIER_T,
        C.PCB_BOARD_OUTLINE_T,
    )
)

_GERBVIEW_TYPES = frozenset((C.GERBER_LAYOUT_T, C.GERBER_DRAW_ITEM_T, C.GERBER_IMAGE_T))

_PAGE_LAYOUT_TYPES = frozenset(
    (C.WSG_LINE_T, C.WSG_RECT_T, C.WSG_POLY_T, C.WSG_TEXT_T, C.WSG_BITMAP_T, C.WSG_PAGE_T, C.WS_PROXY_UNDO_ITEM_T, C.WS_PROXY_UNDO_ITEM_PLUS_T)
)

_MISC_TYPES = frozenset((C.SCREEN_T, C.SYMBOL_LIB_TABLE_T, C.FP_LIB_TABLE_T, C.DESIGN_BLOCK_LIB_TABLE_T, C.SYMBOL_LIBS_T, C.SEARCH_STACK_T, C.S3D_CACHE_T))

_SHAPE_TYPE_NAMES = {
    C.SH_RECT: "SH_RECT",
    C.SH_SEGMENT: "SH_SEGMENT",
    C.SH_LINE_CHAIN: "SH_LINE_CHAIN",
    C.SH_CIRCLE: "SH_CIRCLE",
    C.SH_SIMPLE: "SH_SIMPLE",
    C.SH_POLY_SET: "SH_POLY_SET",
    C.SH_COMPOUND: "SH_COMPOUND",
    C.SH_ARC: "SH_ARC",
    C.SH_NULL: "SH_NULL",
    C.SH_POLY_SET_TRIANGLE: "SH_POLY_SET_TRIANGLE",
}

_ITEM_FLAG_NAMES = (
    "IS_CHANGED",
    "IS_LINKED",
    "IN_EDIT",
    "IS_MOVING",
    "IS_NEW",
    "IS_BROKEN",
    "IS_DELETED",
    "STARTPOINT",
    "ENDPOINT",
    "SELECTED",
    "SELECTED_BY_DRAG",
    "STRUCT_DELETED",
    "CANDIDATE",
    "SKIP_STRUCT",
    "IS_PASTED",
    "IS_SHOWN_AS_BITMAP",
    "COURTYARD_CONFLICT",
    "MALFORMED_F_COURTYARD",
    "MALFORMED_B_COURTYARD",
    "ROUTER_TRANSIENT",
    "CONNECTIVITY_CANDIDATE",
    "HOLE_PROXY",
    "SHOW_ELEC_TYPE",
    "BRIGHTENED",
    "UR_TRANSIENT",
    "IS_DANGLING",
    "ENTERED",
    "SELECTION_CANDIDATE",
)

_GENERATED_FIELD = re.compile(r"^\$\{\w*\}$")

_HTML_ESCAPES = (("&", "&amp;"), ('"', "&quot;"), ("'", "&apos;"), ("<", "&lt;"), (">", "&gt;"))


def BaseType(type_id):
    type_id = _swig_int(type_id, "BaseType", 1, "KICAD_T")
    return _BASE_TYPES.get(type_id, type_id)


def IsNullType(type_id):
    return _swig_int(type_id, "IsNullType", 1, "KICAD_T") <= 0


def IsInstantiableType(type_id):
    type_id = _swig_int(type_id, "IsInstantiableType", 1, "KICAD_T")
    return not IsNullType(type_id) and type_id not in _NOT_INSTANTIABLE


def IsEeschemaType(type_id):
    return _swig_int(type_id, "IsEeschemaType", 1, "KICAD_T") in _EESCHEMA_TYPES


def IsPcbnewType(type_id):
    return _swig_int(type_id, "IsPcbnewType", 1, "KICAD_T") in _PCBNEW_TYPES


def IsGerbviewType(type_id):
    return _swig_int(type_id, "IsGerbviewType", 1, "KICAD_T") in _GERBVIEW_TYPES


def IsPageLayoutEditorType(type_id):
    return _swig_int(type_id, "IsPageLayoutEditorType", 1, "KICAD_T") in _PAGE_LAYOUT_TYPES


def IsMiscType(type_id):
    return _swig_int(type_id, "IsMiscType", 1, "KICAD_T") in _MISC_TYPES


def IsTypeCorrect(type_id):
    return IsNullType(type_id) or IsEeschemaType(type_id) or IsPcbnewType(type_id) or IsGerbviewType(type_id) or IsPageLayoutEditorType(type_id) or IsMiscType(type_id)


def LayerName(layer):
    layer = _swig_int(layer, "LayerName", 1)
    if layer in LAYER_NAMES:
        return LAYER_NAMES[layer]
    if 0 < layer < C.PCB_LAYER_ID_COUNT and layer & 1:
        return "User.%d" % ((layer - C.User_1) // 2 + 1)
    return "In%d.Cu" % ((layer - C.In1_Cu) // 2 + 1)


def BoardLayerFromLegacyId(legacy_id):
    legacy_id = _swig_int(legacy_id, "BoardLayerFromLegacyId", 1)
    if legacy_id in LEGACY_LAYERS:
        return LEGACY_LAYERS[legacy_id]
    if legacy_id < 0:
        return legacy_id if legacy_id in (C.UNDEFINED_LAYER, C.UNSELECTED_LAYER) else C.UNDEFINED_LAYER
    if legacy_id < 31:
        return C.In1_Cu + (legacy_id - 1) * 2
    return C.UNDEFINED_LAYER


def Map3DLayerToPCBLayer(layer):
    return MAP_3D_TO_PCB.get(_swig_int(layer, "Map3DLayerToPCBLayer", 1), C.UNDEFINED_LAYER)


def MapPCBLayerTo3DLayer(layer):
    return MAP_PCB_TO_3D.get(_swig_int(layer, "MapPCBLayerTo3DLayer", 1, "PCB_LAYER_ID"), C.UNDEFINED_LAYER)


def SHAPE_TYPE_asString(shape_type):
    return _SHAPE_TYPE_NAMES.get(_swig_int(shape_type, "SHAPE_TYPE_asString", 1, "SHAPE_TYPE"), "")


def EDAItemFlagsToString(flags):
    flags = _swig_int(flags, "EDAItemFlagsToString", 1, "EDA_ITEM_FLAGS")
    names = [name for name in _ITEM_FLAG_NAMES if flags & getattr(C, name)]
    return " | ".join(names) if names else "0"


def GetNetnameLayer(layer):
    layer = _swig_int(layer, "GetNetnameLayer", 1)
    if IsCopperLayer(layer) or IsViaPadLayer(layer):
        return C.NETNAMES_LAYER_ID_START + layer
    return C.Cmts_User


def EnsureFileExtension(filename, extension):
    if filename.lower().rpartition(".")[2] != extension:
        if not filename.endswith("."):
            filename += "."
        filename += extension
    return filename


def IsUTF8(text):
    if isinstance(text, str):
        return True
    try:
        bytes(text).decode("utf-8")
    except UnicodeDecodeError:
        return False
    return True


def IsGeneratedField(source):
    return _GENERATED_FIELD.match(source) is not None


def DescribeRef(ref):
    if not ref:
        return "<i>unannotated footprint </i>"
    for plain, escaped in _HTML_ESCAPES:
        ref = ref.replace(plain, escaped)
    return ref


def NilUuid():
    return KIID("00000000-0000-0000-0000-000000000000")


_CANONICAL_FIELD_NAMES = {
    C.FIELD_T_REFERENCE: "Reference",
    C.FIELD_T_VALUE: "Value",
    C.FIELD_T_FOOTPRINT: "Footprint",
    C.FIELD_T_DATASHEET: "Datasheet",
    C.FIELD_T_DESCRIPTION: "Description",
    C.FIELD_T_SHEET_NAME: "Sheetname",
    C.FIELD_T_SHEET_FILENAME: "Sheetfile",
    C.FIELD_T_INTERSHEET_REFS: "Intersheetrefs",
}

_MANDATORY_FIELDS = (C.FIELD_T_REFERENCE, C.FIELD_T_VALUE, C.FIELD_T_FOOTPRINT, C.FIELD_T_DATASHEET, C.FIELD_T_DESCRIPTION)


def GetUserFieldName(aFieldNdx, aTranslateForHI):
    return "Field%d" % aFieldNdx


def GetDefaultFieldName(aFieldId, aTranslateForHI):
    return _CANONICAL_FIELD_NAMES.get(aFieldId) or GetUserFieldName(42, aTranslateForHI)


def GetCanonicalFieldName(aFieldType):
    return GetDefaultFieldName(aFieldType, False)


def FieldNamesAreDuplicates(aLhs, aRhs):
    if aLhs == aRhs:
        return True
    if aLhs.lower() != aRhs.lower():
        return False
    return any(aLhs.lower() == GetCanonicalFieldName(field).lower() for field in _MANDATORY_FIELDS)


def ToHAlignment(x):
    if x < 0:
        return C.GR_TEXT_H_ALIGN_LEFT
    if x > 0:
        return C.GR_TEXT_H_ALIGN_RIGHT
    return C.GR_TEXT_H_ALIGN_CENTER


def GetFlippedAlignment(aAlign):
    if aAlign == C.GR_TEXT_H_ALIGN_LEFT:
        return C.GR_TEXT_H_ALIGN_RIGHT
    if aAlign == C.GR_TEXT_H_ALIGN_RIGHT:
        return C.GR_TEXT_H_ALIGN_LEFT
    return aAlign


def JoinExtensions(aExts):
    raise TypeError("in method 'JoinExtensions', argument 1 of type 'std::vector< std::string,std::allocator< std::string > > const &'")


def GetLanguage():
    return ""


_ZONE_CONNECTION_TEXT = {
    C.ZONE_CONNECTION_NONE: "none",
    C.ZONE_CONNECTION_THERMAL: "thermal reliefs",
    C.ZONE_CONNECTION_FULL: "solid",
    C.ZONE_CONNECTION_THT_THERMAL: "thermal reliefs for PTH",
}


def PrintZoneConnection(aConnection):
    return _ZONE_CONNECTION_TEXT.get(aConnection, "inherited")


def ToLAYER_ID(aLayer):
    return C.B_Cu if aLayer == 2147483647 else aLayer


def ToGalLayer(aInteger):
    return aInteger


def IsActionRunning():
    _host.warn_once("IsActionRunning", "Kelvin does not tell pcbnew whether an editor action runs; the answer is False")
    return False


def WarnUserIfOperatingSystemUnsupported():
    return False


def SetOpenGLInfo(aRenderer, aVendor, aVersion):
    return None


def SetOpenGLBackendInfo(aBackend):
    return None


_default_py_encoding = ["ascii"]


def wxGetDefaultPyEncoding():
    return _default_py_encoding[0]


def wxSetDefaultPyEncoding(encoding):
    _default_py_encoding[0] = encoding


def GetCurrentSelection():
    from ._board import _current

    board = _current["board"]
    selected = [] if board is None or board._session is None else board._selected_items()
    if not selected and (board is None or board._session is None or board._session.process is not None):
        _host.warn_once("GetCurrentSelection", "no board in an editor, so there is no editor selection")
    return DRAWINGS(selected)


def new_clone(aItem):
    return aItem.Clone()
