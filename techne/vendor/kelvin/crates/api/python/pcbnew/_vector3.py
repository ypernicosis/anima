import math


def _double(axis):
    field = "_" + axis
    name = f"VECTOR3D_{axis}_set"

    def fget(self):
        return getattr(self, field)

    def fset(self, value):
        if isinstance(value, bool):
            value = int(value)
        if not isinstance(value, (int, float)):
            raise TypeError(f"in method '{name}', argument 2 of type 'double'")
        setattr(self, field, float(value))

    return property(fget, fset)


class VECTOR3D:
    x = _double("x")
    y = _double("y")
    z = _double("z")

    def __init__(self, x=None, y=None, z=None):
        if x is None and y is None and z is None:
            x = y = z = 0.0
        elif x is None or y is None or z is None:
            raise TypeError("Wrong number or type of arguments for overloaded function 'new_VECTOR3D'.")
        self._x = float(x)
        self._y = float(y)
        self._z = float(z)

    def __eq__(self, other):
        return isinstance(other, VECTOR3D) and (self.x, self.y, self.z) == (other.x, other.y, other.z)

    def __ne__(self, other):
        return not self == other

    __hash__ = None

    def __repr__(self):
        return f"VECTOR3D({self.x}, {self.y}, {self.z})"

    def Get(self):
        return (self.x, self.y, self.z)

    def Set(self, x, y, z):
        self._x, self._y, self._z = float(x), float(y), float(z)

    def SetAll(self, value):
        self._x = self._y = self._z = float(value)
        return VECTOR3D(self.x, self.y, self.z)

    def Cross(self, other):
        return VECTOR3D(self.y * other.z - self.z * other.y, self.z * other.x - self.x * other.z, self.x * other.y - self.y * other.x)

    def Dot(self, other):
        from ._board_extra import pointer

        if not isinstance(other, VECTOR3D):
            raise TypeError("in method 'VECTOR3D_Dot', argument 2 of type 'VECTOR3< double > const &'")
        return pointer("VECTOR3_TRAITS< double >::extended_type *")

    def EuclideanNorm(self):
        return math.sqrt(self.x * self.x + self.y * self.y + self.z * self.z)

    def Normalize(self):
        norm = self.EuclideanNorm()
        if not norm > 0.0:
            return VECTOR3D(self.x, self.y, self.z)
        self._x /= norm
        self._y /= norm
        self._z /= norm
        return VECTOR3D(self.x, self.y, self.z)
