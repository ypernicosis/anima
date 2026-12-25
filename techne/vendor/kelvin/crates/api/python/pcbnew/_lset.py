from . import _constants as C
from ._plain import BASE_SET
from ._vector import LSEQ, base_seqVect
from ._layers import canonical_layer_name, copper_layers_in_order, is_copper_layer, layer_id_from_canonical_name


LAYER_SET_BITS = 128
INT_MAX = (1 << 31) - 1
INT_MIN = -(1 << 31)
UNDEFINED_LAYER = -1
UNSELECTED_LAYER = -2
MAX_CU_LAYERS = 32
MAX_USER_DEFINED_LAYERS = 45


class _Bits:
    __slots__ = ("layers", "size")

    def __init__(self, layers=(), size=LAYER_SET_BITS):
        self.layers = set(layers)
        self.size = size

    def copy(self):
        return _Bits(self.layers, self.size)

    def set(self, position):
        if position >= self.size:
            self.size = position + 1
        self.layers.add(position)

    def reset(self, position):
        if position >= self.size:
            self.size = position + 1
        self.layers.discard(position)

    def test(self, position):
        return position in self.layers


def _layer_argument(value, owner, position):
    if isinstance(value, bool):
        value = int(value)
    if not isinstance(value, int):
        raise TypeError(f"in method '{owner}', argument {position} of type 'PCB_LAYER_ID'")
    if not INT_MIN <= value <= INT_MAX:
        raise OverflowError(f"in method '{owner}', argument {position} of type 'PCB_LAYER_ID'")
    return value


def _count_argument(value, owner, position):
    if isinstance(value, bool):
        value = int(value)
    if not isinstance(value, int):
        raise TypeError(f"in method '{owner}', argument {position} of type 'int'")
    if not INT_MIN <= value <= INT_MAX:
        raise OverflowError(f"in method '{owner}', argument {position} of type 'int'")
    return value


def _set_argument(value, owner, position):
    if not isinstance(value, LSET):
        raise TypeError(f"in method '{owner}', argument {position} of type 'LSET'")
    return value


def _sequence_argument(value, owner, position):
    if not isinstance(value, (LSEQ, base_seqVect)):
        raise TypeError(f"in method '{owner}', argument {position} of type 'LSEQ const &'")
    return value


def _add_position(bits, layer):
    if layer < 0:
        raise MemoryError("LSET positions below zero stop KiCad's own Python")
    bits.set(layer)


