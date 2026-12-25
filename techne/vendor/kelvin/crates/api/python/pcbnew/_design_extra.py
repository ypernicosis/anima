from . import _constants as C
from ._geometry import VECTOR2I


def _wrong(method, position, kind):
    return TypeError(f"in method 'BOARD_DESIGN_SETTINGS_{method}', argument {position} of type '{kind}'")


def _pointer(type_name):
    from ._board_extra import pointer

    return pointer(type_name)


POINTER_ATTRIBUTES = {
    "m_DRCSeverities": "std::map< int,SEVERITY,std::less< int >,std::allocator< std::pair< int const,SEVERITY > > > *",
    "m_DefaultFPTextItems": "std::vector< TEXT_ITEM_INFO,std::allocator< TEXT_ITEM_INFO > > *",
    "m_DiffPairMeanderSettings": "PNS::MEANDER_SETTINGS *",
    "m_LineThickness": "int [LAYER_CLASS_COUNT]",
    "m_SingleTrackMeanderSettings": "PNS::MEANDER_SETTINGS *",
    "m_SkewMeanderSettings": "PNS::MEANDER_SETTINGS *",
    "m_TeardropParamsList": "TEARDROP_PARAMETERS_LIST *",
    "m_TextItalic": "bool [LAYER_CLASS_COUNT]",
    "m_TextThickness": "int [LAYER_CLASS_COUNT]",
    "m_TextUpright": "bool [LAYER_CLASS_COUNT]",
    "m_UserLayerNames": "std::map< std::string,wxString,std::less< std::string >,std::allocator< std::pair< std::string const,wxString > > > *",
    "m_ZoneLayerProperties": "std::map< PCB_LAYER_ID,ZONE_LAYER_PROPERTIES,std::less< PCB_LAYER_ID >,std::allocator< std::pair< PCB_LAYER_ID const,ZONE_LAYER_PROPERTIES > > > *",
}


def _pointer_attribute(name, type_name):
    def get(self):
        return _pointer(type_name)

    def put(self, value):
        raise _wrong(name, 2, type_name)

    return property(get, put)


class BDS_EXTRA:
    m_ZoneKeepExternalFillets = False

    @property
    def m_TextSize(self):
        return self.GetTextSize(C.F_SilkS)

    @m_TextSize.setter
    def m_TextSize(self, value):
        raise _wrong("m_TextSize", 2, "VECTOR2I [LAYER_CLASS_COUNT]")

    @property
    def m_DrcExclusions(self):
        from ._maps import STRINGSET

        if "_drc_exclusions" not in self.__dict__:
            self._drc_exclusions = STRINGSET()
            for serialized in (self._board._marker_state_of_project()[1] if getattr(self, "_board", None) is not None else ()):
                self._drc_exclusions.add(serialized)
        return self._drc_exclusions

    @m_DrcExclusions.setter
    def m_DrcExclusions(self, value):
        raise _wrong("m_DrcExclusions", 2, "std::set< wxString,std::less< wxString >,std::allocator< wxString > >")

    @property
    def m_DrcExclusionComments(self):
        from ._maps import MAP_STRING_STRING

        if "_drc_exclusion_comments" not in self.__dict__:
            self._drc_exclusion_comments = MAP_STRING_STRING()
            for serialized, comment in (self._board._marker_state_of_project()[2].items() if getattr(self, "_board", None) is not None else ()):
                self._drc_exclusion_comments[serialized] = comment
        return self._drc_exclusion_comments

    @m_DrcExclusionComments.setter
    def m_DrcExclusionComments(self, value):
        raise _wrong("m_DrcExclusionComments", 2, "std::map< wxString,wxString,std::less< wxString >,std::allocator< std::pair< wxString const,wxString > > >")

    def GetBiggestClearanceValue(self):
        board = self._board
        board._flush()
        return board._session.query("board.clearances")["biggest"]

    def GetDefaultZoneSettings(self):
        from ._zone_settings import ZONE_SETTINGS

        return self.__dict__.setdefault("_zone_settings", ZONE_SETTINGS())

    def SetDefaultZoneSettings(self, aSettings):
        from ._zone_settings import ZONE_SETTINGS

        if not isinstance(aSettings, ZONE_SETTINGS):
            raise _wrong("SetDefaultZoneSettings", 2, "ZONE_SETTINGS const &")
        self.__dict__["_zone_settings"] = aSettings

    def GetStackupDescriptor(self):
        return _pointer("BOARD_STACKUP *")

    def GetTeadropParamsList(self):
        return _pointer("TEARDROP_PARAMETERS_LIST *")

    def GetSeverity(self, aDRCErrorCode):
        if not isinstance(aDRCErrorCode, int):
            raise _wrong("GetSeverity", 2, "int")
        return _pointer("SEVERITY")

    def Ignore(self, aDRCErrorCode):
        if not isinstance(aDRCErrorCode, int):
            raise _wrong("Ignore", 2, "int")
        return False

    def SetAuxOrigin(self, aOrigin):
        if not isinstance(aOrigin, VECTOR2I):
            raise _wrong("SetAuxOrigin", 2, "VECTOR2I const &")
        object.__setattr__(self, "_aux_origin", VECTOR2I(aOrigin.x, aOrigin.y))

    def SetGridOrigin(self, aOrigin):
        if not isinstance(aOrigin, VECTOR2I):
            raise _wrong("SetGridOrigin", 2, "VECTOR2I const &")
        object.__setattr__(self, "_grid_origin", VECTOR2I(aOrigin.x, aOrigin.y))

    def SetBoardThickness(self, aThickness):
        if not isinstance(aThickness, int):
            raise _wrong("SetBoardThickness", 2, "int")
        self.m_BoardThickness = aThickness

    def SetCopperLayerCount(self, aNewLayerCount):
        if not isinstance(aNewLayerCount, int):
            raise _wrong("SetCopperLayerCount", 2, "int")
        self._board.SetCopperLayerCount(aNewLayerCount)

    def SetUserDefinedLayerCount(self, aNewLayerCount):
        if not isinstance(aNewLayerCount, int):
            raise _wrong("SetUserDefinedLayerCount", 2, "int")
        self._board.SetUserDefinedLayerCount(aNewLayerCount)

    def SetEnabledLayers(self, aMask):
        from ._lset import LSET

        if not isinstance(aMask, LSET):
            raise _wrong("SetEnabledLayers", 2, "LSET")
        self._board.SetEnabledLayers(aMask)

    def SetDefaultMasterPad(self):
        return None

    def CloneFrom(self, aOther):
        if not isinstance(aOther, type(self)):
            raise _wrong("CloneFrom", 2, "BOARD_DESIGN_SETTINGS const &")
        for name, value in aOther.__dict__.items():
            if name not in ("_board", "_original", "m_NetSettings"):
                object.__setattr__(self, name, value)

    def LoadFromFile(self, *aDirectory):
        import json
        import os

        board = getattr(self, "_board", None)
        session = getattr(board, "_session", None)
        if session is None:
            return False
        project = os.path.splitext(session.filename)[0] + ".kicad_pro"
        try:
            with open(project, encoding="utf-8") as handle:
                version = json.load(handle)["board"]["design_settings"]["meta"]["version"]
        except (OSError, ValueError, KeyError, TypeError):
            return False
        return isinstance(version, int)


for _name, _type in POINTER_ATTRIBUTES.items():
    setattr(BDS_EXTRA, _name, _pointer_attribute(_name, _type))
