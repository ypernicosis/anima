import functools
import os
import re

from . import _constants as C
from ._gal import GAL_SET
from ._layers import layer_to_proto
from ._kiid import KIID
from ._structs import SwigPyObject as _SwigPyObject
from ._swig import _swig_int
from ._textvars import board_resolve, footprint_resolve

DEFAULT_VARIANT = "< Default >"
PROJECT_VISIBLE_ITEMS = (261, 267, 269, 272, 273, 276, 277, 278, 279, 280, 284, 285, 291, 293, 294, 297, 298, 300, 301, 302, 305, 306)
INITIAL_TIME_STAMP = 2
_PROJECT_VISIBLE_ITEMS = {}
_PROJECT_VISIBLE_LAYERS = {}


class SwigPyObject(_SwigPyObject):
    __slots__ = ("value",)

    def __init__(self, type_name, value=None):
        super().__init__(type_name)
        self.value = value


def pointer(type_name, value=None):
    return SwigPyObject(type_name, value)


def wx_text(value):
    return value.decode("utf-8") if isinstance(value, bytes) else str(value)


NIL_UUID = "00000000-0000-0000-0000-000000000000"


def unwrap_item(item):
    return getattr(item, "_target", item)


def _view_names():
    from . import _items

    return {name for name in dir(_items.BOARD_ITEM) if not name.startswith("_")} | {"m_Uuid", "thisown"}


def _view_attribute(self, name):
    target = object.__getattribute__(self, "_target")
    if name in ("GetClass", "PyGetClass") and getattr(target, "_duplicated_field", False):
        return lambda: "PCB_TEXT"
    if name in _view_names():
        return getattr(target, name)
    raise AttributeError(f"'BOARD_ITEM' object has no attribute '{name}'")


BOARD_ITEM_VIEW = type(
    "BOARD_ITEM",
    (),
    {
        "__slots__": ("_target",),
        "__getattr__": _view_attribute,
        "__repr__": lambda self: f"<pcbnew.BOARD_ITEM; proxy of <Swig Object of type 'BOARD_ITEM *' at 0x{id(self._target):x}> >",
        "__eq__": lambda self, other: unwrap_item(other) is self._target,
        "__hash__": lambda self: id(self._target),
    },
)


def board_item_view(item):
    if isinstance(item, BOARD_ITEM_VIEW):
        return item
    view = BOARD_ITEM_VIEW()
    view._target = item
    return view


_DIGITS = frozenset("0123456789")


def _str_num_cmp(first, second):
    i = j = 0
    while i < len(first) and j < len(second):
        c1, c2 = first[i], second[j]
        if c1 in _DIGITS and c2 in _DIGITS:
            nb1 = nb2 = 0
            while True:
                nb1 = nb1 * 10 + int(first[i])
                i += 1
                if i >= len(first) or first[i] not in _DIGITS:
                    break
            while True:
                nb2 = nb2 * 10 + int(second[j])
                j += 1
                if j >= len(second) or second[j] not in _DIGITS:
                    break
            if nb1 != nb2:
                return -1 if nb1 < nb2 else 1
            c1 = first[i] if i < len(first) else "\0"
            c2 = second[j] if j < len(second) else "\0"
        if c1 != c2:
            return -1 if c1 < c2 else 1
        i += i < len(first)
        j += j < len(second)
    if i == len(first) and j != len(second):
        return -1
    return 1 if i != len(first) and j == len(second) else 0


def _sort_variant_names(first, second):
    if (first == DEFAULT_VARIANT) != (second == DEFAULT_VARIANT):
        return -1 if first == DEFAULT_VARIANT else 1
    return _str_num_cmp(first, second)


def _find_name(names, wanted):
    folded = wanted.lower()
    return next((name for name in names if name.lower() == folded), "")


def _check(value, kind, method, position, type_name):
    if not isinstance(value, kind):
        raise TypeError(f"in method 'BOARD_{method}', argument {position} of type '{type_name}'")
    return value


def _kiid_text(value, method):
    if not isinstance(value, KIID):
        raise TypeError(f"in method 'BOARD_{method}', argument 2 of type 'KIID const &'")
    return value.AsString()


def _item_text(item, method):
    if not hasattr(item, "m_Uuid") or not hasattr(item, "GetClass"):
        raise TypeError(f"in method 'BOARD_{method}', argument 2 of type 'BOARD_ITEM const *'")
    return item.m_Uuid.AsString()


def convert_references(source, replace_token):
    out = []
    length = len(source)
    index = 0
    while index < length:
        character = source[index]
        if character == "\\" and index + 2 < length and source[index + 2] == "{" and source[index + 1] in "$@":
            out.append(source[index : index + 3])
            index += 3
            depth = 1
            while index < length and depth > 0:
                if source[index] == "{":
                    depth += 1
                elif source[index] == "}":
                    depth -= 1
                out.append(source[index])
                index += 1
            continue
        if character == "$" and index + 1 < length and source[index + 1] == "{":
            token = []
            index += 2
            while index < length and source[index] != "}":
                token.append(source[index])
                index += 1
            out.append("${" + replace_token("".join(token)) + "}")
            index += 1
            continue
        out.append(character)
        index += 1
    return "".join(out)


