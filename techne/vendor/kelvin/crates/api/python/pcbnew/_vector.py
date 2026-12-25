from ._design import VIA_DIMENSION
from ._geometry import VECTOR2I, wxPoint
from ._kiid import KIID
from ._structs import SwigPyObject
from ._swig import SwigPyIterator


class _SwigSequence(list):
    thisown = True
    _element_types = None
    _default = None
    _has_capacity = True
    _name = "sequence"

    def __init__(self, *arguments):
        super().__init__()
        if len(arguments) == 0:
            return
        first = arguments[0]
        if isinstance(first, int) and not isinstance(first, bool) and len(arguments) <= 2:
            if len(arguments) == 2:
                self._check(arguments[1])
                list.extend(self, [arguments[1]] * first)
            else:
                list.extend(self, [self._make_default() for _ in range(first)])
            return
        if len(arguments) == 1:
            try:
                items = list(first)
            except TypeError:
                items = None
            if items is not None:
                try:
                    for item in items:
                        self._check(item)
                except TypeError:
                    raise TypeError(f"in method 'new_{type(self).__name__}', argument 1 of type 'std::vector const &'")
                list.extend(self, items)
                return
        raise TypeError(f"Wrong number or type of arguments for overloaded function 'new_{type(self).__name__}'.")

    @classmethod
    def _make_default(cls):
        return cls._default() if callable(cls._default) else cls._default

    def _stored(self, value):
        return value

    def _check(self, value):
        types = self._element_types
        if types is not None and (not isinstance(value, types) or isinstance(value, bool)):
            raise TypeError(f"in method '{type(self).__name__}_append', argument 2 of type 'value_type const &'")

    _HIDDEN = frozenset(("sort", "reverse", "count", "index", "remove", "copy", "extend"))

    def __getattribute__(self, name):
        if name in _SwigSequence._HIDDEN:
            raise AttributeError(f"'{type(self).__name__}' object has no attribute '{name}'")
        return super().__getattribute__(name)

    def __add__(self, other):
        return NotImplemented

    def __mul__(self, other):
        return NotImplemented

    __rmul__ = __mul__

    def __eq__(self, other):
        return self is other

    def __ne__(self, other):
        return self is not other

    __hash__ = object.__hash__

    def __getitem__(self, index):
        try:
            return super().__getitem__(index)
        except IndexError:
            raise IndexError("index out of range")

    def __setitem__(self, index, value):
        if not isinstance(index, slice):
            self._check(value)
            value = self._stored(value)
        try:
            super().__setitem__(index, value)
        except IndexError:
            raise IndexError("index out of range")

    def __delitem__(self, index):
        try:
            super().__delitem__(index)
        except IndexError:
            raise IndexError("index out of range")

    def __repr__(self):
        return f"<pcbnew.{type(self).__name__}; proxy of <Swig Object of type 'std::vector *' at 0x{id(self):x}> >"

    __str__ = __repr__

    def size(self):
        return len(self)

    def empty(self):
        return len(self) == 0

    def front(self):
        return list.__getitem__(self, 0)

    def back(self):
        return list.__getitem__(self, -1)

    def append(self, value):
        self._check(value)
        super().append(self._stored(value))

    push_back = append

    def pop(self):
        if not self:
            raise IndexError("pop from empty container")
        return super().pop()

    def pop_back(self):
        if self:
            super().pop()

    def clear(self):
        del self[:]

    def assign(self, count, value):
        self._check(value)
        self[:] = [self._stored(value)] * count

    def resize(self, new_size, value=None):
        if value is not None:
            self._check(value)
            value = self._stored(value)
        while len(self) > new_size:
            super().pop()
        while len(self) < new_size:
            list.append(self, value if value is not None else self._make_default())

    def swap(self, other):
        mine = list(self)
        self[:] = list(other)
        other[:] = mine

    def get_allocator(self):
        return SwigPyObject("std::allocator< value_type > *")

    def _iterator(self, items, position):
        return SwigPyIterator(items, position)

    def iterator(self):
        return self._iterator(list(self), 0)

    def begin(self):
        return self._iterator(list(self), 0)

    def end(self):
        return self._iterator(list(self), len(self))

    def rbegin(self):
        return self._iterator(list(reversed(self)), 0)

    def rend(self):
        return self._iterator(list(reversed(self)), len(self))

    def insert(self, iterator, value):
        self._check(value)
        position = iterator._position
        list.insert(self, position, self._stored(value))
        return self._iterator(list(self), position)

    def erase(self, iterator, last=None):
        if not isinstance(iterator, SwigPyIterator) or (last is not None and not isinstance(last, SwigPyIterator)):
            raise TypeError(f"in method '{type(self).__name__}_erase', argument 2 of type 'std::deque< value_type >::iterator'")
        first = iterator._position
        stop = last._position if last is not None else first + 1
        del self[first:stop]
        return self._iterator(list(self), first)


