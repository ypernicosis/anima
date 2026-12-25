from . import _constants as C
from ._geometry import BOX2I, VECTOR2I

EDIT_FLAGS = C.IS_NEW | C.IS_PASTED | C.IS_MOVING | C.IS_BROKEN | C.IS_CHANGED | C.STRUCT_DELETED
TEMP_FLAGS = C.CANDIDATE | C.SELECTED_BY_DRAG | C.IS_LINKED | C.SKIP_STRUCT | C.SELECTION_CANDIDATE | C.CONNECTIVITY_CANDIDATE
ALL_FLAGS = 0xFFFFFFFF
BITMAP_OFFSET = 7
BITMAPS = {
    "PCB_TRACK": 46, "PCB_ARC": 46, "PCB_VIA": 627, "PAD": 381, "FOOTPRINT": 332, "PCB_TEXT": 583, "PCB_FIELD": 583, "ZONE": 48,
    "PCB_TEXTBOX": 45, "PCB_BARCODE": 11, "PCB_DIM_ALIGNED": 9, "PCB_DIM_ORTHOGONAL": 38, "PCB_DIM_LEADER": 33, "PCB_DIM_RADIAL": 42,
    "PCB_DIM_CENTER": 16, "PCB_GROUP": 332, "PCB_MARKER": 139, "PCB_POINT": 40, "PCB_REFERENCE_IMAGE": 276, "PCB_TABLE": 569,
    "PCB_TARGET": 39, "EDA_ITEM": 141, "BOARD": 141, "NETINFO_ITEM": 141,
}
SHAPE_IN_FOOTPRINT_BITMAP = 520
SHAPE_ON_BOARD_BITMAP = 21
UNITS_NAMES = {
    C.EDA_UNITS_INCH: 0, C.EDA_UNITS_MM: 1, C.EDA_UNITS_UNSCALED: 2, C.EDA_UNITS_DEGREES: 3, C.EDA_UNITS_PERCENT: 4, C.EDA_UNITS_MILS: 5, C.EDA_UNITS_UM: 6,
    C.EDA_UNITS_CM: 7, C.EDA_UNITS_FS: 8, C.EDA_UNITS_PS: 9, C.EDA_UNITS_PS_PER_INCH: 10, C.EDA_UNITS_PS_PER_CM: 11, C.EDA_UNITS_PS_PER_MM: 12,
}


def check_units_provider(provider, method):
    from ._units import UNITS_PROVIDER

    if not isinstance(provider, UNITS_PROVIDER):
        raise TypeError(f"in method 'EDA_ITEM_{method}', argument 2 of type 'UNITS_PROVIDER *'")


def check_vector(value, method, position):
    if not isinstance(value, VECTOR2I):
        raise TypeError(f"in method '{method}', argument {position} of type 'VECTOR2I const &'")