def _contours(zone):
    return [[(node.point.x_nm, node.point.y_nm) for node in chain.nodes] for polygon in zone._proto.outline.polygons for chain in [polygon.outline, *polygon.holes]]


def _on_segment(point, start, end):
    cross = (end[0] - start[0]) * (point[1] - start[1]) - (end[1] - start[1]) * (point[0] - start[0])
    if cross != 0:
        return False
    return min(start[0], end[0]) <= point[0] <= max(start[0], end[0]) and min(start[1], end[1]) <= point[1] <= max(start[1], end[1])


def _inside(point, contour):
    inside = False
    previous = contour[-1]
    for current in contour:
        if _on_segment(point, previous, current):
            return True
        if (current[1] > point[1]) != (previous[1] > point[1]):
            crossing = (previous[0] - current[0]) * (point[1] - current[1]) / (previous[1] - current[1]) + current[0]
            if point[0] < crossing:
                inside = not inside
        previous = current
    return inside


def _contains(zone, point):
    for polygon in zone._proto.outline.polygons:
        outline = [(node.point.x_nm, node.point.y_nm) for node in polygon.outline.nodes]
        holes = [[(node.point.x_nm, node.point.y_nm) for node in hole.nodes] for hole in polygon.holes]
        if outline and _inside(point, outline) and not any(hole and _inside(point, hole) and not any(_on_segment(point, hole[index - 1], hole[index]) for index in range(len(hole))) for hole in holes):
            return True
    return False


def _segments_touch(first, second):
    from ._seg import SEG
    from ._geometry import VECTOR2I

    return SEG(VECTOR2I(*first[0]), VECTOR2I(*first[1])).Collide(SEG(VECTOR2I(*second[0]), VECTOR2I(*second[1])), 0)


def zones_intersect(first, second):
    if not set(first.GetLayerSet().Seq()) & set(second.GetLayerSet().Seq()):
        return False
    one, two = _contours(first), _contours(second)
    boxes = []
    for contours in (one, two):
        points = [point for contour in contours for point in contour]
        if not points:
            return False
        boxes.append((min(p[0] for p in points), min(p[1] for p in points), max(p[0] for p in points), max(p[1] for p in points)))
    if boxes[0][0] > boxes[1][2] or boxes[1][0] > boxes[0][2] or boxes[0][1] > boxes[1][3] or boxes[1][1] > boxes[0][3]:
        return False
    edges = [[(contour[index - 1], contour[index]) for index in range(len(contour))] for contour in (*one, *two)]
    first_edges = [edge for contour in edges[: len(one)] for edge in contour]
    second_edges = [edge for contour in edges[len(one) :] for edge in contour]
    if any(_segments_touch(a, b) for a in first_edges for b in second_edges):
        return True
    if any(_contains(first, point) for contour in two for point in contour):
        return True
    return any(_contains(second, point) for contour in one for point in contour)


