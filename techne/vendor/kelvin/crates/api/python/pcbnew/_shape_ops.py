import math

from . import _constants as C
from ._geometry import VECTOR2I, KiROUND, euclidean_norm
from ._seg import ECOORD_MAX, INT_MAX, SEG, _isqrt, _rescale
from ._shape_base import check_int, rotate_point, truncating_division

MIN_PRECISION_IU = 4


def _trunc_sqrt(value):
    return int(math.sqrt(float(value)))


def _square(value):
    return value * value


def _norm_squared(vector):
    return vector.x * vector.x + vector.y * vector.y


def _resolve_point(point):
    return VECTOR2I(point.x, point.y)


def _is_chain(shape):
    return shape.Type() == C.SH_LINE_CHAIN


def _is_rounded(shape):
    return shape.Type() == C.SH_RECT and shape._radius > 0


def _unsupported(shape):
    raise NotImplementedError(f"{type(shape).__name__} is not ported for this operation")


def seg_collide_actual(a, b, clearance):
    if clearance < 0:
        return False, 0
    if a.A == a.B:
        distance = b.Distance(a.A)
        return distance == 0 or distance < clearance, distance
    if b.A == b.B:
        distance = a.Distance(b.A)
        return distance == 0 or distance < clearance, distance
    if a.Intersects(b):
        return True, 0
    smallest = ECOORD_MAX
    for squared in (a.SquaredDistance(b.A), a.SquaredDistance(b.B), b.SquaredDistance(a.A), b.SquaredDistance(a.B)):
        if squared == 0:
            return True, 0
        smallest = min(smallest, squared)
    return smallest < clearance * clearance, _isqrt(smallest)


def chain_segment_count(chain):
    count = len(chain._points) - 1
    if chain._closed:
        count += 1
    return max(0, count)


def chain_segment(chain, index):
    points = chain._points
    if index == len(points) - 1 and chain._closed:
        return SEG(points[index], points[0])
    return SEG(points[index], points[index + 1])


def chain_segments(chain):
    return [chain_segment(chain, index) for index in range(chain_segment_count(chain))]


def edge_containing_point(chain, point, accuracy):
    threshold = accuracy + 1
    threshold_squared = threshold * threshold
    points = chain._points
    if not points:
        return -1
    if len(points) == 1:
        return 0 if _norm_squared(points[0] - point) <= threshold_squared else -1
    for index in range(chain_segment_count(chain)):
        segment = chain_segment(chain, index)
        if segment.A == point or segment.B == point:
            return index
        if segment.SquaredDistance(point) <= threshold_squared:
            return index
    return -1


def chain_point_inside(chain, point, accuracy=0, use_bbox_cache=False):
    if use_bbox_cache:
        cached = chain.GetCachedBBox()
        if cached is not None and not cached.Contains(point):
            return False
    points = chain._points
    if not chain._closed or len(points) < 3:
        return False
    inside = False
    count = len(points)
    index = 0
    while index < count:
        p1 = points[index]
        index += 1
        p2 = points[0 if index == count else index]
        diff = p2 - p1
        if diff.y == 0:
            continue
        crossing = _rescale(diff.x, point.y - p1.y, diff.y)
        if ((p1.y >= point.y) != (p2.y >= point.y)) and (point.x - p1.x < crossing):
            inside = not inside
    if accuracy <= 1:
        return inside
    return inside or edge_containing_point(chain, point, accuracy) >= 0


def chain_squared_distance(chain, point, outline_only=False):
    distance = ECOORD_MAX
    if chain._closed and chain_point_inside(chain, point) and not outline_only:
        return 0
    for segment in chain_segments(chain):
        distance = min(distance, segment.SquaredDistance(point))
    return distance


def chain_collide_point(chain, point, clearance, want_actual, want_location):
    if chain._closed and chain_point_inside(chain, point, clearance):
        return True, 0, point
    closest = ECOORD_MAX
    clearance_squared = _square(clearance)
    nearest = None
    for segment in chain_segments(chain):
        candidate = segment.NearestPoint(point)
        squared = _norm_squared(candidate - point)
        if squared < closest:
            nearest = candidate
            closest = squared
            if closest == 0:
                break
            if closest < clearance_squared and not want_actual:
                break
    if closest == 0 or closest < clearance_squared:
        return True, _trunc_sqrt(closest), nearest
    return False, None, None


