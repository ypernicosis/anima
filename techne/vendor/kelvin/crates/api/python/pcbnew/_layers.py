from kipy.proto.board import board_types_pb2 as enums_pb2

from . import _constants

_PROTO_TO_ID = {}
_ID_TO_PROTO = {}
for _value in enums_pb2.BoardLayer.DESCRIPTOR.values:
    if not _value.name.startswith("BL_"):
        continue
    _name = _value.name[3:]
    if hasattr(_constants, _name):
        _PROTO_TO_ID[_value.number] = getattr(_constants, _name)
        _ID_TO_PROTO[getattr(_constants, _name)] = _value.number

CANONICAL_NAMES = {
    _constants.F_Cu: "F.Cu",
    _constants.B_Cu: "B.Cu",
    _constants.F_Adhes: "F.Adhesive",
    _constants.B_Adhes: "B.Adhesive",
    _constants.F_Paste: "F.Paste",
    _constants.B_Paste: "B.Paste",
    _constants.F_SilkS: "F.Silkscreen",
    _constants.B_SilkS: "B.Silkscreen",
    _constants.F_Mask: "F.Mask",
    _constants.B_Mask: "B.Mask",
    _constants.Dwgs_User: "User.Drawings",
    _constants.Cmts_User: "User.Comments",
    _constants.Eco1_User: "User.Eco1",
    _constants.Eco2_User: "User.Eco2",
    _constants.Edge_Cuts: "Edge.Cuts",
    _constants.Margin: "Margin",
    _constants.F_CrtYd: "F.Courtyard",
    _constants.B_CrtYd: "B.Courtyard",
    _constants.F_Fab: "F.Fab",
    _constants.B_Fab: "B.Fab",
}
for _index in range(1, 31):
    CANONICAL_NAMES[getattr(_constants, f"In{_index}_Cu")] = f"In{_index}.Cu"
for _index in range(1, 10):
    CANONICAL_NAMES[getattr(_constants, f"User_{_index}")] = f"User.{_index}"


def layer_from_proto(value):
    return _PROTO_TO_ID.get(value, _constants.UNDEFINED_LAYER)


def layer_to_proto(layer_id):
    return _ID_TO_PROTO.get(layer_id, enums_pb2.BoardLayer.BL_UNDEFINED)


def canonical_layer_name(layer_id):
    return CANONICAL_NAMES.get(layer_id, "")


def layer_id_from_canonical_name(name):
    for layer_id, canonical in CANONICAL_NAMES.items():
        if canonical == name:
            return layer_id
    return _constants.UNDEFINED_LAYER


def is_copper_layer(layer_id):
    return layer_id in (_constants.F_Cu, _constants.B_Cu) or (
        _constants.In1_Cu <= layer_id <= _constants.In30_Cu and layer_id % 2 == 0
    )


def copper_layers_in_order(count):
    layers = [_constants.F_Cu]
    layers.extend(_constants.In1_Cu + 2 * index for index in range(count - 2))
    layers.append(_constants.B_Cu)
    return layers