class BOARD_EXTRA:
    def _variant_state(self):
        state = self.__dict__.get("_variants")
        if state is None:
            state = self.__dict__["_variants"] = {"names": [], "descriptions": {}, "current": ""}
            if self._session is not None:
                answer = self._session.query("board.variants")
                state["names"] = [variant["name"] for variant in answer["variants"]]
                state["descriptions"] = {variant["name"]: variant["description"] for variant in answer["variants"] if variant["description"]}
                state["current"] = answer["current"]
        return state

    def _variant_list(self):
        state = self._variant_state()
        return [{"name": name, "description": state["descriptions"].get(name, "")} for name in state["names"]], state["current"]

    def GetVariantNames(self):
        return pointer("std::vector< wxString,std::allocator< wxString > > *", self._variant_state()["names"])

    def SetVariantNames(self, aNames):
        if not isinstance(aNames, SwigPyObject) or not isinstance(aNames.value, list):
            raise TypeError("in method 'BOARD_SetVariantNames', argument 2 of type 'std::vector< wxString,std::allocator< wxString > > const &'")
        self._variant_state()["names"] = list(aNames.value)

    def GetCurrentVariant(self):
        return self._variant_state()["current"]

    def SetCurrentVariant(self, aVariant):
        state = self._variant_state()
        name = wx_text(aVariant)
        if not name or name.lower() == DEFAULT_VARIANT.lower():
            state["current"] = ""
            return
        state["current"] = _find_name(state["names"], name)

    def HasVariant(self, aVariantName):
        return bool(_find_name(self._variant_state()["names"], wx_text(aVariantName)))

    def GetVariantDescription(self, aVariantName):
        state = self._variant_state()
        name = wx_text(aVariantName)
        if not name or name.lower() == DEFAULT_VARIANT.lower():
            return ""
        return state["descriptions"].get(_find_name(state["names"], name), "")

    def GetVariantNamesForUI(self):
        return sorted([DEFAULT_VARIANT] + self._variant_state()["names"], key=functools.cmp_to_key(_sort_variant_names))

    def AddVariant(self, aVariantName):
        state = self._variant_state()
        name = wx_text(aVariantName)
        if not name or name.lower() == DEFAULT_VARIANT.lower() or self.HasVariant(name):
            return
        state["names"].append(name)

    def SetVariantDescription(self, aVariantName, aDescription):
        state = self._variant_state()
        name = wx_text(aVariantName)
        if not name or name.lower() == DEFAULT_VARIANT.lower():
            return
        actual = _find_name(state["names"], name)
        if not actual:
            return
        description = wx_text(aDescription)
        if description:
            state["descriptions"][actual] = description
        else:
            state["descriptions"].pop(actual, None)

    def DeleteVariant(self, aVariantName):
        state = self._variant_state()
        name = wx_text(aVariantName)
        if not name or name.lower() == DEFAULT_VARIANT.lower():
            return
        actual = _find_name(state["names"], name)
        if not actual:
            return
        state["names"].remove(actual)
        state["descriptions"].pop(actual, None)
        if state["current"].lower() == name.lower():
            state["current"] = ""

    def RenameVariant(self, aOldName, aNewName):
        state = self._variant_state()
        old, new = wx_text(aOldName), wx_text(aNewName)
        if not new or new.lower() == DEFAULT_VARIANT.lower():
            return
        actual = _find_name(state["names"], old)
        if not actual:
            return
        existing = _find_name(state["names"], new)
        if existing and existing.lower() != actual.lower():
            return
        if actual == new:
            return
        state["names"][state["names"].index(actual)] = new
        description = state["descriptions"].pop(actual, None)
        if description:
            state["descriptions"][new] = description
        if state["current"].lower() == old.lower():
            state["current"] = new

    def CopyVariant(self, aOldName, aNewName, aNewDescription=""):
        state = self._variant_state()
        old, new, description = wx_text(aOldName), wx_text(aNewName), wx_text(aNewDescription)
        if not old or not new or new.lower() == DEFAULT_VARIANT.lower():
            return
        actual = _find_name(state["names"], old)
        if not actual or _find_name(state["names"], new):
            return
        self.AddVariant(new)
        self.SetVariantDescription(new, description if description else self.GetVariantDescription(actual))

    def GetBoardPolygonOutlines(self, aOutlines, aInferOutlineIfNecessary, aErrorHandler=None, aAllowUseArcsInPolygons=False, aIncludeNPTHAsOutlines=False):
        from ._shape import SHAPE_LINE_CHAIN, SHAPE_POLY_SET
        from ._geometry import VECTOR2I

        if not isinstance(aOutlines, SHAPE_POLY_SET):
            raise TypeError("in method 'BOARD_GetBoardPolygonOutlines', argument 2 of type 'SHAPE_POLY_SET &'")
        self._flush()
        answer = self._session.query("board.polygon_outlines", infer=bool(aInferOutlineIfNecessary), npth=bool(aIncludeNPTHAsOutlines), epsilon=self.GetOutlinesChainingEpsilon(), max_error=self.GetDesignSettings().m_MaxError)

        def chain(points):
            return SHAPE_LINE_CHAIN([VECTOR2I(x, y) for x, y in points], True)

        aOutlines._outlines = [(chain(polygon["outline"]), [chain(hole) for hole in polygon["holes"]]) for polygon in answer["polygons"]]
        return answer["success"]

    def GetTimeStamp(self):
        return self.__dict__.get("_time_stamp", INITIAL_TIME_STAMP)

    def IncrementTimeStamp(self):
        self._time_stamp = self.GetTimeStamp() + 1

    def _visible_items(self):
        bits = self.__dict__.get("_visible_bits")
        if bits is None:
            key = getattr(self._session, "filename", None) if self._session is not None else id(self)
            key = os.path.splitext(os.path.abspath(key))[0] if isinstance(key, str) else key
            bits = _PROJECT_VISIBLE_ITEMS.get(key)
            if bits is None:
                bits = {item - C.GAL_LAYER_ID_START for item in PROJECT_VISIBLE_ITEMS}
                legacy = legacy_file_state(self)["items"]
                if legacy is not None and 31 not in legacy._bits:
                    bits = set(legacy._bits)
                _PROJECT_VISIBLE_ITEMS[key] = bits
                from ._lset import LSET

                _PROJECT_VISIBLE_LAYERS[key] = LSET.AllLayersMask().FmtHex()
            self.__dict__["_visible_bits"] = bits
            self.__dict__["_project_key"] = key
        return bits

    def _rename_project(self, filename):
        self._visible_items()
        old_key = self.__dict__["_project_key"]
        key = os.path.splitext(os.path.abspath(filename))[0]
        if key != old_key:
            self._project_data()["name"] = os.path.basename(key)
            _PROJECT_VISIBLE_ITEMS.pop(old_key, None)
            _PROJECT_VISIBLE_ITEMS[key] = self.__dict__["_visible_bits"]
            _PROJECT_VISIBLE_LAYERS[key] = _PROJECT_VISIBLE_LAYERS.pop(old_key, None)
            self.__dict__["_project_key"] = key

    def _visible_layers_hex(self):
        from ._lset import LSET

        self._visible_items()
        if getattr(self, "_visible_layers", None) is not None:
            return LSET._from(self._visible_layers).FmtHex(), True
        return _PROJECT_VISIBLE_LAYERS.get(self.__dict__["_project_key"]) or "", False

    def _changed_visible_items(self):
        bits = self._visible_items()
        if bits == {item - C.GAL_LAYER_ID_START for item in PROJECT_VISIBLE_ITEMS}:
            return None
        return sorted(C.GAL_LAYER_ID_START + bit for bit in bits)

    def GetVisibleElements(self):
        visible = GAL_SET()
        visible._bits = set(self._visible_items())
        return visible

    def SetVisibleElements(self, aMask):
        if not isinstance(aMask, GAL_SET):
            raise TypeError("in method 'BOARD_SetVisibleElements', argument 2 of type 'GAL_SET'")
        for position in range(C.GAL_LAYER_ID_END - C.GAL_LAYER_ID_START):
            self.SetElementVisibility(C.GAL_LAYER_ID_START + position, position in aMask._bits)

    def IsElementVisible(self, element):
        return _swig_int(element, "BOARD_IsElementVisible", 2, "GAL_LAYER_ID") - C.GAL_LAYER_ID_START in self._visible_items()

    def SetElementVisibility(self, element, visible):
        bits = self._visible_items()
        position = _swig_int(element, "BOARD_SetElementVisibility", 2, "GAL_LAYER_ID") - C.GAL_LAYER_ID_START
        if visible:
            bits.add(position)
        else:
            bits.discard(position)

    def SetVisibleAlls(self):
        for element in range(C.GAL_LAYER_ID_START, C.GAL_LAYER_ID_BITMASK_END):
            self.SetElementVisibility(element, True)
        self._visible_layers = None

    def GetPageSettings(self):
        return pointer("PAGE_INFO *")

    def SetPageSettings(self, aPageSettings):
        if not isinstance(aPageSettings, SwigPyObject):
            raise TypeError("in method 'BOARD_SetPageSettings', argument 2 of type 'PAGE_INFO const &'")

    def SetTitleBlock(self, aTitleBlock):
        from ._board import TITLE_BLOCK

        if not isinstance(aTitleBlock, TITLE_BLOCK):
            raise TypeError("in method 'BOARD_SetTitleBlock', argument 2 of type 'TITLE_BLOCK const &'")
        copy = TITLE_BLOCK(None, self)
        copy._texts = list(aTitleBlock._texts)
        self._title_block_changed(copy)

    def GetProject(self):
        return pointer("PROJECT *", self)

    def ProjectElementType(self):
        return pointer("PROJECT::ELEM *")

    def GetItemSet(self):
        return pointer("std::set< BOARD_ITEM *,CompareByUuid,std::allocator< BOARD_ITEM * > > *")

    def GetItemByIdCache(self):
        return pointer("std::unordered_map< KIID,BOARD_ITEM * > *")

    def GetStackupOrDefault(self):
        return pointer("BOARD_STACKUP *")

    def GetLengthCalculation(self):
        return pointer("LENGTH_DELAY_CALCULATION *")

    def GetTrackLength(self, aTrack):
        if not hasattr(aTrack, "GetClass") or aTrack.GetClass() not in ("PCB_TRACK", "PCB_VIA", "PCB_ARC"):
            raise TypeError("in method 'BOARD_GetTrackLength', argument 2 of type 'PCB_TRACK const &'")
        return pointer("std::tuple< int,double,double,double,double > *")

    def GetFonts(self):
        return pointer("std::set< KIFONT::OUTLINE_FONT *,std::less< KIFONT::OUTLINE_FONT * >,std::allocator< KIFONT::OUTLINE_FONT * > > *")

    def GetEmbeddedFiles(self):
        return pointer("EMBEDDED_FILES *")

    def GetComponentClassManager(self):
        return pointer("COMPONENT_CLASS_MANAGER *")

    def BoardOutline(self):
        return pointer("PCB_BOARD_OUTLINE *")

    def GetMaxClearanceValue(self):
        self._flush()
        return self._session.query("board.clearances")["max"]

    def InitializeClearanceCache(self):
        return None

    def InvalidateClearanceCache(self, aUuid):
        _kiid_text(aUuid, "InvalidateClearanceCache")

    def EmbedFonts(self):
        return None

    def FixupEmbeddedData(self):
        return None

    def GetNetClasses(self):
        return self.GetDesignSettings().m_NetSettings.GetNetclasses()

    def GetNetClassAssignmentCandidates(self):
        return tuple(sorted(name for name in self._nets() if name))

    def AllConnectedItems(self):
        found = list(self._tracks())
        for footprint in self._footprints():
            found.extend(footprint._pads)
            found.extend(footprint._zones)
            found.extend(item for item in footprint._graphics if hasattr(item, "GetNetCode"))
        found.extend(self._zones())
        found.extend(item for item in self._drawings() if hasattr(item, "GetNetCode"))
        return found

    def GetSortedPadListByXthenYCoord(self, aVector, aNetCode=-1):
        from ._vector import PADS_VEC

        if not isinstance(aVector, PADS_VEC):
            raise TypeError("in method 'BOARD_GetSortedPadListByXthenYCoord', argument 2 of type 'PADS_VEC'")
        self._flush()
        found = [pad for footprint in self._footprints() for pad in footprint._pads if aNetCode < 0 or pad.GetNetCode() == aNetCode]
        if self._session is not None:
            by_id = {pad.m_Uuid.AsString(): pad for pad in found}
            found = [by_id[identifier] for identifier in self._session.query("board.sorted_pads", net=aNetCode)["ids"] if identifier in by_id]
        else:
            found.sort(key=lambda pad: (pad.GetPosition().x, pad.GetPosition().y))
        for pad in found:
            aVector.append(pad)

    def ResolveTextVar(self, token, aDepth):
        return board_resolve(self, wx_text(token), aDepth) is not None

    def ConvertCrossReferencesToKIIDs(self, aSource):
        def replace(token):
            if ":" not in token:
                return token
            reference, _, remainder = token.partition(":")
            for footprint in self._footprints():
                if footprint.GetReference().lower() == reference.lower():
                    if footprint_resolve(self, footprint, remainder, 0) is not None:
                        return footprint.m_Uuid.AsString() + ":" + remainder
                    break
            return token

        return convert_references(wx_text(aSource), replace)

    def ConvertKIIDsToCrossReferences(self, aSource):
        def replace(token):
            if ":" not in token:
                return token
            reference, _, remainder = token.partition(":")
            found = self.ResolveItem(KIID(reference), True) if reference else None
            if found is not None and found.Type() == C.PCB_FOOTPRINT_T:
                return unwrap_item(found).GetReference() + ":" + remainder
            return token

        return convert_references(wx_text(aSource), replace)

    def LegacyTeardrops(self):
        return self.__dict__.get("_legacy_teardrops", False)

    def SetLegacyTeardrops(self, aFlag):
        self._legacy_teardrops = _check(aFlag, bool, "SetLegacyTeardrops", 2, "bool")

    def SetGenerator(self, aGenerator):
        self._generator = wx_text(aGenerator)

    def GetGenerator(self):
        return self.__dict__["_generator"] if "_generator" in self.__dict__ else (self._file_header("generator") or self._file_header("host") or "")

    def SetFileFormatVersionAtLoad(self, aVersion):
        self._format_version = _check(aVersion, int, "SetFileFormatVersionAtLoad", 2, "int")

    def GetFileFormatVersionAtLoad(self):
        if "_format_version" in self.__dict__:
            return self._format_version
        version = self._file_header("version")
        return int(version) if version and version.isdigit() else 0

    def SetProperties(self, aProps):
        from ._maps import MAP_STRING_STRING

        if not isinstance(aProps, MAP_STRING_STRING):
            raise TypeError("in method 'BOARD_SetProperties', argument 2 of type 'std::map< wxString,wxString > const &'")
        self._properties = aProps

    def RepairDuplicateItemUuids(self):
        seen = set()
        duplicates = 0
        for item in self._all_items():
            identity = item.m_Uuid.AsString()
            if identity in seen:
                duplicates += 1
                self.RebindItemUuid(item, KIID())
            seen.add(item.m_Uuid.AsString())
        return duplicates

    def _all_items(self):
        footprints = self._footprints()
        found = list(footprints)
        for footprint in footprints:
            found.extend(footprint._pads)
        found.extend(self._tracks())
        for footprint in footprints:
            found.extend(footprint._fields() if hasattr(footprint, "_fields") else (footprint.Reference(), footprint.Value()))
            found.extend(footprint._graphics)
            found.extend(footprint._zones)
        found.extend(self._zones())
        found.extend(self._drawings())
        found.extend(self.Groups())
        return found

    def GroupsSanityCheck(self, repair=False):
        return ""

    def GroupsSanityCheckInternal(self, repair):
        return ""

    def SanitizeNetcodes(self):
        known = {net.GetNetCode() for net in self._nets().values()}
        for item in self.AllConnectedItems():
            if item.GetNetCode() not in known:
                item.SetNetCode(-1)

    def BuildListOfNets(self):
        self.GetNetCount()

    def SetAreasNetCodesFromNetNames(self):
        return 0

    def UpdateBoardOutline(self):
        return None

    def FlipLayer(self, aLayer):
        from ._layer_ids import FlipLayer

        if isinstance(aLayer, bool) or not isinstance(aLayer, int):
            raise TypeError("in method 'BOARD_FlipLayer', argument 2 of type 'PCB_LAYER_ID'")
        return FlipLayer(aLayer, self.GetCopperLayerCount())

    def SetLayerName(self, aLayer, aLayerName):
        if isinstance(aLayer, bool) or not isinstance(aLayer, int):
            raise TypeError("in method 'BOARD_SetLayerName', argument 2 of type 'PCB_LAYER_ID'")
        name = wx_text(aLayerName)
        names = self.__dict__.setdefault("_layer_names", {})
        if not name:
            names[aLayer] = ""
            return False
        if '"' in name or not self.IsLayerEnabled(aLayer):
            return False
        names[aLayer] = name
        return True

    def SetLayerType(self, aLayer, aLayerType):
        if isinstance(aLayer, bool) or not isinstance(aLayer, int):
            raise TypeError("in method 'BOARD_SetLayerType', argument 2 of type 'PCB_LAYER_ID'")
        if isinstance(aLayerType, bool) or not isinstance(aLayerType, int):
            raise TypeError("in method 'BOARD_SetLayerType', argument 3 of type 'LAYER_T'")
        if not self.IsLayerEnabled(aLayer):
            return False
        self.__dict__.setdefault("_layer_type_changes", {})[aLayer] = aLayerType
        return True

    def SetLayerDescr(self, aIndex, aLayer):
        from ._structs import LAYER

        if isinstance(aIndex, bool) or not isinstance(aIndex, int):
            raise TypeError("in method 'BOARD_SetLayerDescr', argument 2 of type 'PCB_LAYER_ID'")
        if not isinstance(aLayer, LAYER):
            raise TypeError("in method 'BOARD_SetLayerDescr', argument 3 of type 'LAYER const &'")
        if not 0 <= aIndex < C.PCB_LAYER_ID_COUNT:
            return False
        self.__dict__.setdefault("_layer_names", {})[aIndex] = aLayer.m_userName
        self.__dict__.setdefault("_layer_type_changes", {})[aIndex] = aLayer.m_type
        return True

    def RemoveAllItemsOnLayer(self, aLayer):
        if isinstance(aLayer, bool) or not isinstance(aLayer, int):
            raise TypeError("in method 'BOARD_RemoveAllItemsOnLayer', argument 2 of type 'PCB_LAYER_ID'")
        modified = False
        for item in [*self._tracks(), *self._drawings(), *self._zones()]:
            if item.Type() == C.PCB_VIA_T:
                if item.GetViaType() == C.VIATYPE_THROUGH or not item.IsOnLayer(aLayer):
                    continue
                if aLayer in (item.TopLayer(), item.BottomLayer()):
                    self.Remove(item)
                    modified = True
            elif item.IsOnLayer(aLayer):
                remaining = [layer for layer in item.GetLayerSet().Seq() if layer != aLayer]
                if remaining and item.Type() == C.PCB_ZONE_T:
                    item._proto.ClearField("layers")
                    item._proto.layers.extend(layer_to_proto(layer) for layer in remaining)
                    item._touch()
                else:
                    self.Remove(item)
                    modified = True
        return modified

    def Generators(self):
        if self._session is None:
            return ()
        return tuple(pointer("PCB_GENERATOR *") for _ in range(self._session.query("board.generators")["count"]))

    def Points(self):
        return ()

    def SetDesignSettings(self, aSettings):
        from ._design import BOARD_DESIGN_SETTINGS

        if not isinstance(aSettings, BOARD_DESIGN_SETTINGS):
            raise TypeError("in method 'BOARD_SetDesignSettings', argument 2 of type 'BOARD_DESIGN_SETTINGS const &'")

    def ClearProject(self):
        return None

    def RecordDRCExclusions(self):
        return None

    def UpdateRatsnestExclusions(self):
        return None

    def ResolveDRCExclusions(self, aCreateMarkers):
        from ._vector import MARKERS

        return MARKERS()

    def DeleteMARKERs(self, *arguments):
        if len(arguments) not in (0, 2):
            raise TypeError("Wrong number or type of arguments for overloaded function 'BOARD_DeleteMARKERs'.")

    def _project_data(self):
        if self._session is None:
            return None
        if "_project_info" not in self.__dict__:
            self._project_info = self._session.query("board.project")
        return self._project_info

    def SynchronizeProperties(self):
        from ._maps import MAP_STRING_STRING

        project = self._project_data()
        if project is not None:
            self._properties = MAP_STRING_STRING._from_pairs(sorted(project["text_vars"].items()))

    def SynchronizeTuningProfileProperties(self):
        return None

    def SynchronizeNetsAndNetClasses(self, aResetTrackAndViaSizes):
        _check(aResetTrackAndViaSizes, bool, "SynchronizeNetsAndNetClasses", 2, "bool")

    def OnRatsnestChanged(self):
        return None

    def OnItemChanged(self, aItem):
        _item_text(aItem, "OnItemChanged")

    def OnItemsChanged(self, aItems):
        raise TypeError("in method 'BOARD_OnItemsChanged', argument 2 of type 'std::vector< BOARD_ITEM *,std::allocator< BOARD_ITEM * > > &'")

    def TestZoneIntersection(self, aZone1, aZone2):
        from ._items import ZONE

        for zone in (aZone1, aZone2):
            if not isinstance(zone, ZONE):
                raise TypeError("in method 'BOARD_TestZoneIntersection', argument 2 of type 'ZONE *'")
        return zones_intersect(aZone1, aZone2)

    def _id_cache(self):
        cache = self.__dict__.get("_item_ids")
        if cache is None:
            cache = self._item_ids = {}
            for item in self._all_items():
                cache[item.m_Uuid.AsString()] = item
        return cache

    def _children_of(self, item):
        found = []
        if item.Type() == C.PCB_FOOTPRINT_T:
            found.extend(item.GetFields())
        for name in ("_pads", "_graphics", "_zones"):
            found.extend(getattr(item, name, ()))
        return found

    def GetCachedItemById(self, aId):
        identity = _kiid_text(aId, "GetCachedItemById")
        cache = self._id_cache()
        item = cache.get(identity)
        if item is None:
            return None
        if item.m_Uuid.AsString() == identity:
            return board_item_view(item)
        cache.pop(identity, None)
        return None

    def IsItemIndexedById(self, aItem):
        identity = _item_text(aItem, "IsItemIndexedById")
        entry = self._id_cache().get(identity)
        return entry is not None and entry.m_Uuid.AsString() == identity

    def CacheItemById(self, aItem):
        self._id_cache()[_item_text(aItem, "CacheItemById")] = unwrap_item(aItem)

    def CacheAndReturnItemById(self, aId, aItem):
        identity = _kiid_text(aId, "CacheAndReturnItemById")
        _item_text(aItem, "CacheAndReturnItemById")
        self._id_cache()[identity] = unwrap_item(aItem)
        return board_item_view(aItem)

    def UncacheItemById(self, aId):
        self._id_cache().pop(_kiid_text(aId, "UncacheItemById"), None)

    def UncacheItemByPtr(self, aItem):
        _item_text(aItem, "UncacheItemByPtr")
        target = unwrap_item(aItem)
        cache = self._id_cache()
        for key in [key for key, value in cache.items() if value is target or key == target.m_Uuid.AsString()]:
            del cache[key]

    def ClearItemByIdCache(self):
        self._id_cache().clear()

    def CacheChildrenById(self, aParent):
        _item_text(aParent, "CacheChildrenById")
        for child in self._children_of(unwrap_item(aParent)):
            self.CacheItemSubtreeById(child)

    def CacheItemSubtreeById(self, aItem):
        _item_text(aItem, "CacheItemSubtreeById")
        self.CacheItemById(aItem)
        self.CacheChildrenById(aItem)

    def UncacheChildrenById(self, aParent):
        _item_text(aParent, "UncacheChildrenById")
        for child in self._children_of(unwrap_item(aParent)):
            self.UncacheItemSubtreeById(child)

    def UncacheItemSubtreeById(self, aItem):
        _item_text(aItem, "UncacheItemSubtreeById")
        self.UncacheItemById(aItem.m_Uuid)
        self.UncacheChildrenById(aItem)

    def ResolveItem(self, aID, aAllowNullptrReturn=False):
        identity = _kiid_text(aID, "ResolveItem")
        if identity == NIL_UUID:
            return None
        cached = self.GetCachedItemById(aID)
        if cached is not None:
            return cached
        for item in self._all_items():
            if item.m_Uuid.AsString() == identity:
                self._id_cache()[identity] = item
                return board_item_view(item)
        if identity == self.m_Uuid.AsString():
            return board_item_view(self)
        return None if aAllowNullptrReturn else board_item_view(DELETED_BOARD_ITEM.instance())

    def RebindItemUuid(self, aItem, aNewId):
        _item_text(aItem, "RebindItemUuid")
        new = _kiid_text(aNewId, "RebindItemUuid")
        target = unwrap_item(aItem)
        if target.m_Uuid.AsString() == new:
            self.CacheAndReturnItemById(aNewId, target)
            return
        existing = self.GetCachedItemById(aNewId)
        if existing is not None and unwrap_item(existing) is not target:
            return
        self.UncacheItemByPtr(target)
        target._proto.id.value = new
        self.CacheAndReturnItemById(aNewId, target)

    def FillItemMap(self, aMap):
        raise TypeError("in method 'BOARD_FillItemMap', argument 2 of type 'std::map< KIID,EDA_ITEM *,std::less< KIID >,std::allocator< std::pair< KIID const,EDA_ITEM * > > > &'")

    @property
    def m_LegacyVisibleLayers(self):
        from ._lset import LSET

        return self.__dict__.setdefault("_legacy_visible_layers", LSET())

    @m_LegacyVisibleLayers.setter
    def m_LegacyVisibleLayers(self, value):
        self._legacy_visible_layers = value

    @property
    def m_LegacyVisibleItems(self):
        legacy = legacy_file_state(self)["items"]
        return self.__dict__.setdefault("_legacy_visible_items", legacy if legacy is not None else GAL_SET())

    @m_LegacyVisibleItems.setter
    def m_LegacyVisibleItems(self, value):
        self._legacy_visible_items = value

    @property
    def m_maxClearanceValue(self):
        return None

    @property
    def m_ZoneBBoxCache(self):
        return pointer("std::unordered_map< ZONE const *,BOX2I > *")

    @property
    def m_ZonesByNameCache(self):
        return pointer("std::unordered_map< wxString,std::vector< ZONE *,std::allocator< ZONE * > > > *")

    @property
    def m_ZoneIsolatedIslandsMap(self):
        return pointer("std::map< ZONE *,std::map< PCB_LAYER_ID,ISOLATED_ISLANDS,std::less< PCB_LAYER_ID >,std::allocator< std::pair< PCB_LAYER_ID const,ISOLATED_ISLANDS > > >,std::less< ZONE * >,std::allocator< std::pair< ZONE * const,std::map< PCB_LAYER_ID,ISOLATED_ISLANDS,std::less< PCB_LAYER_ID >,std::allocator< std::pair< PCB_LAYER_ID const,ISOLATED_ISLANDS > > > > > > > *")

    @property
    def m_DeflatedZoneOutlineCache(self):
        return pointer("std::unordered_map< ZONE const *,SHAPE_POLY_SET > *")

    @property
    def m_SolderMaskBridges(self):
        from ._items import ZONE

        if "_solder_mask_bridges" not in self.__dict__:
            self._solder_mask_bridges = ZONE(self)
        return self._solder_mask_bridges