def chain_collide_seg(chain, seg, clearance, want_actual, want_location):
    if chain._closed and chain_point_inside(chain, seg.A):
        return True, 0, seg.A
    closest = ECOORD_MAX
    clearance_squared = _square(clearance)
    nearest = None
    for segment in chain_segments(chain):
        squared = segment.SquaredDistance(seg)
        if squared < closest:
            if want_location:
                nearest = segment.NearestPoint(seg)
            closest = squared
            if closest == 0:
                break
            if closest < clearance_squared and not want_actual:
                break
    if closest == 0 or closest < clearance_squared:
        return True, _trunc_sqrt(closest), nearest
    return False, None, None


def rect_outline(rect):
    from ._shape import SHAPE_LINE_CHAIN

    if rect._radius > 0:
        from ._shape_engine import call, descriptor

        return SHAPE_LINE_CHAIN._from_state(call("shape", "RectOutline", None, descriptor(rect))[1])
    x, y = rect._p0.x, rect._p0.y
    chain = SHAPE_LINE_CHAIN()
    for corner in ((x, y), (x + rect._w, y), (x + rect._w, y + rect._h), (x, y + rect._h)):
        chain.Append(VECTOR2I(*corner))
    chain.SetClosed(True)
    return chain


def circle_intersect_line(circle, line):
    center = circle._center
    projected = line.LineProject(center)
    om_distance = euclidean_norm(projected.x - center.x, projected.y - center.y, True)
    if om_distance > circle._radius + MIN_PRECISION_IU:
        return []
    if circle._radius - MIN_PRECISION_IU <= om_distance <= circle._radius + MIN_PRECISION_IU:
        return [projected]
    along = _trunc_sqrt(circle._radius * circle._radius - om_distance * om_distance)
    vector = (line.B - line.A).Resize(along)
    return [vector + projected, VECTOR2I(-vector.x, -vector.y) + projected]


def circle_intersect_seg(circle, seg):
    return [point for point in circle_intersect_line(circle, seg) if seg.Contains(point)]


def circle_collide_seg(circle, seg, clearance, want_actual, want_location):
    min_dist = clearance + circle._radius
    nearest = seg.NearestPoint(circle._center)
    distance_squared = _norm_squared(nearest - circle._center)
    if distance_squared == 0 or distance_squared < _square(min_dist):
        location = None
        if want_location:
            points = circle_intersect_seg(circle, seg)
            location = points[0] if points and distance_squared == 0 else nearest
        actual = max(0, _trunc_sqrt(distance_squared) - circle._radius)
        return True, actual, location
    return False, None, None


def rect_collide_seg(rect, seg, clearance, want_actual, want_location):
    if rect._radius > 0:
        from ._shape_engine import call, encode, vector

        answer = call("chain", "CollideSeg", rect_outline(rect)._state(), encode(seg), clearance, want_actual, want_location)[1]
        if not answer["hit"]:
            return False, None, None
        return True, answer["actual"], vector(answer["location"])
    bbox = rect.BBox()
    if bbox.Contains(seg.A):
        return True, 0, seg.A
    if bbox.Contains(seg.B):
        return True, 0, seg.B
    x, y = rect._p0.x, rect._p0.y
    corners = [VECTOR2I(x, y), VECTOR2I(x, y + rect._h), VECTOR2I(x + rect._w, y + rect._h), VECTOR2I(x + rect._w, y), VECTOR2I(x, y)]
    closest = ECOORD_MAX
    nearest = None
    for index in range(4):
        side = SEG(corners[index], corners[index + 1])
        squared = side.SquaredDistance(seg)
        if squared < closest:
            if want_location:
                nearest = side.NearestPoint(seg)
            closest = squared
        elif want_location and squared == closest:
            candidate = side.NearestPoint(seg)
            if _norm_squared(candidate - seg.A) < _norm_squared(nearest - seg.A):
                nearest = candidate
    if closest == 0 or closest < _square(clearance):
        return True, _trunc_sqrt(closest), nearest
    return False, None, None


def segment_collide_point(shape, point, clearance, want_actual, want_location):
    min_dist = _half_width(shape) + clearance
    squared = shape._seg.SquaredDistance(point)
    if squared == 0 or squared < _square(min_dist):
        return True, max(0, _trunc_sqrt(squared) - _half_width(shape)), shape._seg.NearestPoint(point)
    return False, None, None


def _half_width(shape):
    return truncating_division(shape._width + 1, 2)


def _width_half(width):
    return truncating_division(width, 2)


