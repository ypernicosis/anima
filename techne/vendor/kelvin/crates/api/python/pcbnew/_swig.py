_INT_RANGES = {"unsigned int": (0, 2**32 - 1), "EDA_ITEM_FLAGS": (0, 2**32 - 1), "long": (-(2**63), 2**63 - 1), "long long": (-(2**63), 2**63 - 1)}


def _swig_int(value, method, position=2, kind="int"):
    if not isinstance(value, int):
        raise TypeError(f"in method '{method}', argument {position} of type '{kind}'")
    low, high = _INT_RANGES.get(kind, (-(2**31), 2**31 - 1))
    if not low <= value <= high:
        raise OverflowError(f"in method '{method}', argument {position} of type '{kind}'")
    return int(value)


def _swig_optional_int(value, method):
    if value is None:
        return None
    if not isinstance(value, int):
        raise TypeError("Need an int or None")
    if not -(2**31) <= value < 2**31:
        raise SystemError(f"<built-in function {method}> returned a result with an exception set")
    return int(value)


class SwigPyIterator:
    thisown = True

    def __init__(self, items=(), position=0):
        self._items = list(items)
        self._position = position

    def __iter__(self):
        return self

    def __next__(self):
        if self._position >= len(self._items):
            raise StopIteration
        value = self._items[self._position]
        self._position += 1
        return value

    next = __next__

    def value(self):
        if not 0 <= self._position < len(self._items):
            raise StopIteration
        return self._items[self._position]

    def incr(self, n=1):
        self._position += n
        return self

    def decr(self, n=1):
        self._position -= n
        return self

    def advance(self, n):
        self._position += n
        return self

    def previous(self):
        self._position -= 1
        return self.value()

    def copy(self):
        return SwigPyIterator(self._items, self._position)

    def distance(self, other):
        return other._position - self._position

    def equal(self, other):
        return self._position == other._position

    def __eq__(self, other):
        if not isinstance(other, SwigPyIterator):
            return NotImplemented
        return self._position == other._position

    def __ne__(self, other):
        if not isinstance(other, SwigPyIterator):
            return NotImplemented
        return self._position != other._position

    __hash__ = None

    def __add__(self, n):
        return SwigPyIterator(self._items, self._position + n)

    def __sub__(self, other):
        if isinstance(other, SwigPyIterator):
            return self._position - other._position
        return SwigPyIterator(self._items, self._position - other)

    def __iadd__(self, n):
        self._position += n
        return self

    def __isub__(self, n):
        self._position -= n
        return self

    def __repr__(self):
        return f"<pcbnew.SwigPyIterator; proxy of <Swig Object of type 'swig::SwigPyIterator *' at 0x{id(self):x}> >"
