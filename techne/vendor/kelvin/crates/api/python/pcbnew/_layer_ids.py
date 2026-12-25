from . import _constants as C
from ._swig import _swig_int

F_PAIRS = {
    C.B_Cu: C.F_Cu,
    C.F_Cu: C.B_Cu,
    C.B_SilkS: C.F_SilkS,
    C.F_SilkS: C.B_SilkS,
    C.B_Adhes: C.F_Adhes,
    C.F_Adhes: C.B_Adhes,
    C.B_Mask: C.F_Mask,
    C.F_Mask: C.B_Mask,
    C.B_Paste: C.F_Paste,
    C.F_Paste: C.B_Paste,
    C.B_CrtYd: C.F_CrtYd,
    C.F_CrtYd: C.B_CrtYd,
    C.B_Fab: C.F_Fab,
    C.F_Fab: C.B_Fab,
}
FRONT_LAYERS = (C.F_Cu, C.F_Adhes, C.F_Paste, C.F_SilkS, C.F_Mask, C.F_CrtYd, C.F_Fab)
BACK_LAYERS = (C.B_Cu, C.B_Adhes, C.B_Paste, C.B_SilkS, C.B_Mask, C.B_CrtYd, C.B_Fab)
GERBER_DRAWLAYERS_COUNT = C.PCB_LAYER_ID_COUNT


def IsValidLayer(layer):
    return 0 <= _swig_int(layer, "IsValidLayer", 1) < C.PCB_LAYER_ID_COUNT


def IsPcbLayer(layer):
    return C.F_Cu <= _swig_int(layer, "IsPcbLayer", 1) < C.PCB_LAYER_ID_COUNT


def IsNonCopperLayer(layer):
    layer = _swig_int(layer, "IsNonCopperLayer", 1)
    return bool(layer & 1) and layer <= C.PCB_LAYER_ID_COUNT


def IsCopperLayer(layer, include_synthetic=None):
    layer = _swig_int(layer, "IsCopperLayer", 1)
    if include_synthetic:
        return not IsNonCopperLayer(layer)
    return not (layer & 1) and 0 <= layer < C.PCB_LAYER_ID_COUNT


def IsExternalCopperLayer(layer):
    return _swig_int(layer, "IsExternalCopperLayer", 1) in (C.F_Cu, C.B_Cu)


def IsInnerCopperLayer(layer):
    return IsCopperLayer(layer) and not IsExternalCopperLayer(layer)


def IsViaPadLayer(layer):
    return _swig_int(layer, "IsViaPadLayer", 1) in (C.LAYER_VIA_THROUGH, C.LAYER_VIA_MICROVIA, C.LAYER_VIA_BLIND, C.LAYER_VIA_BURIED)


def IsHoleLayer(layer):
    return _swig_int(layer, "IsHoleLayer", 1) in (C.LAYER_VIA_HOLES, C.LAYER_VIA_HOLEWALLS, C.LAYER_PAD_PLATEDHOLES, C.LAYER_PAD_HOLEWALLS, C.LAYER_NON_PLATEDHOLES)


def IsSolderMaskLayer(layer):
    return _swig_int(layer, "IsSolderMaskLayer", 1) in (C.F_Mask, C.B_Mask)


def IsUserLayer(layer):
    layer = _swig_int(layer, "IsUserLayer", 1, "PCB_LAYER_ID")
    return layer in (C.Dwgs_User, C.Cmts_User, C.Eco1_User, C.Eco2_User) or (layer >= C.User_1 and not IsCopperLayer(layer))


def IsFrontLayer(layer):
    return _swig_int(layer, "IsFrontLayer", 1, "PCB_LAYER_ID") in FRONT_LAYERS


def IsBackLayer(layer):
    return _swig_int(layer, "IsBackLayer", 1, "PCB_LAYER_ID") in BACK_LAYERS


def IsCopperLayerLowerThan(layer_a, layer_b):
    layer_a = _swig_int(layer_a, "IsCopperLayerLowerThan", 1, "PCB_LAYER_ID")
    layer_b = _swig_int(layer_b, "IsCopperLayerLowerThan", 2, "PCB_LAYER_ID")
    if layer_a == layer_b:
        return False
    if layer_a == C.B_Cu:
        return True
    if layer_b == C.B_Cu:
        return False
    return layer_a > layer_b


def FlipLayer(layer, copper_layers_count=0):
    layer = _swig_int(layer, "FlipLayer", 1, "PCB_LAYER_ID")
    copper_layers_count = _swig_int(copper_layers_count, "FlipLayer", 2)
    if layer in F_PAIRS:
        return F_PAIRS[layer]
    if IsCopperLayer(layer) and copper_layers_count >= 4:
        inner_index = (layer - C.In1_Cu) // 2
        flipped = copper_layers_count - 3 - inner_index
        flipped = min(max(flipped, 0), copper_layers_count - 3)
        return C.In1_Cu + flipped * 2
    return layer


def IsNetnameLayer(layer):
    return C.NETNAMES_LAYER_ID_START + C.F_Cu <= _swig_int(layer, "IsNetnameLayer", 1) < C.NETNAMES_LAYER_ID_END


def IsZoneFillLayer(layer):
    return C.LAYER_ZONE_START <= _swig_int(layer, "IsZoneFillLayer", 1) <= C.LAYER_ZONE_END


def IsPadCopperLayer(layer):
    return C.LAYER_PAD_COPPER_START <= _swig_int(layer, "IsPadCopperLayer", 1) <= C.LAYER_PAD_COPPER_END


def IsViaCopperLayer(layer):
    return C.LAYER_VIA_COPPER_START <= _swig_int(layer, "IsViaCopperLayer", 1) <= C.LAYER_VIA_COPPER_END


def IsClearanceLayer(layer):
    return C.LAYER_CLEARANCE_START <= _swig_int(layer, "IsClearanceLayer", 1) <= C.LAYER_CLEARANCE_END


def IsPointsLayer(layer):
    return C.LAYER_POINT_START <= _swig_int(layer, "IsPointsLayer", 1) <= C.LAYER_POINT_END


def IsDCodeLayer(layer):
    return C.GERBVIEW_LAYER_ID_START + GERBER_DRAWLAYERS_COUNT <= _swig_int(layer, "IsDCodeLayer", 1) < C.GERBVIEW_LAYER_ID_START + 2 * GERBER_DRAWLAYERS_COUNT


def CopperLayerToOrdinal(layer):
    layer = _swig_int(layer, "CopperLayerToOrdinal", 1, "PCB_LAYER_ID")
    if not IsCopperLayer(layer):
        return 0
    if layer == C.F_Cu:
        return 0
    if layer == C.B_Cu:
        return C.MAX_CU_LAYERS - 1
    return (layer - C.B_Cu) // 2


def IsImperialUnit(unit):
    return int(unit) in (C.EDA_UNITS_INCH, C.EDA_UNITS_MILS)


def IsMetricUnit(unit):
    return int(unit) in (C.EDA_UNITS_UM, C.EDA_UNITS_MM, C.EDA_UNITS_CM)