def segment_collide_seg(shape, seg, clearance, want_actual, want_location):
    if seg.A == seg.B:
        return segment_collide_point(shape, seg.A, clearance, want_actual, want_location)
    min_dist = _half_width(shape) + clearance
    squared = shape._seg.SquaredDistance(seg)
    if squared == 0 or squared < _square(min_dist):
        return True, max(0, _trunc_sqrt(squared) - _half_width(shape)), shape._seg.NearestPoint(seg)
    return False, None, None


def compound_collide_seg(shape, seg, clearance, want_actual, want_location):
    closest_distance = INT_MAX
    nearest = VECTOR2I(0, 0)
    for item in shape._shapes:
        hit, actual, location = collide_seg(item, seg, clearance, want_actual or want_location, want_location)
        if hit:
            actual = actual if actual is not None else 0
            location = location if location is not None else VECTOR2I(0, 0)
            if actual < closest_distance:
                nearest = location
                closest_distance = actual
                if not want_location and not want_actual:
                    break
            elif want_location and actual == closest_distance:
                if (location - seg.A)._squared() < (nearest - seg.A)._squared():
                    nearest = location
    if closest_distance == 0 or closest_distance < clearance:
        return True, closest_distance if (want_actual or want_location) else None, nearest if want_location else None
    return False, None, None


def collide_seg(shape, seg, clearance, want_actual, want_location):
    kind = shape.Type()
    if kind == C.SH_COMPOUND:
        return compound_collide_seg(shape, seg, clearance, want_actual, want_location)
    if kind == C.SH_RECT:
        return rect_collide_seg(shape, seg, clearance, want_actual, want_location)
    if kind == C.SH_CIRCLE:
        return circle_collide_seg(shape, seg, clearance, want_actual, want_location)
    if kind == C.SH_SEGMENT:
        return segment_collide_seg(shape, seg, clearance, want_actual, want_location)
    if kind == C.SH_LINE_CHAIN:
        return chain_collide_seg(shape, seg, clearance, want_actual, want_location)
    _unsupported(shape)


def collide_point(shape, point, clearance, want_actual, want_location):
    kind = shape.Type()
    if kind == C.SH_SEGMENT:
        return segment_collide_point(shape, point, clearance, want_actual, want_location)
    if kind == C.SH_LINE_CHAIN:
        return chain_collide_point(shape, point, clearance, want_actual, want_location)
    return collide_seg(shape, SEG(point, point), clearance, want_actual, want_location)


def pushout_force(circle, seg, clearance):
    force = VECTOR2I(0, 0)
    center = circle._center
    nearest = seg.NearestPoint(center)
    distance = (nearest - center).EuclideanNorm()
    min_dist = clearance + circle._radius
    if distance < min_dist:
        for correction in range(5):
            force = (center - nearest).Resize(min_dist - distance + correction)
            if seg.Distance(center + force) >= min_dist:
                break
    return force


def collide_circle_circle(a, b, clearance, want_actual, want_location, want_mtv):
    min_dist = clearance + a._radius + b._radius
    delta = b._center - a._center
    distance_squared = _norm_squared(delta)
    if distance_squared == 0 or distance_squared < min_dist * min_dist:
        actual = max(0, _trunc_sqrt(distance_squared) - a._radius - b._radius)
        center = a._center + b._center
        location = VECTOR2I(_truncating_half(center.x), _truncating_half(center.y))
        mtv = delta.Resize(int(min_dist - math.sqrt(distance_squared) + 3)) if want_mtv else None
        return True, actual, location, mtv
    return False, None, None, None


def _truncating_half(value):
    return KiROUND(value / 2)


