from . import _constants as C
from ._geometry import VECTOR2I
from ._swig import _swig_int


def _wrong(method, position, kind):
    return TypeError(f"in method 'BOARD_{method}', argument {position} of type '{kind}'")


class BOARD_MORE:
    def GetContextualTextVars(self, aVars=None):
        raise _wrong("GetContextualTextVars", 2, "wxArrayString *")

    def RemoveAll(self, *aTypes):
        if aTypes:
            raise _wrong("RemoveAll", 2, "std::initializer_list< KICAD_T >")
        self._flush()
        for pool in (self._footprints(), self._tracks(), self._zones(), self._drawings(), self.Groups()):
            for item in list(pool):
                self.Remove(item)
        self._nets_removed = True
        self._cache.pop("nets", None)
        return None

    def DeleteAllFootprints(self):
        for footprint in list(self._footprints()):
            self.Remove(footprint)
        return None

    def DetachAllFootprints(self):
        footprints = list(self._footprints())
        for footprint in footprints:
            self.Remove(footprint)
            footprint._board = None
            footprint._parent = None
        return None

    def RemoveNative(self, aBoardItem, aRemoveMode=0):
        if not hasattr(aBoardItem, "_proto"):
            raise _wrong("RemoveNative", 2, "BOARD_ITEM *")
        self.Remove(aBoardItem)
        return None

    def AddNative(self, aBoardItem, aMode=0, *_):
        if not hasattr(aBoardItem, "_proto"):
            raise _wrong("AddNative", 2, "BOARD_ITEM *")
        self.Add(aBoardItem)
        return None

    def BulkRemoveStaleTeardrops(self, aCommit):
        raise _wrong("BulkRemoveStaleTeardrops", 2, "BOARD_COMMIT &")

    def FinalizeBulkAdd(self, aNewItems):
        raise _wrong("FinalizeBulkAdd", 2, "std::vector< BOARD_ITEM *,std::allocator< BOARD_ITEM * > > &")

    def FinalizeBulkRemove(self, aRemovedItems):
        raise _wrong("FinalizeBulkRemove", 2, "std::vector< BOARD_ITEM *,std::allocator< BOARD_ITEM * > > &")

    def OnItemsCompositeUpdate(self, aAddedItems, aRemovedItems, aChangedItems):
        raise _wrong("OnItemsCompositeUpdate", 2, "std::vector< BOARD_ITEM *,std::allocator< BOARD_ITEM * > > &")

    def SaveToHistory(self, aProjectPath, aFileData):
        raise _wrong("SaveToHistory", 3, "std::vector< HISTORY_FILE_DATA,std::allocator< HISTORY_FILE_DATA > > &")

    def SynchronizeComponentClasses(self, aNewSheetPaths):
        raise _wrong("SynchronizeComponentClasses", 2, "std::unordered_set< wxString > const &")

    def RunOnNestedEmbeddedFiles(self, aFunction):
        raise _wrong("RunOnNestedEmbeddedFiles", 2, "std::function< void (EMBEDDED_FILES *) > const &")

    def CacheTriangulation(self, aReporter=None, aZones=None):
        return None

    def RemoveUnusedNets(self, aCommit=None):
        return None

    def UpdateUserUnits(self, aItem, aView):
        if not hasattr(aItem, "_proto"):
            raise _wrong("UpdateUserUnits", 2, "BOARD_ITEM *")
        return None

    def SetProject(self, aProject, aReferenceOnly=False):
        from ._structs import SwigPyObject

        if not isinstance(aProject, SwigPyObject) and aProject is not None:
            raise _wrong("SetProject", 2, "PROJECT *")
        return None

    def SetEmbeddedFilesDelegate(self, aDelegate):
        return None

    def GetHistoryLifetimeToken(self):
        from ._board_extra import pointer

        return pointer("std::weak_ptr< void > *")

    def AddListener(self, aListener):
        if aListener is not None:
            raise _wrong("AddListener", 2, "BOARD_LISTENER *")
        return None

    def RemoveListener(self, aListener):
        if aListener is not None:
            raise _wrong("RemoveListener", 2, "BOARD_LISTENER *")
        return None

    def RemoveAllListeners(self):
        return None

    def Save(self, filename):
        from ._board import SaveBoard

        return SaveBoard(filename, self)

    def MapNets(self, aDestBoard):
        if not hasattr(aDestBoard, "FindNet"):
            raise _wrong("MapNets", 2, "BOARD *")
        for item in self.AllConnectedItems():
            name = item.GetNetname()
            net = aDestBoard.FindNet(name)
            if net is not None:
                item.SetNet(net)
        return None

    def AddArea(self, aNewZonesList, aNetcode, aLayer, aStartPointPosition, aHatch):
        from ._items import ZONE

        _swig_int(aNetcode, "BOARD_AddArea", 3)
        aLayer = _swig_int(aLayer, "BOARD_AddArea", 4, "PCB_LAYER_ID")
        if not isinstance(aStartPointPosition, VECTOR2I):
            raise _wrong("AddArea", 5, "VECTOR2I")
        aHatch = _swig_int(aHatch, "BOARD_AddArea", 6, "ZONE_BORDER_DISPLAY_STYLE")
        zone = ZONE(self)
        zone._start_area(aLayer, aStartPointPosition, aHatch)
        self.Add(zone)
        return zone

    def ConvertBrdLayerToPolygonalContours(self, aLayer, aOutlines, aRenderSettings=None):
        from ._shape import SHAPE_POLY_SET
        from ._shape_json import polygons_to_outlines

        if not isinstance(aOutlines, SHAPE_POLY_SET):
            raise _wrong("ConvertBrdLayerToPolygonalContours", 3, "SHAPE_POLY_SET &")
        aLayer = _swig_int(aLayer, "BOARD_ConvertBrdLayerToPolygonalContours", 2, "PCB_LAYER_ID")
        self._flush()
        answer = self._session.query("board.layer_contours", layer=aLayer, max_error=self.GetDesignSettings().m_MaxError)
        aOutlines._outlines.extend(polygons_to_outlines(answer["polygons"]))
        return None
