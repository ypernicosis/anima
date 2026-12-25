import math

from ._geometry import EDA_ANGLE, VECTOR2I, VECTOR2L, KiROUND
from ._swig import _swig_int

ECOORD_MAX = (1 << 63) - 1
INT_MAX = (1 << 31) - 1
INT_MIN = -(1 << 31)
SQRT_MAX = 3037000499


def _truncating_division(numerator, denominator):
    quotient = abs(numerator) // abs(denominator)
    return quotient if (numerator < 0) == (denominator < 0) else -quotient


def _rescale(numerator, value, denominator):
    product = numerator * value
    half = _truncating_division(denominator, 2)
    if (product < 0) != (denominator < 0):
        return _truncating_division(product - half, denominator)
    return _truncating_division(product + half, denominator)


def _sign(value):
    return (0 < value) - (value < 0)


def _isqrt(value):
    if value < 0:
        return SQRT_MAX
    root = int(math.sqrt(float(value)))
    while root < SQRT_MAX and root * root < value:
        root += 1
    while root > SQRT_MAX or root * root > value:
        root -= 1
    return root


def _round_to_int(value):
    rounded = KiROUND(value)
    return max(INT_MIN, min(INT_MAX, rounded))


def _point(vector):
    return (vector.x, vector.y)


def _cross(a, b):
    return a[0] * b[1] - a[1] * b[0]


def _dot(a, b):
    return a[0] * b[0] + a[1] * b[1]


class OPT_VECTOR2I:
    def __init__(self, value=None):
        self._value = value

    def __bool__(self):
        return True


def _end_point(field, name):
    def fget(self):
        return getattr(self, field)

    def fset(self, value):
        if type(value) is not VECTOR2I:
            raise TypeError(f"in method 'SEG_{name}_set', argument 2 of type 'VECTOR2I *'")
        setattr(self, field, VECTOR2I(value.x, value.y))

    return property(fget, fset)