class EDA_ITEM_EXTRA:
    def Serialize(self, aContainer):
        raise TypeError(f"invalid null reference in method '{self._class_name}_Serialize', argument 2 of type 'google::protobuf::Any &'")

    def Deserialize(self, aContainer):
        raise TypeError(f"invalid null reference in method '{self._class_name}_Deserialize', argument 2 of type 'google::protobuf::Any const &'")

    _rollover = False
    _rollover_position = None
    _force_visible = False
    _group = None
    _group_set = False

    def IsModified(self):
        return bool(self._flags & C.IS_CHANGED)

    def IsNew(self):
        return bool(self._flags & C.IS_NEW)

    def IsMoving(self):
        return bool(self._flags & C.IS_MOVING)

    def IsSelected(self):
        return bool(self._flags & C.SELECTED)

    def IsEntered(self):
        return bool(self._flags & C.ENTERED)

    def IsBrightened(self):
        return bool(self._flags & C.BRIGHTENED)

    def IsShownAsBitmap(self):
        return bool(self._flags & C.IS_SHOWN_AS_BITMAP)

    def SetSelected(self):
        self._flags |= C.SELECTED

    def ClearSelected(self):
        self._flags &= ~C.SELECTED

    def SetBrightened(self):
        self._flags |= C.BRIGHTENED

    def ClearBrightened(self):
        self._flags &= ~C.BRIGHTENED

    def SetModified(self):
        self._flags |= C.IS_CHANGED
        parent = self.GetParent()
        if parent is not None and parent is not self:
            parent.SetModified()

    def XorFlags(self, aMask):
        self._flags ^= aMask

    def ClearFlags(self, aMask=ALL_FLAGS):
        self._flags &= ~aMask

    def HasFlag(self, aFlag):
        return (self._flags & aFlag) == aFlag

    def GetEditFlags(self):
        return self._flags & EDIT_FLAGS

    def ClearEditFlags(self):
        self._flags &= ~EDIT_FLAGS

    def GetTempFlags(self):
        return self._flags & TEMP_FLAGS

    def ClearTempFlags(self):
        self._flags &= ~TEMP_FLAGS

    def SetIsShownAsBitmap(self, aBitmap):
        if aBitmap:
            self._flags |= C.IS_SHOWN_AS_BITMAP
        else:
            self._flags &= ~C.IS_SHOWN_AS_BITMAP

    def RenderAsBitmap(self, aWorldScale):
        return False

    def IsRollover(self):
        return self._rollover

    def SetIsRollover(self, aIsRollover, aMousePos):
        check_vector(aMousePos, "EDA_ITEM_SetIsRollover", 3)
        self._rollover = bool(aIsRollover)
        self._rollover_position = VECTOR2I(aMousePos.x, aMousePos.y)

    def GetRolloverPos(self):
        return self._rollover_position if self._rollover_position is not None else VECTOR2I(0, 0)

    def IsForceVisible(self):
        return self._force_visible

    def SetForceVisible(self, aEnable):
        self._force_visible = bool(aEnable)

    def IsLocked(self):
        return False

    def SetLocked(self, aLocked):
        return None

    def GetBoundingBox(self):
        return BOX2I(VECTOR2I(0, 0), VECTOR2I(0, 0))

    def GetPosition(self):
        return VECTOR2I(0, 0)

    def SetPosition(self, aPos):
        check_vector(aPos, "EDA_ITEM_SetPosition", 2)
        return None

    def HitTest(self, aPosition, aAccuracy=0):
        return False

    def ViewBBox(self):
        return self.GetBoundingBox()

    def ViewGetLayers(self):
        return [1]

    def GetEmbeddedFiles(self):
        return None

    def GetEmbeddedFonts(self):
        from ._board_extra import pointer

        return pointer("std::vector< wxString,std::allocator< wxString > > const *")

    def GetMenuImage(self):
        return BITMAPS.get(self._class_name, BITMAPS["EDA_ITEM"]) - BITMAP_OFFSET

    def GetParentGroup(self):
        if self._group_set:
            return self._group
        return self._find_parent_group()

    def _find_parent_group(self):
        return None

    def SetParentGroup(self, aGroup):
        if aGroup is not None and not hasattr(aGroup, "AddItem"):
            raise TypeError("in method 'EDA_ITEM_SetParentGroup', argument 2 of type 'EDA_GROUP *'")
        self._group = aGroup
        self._group_set = True

    def SetParent(self, aParent):
        if aParent is self:
            return
        self._parent = aParent

    def GetMsgPanelInfo(self, aFrame, aList):
        if aFrame is not None:
            raise TypeError("in method 'EDA_ITEM_GetMsgPanelInfo', argument 2 of type 'EDA_DRAW_FRAME *'")
        raise TypeError("in method 'EDA_ITEM_GetMsgPanelInfo', argument 3 of type 'std::vector< MSG_PANEL_ITEM,std::allocator< MSG_PANEL_ITEM > > &'")

    def Matches(self, aSearchData, aAuxData=None):
        return False

    def Replace(self, aSearchData, aAuxData=None):
        raise TypeError(f"invalid null reference in method 'EDA_ITEM_Replace', argument 2 of type 'EDA_SEARCH_DATA const &'")

    def ViewGetLOD(self, aLayer, aView):
        if aView is not None:
            raise TypeError(f"in method '{self._class_name}_ViewGetLOD', argument 3 of type 'KIGFX::VIEW const *'")
        return 0.0

    def Visit(self, inspector, testData, aScanTypes):
        if self._type in aScanTypes:
            if inspector(self, testData) == C.INSPECT_RESULT_QUIT:
                return C.INSPECT_RESULT_QUIT
        return C.INSPECT_RESULT_CONTINUE

    @staticmethod
    def Sort(aLeft, aRight):
        return False

    def _describe(self, provider, disambiguate, full, method):
        check_units_provider(provider, method)
        board = self._board
        identity = self.m_Uuid.AsString()
        if board is None or board._session is None or not identity:
            return "Undefined item description for " + self._class_name
        board._flush()
        answer = board._session.query("item.description", item=identity, units=UNITS_NAMES.get(provider.GetUserUnits(), 2), disambiguate=disambiguate, full=bool(full))
        return answer["text"]

    def GetItemDescription(self, aUnitsProvider, aFull):
        return self._describe(aUnitsProvider, False, aFull, "GetItemDescription")

    def DisambiguateItemDescription(self, aUnitsProvider, aFull):
        return self._describe(aUnitsProvider, True, aFull, "DisambiguateItemDescription")