MIN_VISIBILITY_BITS = tuple(item - C.GAL_LAYER_ID_START for item in (C.LAYER_PAD_PLATEDHOLES, C.LAYER_VIA_HOLES, C.LAYER_SELECT_OVERLAY, C.LAYER_GP_OVERLAY, C.LAYER_RATSNEST))
LEGACY_FILE_FLAGS = {"m_LegacyDesignSettingsLoaded": "design", "m_LegacyNetclassesLoaded": "netclasses", "m_LegacyCopperEdgeClearanceLoaded": "edge"}


def legacy_file_state(board):
    state = board.__dict__.get("_legacy_file")
    if state is not None:
        return state
    state = {"design": False, "netclasses": False, "edge": False, "items": None, "setup": None}
    filename = getattr(getattr(board, "_session", None), "filename", None)
    try:
        with open(filename, encoding="utf-8") as handle:
            text = handle.read()
    except (OSError, TypeError):
        text = ""
    if text:
        from ._design import _legacy_setup

        setup = text[text.find("(setup") :] if "(setup" in text else ""
        legacy = _legacy_setup(setup)
        state["setup"] = legacy
        state["design"] = legacy["loaded"]
        state["edge"] = legacy["edge"]
        state["netclasses"] = re.search(r"^\s*\(net_class\s", text, re.MULTILINE) is not None
        found = re.search(r"\(visible_elements\s+([0-9A-Fa-f]+)\)", setup)
        if found:
            visible = min(int(found.group(1), 16), 0x7FFFFFFF)
            for position in MIN_VISIBILITY_BITS:
                visible |= 1 << position
            items = GAL_SET.DefaultVisible()
            for position in range(32):
                if visible & (1 << position):
                    items._bits.add(position)
                else:
                    items._bits.discard(position)
            state["items"] = items
    board.__dict__["_legacy_file"] = state
    return state