class LSET(BASE_SET):
    thisown = True
    _statics = {}

    def __init__(self, *arguments):
        if len(arguments) > 1:
            raise TypeError(f"new_LSET expected at most 1 arguments, got {len(arguments)}")
        self._bits = _Bits()
        if not arguments:
            return
        source = arguments[0]
        if isinstance(source, LSET):
            self._bits = source._bits.copy()
        elif isinstance(source, (LSEQ, base_seqVect)):
            for layer in source:
                if layer >= 0:
                    self._bits.set(layer)
        else:
            raise TypeError("in method 'new_LSET', argument 1 of type 'std::vector< PCB_LAYER_ID,std::allocator< PCB_LAYER_ID > > const &'")

    def __repr__(self):
        return f"<pcbnew.LSET; proxy of <Swig Object of type 'LSET *' at 0x{id(self):x}> >"

    @property
    def _layers(self):
        return self._bits.layers

    @classmethod
    def _wrap(cls, bits):
        result = cls.__new__(cls)
        result._bits = bits
        return result

    @classmethod
    def _from(cls, layers):
        result = cls()
        if isinstance(layers, int):
            layers = [layers]
        for layer in layers:
            result._bits.set(layer)
        return result

    @classmethod
    def _static(cls, name, layers):
        bits = cls._statics.get(name)
        if bits is None:
            bits = cls._statics[name] = _Bits(layers)
        return cls._wrap(bits)

    @staticmethod
    def AllCuMask(*arguments):
        if len(arguments) > 1:
            raise TypeError("Wrong number or type of arguments for overloaded function 'LSET_AllCuMask'.")
        if not arguments:
            return LSET._static("AllCuMask", copper_layers_in_order(MAX_CU_LAYERS))
        count = _count_argument(arguments[0], "LSET_AllCuMask", 1)
        if count == MAX_CU_LAYERS:
            return LSET(LSET.AllCuMask())
        return LSET._from(copper_layers_in_order(count))

    @staticmethod
    def ExternalCuMask():
        return LSET._static("ExternalCuMask", [C.F_Cu, C.B_Cu])

    @staticmethod
    def InternalCuMask():
        return LSET._static("InternalCuMask", range(C.In1_Cu, C.In30_Cu + 1, 2))

    @staticmethod
    def AllLayersMask():
        return LSET._static("AllLayersMask", range(0, LAYER_SET_BITS))

    @staticmethod
    def AllNonCuMask():
        return LSET._from(range(1, LAYER_SET_BITS, 2))

    @staticmethod
    def FrontAssembly():
        return LSET._static("FrontAssembly", [C.F_SilkS, C.F_Mask, C.F_Fab, C.F_CrtYd])

    @staticmethod
    def BackAssembly():
        return LSET._static("BackAssembly", [C.B_SilkS, C.B_Mask, C.B_Fab, C.B_CrtYd])

    @staticmethod
    def BackTechMask():
        return LSET._static("BackTechMask", [C.B_SilkS, C.B_Mask, C.B_Adhes, C.B_Paste, C.B_CrtYd, C.B_Fab])

    @staticmethod
    def BackBoardTechMask():
        return LSET._static("BackBoardTechMask", [C.B_SilkS, C.B_Mask, C.B_Adhes, C.B_Paste])

    @staticmethod
    def FrontTechMask():
        return LSET._static("FrontTechMask", [C.F_SilkS, C.F_Mask, C.F_Adhes, C.F_Paste, C.F_CrtYd, C.F_Fab])

    @staticmethod
    def FrontBoardTechMask():
        return LSET._static("FrontBoardTechMask", [C.F_SilkS, C.F_Mask, C.F_Adhes, C.F_Paste])

    @staticmethod
    def AllTechMask():
        return LSET._static("AllTechMask", LSET.BackTechMask()._layers | LSET.FrontTechMask()._layers)

    @staticmethod
    def AllBoardTechMask():
        return LSET._static("AllBoardTechMask", LSET.BackBoardTechMask()._layers | LSET.FrontBoardTechMask()._layers)

    @staticmethod
    def UserMask():
        return LSET._static("UserMask", [C.Dwgs_User, C.Cmts_User, C.Eco1_User, C.Eco2_User, C.Edge_Cuts, C.Margin])

    @staticmethod
    def PhysicalLayersMask():
        return LSET._static("PhysicalLayersMask", LSET.AllBoardTechMask()._layers | LSET.AllCuMask()._layers)

    @staticmethod
    def UserDefinedLayersMask(aUserDefinedLayerCount=MAX_USER_DEFINED_LAYERS):
        count = _count_argument(aUserDefinedLayerCount, "LSET_UserDefinedLayersMask", 1)
        result = LSET()
        layer = C.User_1
        for _ in range(1, count + 1):
            if layer > result._bits.size:
                break
            result._bits.set(layer)
            layer += 2
        return result

    @staticmethod
    def FrontMask():
        return LSET._static("FrontMask", LSET.FrontTechMask()._layers | {C.F_Cu})

    @staticmethod
    def BackMask():
        return LSET._static("BackMask", LSET.BackTechMask()._layers | {C.B_Cu})

    @staticmethod
    def SideSpecificMask():
        return LSET._static("SideSpecificMask", LSET.BackTechMask()._layers | LSET.FrontTechMask()._layers | LSET.AllCuMask()._layers)

    @staticmethod
    def Name(layer):
        return canonical_layer_name(layer)

    @staticmethod
    def NameToLayer(name):
        return layer_id_from_canonical_name(name)

    @staticmethod
    def IsBetween(aStart, aEnd, aLayer):
        start_layer = _layer_argument(aStart, "LSET_IsBetween", 1)
        end_layer = _layer_argument(aEnd, "LSET_IsBetween", 2)
        layer = _layer_argument(aLayer, "LSET_IsBetween", 3)
        if layer == start_layer or layer == end_layer:
            return True
        start = min(start_layer, end_layer)
        end = max(start_layer, end_layer)
        if end == C.B_Cu:
            end = 0
        return not (layer & 1) and layer >= start and layer <= end

    @staticmethod
    def LayerCount(aStart, aEnd, aCopperLayerCount):
        start_layer = _layer_argument(aStart, "LSET_LayerCount", 1)
        end_layer = _layer_argument(aEnd, "LSET_LayerCount", 2)
        count = _count_argument(aCopperLayerCount, "LSET_LayerCount", 3)
        start, end = start_layer, end_layer
        if not (is_copper_layer(start_layer) and is_copper_layer(end_layer)):
            return count
        if start_layer == C.B_Cu:
            start, end = end, start
        if start_layer == end_layer:
            return 1
        if start_layer == C.F_Cu:
            if end_layer == C.B_Cu:
                return count
            return _truncating_division(end - start, 2) - 1
        if end_layer == C.B_Cu:
            return count - _truncating_division(start, 2) + 1
        return _truncating_division(end - start, 2)

    def Contains(self, layer):
        layer = _layer_argument(layer, "LSET_Contains", 2)
        return layer >= 0 and self._bits.test(layer)

    def ContainsAll(self, other):
        return _set_argument(other, "LSET_ContainsAll", 2)._layers <= self._layers

    def addLayer(self, aLayer):
        _add_position(self._bits, _layer_argument(aLayer, "LSET_addLayer", 2))
        return LSET._wrap(self._bits)

    def removeLayer(self, aLayer):
        layer = _layer_argument(aLayer, "LSET_removeLayer", 2)
        if layer < 0:
            raise MemoryError("LSET positions below zero stop KiCad's own Python")
        self._bits.reset(layer)
        return LSET._wrap(self._bits)

    def addLayerSet(self, aLayerSet):
        other = _set_argument(aLayerSet, "LSET_addLayerSet", 2)
        self._bits.layers |= other._layers
        return LSET._wrap(self._bits)

    def removeLayerSet(self, aLayerSet):
        other = _set_argument(aLayerSet, "LSET_removeLayerSet", 2)
        self._bits.layers -= other._layers
        return LSET._wrap(self._bits)

    def AddLayer(self, layer):
        return self.addLayer(layer)

    def RemoveLayer(self, layer):
        return self.removeLayer(layer)

    def AddLayerSet(self, other):
        return self.addLayerSet(other)

    def RemoveLayerSet(self, other):
        return self.removeLayerSet(other)

    def ClearCopperLayers(self):
        for position in range(0, self._bits.size, 2):
            self._bits.layers.discard(position)
        return LSET._wrap(self._bits)

    def ClearNonCopperLayers(self):
        for position in range(1, self._bits.size, 2):
            self._bits.layers.discard(position)
        return LSET._wrap(self._bits)

    def ClearUserDefinedLayers(self):
        for position in range(C.User_1, self._bits.size, 2):
            self._bits.layers.discard(position)
        return LSET._wrap(self._bits)

    def FlipStandardLayers(self, aCopperLayersCount=0):
        count = _count_argument(aCopperLayersCount, "LSET_FlipStandardLayers", 2)
        old = set(self._layers)
        self._bits.layers.clear()
        flip_map = {
            C.F_Cu: C.B_Cu, C.B_Cu: C.F_Cu, C.F_SilkS: C.B_SilkS, C.B_SilkS: C.F_SilkS, C.F_Adhes: C.B_Adhes, C.B_Adhes: C.F_Adhes,
            C.F_Mask: C.B_Mask, C.B_Mask: C.F_Mask, C.F_Paste: C.B_Paste, C.B_Paste: C.F_Paste, C.F_CrtYd: C.B_CrtYd, C.B_CrtYd: C.F_CrtYd,
            C.F_Fab: C.B_Fab, C.B_Fab: C.F_Fab,
        }
        for key in sorted(flip_map):
            if key in old:
                self._bits.set(flip_map[key])
            old.discard(key)
        if count >= 4:
            internal = old & LSET.InternalCuMask()._layers
            inner_count = count - 2
            for index in range(1, inner_count + 1):
                if (inner_count - index + 1) * 2 + C.B_Cu in internal:
                    self._bits.set(index * 2 + C.B_Cu)
        old = {position for position in old if position % 2}
        for position in sorted(old):
            self._bits.set(position)
        return LSET._wrap(self._bits)

    def ExtractLayer(self):
        if not self._layers:
            return UNSELECTED_LAYER
        if len(self._layers) > 1:
            return UNDEFINED_LAYER
        return next(iter(self._layers))

    def RunOnLayers(self, aFunction):
        raise TypeError("in method 'LSET_RunOnLayers', argument 2 of type 'std::function< void (PCB_LAYER_ID) > const &'")

    def _copper(self):
        positions = [position for position in sorted(self._layers) if position % 2 == 0 and position != C.B_Cu]
        if C.B_Cu in self._layers:
            positions.append(C.B_Cu)
        return positions

    def _non_copper(self):
        return [position for position in sorted(self._layers) if position % 2 == 1]

    def Seq(self, *arguments):
        if len(arguments) > 1:
            raise TypeError("Wrong number or type of arguments for overloaded function 'LSET_Seq'.")
        if arguments:
            sequence = _sequence_argument(arguments[0], "LSET_Seq", 2)
            return LSEQ(layer for layer in sequence if layer in self._layers)
        return LSEQ(sorted(self._layers))

    def CuStack(self):
        return LSEQ(self._copper())

    def TechAndUserUIOrder(self):
        listed = [C.F_Adhes, C.B_Adhes, C.F_Paste, C.B_Paste, C.F_SilkS, C.B_SilkS, C.F_Mask, C.B_Mask, C.Dwgs_User, C.Cmts_User, C.Eco1_User, C.Eco2_User, C.Edge_Cuts, C.Margin, C.F_CrtYd, C.B_CrtYd, C.F_Fab, C.B_Fab]
        extra = [layer for layer in self._non_copper() if layer >= C.User_1]
        return LSEQ([layer for layer in listed if layer in self._layers] + extra)

    def UIOrder(self):
        return LSEQ(list(self.CuStack()) + list(self.TechAndUserUIOrder()))

    def SeqStackupTop2Bottom(self, aSelectedLayer=UNDEFINED_LAYER):
        selected = _layer_argument(aSelectedLayer, "LSET_SeqStackupTop2Bottom", 2)
        pick = lambda layers: [layer for layer in layers if layer in self._layers]
        sequence = pick([C.Edge_Cuts, C.Margin, C.Dwgs_User, C.Cmts_User, C.Eco1_User, C.Eco2_User])
        sequence += [layer for layer in self._non_copper() if layer >= C.User_1]
        sequence += pick([C.F_Fab, C.F_SilkS, C.F_Paste, C.F_Adhes, C.F_Mask, C.F_CrtYd])
        sequence += self._copper()
        sequence += pick([C.B_CrtYd, C.B_Mask, C.B_Adhes, C.B_Paste, C.B_SilkS, C.B_Fab])
        if selected != UNDEFINED_LAYER and selected in sequence:
            sequence.remove(selected)
            sequence.insert(0, selected)
        return LSEQ(sequence)

    def SeqStackupForPlotting(self):
        pick = lambda layers: [layer for layer in layers if layer in self._layers]
        sequence = pick([C.B_Cu, C.B_Mask, C.B_Paste, C.B_SilkS, C.B_Adhes, C.B_CrtYd, C.B_Fab])
        sequence += list(reversed([layer for layer in self._copper() if layer != C.B_Cu]))
        sequence += pick([C.F_Mask, C.F_Paste, C.F_SilkS, C.F_Adhes, C.F_CrtYd, C.F_Fab])
        sequence += pick([C.Dwgs_User, C.Cmts_User, C.Eco1_User, C.Eco2_User])
        sequence += list(reversed([layer for layer in self._non_copper() if layer >= C.User_1]))
        sequence += pick([C.Margin, C.Edge_Cuts])
        return LSEQ(sequence)

    def FmtBin(self):
        text = []
        for bit in range(self._bits.size):
            if bit:
                if not bit % 8:
                    text.append("|")
                elif not bit % 4:
                    text.append("_")
            text.append("1" if bit in self._layers else "0")
        return "".join(reversed(text))

    def FmtHex(self):
        size = self._bits.size
        nibbles = []
        for nibble in range((size + 3) // 4):
            index = 0
            for bit in range(4):
                position = nibble * 4 + bit
                if position >= size:
                    break
                if position in self._layers:
                    index |= 1 << bit
            if nibble and not nibble % 8:
                nibbles.append("_")
            nibbles.append("0123456789abcdef"[index])
        return "".join(reversed(nibbles))

    def ParseHex(self, aString):
        if not isinstance(aString, str):
            raise TypeError("in method 'LSET_ParseHex', argument 2 of type 'std::string const &'")
        data = aString.encode("utf-8")
        size = self._bits.size
        parsed = set()
        index = len(data) - 1
        nibble_index = 0
        while index > -1:
            character = data[index]
            index -= 1
            if character == ord("_"):
                continue
            if ord("0") <= character <= ord("9"):
                nibble = character - ord("0")
            elif ord("a") <= character <= ord("f"):
                nibble = character - ord("a") + 10
            elif ord("A") <= character <= ord("F"):
                nibble = character - ord("A") + 10
            else:
                break
            bit = nibble_index * 4
            offset = 0
            while bit < size and offset < 4:
                if nibble & (1 << offset):
                    parsed.add(bit)
                bit += 1
                offset += 1
            if bit >= size:
                break
            nibble_index += 1
        consumed = len(data) - 1 - index
        if consumed > 0:
            self._bits.layers = parsed
        return consumed


def _truncating_division(numerator, denominator):
    quotient = abs(numerator) // abs(denominator)
    return quotient if (numerator < 0) == (denominator < 0) else -quotient
