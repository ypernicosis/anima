import copy

from . import _items as items
from ._geometry import VECTOR2I
from ._structs import SwigPyObject
from ._swig import _swig_int
from ._vector import PADS_VEC, TRACKS_VEC

_IGNORE_NETS = 1
_EXCLUDE_ZONES = 2


def _type_error(method, argument, kind):
    return TypeError(f"in method 'CONNECTIVITY_DATA_{method}', argument {argument} of type '{kind}'\nAdditional information:\nWrong number or type of arguments for overloaded function 'CONNECTIVITY_DATA_{method}'.")


def _integer(method, argument, value, kind="int"):
    return _swig_int(value, f"CONNECTIVITY_DATA_{method}", argument, kind)


def _as_base(item):
    if item is None:
        return None
    base = copy.copy(item)
    base.__class__ = items.BOARD_CONNECTED_ITEM
    return base


class CN_DISJOINT_NET_ENTRY:
    thisown = True

    def __init__(self):
        self._a = None
        self._b = None
        self._anchorA = VECTOR2I(0, 0)
        self._anchorB = VECTOR2I(0, 0)
        self._net = 0

    def __setattr__(self, name, value):
        if name in ("a", "b") and value is not None and not isinstance(value, items.BOARD_CONNECTED_ITEM):
            raise TypeError(f"in method 'CN_DISJOINT_NET_ENTRY_{name}_set', argument 2 of type 'BOARD_CONNECTED_ITEM *'")
        if name in ("a", "b"):
            name = "_" + name
        if name in ("anchorA", "anchorB"):
            if type(value) is not VECTOR2I:
                raise TypeError(f"in method 'CN_DISJOINT_NET_ENTRY_{name}_set', argument 2 of type 'VECTOR2I *'")
            value = VECTOR2I(value.x, value.y)
            name = "_" + name
        elif name == "net":
            if isinstance(value, bool) or not isinstance(value, int):
                raise TypeError("in method 'CN_DISJOINT_NET_ENTRY_net_set', argument 2 of type 'int'")
            name = "_net"
        object.__setattr__(self, name, value)

    @property
    def a(self):
        return _as_base(self._a)

    @property
    def b(self):
        return _as_base(self._b)

    @property
    def anchorA(self):
        return self._anchorA

    @property
    def anchorB(self):
        return self._anchorB

    @property
    def net(self):
        return self._net

    def __dir__(self):
        return sorted({"a", "anchorA", "anchorB", "b", "net", "this", "thisown"} | {name for name in self.__dict__ if not name.startswith("_") and name not in ("a", "b")})

    def __repr__(self):
        return f"<pcbnew.CN_DISJOINT_NET_ENTRY; proxy of <Swig Object of type 'CN_DISJOINT_NET_ENTRY *' at 0x{id(self):x}> >"


