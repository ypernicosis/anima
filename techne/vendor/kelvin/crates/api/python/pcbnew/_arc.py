import math
import sys

EPSILON = sys.float_info.epsilon
INT_MIN = -(2**31)
INT_MAX = 2**31 - 1


def _div(numerator, denominator):
    if denominator == 0.0:
        if numerator == 0.0 or numerator != numerator:
            return math.nan
        negative = (numerator < 0) != (math.copysign(1.0, denominator) < 0)
        return -math.inf if negative else math.inf
    return numerator / denominator


def _sqrt(value):
    return math.sqrt(value) if value >= 0.0 else math.nan


def _norm(x, y):
    return _hypot(x, y)


def _hypot(x, y):
    if x != x or y != y:
        return math.nan
    return math.hypot(x, y)


def _round_half_away(value):
    magnitude = abs(value)
    whole = math.floor(magnitude)
    rounded = whole + 1 if magnitude - whole >= 0.5 else whole
    return int(rounded) if value >= 0 else -int(rounded)


def calc_arc_center_double(start, mid, end):
    start_x, start_y = float(start[0]), float(start[1])
    mid_x, mid_y = float(mid[0]), float(mid[1])
    end_x, end_y = float(end[0]), float(end[1])
    if max(start_x, mid_x, end_x) - min(start_x, mid_x, end_x) < 5.0 and max(start_y, mid_y, end_y) - min(start_y, mid_y, end_y) < 5.0:
        return (start_x + mid_x + end_x) / 3.0, (start_y + mid_y + end_y) / 3.0
    y_delta_21 = mid_y - start_y
    x_delta_21 = mid_x - start_x
    y_delta_32 = end_y - mid_y
    x_delta_32 = end_x - mid_x
    if (x_delta_21 == 0.0 and y_delta_32 == 0.0) or (y_delta_21 == 0.0 and x_delta_32 == 0.0):
        return (start_x + end_x) / 2.0, (start_y + end_y) / 2.0
    if x_delta_21 == 0.0:
        x_delta_21 = EPSILON
    if x_delta_32 == 0.0:
        x_delta_32 = -EPSILON
    a_slope = y_delta_21 / x_delta_21
    b_slope = y_delta_32 / x_delta_32
    da_slope = a_slope * _norm(_div(0.5, y_delta_21), _div(0.5, x_delta_21))
    db_slope = b_slope * _norm(_div(0.5, y_delta_32), _div(0.5, x_delta_32))
    if a_slope == b_slope:
        if start_x == end_x and start_y == end_y:
            return (start_x + mid_x) / 2.0, (start_y + mid_y) / 2.0
        a_slope += EPSILON
        b_slope -= EPSILON
    if a_slope == 0.0:
        a_slope = 1e-10
    if b_slope == 0.0:
        b_slope = 1e-10
    sqrt_half = math.sqrt(0.5)
    ab_slope_start_end_y = a_slope * b_slope * (start_y - end_y)
    dab_slope_start_end_y = ab_slope_start_end_y * _sqrt(
        _div(da_slope, a_slope) * _div(da_slope, a_slope)
        + _div(db_slope, b_slope) * _div(db_slope, b_slope)
        + _div(sqrt_half, start_y - end_y) * _div(sqrt_half, start_y - end_y)
    )
    b_slope_start_mid_x = b_slope * (start_x + mid_x)
    db_slope_start_mid_x = b_slope_start_mid_x * _sqrt(
        _div(db_slope, b_slope) * _div(db_slope, b_slope) + _div(sqrt_half, start_x + mid_x) * _div(sqrt_half, start_x + mid_x)
    )
    a_slope_mid_end_x = a_slope * (mid_x + end_x)
    da_slope_mid_end_x = a_slope_mid_end_x * _sqrt(
        _div(da_slope, a_slope) * _div(da_slope, a_slope) + _div(sqrt_half, mid_x + end_x) * _div(sqrt_half, mid_x + end_x)
    )
    twice_ba_slope_diff = 2 * (b_slope - a_slope)
    dtwice_ba_slope_diff = 2 * _sqrt(db_slope * db_slope + da_slope * da_slope)
    center_numerator_x = ab_slope_start_end_y + b_slope_start_mid_x - a_slope_mid_end_x
    d_center_numerator_x = _sqrt(
        dab_slope_start_end_y * dab_slope_start_end_y + db_slope_start_mid_x * db_slope_start_mid_x + da_slope_mid_end_x * da_slope_mid_end_x
    )
    center_x = _div(ab_slope_start_end_y + b_slope_start_mid_x - a_slope_mid_end_x, twice_ba_slope_diff)
    d_center_x = center_x * _sqrt(
        _div(d_center_numerator_x, center_numerator_x) * _div(d_center_numerator_x, center_numerator_x)
        + _div(dtwice_ba_slope_diff, twice_ba_slope_diff) * _div(dtwice_ba_slope_diff, twice_ba_slope_diff)
    )
    center_numerator_y = (start_x + mid_x) / 2.0 - center_x
    d_center_numerator_y = _sqrt(1.0 / 8.0 + d_center_x * d_center_x)
    center_first_term = _div(center_numerator_y, a_slope)
    dcenter_first_term_y = center_first_term * _sqrt(
        _div(d_center_numerator_y, center_numerator_y) * _div(d_center_numerator_y, center_numerator_y)
        + _div(da_slope, a_slope) * _div(da_slope, a_slope)
    )
    center_y = center_first_term + (start_y + mid_y) / 2.0
    d_center_y = _sqrt(dcenter_first_term_y * dcenter_first_term_y + 1.0 / 8.0)
    rounded100_x = math.floor((center_x + 50.0) / 100.0) * 100.0
    rounded100_y = math.floor((center_y + 50.0) / 100.0) * 100.0
    rounded10_x = math.floor((center_x + 5.0) / 10.0) * 10.0
    rounded10_y = math.floor((center_y + 5.0) / 10.0) * 10.0
    if abs(rounded100_x - center_x) < d_center_x and abs(rounded100_y - center_y) < d_center_y:
        return rounded100_x, rounded100_y
    if abs(rounded10_x - center_x) < d_center_x and abs(rounded10_y - center_y) < d_center_y:
        return rounded10_x, rounded10_y
    return center_x, center_y