class SEG:
    A = _end_point("_a", "A")
    B = _end_point("_b", "B")

    def __init__(self, *arguments):
        self._index = -1
        if len(arguments) == 0:
            self._a = VECTOR2I(0, 0)
            self._b = VECTOR2I(0, 0)
        elif len(arguments) == 1 and isinstance(arguments[0], SEG):
            other = arguments[0]
            self._a, self._b, self._index = VECTOR2I(other.A.x, other.A.y), VECTOR2I(other.B.x, other.B.y), other._index
        elif len(arguments) == 4:
            self._a = VECTOR2I(arguments[0], arguments[1])
            self._b = VECTOR2I(arguments[2], arguments[3])
        elif len(arguments) in (2, 3):
            self._a, self._b = VECTOR2I(arguments[0].x, arguments[0].y), VECTOR2I(arguments[1].x, arguments[1].y)
            if len(arguments) == 3:
                self._index = _swig_int(arguments[2], "new_SEG", 3)
        else:
            raise TypeError("Wrong number or type of arguments for overloaded function 'new_SEG'.")

    def __eq__(self, other):
        return isinstance(other, SEG) and self.A == other.A and self.B == other.B

    def __ne__(self, other):
        return not self == other

    __hash__ = None

    def CanonicalCoefs(self, qA, qB, qC):
        raise TypeError("in method 'SEG_CanonicalCoefs', argument 2 of type 'SEG::ecoord &'")

    def NearestPoints(self, aSeg, aPtA, aPtB, aDistSq):
        raise TypeError("in method 'SEG_NearestPoints', argument 2 of type 'SEG const &'")

    @staticmethod
    def Square(a):
        a = _swig_int(a, "SEG_Square", 1)
        return a * a

    def Index(self):
        return self._index

    def Length(self):
        return (self.A - self.B).EuclideanNorm()

    def SquaredLength(self):
        return (self.A - self.B).SquaredEuclideanNorm()

    def Center(self):
        return self.A + (self.B - self.A) / 2

    def Reverse(self):
        self._a, self._b = self._b, self._a

    def Reversed(self):
        return SEG(self.B, self.A)

    def Side(self, point):
        determinant = (self.B - self.A).Cross(point - self.A)
        return -1 if determinant < 0 else (1 if determinant > 0 else 0)

    def TCoef(self, point):
        return (self.B - self.A).Dot(point - self.A)

    def LineProject(self, point):
        d = self.B - self.A
        length_squared = d.Dot(d)
        if length_squared == 0:
            return VECTOR2I(self.A.x, self.A.y)
        t = d.Dot(point - self.A)
        return VECTOR2I(self.A.x + _rescale(t, d.x, length_squared), self.A.y + _rescale(t, d.y, length_squared))

    def LineDistance(self, point, determine_side=False):
        p = self.A.y - self.B.y
        q = self.B.x - self.A.x
        r = -p * self.A.x - q * self.A.y
        length_squared = p * p + q * q
        determinant = p * point.x + q * point.y + r
        distance_squared = _rescale(determinant, determinant, length_squared) if length_squared > 0 else 0
        distance = _isqrt(distance_squared)
        return _sign(determinant) * distance if determine_side else abs(distance)

    def Angle(self, other):
        this_angle = EDA_ANGLE(self.A - self.B).Normalize180()
        other_angle = EDA_ANGLE(other.A - other.B).Normalize180()
        difference = (this_angle - other_angle).Normalize180()
        return EDA_ANGLE(abs(difference.AsDegrees()))

    def _nearest_point_to_point(self, point):
        dx = self.B.x - self.A.x
        dy = self.B.y - self.A.y
        length_squared = dx * dx + dy * dy
        if length_squared == 0:
            return VECTOR2I(self.A.x, self.A.y)
        t = dx * (point.x - self.A.x) + dy * (point.y - self.A.y)
        if t < 0:
            return VECTOR2I(self.A.x, self.A.y)
        if t > length_squared:
            return VECTOR2I(self.B.x, self.B.y)
        return VECTOR2I(self.A.x + _rescale(t, dx, length_squared), self.A.y + _rescale(t, dy, length_squared))

    def NearestPoint(self, target):
        if isinstance(target, SEG):
            return self._nearest_point_to_segment(target)
        return self._nearest_point_to_point(target)

    def _nearest_point_to_segment(self, other):
        crossing = self._intersection(other)
        if crossing is not None:
            return crossing
        origins = [other._nearest_point_to_point(self.A), other._nearest_point_to_point(self.B), self._nearest_point_to_point(other.A), self._nearest_point_to_point(other.B)]
        outputs = [self.A, self.B, origins[2], origins[3]]
        distances = [(origins[0] - self.A).SquaredEuclideanNorm(), (origins[1] - self.B).SquaredEuclideanNorm(), (origins[2] - other.A).SquaredEuclideanNorm(), (origins[3] - other.B).SquaredEuclideanNorm()]
        best = 0
        for index in range(4):
            if distances[index] < distances[best]:
                best = index
        return VECTOR2I(outputs[best].x, outputs[best].y)

    def ReflectPoint(self, point):
        d = self.B - self.A
        length_squared = d.Dot(d)
        t = d.Dot(point - self.A)
        if not length_squared:
            center = (point.x, point.y)
        else:
            center = (self.A.x + _rescale(t, d.x, length_squared), self.A.y + _rescale(t, d.y, length_squared))
        return VECTOR2I(2 * center[0] - point.x, 2 * center[1] - point.y)

    def SquaredDistance(self, target):
        if isinstance(target, SEG):
            return self._squared_distance_to_segment(target)
        return self._squared_distance_to_point(target)

    def _squared_distance_to_point(self, point):
        ab = (self.B.x - self.A.x, self.B.y - self.A.y)
        ap = (point.x - self.A.x, point.y - self.A.y)
        e = _dot(ap, ab)
        if e <= 0:
            return _dot(ap, ap)
        f = _dot(ab, ab)
        if e >= f:
            bp = (point.x - self.B.x, point.y - self.B.y)
            return _dot(bp, bp)
        g = _dot(ap, ap) - (float(e) * e) / f
        if g < 0 or g > float(ECOORD_MAX):
            return 0
        return KiROUND(g)

    def _squared_distance_to_segment(self, other):
        if self.A == self.B:
            return other._squared_distance_to_point(self.A)
        if other.A == other.B:
            return self._squared_distance_to_point(other.A)
        if self.Intersects(other):
            return 0
        points = [other._nearest_point_to_point(self.A) - self.A, other._nearest_point_to_point(self.B) - self.B, self._nearest_point_to_point(other.A) - other.A, self._nearest_point_to_point(other.B) - other.B]
        return min([ECOORD_MAX] + [point.SquaredEuclideanNorm() for point in points])

    def Distance(self, target):
        return _isqrt(self.SquaredDistance(target))

    def Contains(self, target):
        if isinstance(target, SEG):
            return self._contains_segment(target)
        return self._squared_distance_to_point(target) <= 3

    def _contains_segment(self, other):
        if other.A == other.B:
            return self.Contains(other.A)
        if not self.Collinear(other):
            return False
        return self.Contains(other.A) and self.Contains(other.B)

    def Collinear(self, other):
        qa = self.A.y - self.B.y
        qb = self.B.x - self.A.x
        qc = -qa * self.A.x - qb * self.A.y
        d1 = abs(other.A.x * qa + other.A.y * qb + qc)
        d2 = abs(other.B.x * qa + other.B.y * qb + qc)
        return d1 <= 1 and d2 <= 1

    def Overlaps(self, other):
        if other.A == other.B:
            if self.A == other.A or self.B == other.A:
                return False
            return self.Contains(other.A)
        if not self.Collinear(other):
            return False
        if self.Contains(other.A) or self.Contains(other.B):
            return True
        return other.Contains(self.A) or other.Contains(self.B)

    def _collinear_overlap(self, other, use_x_axis, ignore_endpoints):
        if use_x_axis:
            start1, end1, start2, end2, other_start, other_end = self.A.x, self.B.x, other.A.x, other.B.x, self.A.y, self.B.y
        else:
            start1, end1, start2, end2, other_start, other_end = self.A.y, self.B.y, other.A.y, other.B.y, self.A.x, self.B.x
        low1, high1 = min(start1, end1), max(start1, end1)
        low2, high2 = min(start2, end2), max(start2, end2)
        if not (high1 >= low2 and high2 >= low1):
            return None
        overlap_start, overlap_end = max(low1, low2), min(high1, high2)
        if ignore_endpoints and overlap_start == overlap_end:
            if overlap_start in (low1, high1) and overlap_start in (low2, high2):
                return None
        projection = _truncating_division(overlap_start + overlap_end, 2)
        if end1 != start1:
            along = other_start + _rescale(projection - start1, other_end - other_start, end1 - start1)
        else:
            along = other_start
        return VECTOR2I(projection, along) if use_x_axis else VECTOR2I(along, projection)

    def _intersection(self, other, ignore_endpoints=False, lines=False):
        if not lines:
            if max(self.A.x, self.B.x) < min(other.A.x, other.B.x) or max(other.A.x, other.B.x) < min(self.A.x, self.B.x):
                return None
            if max(self.A.y, self.B.y) < min(other.A.y, other.B.y) or max(other.A.y, other.B.y) < min(self.A.y, self.B.y):
                return None
        dir1 = (self.B.x - self.A.x, self.B.y - self.A.y)
        dir2 = (other.B.x - other.A.x, other.B.y - other.A.y)
        offset = (other.A.x - self.A.x, other.A.y - self.A.y)
        determinant = _cross(dir2, dir1)
        if determinant == 0:
            if _cross(dir1, offset) != 0:
                return None
            if lines:
                if other.A == other.B:
                    return VECTOR2I(other.A.x, other.A.y)
                if self.A == self.B:
                    return VECTOR2I(self.A.x, self.A.y)
                return (self.A + other.A) / 2
            return self._collinear_overlap(other, abs(dir1[0]) >= abs(dir1[1]), ignore_endpoints)
        param2 = _cross(dir2, offset)
        param1 = _cross(dir1, offset)
        if not lines:
            if determinant > 0:
                if param1 < 0 or param1 > determinant or param2 < 0 or param2 > determinant:
                    return None
            elif param1 > 0 or param1 < determinant or param2 > 0 or param2 < determinant:
                return None
            if ignore_endpoints and param1 in (0, determinant) and param2 in (0, determinant):
                return None
        x = other.A.x + _rescale(param1, dir2[0], determinant)
        y = other.A.y + _rescale(param1, dir2[1], determinant)
        if x > INT_MAX or x < INT_MIN or y > INT_MAX or y < INT_MIN:
            return None
        return VECTOR2I(x, y)

    def Intersects(self, other):
        return self._intersection(other) is not None

    def Intersect(self, other, ignore_endpoints=False, lines=False):
        return OPT_VECTOR2I(self._intersection(other, ignore_endpoints, lines))

    def IntersectLines(self, other):
        return OPT_VECTOR2I(self._intersection(other, False, True))

    def IntersectsLine(self, slope, offset, intersection):
        direction = (self.B.x - self.A.x, self.B.y - self.A.y)
        if direction[0] == 0:
            y = slope * self.A.x + offset
            low, high = min(self.A.y, self.B.y), max(self.A.y, self.B.y)
            if low <= y <= high:
                intersection.Set(self.A.x, _round_to_int(y))
                return True
            return False
        line_direction = (1000, int(slope * 1000))
        if _cross(direction, line_direction) == 0:
            expected = slope * self.A.x + offset
            if abs(self.A.y - expected) < 0.5:
                middle = (self.A + self.B) / 2
                intersection.Set(middle.x, middle.y)
                return True
            return False
        numerator = slope * self.A.x + offset - self.A.y
        denominator = direction[1] - slope * direction[0]
        t = numerator / denominator
        if 0.0 <= t <= 1.0:
            intersection.Set(_round_to_int(self.A.x + t * direction[0]), _round_to_int(self.A.y + t * direction[1]))
            return True
        return False

    def PerpendicularSeg(self, point):
        return SEG(point, (self.B - self.A).Perpendicular() + point)

    def ParallelSeg(self, point):
        return SEG(point, (self.B - self.A) + point)

    def Collide(self, other, clearance, actual=None):
        if actual is not None:
            raise TypeError("in method 'SEG_Collide', argument 4 of type 'int *'")
        if clearance < 0:
            return False
        if self.A == self.B:
            distance = other.Distance(self.A)
            return distance == 0 or distance < clearance
        if other.A == other.B:
            distance = self.Distance(other.A)
            return distance == 0 or distance < clearance
        if self.Intersects(other):
            return True
        clearance_squared = clearance * clearance
        smallest = ECOORD_MAX
        for distance in (self.SquaredDistance(other.A), self.SquaredDistance(other.B), other.SquaredDistance(self.A), other.SquaredDistance(self.B)):
            if distance == 0:
                return True
            smallest = min(smallest, distance)
        return smallest < clearance_squared

    def _mutual_distance_squared(self, other):
        a, b = self, other
        if a.SquaredLength() < b.SquaredLength():
            a, b = b, a
        p = a.A.y - a.B.y
        q = a.B.x - a.A.x
        r = -p * a.A.x - q * a.A.y
        length_squared = p * p + q * q
        if length_squared == 0:
            return None
        det1 = p * b.A.x + q * b.A.y + r
        det2 = p * b.B.x + q * b.B.y + r
        return _sign(det1) * _rescale(det1, det1, length_squared), _sign(det2) * _rescale(det2, det2, length_squared)

    def ApproxCollinear(self, other, distance_threshold=1):
        threshold_squared = self.Square(distance_threshold)
        distances = self._mutual_distance_squared(other)
        if distances is None:
            return False
        return abs(distances[0]) <= threshold_squared and abs(distances[1]) <= threshold_squared

    def ApproxParallel(self, other, distance_threshold=1):
        threshold_squared = self.Square(distance_threshold)
        distances = self._mutual_distance_squared(other)
        if distances is None:
            return False
        return abs(distances[0] - distances[1]) <= threshold_squared

    def ApproxPerpendicular(self, other):
        return other.ApproxParallel(self.PerpendicularSeg(self.A))