class _SwigVector(_SwigSequence):
    def capacity(self):
        return max(len(self), getattr(self, "_capacity", 0))

    def reserve(self, count):
        self._capacity = max(count, getattr(self, "_capacity", 0))


class _SwigDeque(_SwigSequence):
    def push_front(self, value):
        self._check(value)
        list.insert(self, 0, self._stored(value))

    def pop_front(self):
        if self:
            list.pop(self, 0)


class intVector(_SwigVector):
    _element_types = (int,)
    _default = 0


class base_seqVect(_SwigVector):
    _element_types = (int,)
    _default = 0


class LSEQ(base_seqVect):
    _element_types = (int,)
    _default = 0

    def _check(self, value):
        super()._check(value)
        if not -(2**31) <= value <= 2**31 - 1:
            raise OverflowError("in method 'base_seqVect_append', argument 2 of type 'std::vector< enum PCB_LAYER_ID >::value_type const &'")

    def TestLayers(self, aRhs, aLhs):
        for position, layer in ((2, aRhs), (3, aLhs)):
            if isinstance(layer, bool) or not isinstance(layer, int):
                raise TypeError(f"in method 'LSEQ_TestLayers', argument {position} of type 'PCB_LAYER_ID'")
        if aRhs == aLhs:
            return 0
        items = list(self)
        rhs = items.index(aRhs) if aRhs in items else len(items)
        lhs = items.index(aLhs) if aLhs in items else len(items)
        return lhs - rhs


class wxPoint_Vector(_SwigVector):
    _element_types = (wxPoint,)
    _default = staticmethod(lambda: wxPoint(0, 0))


class VECTOR_VECTOR2I(_SwigVector):
    _element_types = (VECTOR2I,)
    _default = staticmethod(lambda: VECTOR2I(0, 0))


class KIID_VECT_LIST(_SwigVector):
    _element_types = (KIID,)
    _default = staticmethod(KIID)

    def append(self, value):
        self._check(value)
        list.append(self, value._copy())

    push_back = append

    def insert(self, iterator, value):
        self._check(value)
        return super().insert(iterator, value._copy())

    def __setitem__(self, index, value):
        if not isinstance(index, slice):
            self._check(value)
            value = value._copy()
        super().__setitem__(index, value)

    def assign(self, count, value):
        self._check(value)
        self[:] = [value._copy() for _ in range(count)]

    def resize(self, new_size, value=None):
        if value is not None:
            self._check(value)
        while len(self) > new_size:
            list.pop(self)
        while len(self) < new_size:
            list.append(self, value._copy() if value is not None else self._make_default())


class KIID_PATH(KIID_VECT_LIST):
    def __init__(self, *arguments):
        if len(arguments) > 1:
            raise TypeError(f"new_KIID_PATH expected at most 1 arguments, got {len(arguments)}")
        list.__init__(self)
        if not arguments:
            return
        argument = arguments[0]
        text = argument.decode("utf-8") if isinstance(argument, bytes) else str(argument)
        for step in text.split("/"):
            if step:
                list.append(self, KIID(step))

    def AsString(self):
        return "".join("/" + step.AsString() for step in self)

    def MakeRelativeTo(self, aPath):
        if not isinstance(aPath, KIID_PATH):
            raise TypeError("in method 'KIID_PATH_MakeRelativeTo', argument 2 of type 'KIID_PATH const &'")
        copy = list(self)
        del self[:]
        if len(aPath) > len(copy):
            return False
        for index, step in enumerate(aPath):
            if copy[index] != step:
                list.extend(self, copy)
                return False
        list.extend(self, copy[len(aPath) :])
        return True

    def EndsWith(self, aPath):
        if not isinstance(aPath, KIID_PATH):
            raise TypeError("in method 'KIID_PATH_EndsWith', argument 2 of type 'KIID_PATH const &'")
        return len(aPath) <= len(self) and list(self[len(self) - len(aPath) :]) == list(aPath)

    def __eq__(self, other):
        return isinstance(other, KIID_PATH) and list(self) == list(other)

    def __ne__(self, other):
        return not self == other

    def __lt__(self, other):
        if not isinstance(other, KIID_PATH):
            return NotImplemented
        return list.__lt__(self, other)

    __hash__ = None


class VIA_DIMENSION_Vector(_SwigVector):
    _element_types = (VIA_DIMENSION,)
    _default = staticmethod(lambda: VIA_DIMENSION())


class VECTOR_SHAPEPTR(_SwigVector):
    pass


class VECTOR_FP_3DMODEL(_SwigVector):
    pass


class PADS_VEC(_SwigVector):
    pass


class TRACKS_VEC(_SwigVector):
    pass


class ZONES(_SwigVector):
    pass


class MARKERS(_SwigVector):
    pass


class PCB_FIELD_VEC(_SwigVector):
    pass


class GROUPS(_SwigDeque):
    pass


class GENERATORS(_SwigDeque):
    pass


class FOOTPRINTS(_SwigDeque):
    pass


class PCB_FIELDS(_SwigDeque):
    pass


class PCB_POINTS(_SwigDeque):
    pass
