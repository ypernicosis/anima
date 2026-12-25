from . import _constants as C
from ._geometry import EDA_ANGLE
from ._lset import LSET
from ._structs import SwigPyObject

MM = 1000000




def _swig_error(name, kind):
    return TypeError(f"in method 'ZONE_SETTINGS_{name}_set', argument 2 of type '{kind}'")


def _member(name, kind):
    key = "_" + name

    def getter(self):
        return self.__dict__[key]

    def setter(self, value):
        if kind in ("int", "long", "unsigned int", "ZONE_FILL_MODE", "ZONE_BORDER_DISPLAY_STYLE"):
            if not isinstance(value, int):
                raise _swig_error(name, kind)
            if kind == "unsigned int" and value < 0:
                raise OverflowError(f"in method 'ZONE_SETTINGS_{name}_set', argument 2 of type '{kind}'")
        elif kind == "double":
            if isinstance(value, bool) or not isinstance(value, (int, float)):
                raise _swig_error(name, kind)
            value = float(value)
        elif kind == "bool":
            if not isinstance(value, bool):
                raise _swig_error(name, kind)
        elif kind == "wxString":
            if isinstance(value, bytes):
                value = value.decode("utf-8")
            value = value if isinstance(value, str) else str(value)
        elif kind == "EDA_ANGLE":
            if not isinstance(value, EDA_ANGLE):
                raise _swig_error(name, "EDA_ANGLE *")
            value = EDA_ANGLE(value.AsDegrees())
        elif kind == "LSET":
            if not isinstance(value, LSET):
                raise _swig_error(name, "LSET *")
            value = LSET._from(value.Seq())
        elif not isinstance(value, SwigPyObject):
            raise _swig_error(name, kind)
        self.__dict__[key] = value

    return property(getter, setter)


MEMBER_KINDS = {
    "m_ZonePriority": "unsigned int",
    "m_FillMode": "ZONE_FILL_MODE",
    "m_ZoneClearance": "int",
    "m_ZoneMinThickness": "int",
    "m_HatchThickness": "int",
    "m_HatchGap": "int",
    "m_HatchOrientation": "EDA_ANGLE",
    "m_HatchSmoothingLevel": "int",
    "m_HatchSmoothingValue": "double",
    "m_HatchHoleMinArea": "double",
    "m_HatchBorderAlgorithm": "int",
    "m_Netcode": "int",
    "m_ZoneBorderDisplayStyle": "ZONE_BORDER_DISPLAY_STYLE",
    "m_BorderHatchPitch": "int",
    "m_Layers": "LSET",
    "m_Name": "wxString",
    "m_ThermalReliefGap": "long",
    "m_ThermalReliefSpokeWidth": "long",
    "m_Locked": "bool",
    "m_TeardropType": "TEARDROP_TYPE *",
    "m_LayerProperties": "std::map< PCB_LAYER_ID,ZONE_LAYER_PROPERTIES,std::less< PCB_LAYER_ID >,std::allocator< std::pair< PCB_LAYER_ID const,ZONE_LAYER_PROPERTIES > > > *",
}
OPAQUE_DEFAULTS = {"m_TeardropType": "TEARDROP_TYPE *", "m_LayerProperties": "std::map< PCB_LAYER_ID,ZONE_LAYER_PROPERTIES,std::less< PCB_LAYER_ID >,std::allocator< std::pair< PCB_LAYER_ID const,ZONE_LAYER_PROPERTIES > > > *"}


