import re

from ._color import COLOR4D
from ._maps import STRINGSET, netclasses_map

DEFAULT = "Default"
DEFAULT_DESCRIPTION = "This is the default net class."
INT_MAX = 2147483647


def _project_declares_default(board):
    import json
    import os

    project = os.path.splitext(board._session.filename)[0] + ".kicad_pro"
    try:
        with open(project, encoding="utf-8") as handle:
            classes = json.load(handle)["net_settings"]["classes"]
    except (OSError, ValueError, KeyError, TypeError):
        return False
    return any(isinstance(entry, dict) and entry.get("name") == DEFAULT for entry in classes)

PARAMS = (
    ("Clearance", "clearance"),
    ("TrackWidth", "track_width"),
    ("ViaDiameter", "via_diameter"),
    ("ViaDrill", "via_drill"),
    ("uViaDiameter", "uvia_diameter"),
    ("uViaDrill", "uvia_drill"),
    ("DiffPairWidth", "diff_pair_width"),
    ("DiffPairGap", "diff_pair_gap"),
    ("DiffPairViaGap", "diff_pair_via_gap"),
    ("WireWidth", "wire_width"),
    ("BusWidth", "bus_width"),
    ("LineStyle", "line_style"),
)
DEFAULT_VALUES = {
    "clearance": 200000,
    "via_drill": 300000,
    "uvia_drill": 100000,
    "track_width": 200000,
    "via_diameter": 600000,
    "uvia_diameter": 300000,
    "diff_pair_width": 200000,
    "diff_pair_gap": 250000,
    "diff_pair_via_gap": 250000,
    "wire_width": 1524,
    "bus_width": 3048,
    "line_style": 0,
}
OPTIONAL_KEYS = tuple(key for _, key in PARAMS) + ("pcb_color", "schematic_color", "tuning_profile")


def _text(value, method, position):
    if isinstance(value, bool) or not isinstance(value, (str, int)):
        raise TypeError(f"in method '{method}', argument {position} of type 'wxString const &'")
    return str(value)


def _number(value, method, position):
    if not isinstance(value, int):
        raise TypeError(f"in method '{method}', argument {position} of type 'int'")
    return int(value)


def _color(value, method, position):
    if not isinstance(value, COLOR4D):
        raise TypeError(f"in method '{method}', argument {position} of type 'KIGFX::COLOR4D const &'")
    return COLOR4D(value.r, value.g, value.b, value.a)


def _unspecified():
    return COLOR4D(0.0, 0.0, 0.0, 0.0)


def _pointer(type_name):
    from ._board_extra import pointer

    return pointer(type_name)


def _unspecified_color(color):
    return color.r == 0.0 and color.g == 0.0 and color.b == 0.0 and color.a == 0.0


