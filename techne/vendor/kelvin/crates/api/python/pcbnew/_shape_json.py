from ._geometry import VECTOR2I


def _vector(pair):
    return VECTOR2I(pair[0], pair[1])


def _chain(node):
    from ._shape import SHAPE_LINE_CHAIN

    return SHAPE_LINE_CHAIN([_vector(point) for point in node["points"]], node["closed"])


def polygons_to_outlines(polygons):
    return [(_chain(polygon["outline"]), [_chain(hole) for hole in polygon["holes"]]) for polygon in polygons]


def build_shape(node):
    from ._shape import SHAPE_COMPOUND, SHAPE_LINE_CHAIN, SHAPE_POLY_SET
    from ._shape_arc import SHAPE_ARC
    from ._shape_base import SHAPE, as_shape_view
    from ._shape_simple import SHAPE_CIRCLE, SHAPE_RECT, SHAPE_SEGMENT

    kind = node["type"]
    if kind == "rect":
        position, size = _vector(node["position"]), _vector(node["size"])
        return as_shape_view(SHAPE_RECT(position, size.x, size.y))
    if kind == "segment":
        return as_shape_view(SHAPE_SEGMENT(_vector(node["a"]), _vector(node["b"]), node["width"]))
    if kind == "circle":
        return as_shape_view(SHAPE_CIRCLE(_vector(node["center"]), node["radius"]))
    if kind == "arc":
        return as_shape_view(SHAPE_ARC._from_state([*node["start"], *node["mid"], *node["end"], node["width"]]))
    if kind == "chain":
        return as_shape_view(_chain(node["chain"]))
    if kind == "simple":
        return as_shape_view(SHAPE_LINE_CHAIN([_vector(point) for point in node["points"]], True))
    if kind == "poly":
        return as_shape_view(SHAPE_POLY_SET(polygons_to_outlines(node["polygons"])))
    if kind == "compound":
        return as_shape_view(SHAPE_COMPOUND._from(build_shape(child) for child in node["shapes"]))
    return as_shape_view(SHAPE.__new__(SHAPE))