class ZONE_SETTINGS:
    CORNER_SMOOTHING_NO_SMOOTHING = 0
    CORNER_SMOOTHING_CHAMFER = 1
    CORNER_SMOOTHING_FILLET = 2

    def __init__(self):
        self.m_ZonePriority = 0
        self.m_FillMode = C.ZONE_FILL_MODE_POLYGONS
        self.m_ZoneClearance = MM // 2
        self.m_ZoneMinThickness = MM // 4
        self.m_HatchThickness = max(self.m_ZoneMinThickness * 4, MM)
        self.m_HatchGap = max(self.m_ZoneMinThickness * 6, MM * 3 // 2)
        self.m_HatchOrientation = EDA_ANGLE(0)
        self.m_HatchSmoothingLevel = 0
        self.m_HatchSmoothingValue = 0.1
        self.m_HatchHoleMinArea = 0.15
        self.m_HatchBorderAlgorithm = 1
        self.m_Netcode = 0
        self.m_ZoneBorderDisplayStyle = C.ZONE_BORDER_DISPLAY_STYLE_DIAGONAL_EDGE
        self.m_BorderHatchPitch = MM // 2
        self.m_Layers = LSET._from([C.F_Cu])
        self.m_Name = ""
        self.m_ThermalReliefGap = MM // 2
        self.m_ThermalReliefSpokeWidth = MM // 2
        self._padConnection = C.ZONE_CONNECTION_THERMAL
        self.m_Locked = False
        self._cornerSmoothingType = self.CORNER_SMOOTHING_NO_SMOOTHING
        self._cornerRadius = 0
        self._removeIslands = C.ISLAND_REMOVAL_MODE_ALWAYS
        self._minIslandArea = 10 * MM * MM
        self._isRuleArea = False
        self._placementAreaSourceType = C.PLACEMENT_SOURCE_T_SHEETNAME
        self._placementAreaSource = ""
        self._keepoutDoNotAllowZoneFills = False
        self._keepoutDoNotAllowVias = True
        self._keepoutDoNotAllowTracks = True
        self._keepoutDoNotAllowPads = True
        self._keepoutDoNotAllowFootprints = False
        self._placementAreaEnabled = False
        self.m_TeardropType = SwigPyObject(OPAQUE_DEFAULTS['m_TeardropType'])
        self.m_LayerProperties = SwigPyObject(OPAQUE_DEFAULTS['m_LayerProperties'])
        self._layer_properties = {}

    @staticmethod
    def GetDefaultSettings():
        return ZONE_SETTINGS()

    def CopyFrom(self, other, copy_full=True):
        if not isinstance(other, ZONE_SETTINGS):
            raise TypeError("in method 'ZONE_SETTINGS_CopyFrom', argument 2 of type 'ZONE_SETTINGS const &'")
        for name, value in vars(other).items():
            if not copy_full and name in ("_m_TeardropType", "_m_Layers"):
                continue
            self.__dict__[name] = value.__class__(value) if isinstance(value, (EDA_ANGLE, LSET)) else value

    def ExportSetting(self, target, full_export=True):
        from ._items import ZONE

        if not isinstance(target, ZONE):
            raise TypeError("in method 'ZONE_SETTINGS_ExportSetting', argument 2 of type 'ZONE &'")
        if not isinstance(full_export, bool):
            raise TypeError("in method 'ZONE_SETTINGS_ExportSetting', argument 3 of type 'bool'")
        target.SetFillMode(self.m_FillMode)
        target.SetLocalClearance(self.m_ZoneClearance)
        target.SetMinThickness(self.m_ZoneMinThickness)
        target.SetHatchThickness(self.m_HatchThickness)
        target.SetHatchGap(self.m_HatchGap)
        target.SetHatchOrientation(self.m_HatchOrientation)
        target.SetHatchSmoothingLevel(self.m_HatchSmoothingLevel)
        target.SetHatchSmoothingValue(self.m_HatchSmoothingValue)
        target.SetHatchBorderAlgorithm(self.m_HatchBorderAlgorithm)
        target.SetHatchHoleMinArea(self.m_HatchHoleMinArea)
        target.SetThermalReliefGap(self.m_ThermalReliefGap)
        target.SetThermalReliefSpokeWidth(self.m_ThermalReliefSpokeWidth)
        target.SetPadConnection(self._padConnection)
        target.SetCornerSmoothingType(self._cornerSmoothingType)
        target.SetCornerRadius(self._cornerRadius)
        target.SetIsRuleArea(self._isRuleArea)
        target.SetPlacementAreaEnabled(self._placementAreaEnabled)
        target.SetPlacementAreaSourceType(self._placementAreaSourceType)
        target.SetPlacementAreaSource(self._placementAreaSource)
        target.SetDoNotAllowZoneFills(self._keepoutDoNotAllowZoneFills)
        target.SetDoNotAllowVias(self._keepoutDoNotAllowVias)
        target.SetDoNotAllowTracks(self._keepoutDoNotAllowTracks)
        target.SetDoNotAllowPads(self._keepoutDoNotAllowPads)
        target.SetDoNotAllowFootprints(self._keepoutDoNotAllowFootprints)
        target.SetLocked(self.m_Locked)
        target.SetIslandRemovalMode(self._removeIslands)
        target.SetMinIslandArea(self._minIslandArea)
        if full_export:
            target.SetAssignedPriority(self.m_ZonePriority)
            target.SetLayerSet(self.m_Layers)
            target.SetZoneName(self.m_Name)
            if not self._isRuleArea:
                target.SetNetCode(self.m_Netcode)
        target.SetBorderDisplayStyle(self.m_ZoneBorderDisplayStyle, self.m_BorderHatchPitch, True)

    def SetupLayersList(self, list_box, frame, layer_set):
        raise TypeError("in method 'ZONE_SETTINGS_SetupLayersList', argument 2 of type 'wxDataViewListCtrl *'")

    def SetCornerRadius(self, radius):
        self._cornerRadius = max(radius, 0)

    def GetCornerRadius(self):
        return self._cornerRadius

    def HasKeepoutParametersSet(self):
        return self._keepoutDoNotAllowTracks or self._keepoutDoNotAllowVias or self._keepoutDoNotAllowPads or self._keepoutDoNotAllowFootprints or self._keepoutDoNotAllowZoneFills


for _name, _kind in MEMBER_KINDS.items():
    setattr(ZONE_SETTINGS, _name, _member(_name, _kind))


def _property(attribute, name):
    getter = lambda self: getattr(self, attribute)
    setter = lambda self, value: setattr(self, attribute, value)
    setattr(ZONE_SETTINGS, f"Get{name}", getter)
    setattr(ZONE_SETTINGS, f"Set{name}", setter)


for _attribute, _name in (
    ("_cornerSmoothingType", "CornerSmoothingType"),
    ("_padConnection", "PadConnection"),
    ("_removeIslands", "IslandRemovalMode"),
    ("_minIslandArea", "MinIslandArea"),
    ("_isRuleArea", "IsRuleArea"),
    ("_placementAreaEnabled", "PlacementAreaEnabled"),
    ("_placementAreaSourceType", "PlacementAreaSourceType"),
    ("_placementAreaSource", "PlacementAreaSource"),
    ("_keepoutDoNotAllowZoneFills", "DoNotAllowZoneFills"),
    ("_keepoutDoNotAllowVias", "DoNotAllowVias"),
    ("_keepoutDoNotAllowTracks", "DoNotAllowTracks"),
    ("_keepoutDoNotAllowPads", "DoNotAllowPads"),
    ("_keepoutDoNotAllowFootprints", "DoNotAllowFootprints"),
):
    _property(_attribute, _name)