def collide_rect_circle(a, b, clearance, want_actual, want_location, want_mtv):
    if a._radius > 0:
        from ._shape_engine import engine_collide

        return engine_collide(a, b, clearance, want_actual, want_location, want_mtv)
    center = b._center
    p0 = a._p0
    size = a.GetSize()
    radius = b._radius
    min_dist = clearance + radius
    min_dist_squared = _square(min_dist)
    corners = [VECTOR2I(p0.x, p0.y), VECTOR2I(p0.x, p0.y + size.y), VECTOR2I(p0.x + size.x, p0.y + size.y), VECTOR2I(p0.x + size.x, p0.y), VECTOR2I(p0.x, p0.y)]
    nearest_side = ECOORD_MAX
    nearest = None
    inside = p0.x <= center.x <= p0.x + size.x and p0.y <= center.y <= p0.y + size.y
    if inside and not want_actual and not want_location and not want_mtv:
        return True, None, None, None
    for index in range(4):
        side = SEG(corners[index], corners[index + 1])
        point = side.NearestPoint(center)
        side_squared = _norm_squared(point - center)
        if side_squared < nearest_side:
            nearest = point
            nearest_side = side_squared
            if want_mtv:
                continue
            if nearest_side == 0:
                break
            if nearest_side < min_dist_squared and not want_actual:
                break
    if inside or nearest_side == 0 or nearest_side < min_dist_squared:
        actual = max(0, _trunc_sqrt(nearest_side) - radius)
        mtv = None
        if want_mtv:
            delta = center - nearest
            if inside:
                length = abs(int(min_dist + 1 + math.sqrt(nearest_side))) + 1
                resized = delta.Resize(length)
                mtv = VECTOR2I(-resized.x, -resized.y)
            else:
                mtv = delta.Resize(abs(int(min_dist + 1 - math.sqrt(nearest_side))) + 1)
        return True, actual, nearest, mtv
    return False, None, None, None


def collide_circle_segment(a, b, clearance, want_actual, want_location, want_mtv):
    half = _width_half(b._width)
    hit, actual, location = circle_collide_seg(a, b._seg, clearance + half, want_actual, want_location)
    if not hit:
        return False, None, None, None
    mtv = None
    if want_mtv:
        force = pushout_force(a, b._seg, clearance + half)
        mtv = VECTOR2I(-force.x, -force.y)
    if want_actual:
        actual = max(0, actual - half)
    return True, actual, location, mtv


def _collide_with_segment_shape(first, segment, clearance, want_actual, want_location, collide_seg_function):
    hit, actual, location = collide_seg_function(first, segment._seg, clearance + _width_half(segment._width), want_actual, want_location)
    if hit and want_actual:
        actual = max(0, actual - _width_half(segment._width))
    return hit, actual, location, None


def collide_segment_segment(a, b, clearance, want_actual, want_location, want_mtv):
    return _collide_with_segment_shape(a, b, clearance, want_actual, want_location, segment_collide_seg)


def collide_rect_segment(a, b, clearance, want_actual, want_location, want_mtv):
    if a._radius > 0:
        return collide_chain_segment(rect_outline(a), b, clearance, want_actual, want_location, want_mtv)
    return _collide_with_segment_shape(a, b, clearance, want_actual, want_location, rect_collide_seg)


def collide_chain_segment(a, b, clearance, want_actual, want_location, want_mtv):
    return _collide_with_segment_shape(a, b, clearance, want_actual, want_location, chain_collide_seg)


def collide_chain_chain(a, b, clearance, want_actual, want_location, want_mtv):
    closest = INT_MAX
    nearest = None
    points_a, points_b = a._points, b._points
    if b._closed and points_a and chain_point_inside(b, points_a[0]):
        closest = 0
        nearest = points_a[0]
    elif a._closed and points_b and chain_point_inside(a, points_b[0]):
        closest = 0
        nearest = points_b[0]
    else:
        key = lambda segment: (segment.A.x, segment.A.y)
        segments_a = sorted(chain_segments(a), key=key)
        segments_b = sorted(chain_segments(b), key=key)
        for segment_a in segments_a:
            for segment_b in segments_b:
                hit, distance = seg_collide_actual(segment_a, segment_b, clearance)
                if hit:
                    if distance < closest:
                        nearest = segment_a.NearestPoint(segment_b)
                        closest = distance
                    if closest == 0:
                        break
                    if not want_actual:
                        break
    if closest == 0 or closest < clearance:
        return True, closest, nearest, None
    return False, None, None, None


def collide_rect_chain(a, b, clearance, want_actual, want_location, want_mtv):
    if a._radius > 0:
        return collide_chain_chain(rect_outline(a), b, clearance, want_actual, want_location, want_mtv)
    closest = INT_MAX
    nearest = None
    if b._closed and chain_point_inside(b, a.Centre()):
        nearest = a.Centre()
        closest = 0
    else:
        for segment in chain_segments(b):
            hit, distance, location = rect_collide_seg(a, segment, clearance, want_actual or want_location, want_location)
            if hit:
                if distance < closest:
                    nearest = location
                    closest = distance
                if closest == 0:
                    break
                if not want_actual:
                    break
    if closest == 0 or closest < clearance:
        return True, closest, nearest, None
    return False, None, None, None


