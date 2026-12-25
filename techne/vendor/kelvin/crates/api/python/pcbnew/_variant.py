from ._maps import MAP_STRING_STRING


def _flag(setter):
    def convert(value):
        if not isinstance(value, bool):
            raise TypeError(f"in method 'FOOTPRINT_VARIANT_{setter}', argument 2 of type 'bool'")
        return value

    return convert


class FOOTPRINT_VARIANT:
    thisown = True

    def __init__(self, *arguments):
        if len(arguments) > 1:
            raise TypeError(f"new_FOOTPRINT_VARIANT expected at most 1 arguments, got {len(arguments)}")
        self._name = str(arguments[0]) if arguments else ""
        self._dnp = False
        self._exclude_from_bom = False
        self._exclude_from_pos_files = False
        self._fields = {}
        self._owner = None

    def _changed(self):
        if self._owner is not None:
            self._owner._variant_changed()

    def GetName(self):
        return self._name

    def SetName(self, aName):
        self._name = str(aName)
        self._changed()

    def GetDNP(self):
        return self._dnp

    def SetDNP(self, aDNP):
        self._dnp = _flag("SetDNP")(aDNP)
        self._changed()

    def GetExcludedFromBOM(self):
        return self._exclude_from_bom

    def SetExcludedFromBOM(self, aExclude):
        self._exclude_from_bom = _flag("SetExcludedFromBOM")(aExclude)
        self._changed()

    def GetExcludedFromPosFiles(self):
        return self._exclude_from_pos_files

    def SetExcludedFromPosFiles(self, aExclude):
        self._exclude_from_pos_files = _flag("SetExcludedFromPosFiles")(aExclude)
        self._changed()

    def GetFieldValue(self, aFieldName):
        return self._fields.get(str(aFieldName), "")

    def SetFieldValue(self, aFieldName, aValue):
        self._fields[str(aFieldName)] = str(aValue)
        self._changed()

    def HasFieldValue(self, aFieldName):
        return str(aFieldName) in self._fields

    def GetFields(self):
        return MAP_STRING_STRING._from_pairs(sorted(self._fields.items()))

    def _state(self):
        return (self._name, self._dnp, self._exclude_from_bom, self._exclude_from_pos_files, self._fields)

    def __eq__(self, other):
        return isinstance(other, FOOTPRINT_VARIANT) and self._state() == other._state()

    def __ne__(self, other):
        return not self == other

    __hash__ = None

    def __repr__(self):
        return f"<pcbnew.FOOTPRINT_VARIANT; proxy of <Swig Object of type 'FOOTPRINT_VARIANT *' at 0x{id(self):x}> >"