class NETCLASS:
    Default = DEFAULT

    def __init__(self, *arguments):
        if not arguments or len(arguments) > 2 or (len(arguments) == 2 and not isinstance(arguments[1], bool)):
            raise TypeError("Wrong number or type of arguments for overloaded function 'new_NETCLASS'.")
        name = _text(arguments[0], "new_NETCLASS", 1)
        self._board = None
        self._name = ""
        self._is_default = False
        self._constituents = None
        self._constituent_names = None
        self._description = ""
        self._priority = -1
        self._tuning_profile = ""
        self._pcb_color = _unspecified()
        self._schematic_color = _unspecified()
        self._values = {key: None for _, key in PARAMS}
        self._parents = {}
        self.SetName(name)
        if len(arguments) == 1 or arguments[1]:
            self._values.update(DEFAULT_VALUES)
        self.ResetParents()

    @classmethod
    def _from_detail(cls, detail, board):
        net_class = cls(detail["name"], False)
        net_class._board = board
        net_class._assign(detail)
        return net_class

    def _assign(self, detail):
        self._name = detail["name"]
        self._is_default = self._name == DEFAULT
        self._priority = detail["priority"]
        self._pcb_color = COLOR4D(*detail["pcb_color"])
        self._schematic_color = COLOR4D(*detail["schematic_color"])
        self._tuning_profile = detail["tuning_profile"]
        for _, key in PARAMS:
            self._values[key] = detail["params"][key]["value"]
            self._parents[key] = detail["params"][key]["parent"]
        for key in ("pcb_color", "schematic_color"):
            self._parents[key] = detail["name"]
        self._parents["tuning_profile"] = detail["tuning_profile_parent"]
        names = detail["constituents"]
        self._constituents = None
        self._constituent_names = None if names == [self._name] else list(names)

    def _detail(self):
        return {
            "name": self._name,
            "priority": self._priority,
            "constituents": self._members(),
            "params": {key: {"value": self._values[key], "parent": self._parent_name(key)} for _, key in PARAMS},
            "pcb_color": [self._pcb_color.r, self._pcb_color.g, self._pcb_color.b, self._pcb_color.a],
            "schematic_color": [self._schematic_color.r, self._schematic_color.g, self._schematic_color.b, self._schematic_color.a],
            "tuning_profile": self._tuning_profile,
            "tuning_profile_parent": self._parent_name("tuning_profile"),
        }

    def _members(self):
        if self._constituents is not None:
            return [member._name for member in self._constituents]
        if self._constituent_names is not None:
            return list(self._constituent_names)
        return [self._name]

    def _member_objects(self):
        if self._constituents is not None:
            return list(self._constituents)
        if self._constituent_names is not None:
            return [self._lookup(name) for name in self._constituent_names]
        return [self]

    def _lookup(self, name):
        if name == self._name:
            return self
        if self._board is not None:
            found = self._board.GetDesignSettings().m_NetSettings._by_name(name)
            if found is not None:
                return found
        return NETCLASS(name, False)

    def _parent_name(self, key):
        parent = self._parents.get(key)
        if parent is None:
            return ""
        return parent if isinstance(parent, str) else parent._name

    def _parent(self, key):
        parent = self._parents.get(key)
        if isinstance(parent, str):
            return self._lookup(parent)
        return parent

    def ResetParents(self):
        for key in OPTIONAL_KEYS:
            self._parents[key] = self

    def ResetParameters(self):
        self._pcb_color = _unspecified()
        self._schematic_color = _unspecified()
        for _, key in PARAMS:
            self._values[key] = None
        self.ResetParents()

    def GetClass(self):
        return "NETCLASS"

    def IsDefault(self):
        return self._is_default

    def SetName(self, aName):
        self._name = _text(aName, "NETCLASS_SetName", 2)
        if self._name == DEFAULT:
            self._is_default = True

    def GetName(self):
        members = self._members()
        if len(members) == 1:
            return self._name
        return ",".join(members)

    def GetHumanReadableName(self):
        members = self._members()
        if len(members) == 1:
            return self._name
        if len(members) == 2:
            return f"{members[0]} and {members[1]}"
        if len(members) == 3:
            return f"{members[0]}, {members[1]} and {members[2]}"
        return f"{members[0]}, {members[1]} and {len(members) - 2} more"

    def GetDescription(self):
        return self._description

    def SetDescription(self, aDesc):
        self._description = _text(aDesc, "NETCLASS_SetDescription", 2)

    def GetPriority(self):
        return self._priority

    def SetPriority(self, aPriority):
        self._priority = _number(aPriority, "NETCLASS_SetPriority", 2)

    def GetTuningProfile(self):
        return self._tuning_profile

    def SetTuningProfile(self, aTuningProfile):
        self._tuning_profile = _text(aTuningProfile, "NETCLASS_SetTuningProfile", 2)

    def HasTuningProfile(self):
        return bool(self._tuning_profile)

    def SetTuningProfileParent(self, parent):
        self._set_parent("tuning_profile", parent, "SetTuningProfileParent")

    def GetTuningProfileParent(self):
        return self._parent("tuning_profile")

    def HasPcbColor(self):
        return False if self._is_default else not _unspecified_color(self._pcb_color)

    def GetPcbColor(self, aIsForSave=False):
        if aIsForSave or not self._is_default:
            return COLOR4D(self._pcb_color.r, self._pcb_color.g, self._pcb_color.b, self._pcb_color.a)
        return _unspecified()

    def SetPcbColor(self, aColor):
        self._pcb_color = _color(aColor, "NETCLASS_SetPcbColor", 2)

    def SetPcbColorParent(self, parent):
        self._set_parent("pcb_color", parent, "SetPcbColorParent")

    def GetPcbColorParent(self):
        return self._parent("pcb_color")

    def GetSchematicColor(self, aIsForSave=False):
        if aIsForSave or not self._is_default:
            return COLOR4D(self._schematic_color.r, self._schematic_color.g, self._schematic_color.b, self._schematic_color.a)
        return _unspecified()

    def SetSchematicColor(self, aColor):
        self._schematic_color = _color(aColor, "NETCLASS_SetSchematicColor", 2)

    def SetSchematicColorParent(self, parent):
        self._set_parent("schematic_color", parent, "SetSchematicColorParent")

    def GetSchematicColorParent(self):
        return self._parent("schematic_color")

    def _set_parent(self, key, parent, method):
        if parent is not None and not isinstance(parent, NETCLASS):
            raise TypeError(f"in method 'NETCLASS_{method}', argument 2 of type 'NETCLASS *'")
        self._parents[key] = parent

    def GetConstituentNetclasses(self):
        return _pointer("std::vector< NETCLASS *,std::allocator< NETCLASS * > > const *")

    def GetConstituentOwners(self):
        return _pointer("std::vector< std::shared_ptr< NETCLASS >,std::allocator< std::shared_ptr< NETCLASS > > > const *")

    def SetConstituentNetclasses(self, constituents):
        raise TypeError("in method 'NETCLASS_SetConstituentNetclasses', argument 2 of type 'std::vector< NETCLASS *,std::allocator< NETCLASS * > > &&'")

    def SetConstituentOwners(self, aConstituents):
        raise TypeError("in method 'NETCLASS_SetConstituentOwners', argument 2 of type 'std::vector< std::shared_ptr< NETCLASS >,std::allocator< std::shared_ptr< NETCLASS > > > &&'")

    def ContainsNetclassWithName(self, netclass):
        pattern = _text(netclass, "NETCLASS_ContainsNetclassWithName", 2)
        expression = re.compile("".join(".*" if char == "*" else "." if char == "?" else re.escape(char) for char in pattern), re.DOTALL)
        return any(expression.fullmatch(member) for member in self._members())

    def Serialize(self, *_arguments):
        raise TypeError("in method 'NETCLASS_Serialize', argument 2 of type 'google::protobuf::Any &'")

    def Deserialize(self, *_arguments):
        raise TypeError("in method 'NETCLASS_Deserialize', argument 2 of type 'google::protobuf::Any const &'")

    def _members_equal(self, other):
        return isinstance(other, NETCLASS) and self._members() == other._members()