def collide_rect_rect(a, b, clearance, want_actual, want_location, want_mtv):
    if clearance or want_actual or want_location or want_mtv or a._radius > 0 or b._radius > 0:
        return collide_chain_chain(rect_outline(a), rect_outline(b), clearance, want_actual, want_location, want_mtv)
    return a.BBox().Intersects(b.BBox()), None, None, None


def collide_circle_chain(a, b, clearance, want_actual, want_location, want_mtv):
    closest = INT_MAX
    nearest = None
    if b._closed and chain_point_inside(b, a._center):
        nearest = a._center
        closest = 0
    else:
        for segment in chain_segments(b):
            hit, distance, location = circle_collide_seg(a, segment, clearance, want_actual or want_location, want_location)
            if hit:
                if distance < closest:
                    nearest = location
                    closest = distance
                if closest == 0:
                    break
                if not want_actual:
                    break
    if closest == 0 or closest < clearance:
        return True, closest, nearest, None
    return False, None, None, None


_PAIRS = {}


def _register(kind_a, kind_b, function, reverse=False):
    _PAIRS[(kind_a, kind_b)] = (function, reverse)


_register(C.SH_RECT, C.SH_RECT, collide_rect_rect)
_register(C.SH_RECT, C.SH_CIRCLE, collide_rect_circle)
_register(C.SH_RECT, C.SH_LINE_CHAIN, collide_rect_chain)
_register(C.SH_RECT, C.SH_SEGMENT, collide_rect_segment)
_register(C.SH_CIRCLE, C.SH_RECT, collide_rect_circle, True)
_register(C.SH_CIRCLE, C.SH_CIRCLE, collide_circle_circle)
_register(C.SH_CIRCLE, C.SH_LINE_CHAIN, collide_circle_chain)
_register(C.SH_CIRCLE, C.SH_SEGMENT, collide_circle_segment)
_register(C.SH_LINE_CHAIN, C.SH_RECT, collide_rect_chain, True)
_register(C.SH_LINE_CHAIN, C.SH_CIRCLE, collide_circle_chain, True)
_register(C.SH_LINE_CHAIN, C.SH_LINE_CHAIN, collide_chain_chain)
_register(C.SH_LINE_CHAIN, C.SH_SEGMENT, collide_chain_segment)
_register(C.SH_SEGMENT, C.SH_RECT, collide_rect_segment, True)
_register(C.SH_SEGMENT, C.SH_CIRCLE, collide_circle_segment, True)
_register(C.SH_SEGMENT, C.SH_LINE_CHAIN, collide_chain_segment, True)
_register(C.SH_SEGMENT, C.SH_SEGMENT, collide_segment_segment)


def collide_shapes(a, b, clearance, want_actual, want_location, want_mtv):
    if a.Type() != C.SH_COMPOUND and b.Type() != C.SH_COMPOUND:
        return collide_single_shapes(a, b, clearance, want_actual, want_location, want_mtv)
    if a.Type() == C.SH_COMPOUND and b.Type() == C.SH_COMPOUND:
        pairs = [(elem_a, elem_b) for elem_a in a._shapes for elem_b in b._shapes]
    elif a.Type() == C.SH_COMPOUND:
        pairs = [(elem_a, b) for elem_a in a._shapes]
    else:
        pairs = [(a, elem_b) for elem_b in b._shapes]
    current_actual = INT_MAX
    current_location = VECTOR2I(0, 0)
    current_mtv = VECTOR2I(0, 0)
    colliding = False
    for elem_a, elem_b in pairs:
        hit, actual, location, mtv = collide_single_shapes(elem_a, elem_b, clearance, want_actual or want_location, want_location, want_mtv)
        if hit:
            actual = actual if actual is not None else 0
            if actual < current_actual:
                current_actual = actual
                current_location = location if location is not None else VECTOR2I(0, 0)
            if want_mtv and mtv is not None and mtv._squared() > current_mtv._squared():
                current_mtv = mtv
            colliding = True
            if not (want_actual and current_actual > 0) and not want_mtv:
                break
    if not colliding:
        return False, None, None, None
    return True, current_actual if (want_actual or want_location) else None, current_location if want_location else None, current_mtv if want_mtv else None


