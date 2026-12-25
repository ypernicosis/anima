import math
import os

from . import _files
from ._shape_engine import session
from ._structs import UTILS_BOX3D


def _wx_text(value):
    if isinstance(value, bytes):
        return value.decode("utf-8")
    return str(value)


def _double(value, method, position):
    if isinstance(value, (int, float)):
        return float(value)
    raise TypeError(f"in method 'UTILS_STEP_MODEL_{method}', argument {position} of type 'double'")


class UTILS_STEP_MODEL:
    thisown = True

    def __init__(self):
        self._path = None

    @staticmethod
    def LoadSTEP(aFileName):
        path = os.path.abspath(_wx_text(aFileName))
        answer = session().query("step.call", method="box", path=path)
        if not answer["loaded"]:
            return None
        model = object.__new__(UTILS_STEP_MODEL)
        model._path = path
        model._low = answer["min"]
        model._high = answer["max"]
        model._tolerance = answer["tolerance"]
        model._scale = 1.0
        model._offset = [0.0, 0.0, 0.0]
        return model

    def _loaded(self):
        if self._path is None:
            raise RuntimeError("UTILS_STEP_MODEL has no STEP data: create it with UTILS_STEP_MODEL.LoadSTEP")

    def GetBoundingBox(self):
        self._loaded()
        gap = abs(self._scale) * self._tolerance
        result = UTILS_BOX3D()
        for axis, name in enumerate("xyz"):
            first = self._low[axis] * self._scale + self._offset[axis]
            second = self._high[axis] * self._scale + self._offset[axis]
            setattr(result._min, name, min(first, second) - gap)
            setattr(result._max, name, max(first, second) + gap)
        return result

    def Translate(self, aX, aY, aZ):
        shift = [_double(value, "Translate", position) for position, value in enumerate((aX, aY, aZ), start=2)]
        self._loaded()
        self._offset = [offset + part for offset, part in zip(self._offset, shift)]

    def Scale(self, aScale):
        factor = _double(aScale, "Scale", 2)
        self._loaded()
        self._scale *= factor
        self._offset = [offset * factor for offset in self._offset]

    def SaveSTEP(self, aFileName):
        output = os.path.abspath(_wx_text(aFileName))
        self._loaded()
        if not all(math.isfinite(value) for value in [self._scale, *self._offset]):
            return False
        _files.allow(output)
        answer = session().query("step.call", method="save", path=self._path, output=output, scale=self._scale, offset=self._offset)
        return answer["saved"]

    def __repr__(self):
        return f"<pcbnew.UTILS_STEP_MODEL; proxy of <Swig Object of type 'UTILS_STEP_MODEL *' at 0x{id(self):x}> >"