def _accessors(method, key):
    def has(self):
        return self._values[key] is not None

    def get(self):
        value = self._values[key]
        if value is None:
            return 0 if key == "line_style" else -1
        return value

    def get_optional(self):
        return self._values[key]

    def set_value(self, aValue):
        self._values[key] = _number(aValue, f"NETCLASS_Set{method}", 2)

    def set_parent(self, parent):
        self._set_parent(key, parent, f"Set{method}Parent")

    def get_parent(self):
        return self._parent(key)

    return has, get, get_optional, set_value, set_parent, get_parent


for _method, _key in PARAMS:
    _has, _get, _optional, _set, _set_parent, _get_parent = _accessors(_method, _key)
    setattr(NETCLASS, "Has" + _method, _has)
    setattr(NETCLASS, "Get" + _method, _get)
    setattr(NETCLASS, "Get" + _method + "Opt", _optional)
    setattr(NETCLASS, "Set" + _method, _set)
    setattr(NETCLASS, "Set" + _method + "Parent", _set_parent)
    setattr(NETCLASS, "Get" + _method + "Parent", _get_parent)


def _name_of(value):
    return str(value)


class NET_SETTINGS:
    def __init__(self, *arguments):
        if arguments and not hasattr(arguments[0], "GetDesignSettings"):
            raise TypeError("Wrong number or type of arguments for overloaded function 'new_NET_SETTINGS'.")
        self._board = arguments[0] if arguments else None
        self._loaded = False
        self._default = None
        self._classes = {}
        self._implicit = {}
        self._patterns = []
        self._labels = {}
        self._colors = {}
        self._effective = {}
        self._composite = {}
        self._composite_net = {}
        self._pending = set()
        self._fetched = {}
        self._dirty = False

    def _load(self):
        if self._loaded:
            return
        self._loaded = True
        board = self._board
        if board is None or board._session is None:
            self._default = NETCLASS(DEFAULT)
            self._default._priority = INT_MAX
            self._default._description = DEFAULT_DESCRIPTION
            return
        dump = board._session.query("net_settings.dump")
        self._default = NETCLASS._from_detail(dump["default"], board)
        if not _project_declares_default(board):
            self._default._description = DEFAULT_DESCRIPTION
        self._classes = {detail["name"]: NETCLASS._from_detail(detail, board) for detail in dump["classes"]}
        self._patterns = [[pattern, name] for pattern, name in dump["patterns"]]
        self._labels = {net: set(names) for net, names in dump["labels"].items()}
        self._pending = {name for name in board._nets() if name}

    def _by_name(self, name):
        self._load()
        if name == DEFAULT:
            return self._default
        return self._classes.get(name) or self._implicit.get(name)

    def _state(self):
        return {
            "default": self._default._detail(),
            "classes": [net_class._detail() for net_class in self._classes.values()],
            "patterns": self._patterns,
            "labels": {net: sorted(names) for net, names in self._labels.items()},
        }

    def _touch(self):
        self._dirty = True

    def SetDefaultNetclass(self, netclass):
        self._load()
        if not isinstance(netclass, NETCLASS):
            raise TypeError("in method 'NET_SETTINGS_SetDefaultNetclass', argument 2 of type 'std::shared_ptr< NETCLASS >'")
        netclass._board = self._board
        self._default = netclass
        self._touch()

    def GetDefaultNetclass(self):
        self._load()
        return self._default

    def HasNetclass(self, netclassName):
        self._load()
        return _text(netclassName, "NET_SETTINGS_HasNetclass", 2) in self._classes

    def SetNetclass(self, netclassName, netclass):
        self._load()
        name = _text(netclassName, "NET_SETTINGS_SetNetclass", 2)
        if not isinstance(netclass, NETCLASS):
            raise TypeError("in method 'NET_SETTINGS_SetNetclass', argument 3 of type 'std::shared_ptr< NETCLASS > &'")
        netclass._board = self._board
        self._classes[name] = netclass
        self._touch()

    def SetNetclasses(self, netclasses):
        self._load()
        if not isinstance(netclasses, netclasses_map):
            raise TypeError("in method 'NET_SETTINGS_SetNetclasses', argument 2 of type 'std::map< wxString,std::shared_ptr< NETCLASS >,std::less< wxString >,std::allocator< std::pair< wxString const,std::shared_ptr< NETCLASS > > > > const &'")
        self._classes = {_name_of(key): value for key, value in netclasses.items()}
        self.ClearAllCaches()

    def GetNetclasses(self):
        self._load()
        return netclasses_map._from_pairs(sorted(self._classes.items(), key=lambda pair: pair[0]))

    def _resolve_pending(self):
        for name in sorted(self._pending):
            self._resolve(name)

    def GetCompositeNetclasses(self):
        self._load()
        self._resolve_pending()
        return netclasses_map._from_pairs(sorted(self._composite.items(), key=lambda pair: pair[0]))

    def ClearNetclasses(self):
        self._load()
        self._classes = {}
        self._implicit = {}
        self.ClearAllCaches()

    def GetNetclassLabelAssignments(self):
        return _pointer("std::map< wxString,std::set< wxString,std::less< wxString >,std::allocator< wxString > >,std::less< wxString >,std::allocator< std::pair< wxString const,std::set< wxString,std::less< wxString >,std::allocator< wxString > > > > > const *")

    def ClearNetclassLabelAssignments(self):
        self._load()
        self._labels = {}
        self._touch()

    def ClearNetclassLabelAssignment(self, netName):
        self._load()
        self._labels.pop(_text(netName, "NET_SETTINGS_ClearNetclassLabelAssignment", 2), None)
        self._touch()

    def _names_of(self, netclasses, method):
        if not isinstance(netclasses, STRINGSET):
            raise TypeError(f"in method 'NET_SETTINGS_{method}', argument 3 of type 'std::set< wxString,std::less< wxString >,std::allocator< wxString > > const &'")
        return {str(item) for item in netclasses}

    def SetNetclassLabelAssignment(self, netName, netclasses):
        self._load()
        name = _text(netName, "NET_SETTINGS_SetNetclassLabelAssignment", 2)
        self._labels[name] = self._names_of(netclasses, "SetNetclassLabelAssignment")
        self._touch()

    def AppendNetclassLabelAssignment(self, netName, netclasses):
        self._load()
        name = _text(netName, "NET_SETTINGS_AppendNetclassLabelAssignment", 2)
        self._labels.setdefault(name, set()).update(self._names_of(netclasses, "AppendNetclassLabelAssignment"))
        self._touch()

    def HasNetclassLabelAssignment(self, netName):
        self._load()
        return _text(netName, "NET_SETTINGS_HasNetclassLabelAssignment", 2) in self._labels

    def SetNetclassPatternAssignment(self, pattern, netclass):
        self._load()
        pattern = _text(pattern, "NET_SETTINGS_SetNetclassPatternAssignment", 2)
        netclass = _text(netclass, "NET_SETTINGS_SetNetclassPatternAssignment", 3)
        answer = self._board._session.query("net_settings.bus_members", pattern=pattern) if self._board is not None and self._board._session is not None else {"members": [pattern]}
        for member in answer["members"]:
            if [member, netclass] not in self._patterns:
                self._patterns.append([member, netclass])
        self.ClearAllCaches()

    def SetNetclassPatternAssignments(self, netclassPatterns):
        raise TypeError("in method 'NET_SETTINGS_SetNetclassPatternAssignments', argument 2 of type 'std::vector< std::pair< std::unique_ptr< EDA_COMBINED_MATCHER >,wxString >,std::allocator< std::pair< std::unique_ptr< EDA_COMBINED_MATCHER >,wxString > > > &&'")

    def GetNetclassPatternAssignments(self):
        return _pointer("std::vector< std::pair< std::unique_ptr< EDA_COMBINED_MATCHER >,wxString >,std::allocator< std::pair< std::unique_ptr< EDA_COMBINED_MATCHER >,wxString > > > *")

    def ClearNetclassPatternAssignments(self):
        self._load()
        self._patterns = []
        self._touch()

    def ClearCacheForNet(self, netName):
        self._load()
        name = _text(netName, "NET_SETTINGS_ClearCacheForNet", 2)
        found = self._effective.pop(name, None)
        if found is not None:
            self._composite.pop(found.GetName(), None)
        self._pending.discard(name)
        self._fetched.pop(name, None)

    def ClearAllCaches(self):
        self._load()
        self._effective = {}
        self._composite = {}
        self._pending = set()
        self._fetched = {}
        self._touch()

    def SetNetColorAssignment(self, netName, color):
        self._load()
        self._colors[_text(netName, "NET_SETTINGS_SetNetColorAssignment", 2)] = _color(color, "NET_SETTINGS_SetNetColorAssignment", 3)

    def GetNetColorAssignments(self):
        return _pointer("std::map< wxString,KIGFX::COLOR4D,std::less< wxString >,std::allocator< std::pair< wxString const,KIGFX::COLOR4D > > > const *")

    def ClearNetColorAssignments(self):
        self._load()
        self._colors = {}

    def RenameNetPathPrefix(self, aOldPrefix, aNewPrefix):
        self._load()
        old = _text(aOldPrefix, "NET_SETTINGS_RenameNetPathPrefix", 2)
        new = _text(aNewPrefix, "NET_SETTINGS_RenameNetPathPrefix", 3)
        if not old or old == new:
            return False
        changed = False
        for entry in self._patterns:
            if entry[0].startswith(old):
                entry[0] = new + entry[0][len(old):]
                changed = True
        colors = {}
        for net, color in self._colors.items():
            if net.startswith(old):
                colors[new + net[len(old):]] = color
                changed = True
            else:
                colors[net] = color
        if changed:
            self._colors = colors
            self.ClearAllCaches()
        return changed

    def HasEffectiveNetClass(self, aNetName):
        self._load()
        name = _text(aNetName, "NET_SETTINGS_HasEffectiveNetClass", 2)
        return name in self._effective or name in self._pending

    def GetCachedEffectiveNetClass(self, aNetName):
        self._load()
        name = _text(aNetName, "NET_SETTINGS_GetCachedEffectiveNetClass", 2)
        if name in self._effective or name in self._pending:
            return self._resolve(name)
        raise RuntimeError("map::at")

    def GetEffectiveNetClass(self, aNetName):
        self._load()
        name = _text(aNetName, "NET_SETTINGS_GetEffectiveNetClass", 2)
        if not name:
            return self._default
        return self._resolve(name)

    def _resolve(self, name):
        found = self._effective.get(name)
        if found is not None:
            return found
        detail = self._fetched.pop(name, None)
        if detail is None:
            detail = self._compute(name)
        found = self._build(detail)
        self._effective[name] = found
        self._pending.discard(name)
        if len(detail["constituents"]) > 1:
            self._composite[found.GetName()] = found
            self._composite_net[found.GetName()] = name
        return found

    def _compute(self, name):
        board = self._board
        if board is None or board._session is None:
            return self._default._detail()
        if self._pending and not self._dirty and name in self._pending:
            names = sorted(self._pending)
            self._fetched = board._session.query("net_settings.effective_all", nets=names)["classes"]
            return self._fetched.pop(name)
        return board._session.query("net_settings.effective", net=name, state=self._state())

    def _build(self, detail):
        members = detail["constituents"]
        if len(members) == 1:
            found = self._by_name(members[0])
            if found is not None:
                return found
            net_class = NETCLASS._from_detail(detail, self._board)
            self._implicit[members[0]] = net_class
            return net_class
        return NETCLASS._from_detail(detail, self._board)

    def RecomputeEffectiveNetclasses(self):
        self._load()
        board = self._board
        if board is None or board._session is None:
            return None
        self._resolve_pending()
        for composite_name, net_class in self._composite.items():
            net_class._assign(self._compute(self._composite_net[composite_name]))
        return None

    def GetNetClassByName(self, aNetName):
        self._load()
        name = _text(aNetName, "NET_SETTINGS_GetNetClassByName", 2)
        return self._classes.get(name, self._default)

    @staticmethod
    def ParseBusVector(aBus, aName, aMemberList):
        raise TypeError("in method 'NET_SETTINGS_ParseBusVector', argument 2 of type 'wxString const &'")

    @staticmethod
    def ParseBusGroup(aGroup, aName, aMemberList):
        raise TypeError("in method 'NET_SETTINGS_ParseBusGroup', argument 2 of type 'wxString const &'")

    @staticmethod
    def ForEachBusMember(aBusPattern, aFunction):
        raise TypeError("in method 'NET_SETTINGS_ForEachBusMember', argument 2 of type 'std::function< void (wxString const &) > const &'")