def calc_arc_center(start, mid, end):
    center_x, center_y = calc_arc_center_double(start, mid, end)

    def clamp_round(value):
        return _round_half_away(min(max(value, float(INT_MIN + 100)), float(INT_MAX - 100)))

    return clamp_round(center_x), clamp_round(center_y)


def vector_angle_degrees(x, y):
    if x == 0.0 and y == 0.0:
        return 0.0
    if y == 0.0:
        return 0.0 if x >= 0 else -180.0
    if x == 0.0:
        return 90.0 if y >= 0.0 else -90.0
    if x == y:
        return 45.0 if x >= 0.0 else -180.0 + 45.0
    if x == -y:
        return -45.0 if x >= 0.0 else 180.0 - 45.0
    return math.atan2(y, x) / (math.pi / 180.0)


def normalize_180(value):
    while value <= -180.0:
        value += 360.0
    while value > 180.0:
        value -= 360.0
    return value


def arc_radius(start, mid, end):
    center_x, center_y = calc_arc_center(start, mid, end)
    return min(math.hypot(center_x - start[0], center_y - start[1]), float(INT_MAX) / 2.0)


def arc_angle_degrees(start, mid, end):
    center_x, center_y = calc_arc_center(start, mid, end)
    start_angle = vector_angle_degrees(start[0] - center_x, start[1] - center_y)
    mid_angle = vector_angle_degrees(mid[0] - center_x, mid[1] - center_y)
    end_angle = vector_angle_degrees(end[0] - center_x, end[1] - center_y)
    angle1 = normalize_180(mid_angle - start_angle)
    angle2 = normalize_180(end_angle - mid_angle)
    return normalize_180(angle1) + normalize_180(angle2)


MIN_SEGCOUNT_FOR_CIRCLE = 8
ARC_HIGH_DEF = 5000
ARC_POLYGONIZATION_MAX_ERROR = ARC_HIGH_DEF // 5


def get_arc_to_segment_count(radius, error_max, arc_angle_degrees):
    radius = max(1, int(radius))
    relative_error = max(1, int(error_max)) / radius
    increment = min(360.0 / MIN_SEGCOUNT_FOR_CIRCLE, 180.0 / math.pi * math.acos(1.0 - relative_error) * 2.0)
    return max(_round_half_away(abs(arc_angle_degrees) / increment), 2)


def circle_to_end_segment_delta_radius(radius, segment_count):
    segment_count = 3 if segment_count <= 2 else segment_count
    return _round_half_away(abs(radius * (1.0 - 1.0 / math.cos(math.pi / segment_count))))


def arc_polyline_points(start, mid, end, max_error=ARC_POLYGONIZATION_MAX_ERROR):
    center_x, center_y = calc_arc_center(start, mid, end)
    radius = math.hypot(start[0] - center_x, start[1] - center_y)
    start_degrees = vector_angle_degrees(start[0] - center_x, start[1] - center_y)
    end_degrees = vector_angle_degrees(end[0] - center_x, end[1] - center_y)
    if tuple(start) == tuple(end):
        central = 360.0
    else:
        central = end_degrees - start_degrees
        counter_clockwise = (end[0] - mid[0]) * (start[1] - mid[1]) - (end[1] - mid[1]) * (start[0] - mid[0]) > 0
        if counter_clockwise:
            if central < 0:
                central += 360.0
        elif central > 0:
            central -= 360.0
    start_degrees %= 360.0
    chord_distance = _distance_to_segment(mid, start, end)
    half_error = max(1.0, max_error / 2.0)
    if radius < half_error or chord_distance < half_error:
        count = 0
        effective = radius
    else:
        count = get_arc_to_segment_count(int(radius), max_error, central)
        effective = circle_to_end_segment_delta_radius(int(radius), int(count * 360.0 / abs(central)))
    radius += effective / 2.0
    count *= 2
    points = [(start[0], start[1])]
    for index in range(1, count, 2):
        angle = (start_degrees + central * index / count) * math.pi / 180.0
        points.append((_round_half_away(center_x + radius * math.cos(angle)), _round_half_away(center_y + radius * math.sin(angle))))
    points.append((end[0], end[1]))
    return points


def _distance_to_segment(point, start, end):
    dx, dy = end[0] - start[0], end[1] - start[1]
    length_squared = dx * dx + dy * dy
    if length_squared == 0:
        return math.hypot(point[0] - start[0], point[1] - start[1])
    t = ((point[0] - start[0]) * dx + (point[1] - start[1]) * dy) / length_squared
    t = min(max(t, 0.0), 1.0)
    return math.hypot(point[0] - (start[0] + t * dx), point[1] - (start[1] + t * dy))