CLASS_KEYS = {"copper": "copper", "silk": "silk", "fab": "fab", "other": "other", "courtyard": "courtyard", "edges": "board_outline"}


def legacy_project_overrides(board):
    legacy = legacy_file_state(board)["setup"]
    if not legacy or not legacy["loaded"]:
        return {}
    from ._design import DEFAULT_INTEGERS, SCALED_RULES

    settings = board.GetDesignSettings()
    prefix = "board.design_settings."
    found = {prefix + "meta.filename": "board_design_settings.json"}
    rules = {attribute: key for key, (attribute, *_limits) in SCALED_RULES.items()}
    integers = {attribute: keys for attribute, keys, _default in DEFAULT_INTEGERS}
    for attribute in legacy["values"]:
        value = getattr(settings, attribute)
        if attribute in rules:
            found[prefix + "rules." + rules[attribute]] = value / 1e6
        elif attribute in integers:
            found[prefix + "defaults." + ".".join(integers[attribute])] = value
    for name in legacy["classes"]:
        fields = settings._classes[name]
        key = CLASS_KEYS[name]
        found[prefix + "defaults." + key + "_line_width"] = fields["line"] / 1e6
        if name in ("copper", "silk", "fab", "other"):
            found[prefix + "defaults." + key + "_text_size_h"] = fields["size"][0] / 1e6
            found[prefix + "defaults." + key + "_text_size_v"] = fields["size"][1] / 1e6
            found[prefix + "defaults." + key + "_text_thickness"] = fields["thickness"] / 1e6
            found[prefix + "defaults." + key + "_text_italic"] = fields["italic"]
            found[prefix + "defaults." + key + "_text_upright"] = fields["upright"]
    if legacy["track_widths"]:
        found[prefix + "track_widths"] = [width / 1e6 for width in settings.m_TrackWidthList]
    if legacy["vias"]:
        found[prefix + "via_dimensions"] = [{"diameter": via.m_Diameter / 1e6, "drill": via.m_Drill / 1e6} for via in settings.m_ViasDimensionsList]
    if legacy["pairs"]:
        found[prefix + "diff_pair_dimensions"] = [{"gap": pair.m_Gap / 1e6, "via_gap": pair.m_ViaGap / 1e6, "width": pair.m_Width / 1e6} for pair in settings.m_DiffPairDimensionsList]
    pad = legacy["pad"]
    if "size" in pad:
        found[prefix + "defaults.pads.width"] = pad["size"][0] / 1e6
        found[prefix + "defaults.pads.height"] = pad["size"][1] / 1e6
    if "drill" in pad:
        found[prefix + "defaults.pads.drill"] = pad["drill"] / 1e6
    if legacy["zone_clearance"] is not None:
        found[prefix + "defaults.zones.min_clearance"] = legacy["zone_clearance"] / 1e6
    return found


def _legacy_flag(name):
    def get(self):
        if "_" + name in self.__dict__:
            return self.__dict__["_" + name]
        return legacy_file_state(self)[LEGACY_FILE_FLAGS[name]]

    def set_(self, value):
        self.__dict__["_" + name] = _check(value, bool, name + "_set", 2, "bool")

    return property(get, set_)


for _name in ("m_LegacyDesignSettingsLoaded", "m_LegacyNetclassesLoaded", "m_LegacyCopperEdgeClearanceLoaded"):
    setattr(BOARD_EXTRA, _name, _legacy_flag(_name))


class DELETED_BOARD_ITEM:
    thisown = False
    _instance = None

    @classmethod
    def instance(cls):
        if cls._instance is None:
            cls._instance = cls()
            cls._instance._uuid = KIID()
        return cls._instance

    def GetClass(self):
        return "DELETED_BOARD_ITEM"

    @property
    def m_Uuid(self):
        return self._uuid

    def Type(self):
        return C.TYPE_NOT_INIT