class CONNECTIVITY_DATA:
    thisown = True

    def __init__(self, board=None):
        if board is not None:
            raise TypeError("Wrong number or type of arguments for overloaded function 'new_CONNECTIVITY_DATA'.\n  Possible C/C++ prototypes are:\n    CONNECTIVITY_DATA::CONNECTIVITY_DATA()\n    CONNECTIVITY_DATA::CONNECTIVITY_DATA(std::shared_ptr< CONNECTIVITY_DATA > const &,std::vector< BOARD_ITEM *,std::allocator< BOARD_ITEM * > > const &)\n")
        self._board = None

    @classmethod
    def _for(cls, board):
        data = cls()
        data._board = board
        return data

    def __dir__(self):
        return sorted({name for name in dir(type(self)) if not name.startswith("_")} | {"this"})

    def __repr__(self):
        return f"<pcbnew.CONNECTIVITY_DATA; proxy of <Swig Object of type 'std::shared_ptr< CONNECTIVITY_DATA > *' at 0x{id(self):x}> >"

    def _ask(self, name, **arguments):
        board = self._board
        if board is None or board._session is None:
            return None
        board._flush()
        return board._session.query(name, **arguments)

    def _item_argument(self, method, item, kind="BOARD_CONNECTED_ITEM const *", required=items.BOARD_CONNECTED_ITEM):
        if not isinstance(item, required):
            raise TypeError(f"in method 'CONNECTIVITY_DATA_{method}', argument 2 of type '{kind}'\nAdditional information:\nWrong number or type of arguments for overloaded function 'CONNECTIVITY_DATA_{method}'.")
        return item.m_Uuid.AsString()

    def _resolve(self, identifiers):
        board = self._board
        by_id = {}
        for pool in (board._all_pads(), board._tracks(), board._zones(), board._drawings()):
            for member in pool:
                by_id[member.m_Uuid.AsString()] = member
        return [by_id[identifier] for identifier in identifiers if identifier in by_id]

    def GetNetCount(self):
        answer = self._ask("connectivity.net_count")
        return 0 if answer is None else answer["count"]

    def GetNodeCount(self, aNet=-1):
        answer = self._ask("connectivity.node_count", net=_integer("GetNodeCount", 2, aNet))
        return 0 if answer is None else answer["count"]

    def GetPadCount(self, aNet=-1):
        answer = self._ask("connectivity.pad_count", net=_integer("GetPadCount", 2, aNet))
        return 0 if answer is None else answer["count"]

    def GetUnconnectedCount(self, aVisibileOnly):
        if not isinstance(aVisibileOnly, bool):
            raise _type_error("GetUnconnectedCount", 2, "bool")
        answer = self._ask("connectivity.unconnected_count", visible_only=aVisibileOnly)
        return 0 if answer is None else answer["count"]

    def GetConnectedItems(self, aItem, aFlags=0):
        identifier = self._item_argument("GetConnectedItems", aItem, "BOARD_CONNECTED_ITEM const *")
        answer = self._ask("connectivity.connected_items", item=identifier, flags=_integer("GetConnectedItems", 3, aFlags))
        return self._resolve(answer["items"])

    def GetConnectedPads(self, aItem, pads=None):
        identifier = self._item_argument("GetConnectedPads", aItem)
        if pads is not None:
            raise _type_error("GetConnectedPads", 3, "std::set< PAD *,std::less< PAD * >,std::allocator< PAD * > > *")
        return PADS_VEC(self._resolve(self._ask("connectivity.connected_pads", item=identifier)["items"]))

    def GetConnectedTracks(self, aItem):
        identifier = self._item_argument("GetConnectedTracks", aItem)
        return TRACKS_VEC(self._resolve(self._ask("connectivity.connected_tracks", item=identifier)["items"]))

    def GetConnectedPadsAndVias(self, aItem, pads, vias):
        self._item_argument("GetConnectedPadsAndVias", aItem)
        raise _type_error("GetConnectedPadsAndVias", 3, "std::vector< PAD *,std::allocator< PAD * > > *")

    def GetNetItems(self, aNetCode, aTypes):
        _integer("GetNetItems", 2, aNetCode)
        raise _type_error("GetNetItems", 3, "std::vector< KICAD_T,std::allocator< KICAD_T > > const &")

    def GetConnectedItemsAtAnchor(self, aItem, aAnchor, aTypes, aMaxError=0):
        self._item_argument("GetConnectedItemsAtAnchor", aItem)
        if type(aAnchor) is not VECTOR2I:
            raise _type_error("GetConnectedItemsAtAnchor", 3, "VECTOR2I const &")
        raise _type_error("GetConnectedItemsAtAnchor", 4, "std::vector< KICAD_T,std::allocator< KICAD_T > > const &")

    def IsConnectedOnLayer(self, aItem, aLayer, *aTypes):
        identifier = self._item_argument("IsConnectedOnLayer", aItem)
        aLayer = _integer("IsConnectedOnLayer", 3, aLayer)
        if aTypes:
            raise _type_error("IsConnectedOnLayer", 4, "std::initializer_list< KICAD_T > const &")
        return self._ask("connectivity.is_connected_on_layer", item=identifier, layer=aLayer, types=[])["value"]

    def TestTrackEndpointDangling(self, aTrack, aIgnoreTracksInPads, aPos=None):
        identifier = self._item_argument("TestTrackEndpointDangling", aTrack, "PCB_TRACK *", items.PCB_TRACK)
        if not isinstance(aIgnoreTracksInPads, bool):
            raise _type_error("TestTrackEndpointDangling", 3, "bool")
        answer = self._ask("connectivity.dangling", item=identifier, ignore_tracks_in_pads=aIgnoreTracksInPads)
        if answer["dangling"] and aPos is not None:
            aPos.x, aPos.y = answer["position"]
        return answer["dangling"]

    def GetZoneIslandConnections(self, aZone, aLayer, aIslands):
        identifier = self._item_argument("GetZoneIslandConnections", aZone, "ZONE const *", items.ZONE)
        aLayer = _integer("GetZoneIslandConnections", 3, aLayer, "PCB_LAYER_ID")
        if not isinstance(aIslands, list):
            raise _type_error("GetZoneIslandConnections", 4, "std::vector< std::set< BOARD_ITEM const *,std::less< BOARD_ITEM const * >,std::allocator< BOARD_ITEM const * > >,std::allocator< std::set< BOARD_ITEM const *,std::less< BOARD_ITEM const * >,std::allocator< BOARD_ITEM const * > > > > *")
        answer = self._ask("connectivity.zone_islands", item=identifier, layer=aLayer)
        aIslands.extend(self._resolve(island) for island in answer["islands"])

    def HasNetNameForNetCode(self, nc):
        _integer("HasNetNameForNetCode", 2, nc)
        return any(net.GetNetCode() == nc for net in self._board._nets().values()) if self._board is not None else False

    def GetNetNameForNetCode(self, nc):
        _integer("GetNetNameForNetCode", 2, nc)
        for net in self._board._nets().values() if self._board is not None else ():
            if net.GetNetCode() == nc:
                return net.GetNetname()
        raise IndexError("unordered_map::at")

    def GetNetSettings(self):
        return self._board.GetDesignSettings().m_NetSettings

    def GetRatsnestForNet(self, aNet):
        _integer("GetRatsnestForNet", 2, aNet)
        return SwigPyObject("RN_NET *") if 0 <= aNet <= self.GetNetCount() else None

    def GetLocalRatsnest(self):
        return SwigPyObject("std::vector< RN_DYNAMIC_LINE,std::allocator< RN_DYNAMIC_LINE > > *")

    def GetLock(self):
        return SwigPyObject("KISPINLOCK *")

    def GetConnectivityAlgo(self):
        return SwigPyObject("std::shared_ptr< CN_CONNECTIVITY_ALGO > *")

    def GetFromToCache(self):
        return SwigPyObject("std::shared_ptr< FROM_TO_CACHE > *")

    def Build(self, *arguments):
        return True

    def Add(self, aItem):
        self._item_argument("Add", aItem, "BOARD_ITEM *", items.BOARD_ITEM)
        return True

    def Remove(self, aItem):
        self._item_argument("Remove", aItem, "BOARD_ITEM *", items.BOARD_ITEM)
        return True

    def Update(self, aItem):
        self._item_argument("Update", aItem, "BOARD_ITEM *", items.BOARD_ITEM)
        return True

    def MarkItemNetAsDirty(self, aItem):
        self._item_argument("MarkItemNetAsDirty", aItem, "BOARD_ITEM *", items.BOARD_ITEM)

    def RecalculateRatsnest(self, aCommit=None):
        if self._board is not None:
            self._board._flush()

    def PropagateNets(self, aCommit=None):
        if self._board is not None:
            self._board._flush()

    def ClearRatsnest(self):
        return None

    def RemoveInvalidRefs(self):
        return None

    def RefreshNetcodeMap(self, aBoard):
        from ._board import BOARD

        if not isinstance(aBoard, BOARD):
            raise _type_error("RefreshNetcodeMap", 2, "BOARD *")

    def Move(self, aDelta):
        if type(aDelta) is not VECTOR2I:
            raise _type_error("Move", 2, "VECTOR2I")

    def HideLocalRatsnest(self):
        return None

    def ClearLocalRatsnest(self):
        return None

    def BlockRatsnestItems(self, aItems):
        raise _type_error("BlockRatsnestItems", 2, "std::vector< BOARD_ITEM *,std::allocator< BOARD_ITEM * > > const &")

    def ComputeLocalRatsnest(self, aItems, aDynamicData, aInternalOffset=None):
        raise _type_error("ComputeLocalRatsnest", 2, "std::vector< BOARD_ITEM *,std::allocator< BOARD_ITEM * > > const &")

    def FillIsolatedIslandsMap(self, aMap, aConnectivityAlreadyRebuilt=False):
        raise _type_error("FillIsolatedIslandsMap", 2, "std::map< ZONE *,std::map< PCB_LAYER_ID,ISOLATED_ISLANDS,std::less< PCB_LAYER_ID >,std::allocator< std::pair< PCB_LAYER_ID const,ISOLATED_ISLANDS > > >,std::less< ZONE * >,std::allocator< std::pair< ZONE *const,std::map< PCB_LAYER_ID,ISOLATED_ISLANDS,std::less< PCB_LAYER_ID >,std::allocator< std::pair< PCB_LAYER_ID const,ISOLATED_ISLANDS > > > > > > &")

    def RunOnUnconnectedEdges(self, aFunc):
        raise _type_error("RunOnUnconnectedEdges", 2, "std::function< bool (CN_EDGE &) >")

    def SetProgressReporter(self, aReporter):
        raise _type_error("SetProgressReporter", 2, "PROGRESS_REPORTER *")