def collide_single_shapes(a, b, clearance, want_actual, want_location, want_mtv):
    entry = _PAIRS.get((a.Type(), b.Type()))
    if getattr(a, "_arcs", None) or getattr(b, "_arcs", None) or _is_rounded(a) or _is_rounded(b):
        entry = None
    if a.Type() == C.SH_NULL or b.Type() == C.SH_NULL:
        return False, None, None, None
    if entry is None:
        from ._shape_engine import engine_collide

        return engine_collide(a, b, clearance, want_actual, want_location, want_mtv)
    function, reverse = entry
    if reverse:
        hit, actual, location, mtv = function(b, a, clearance, want_actual, want_location, want_mtv)
        if hit and mtv is not None:
            mtv = VECTOR2I(-mtv.x, -mtv.y)
        return hit, actual, location, mtv
    return function(a, b, clearance, want_actual, want_location, want_mtv)


def _assign(target, value):
    if target is not None and value is not None:
        target.x, target.y = value.x, value.y


def _clearance_argument(shape, value, position):
    return check_int(value, f"{type(shape).__name__}_Collide", position)


def _location_argument(shape, value, position):
    if value is None:
        return None
    if not isinstance(value, VECTOR2I):
        raise TypeError(f"in method '{type(shape).__name__}_Collide', argument {position} of type 'VECTOR2I *'")
    return value


def _actual_argument(shape, value, position):
    if value is not None:
        raise TypeError(f"in method '{type(shape).__name__}_Collide', argument {position} of type 'int *'")


def collide_call(shape, arguments):
    from ._shape_base import SHAPE

    name = f"{type(shape).__name__}_Collide"
    if not arguments or len(arguments) > 5:
        raise TypeError(f"Wrong number or type of arguments for overloaded function '{name}'.")
    first = arguments[0]
    if isinstance(first, SEG):
        form = "seg"
    elif isinstance(first, VECTOR2I):
        form = "point"
    elif isinstance(first, SHAPE):
        form = "shape"
    else:
        raise TypeError(f"in method '{name}', argument 2 of type 'SHAPE const *'")
    if form not in shape._collide_forms:
        raise TypeError(f"in method '{name}', argument 2 of type '{'SEG const &' if shape._collide_forms == ('seg',) else 'SHAPE const *'}'")
    rest = arguments[1:]
    if form == "shape" and len(rest) == 2 and isinstance(rest[1], VECTOR2I):
        clearance = _clearance_argument(shape, rest[0], 3)
        hit, _, _, mtv = collide_shapes(shape, first, clearance, False, False, True)
        if hit:
            _assign(rest[1], mtv)
        return hit
    if len(rest) > 3:
        raise TypeError(f"Wrong number or type of arguments for overloaded function '{name}'.")
    clearance = _clearance_argument(shape, rest[0], 3) if len(rest) > 0 else 0
    if len(rest) > 1:
        _actual_argument(shape, rest[1], 4)
    location_target = _location_argument(shape, rest[2], 5) if len(rest) > 2 else None
    want_location = location_target is not None
    if form == "shape":
        hit, _, location, _ = collide_shapes(shape, first, clearance, False, want_location, False)
    elif form == "seg":
        hit, _, location = collide_seg(shape, first, clearance, False, want_location)
    else:
        hit, _, location = collide_point(shape, first, clearance, False, want_location)
    if hit:
        _assign(location_target, location)
    return hit


