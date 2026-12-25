import re

from . import _constants as C
from ._geometry import KiROUND
from ._layer_ids import IsCopperLayer

COPPER_DEFAULT_THICKNESS = 35000
MASK_DEFAULT_THICKNESS = 10000
UNDEFINED = C.UNDEFINED_LAYER


def _copper_id(name):
    if name == "F.Cu":
        return C.F_Cu
    if name == "B.Cu":
        return C.B_Cu
    match = re.fullmatch(r"In(\d+)\.Cu", name)
    return 2 + 2 * int(match.group(1)) if match else None


def _stackup_text(text):
    start = text.find("(stackup")
    if start < 0:
        return None
    depth = 0
    in_string = False
    for index in range(start, len(text)):
        char = text[index]
        if char == '"':
            in_string = not in_string
        elif not in_string:
            if char == "(":
                depth += 1
            elif char == ")":
                depth -= 1
                if depth == 0:
                    return text[start : index + 1]
    return None


def _parse_items(block):
    items = []
    depth = 0
    in_string = False
    start = None
    for index, char in enumerate(block):
        if char == '"':
            in_string = not in_string
        elif not in_string:
            if char == "(":
                depth += 1
                if depth == 2:
                    start = index
            elif char == ")":
                if depth == 2 and start is not None:
                    chunk = block[start : index + 1]
                    if chunk.startswith("(layer"):
                        items.append(chunk)
                    start = None
                depth -= 1
    result = []
    for chunk in items:
        name = re.match(r'\(layer\s+"([^"]*)"', chunk)
        if name is None:
            continue
        layer = _copper_id(name.group(1))
        if layer is None:
            if name.group(1).startswith("dielectric"):
                layer = UNDEFINED
            else:
                continue
        thicknesses = [KiROUND(float(value) * 1e6) for value in re.findall(r"\(thickness\s+([-0-9.eE]+)", chunk)]
        result.append((layer, thicknesses or [0]))
    return result


def _default_items(board):
    settings = board.GetDesignSettings()
    enabled = [int(layer) for layer in board.GetEnabledLayers().Seq()]
    copper = sorted((layer for layer in enabled if IsCopperLayer(layer)), key=lambda layer: (layer == C.B_Cu, layer))
    count = board.GetCopperLayerCount()
    thickness = settings.GetBoardThickness() if hasattr(settings, "GetBoardThickness") else settings.m_BoardThickness
    masks = len([layer for layer in (C.F_Mask, C.B_Mask) if layer in enabled])
    dielectric = thickness - COPPER_DEFAULT_THICKNESS * count - MASK_DEFAULT_THICKNESS * masks
    dielectric = int(dielectric / max(1, count - 1))
    items = []
    for layer in copper:
        items.append((layer, [COPPER_DEFAULT_THICKNESS]))
        if layer == C.B_Cu:
            break
        items.append((UNDEFINED, [dielectric]))
    return items


def stackup_items(board):
    cache = board._cache
    if "stackup_items" not in cache:
        text = ""
        try:
            with open(board._session.filename, encoding="utf-8") as handle:
                text = handle.read()
        except (OSError, AttributeError):
            pass
        block = _stackup_text(text)
        items = _parse_items(block) if block is not None else None
        cache["stackup_items"] = items if items else _default_items(board)
    return cache["stackup_items"]


def layer_distance(board, first, second):
    if first == second:
        return 0
    if second != C.B_Cu and (second < first or first == C.B_Cu):
        first, second = second, first
    total = 0
    started = False
    half = False
    for layer, thicknesses in stackup_items(board):
        if layer != UNDEFINED and not IsCopperLayer(layer):
            continue
        if not started and layer != UNDEFINED and layer == first:
            started = True
            if first not in (C.F_Cu, C.B_Cu):
                half = True
        elif not started:
            continue
        if started and layer != UNDEFINED and layer == second:
            if second not in (C.F_Cu, C.B_Cu):
                half = True
        for thickness in thicknesses:
            total += int(thickness / 2) if half else thickness
        half = False
        if layer != UNDEFINED and layer == second:
            break
    return total