def get_clearance(shape, other):
    from ._shape_base import SHAPE

    if not isinstance(other, SHAPE):
        raise TypeError("in method 'SHAPE_GetClearance', argument 2 of type 'SHAPE const *'")
    actual_clearance = INT_MAX
    hit, actual, _, _ = collide_shapes(shape, other, INT_MAX // 2, True, False, False)
    temp = actual if hit and actual is not None else 0
    if temp < actual_clearance:
        actual_clearance = temp
    return actual_clearance


def _nearest_circle_circle(a, b):
    delta = b._center - a._center
    distance = delta.EuclideanNorm()
    if distance == 0:
        return a._center + VECTOR2I(a._radius, 0), b._center + VECTOR2I(b._radius, 0)
    resized_b = delta.Resize(b._radius)
    return a._center + delta.Resize(a._radius), b._center - resized_b


def _nearest_circle_rect(circle, rect):
    c = circle._center
    p0 = rect._p0
    size = rect.GetSize()
    point_b = VECTOR2I(max(p0.x, min(c.x, p0.x + size.x)), max(p0.y, min(c.y, p0.y + size.y)))
    if point_b == c:
        to_left = c.x - p0.x
        to_right = p0.x + size.x - c.x
        to_top = c.y - p0.y
        to_bottom = p0.y + size.y - c.y
        smallest = min(to_left, to_right, to_top, to_bottom)
        if smallest == to_left:
            return c - VECTOR2I(circle._radius, 0), VECTOR2I(p0.x, c.y)
        if smallest == to_right:
            return c + VECTOR2I(circle._radius, 0), VECTOR2I(p0.x + size.x, c.y)
        if smallest == to_top:
            return c - VECTOR2I(0, circle._radius), VECTOR2I(c.x, p0.y)
        return c + VECTOR2I(0, circle._radius), VECTOR2I(c.x, p0.y + size.y)
    return c + (point_b - c).Resize(circle._radius), point_b


def _nearest_circle_seg(circle, seg):
    point_b = seg.NearestPoint(circle._center)
    if point_b == circle._center:
        direction = (seg.B - seg.A).Perpendicular().Resize(circle._radius)
    else:
        direction = (point_b - circle._center).Resize(circle._radius)
    return circle._center + direction, point_b


def _nearest_seg_seg(a, b):
    point_a = a.NearestPoint(b)
    return point_a, b.NearestPoint(point_a)


def _best(candidates):
    best = None
    best_squared = ECOORD_MAX
    for point_a, point_b in candidates:
        squared = _norm_squared(point_b - point_a)
        if squared < best_squared:
            best_squared = squared
            best = (point_a, point_b)
    return best


def _nearest_seg_chain(seg, chain):
    return _best(_nearest_seg_seg(seg, segment) for segment in chain_segments(chain))


def _nearest_circle_chain(circle, chain):
    return _best(_nearest_circle_seg(circle, segment) for segment in chain_segments(chain))


def _nearest_chain_chain(a, b):
    segments_b = chain_segments(b)
    return _best(_nearest_seg_seg(segment_a, segment_b) for segment_a in chain_segments(a) for segment_b in segments_b)


def _widen(points, shape):
    point_a, point_b = points
    point_a = point_a + (point_b - point_a).Resize(_width_half(shape._width))
    return point_a, point_b


def _swap(points):
    return None if points is None else (points[1], points[0])


def _nearest_rect_rect(a, b):
    return _nearest_chain_chain(rect_outline(a), rect_outline(b))


def _nearest_rect_seg(rect, seg):
    return _swap(_nearest_seg_chain(seg, rect_outline(rect)))


def _nearest_rect_chain(rect, chain):
    return _nearest_chain_chain(rect_outline(rect), chain)


def _nearest_segment_circle(segment, circle):
    points = _swap(_nearest_circle_seg(circle, segment._seg))
    return _widen(points, segment)


def _nearest_segment_rect(segment, rect):
    points = _swap(_nearest_rect_seg(rect, segment._seg))
    return _widen(points, segment)


def _nearest_segment_segment(a, b):
    point_a, point_b = _nearest_seg_seg(a._seg, b._seg)
    point_a = point_a + (point_b - point_a).Resize(_width_half(a._width))
    point_b = point_b + (point_a - point_b).Resize(_width_half(b._width))
    return point_a, point_b


def _nearest_segment_chain(segment, chain):
    points = _nearest_seg_chain(segment._seg, chain)
    return None if points is None else _widen(points, segment)


_NEAREST = {}


def _register_nearest(kind_a, kind_b, function, reverse=False):
    _NEAREST[(kind_a, kind_b)] = (function, reverse)


_register_nearest(C.SH_RECT, C.SH_RECT, _nearest_rect_rect)
_register_nearest(C.SH_RECT, C.SH_CIRCLE, _nearest_circle_rect, True)
_register_nearest(C.SH_RECT, C.SH_LINE_CHAIN, _nearest_rect_chain)
_register_nearest(C.SH_RECT, C.SH_SEGMENT, _nearest_segment_rect, True)
_register_nearest(C.SH_CIRCLE, C.SH_RECT, _nearest_circle_rect)
_register_nearest(C.SH_CIRCLE, C.SH_CIRCLE, _nearest_circle_circle)
_register_nearest(C.SH_CIRCLE, C.SH_LINE_CHAIN, _nearest_circle_chain)
_register_nearest(C.SH_CIRCLE, C.SH_SEGMENT, _nearest_segment_circle, True)
_register_nearest(C.SH_LINE_CHAIN, C.SH_RECT, _nearest_rect_chain, True)
_register_nearest(C.SH_LINE_CHAIN, C.SH_CIRCLE, _nearest_circle_chain, True)
_register_nearest(C.SH_LINE_CHAIN, C.SH_LINE_CHAIN, _nearest_chain_chain)
_register_nearest(C.SH_LINE_CHAIN, C.SH_SEGMENT, _nearest_segment_chain, True)
_register_nearest(C.SH_SEGMENT, C.SH_RECT, _nearest_segment_rect)
_register_nearest(C.SH_SEGMENT, C.SH_CIRCLE, _nearest_segment_circle)
_register_nearest(C.SH_SEGMENT, C.SH_LINE_CHAIN, _nearest_segment_chain)
_register_nearest(C.SH_SEGMENT, C.SH_SEGMENT, _nearest_segment_segment)


def nearest_points_call(shape, other, point_this, point_other):
    from ._shape_base import SHAPE

    if not isinstance(other, SHAPE):
        raise TypeError("in method 'SHAPE_NearestPoints', argument 2 of type 'SHAPE const *'")
    for position, value in ((3, point_this), (4, point_other)):
        if not isinstance(value, VECTOR2I):
            raise TypeError(f"in method 'SHAPE_NearestPoints', argument {position} of type 'VECTOR2I &'")
    entry = _NEAREST.get((shape.Type(), other.Type()))
    if getattr(shape, "_arcs", None) or getattr(other, "_arcs", None) or _is_rounded(shape) or _is_rounded(other):
        entry = None
    if entry is None:
        from ._shape_engine import engine_nearest_points

        return engine_nearest_points(shape, other, point_this, point_other)
    function, reverse = entry
    if reverse:
        points = _swap(function(other, shape))
    else:
        points = function(shape, other)
    if points is None:
        return False
    _assign(point_this, points[0])
    _assign(point_other, points[1])
    return True


def polygon_outline(shape, error=0):
    from ._shape import SHAPE_POLY_SET

    buffer = SHAPE_POLY_SET()
    shape.TransformToPolygon(buffer, error, C.ERROR_INSIDE)
    return buffer


def squared_distance(shape, point, outline_only):
    if not isinstance(point, VECTOR2I):
        raise TypeError(f"in method '{type(shape).__name__}_SquaredDistance', argument 2 of type 'VECTOR2I const &'")
    if _is_chain(shape):
        return chain_squared_distance(shape, point, outline_only)
    buffer = polygon_outline(shape)
    if buffer.OutlineCount() < 1:
        return ECOORD_MAX
    return chain_squared_distance(buffer.Outline(0), point, outline_only)


def point_inside(shape, point, accuracy, use_bbox_cache=False):
    if not isinstance(point, VECTOR2I):
        raise TypeError(f"in method '{type(shape).__name__}_PointInside', argument 2 of type 'VECTOR2I const &'")
    accuracy = check_int(accuracy, f"{type(shape).__name__}_PointInside", 3)
    if _is_chain(shape):
        return chain_point_inside(shape, point, accuracy, use_bbox_cache)
    buffer = polygon_outline(shape, accuracy)
    if buffer.OutlineCount() < 1:
        return False
    return chain_point_inside(buffer.Outline(0), point, accuracy, use_bbox_cache)


def transform_circle_to_polygon(buffer, center, radius, error, error_loc, min_segment_count=0):
    from ._geometry import EDA_ANGLE, KiROUND

    radius_for_count = max(1, radius)
    error_for_count = max(1, error)
    relative_error = error_for_count / radius_for_count
    cosine = 1.0 - relative_error
    increment = 180 / math.pi * (math.acos(cosine) if -1.0 <= cosine <= 1.0 else math.nan) * 2
    increment = min(360.0 / 8, increment)
    count = max(KiROUND(abs(360.0) / increment), 2)
    count = max(min_segment_count, count)
    count = (count + 7) // 8 * 8
    delta = EDA_ANGLE(360.0 / count)
    if error_loc == C.ERROR_OUTSIDE:
        alpha = math.pi / (count if count > 2 else 3)
        delta_radius = KiROUND(abs(radius * (1 - 1 / math.cos(alpha))))
        radius += delta_radius
    buffer.NewOutline()
    angle = EDA_ANGLE(delta.AsDegrees() / 2)
    while angle.AsDegrees() < 360.0:
        corner = rotate_point(VECTOR2I(radius, 0), VECTOR2I(0, 0), angle)
        buffer.Append(corner.x + center.x, corner.y + center.y)
        angle = EDA_ANGLE(angle.AsDegrees() + delta.AsDegrees())
    corner = rotate_point(VECTOR2I(radius, 0), VECTOR2I(0, 0), EDA_ANGLE(delta.AsDegrees() / 2))
    buffer.Append(corner.x + center.x, corner.y + center.y)

