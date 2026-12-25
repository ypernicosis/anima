from ._swig import SwigPyIterator


class wxString:
    thisown = True

    def __init__(self):
        self._text = ""

    @classmethod
    def _of(cls, text):
        instance = cls.__new__(cls)
        instance._text = text
        return instance

    def __str__(self):
        return self._text

    def __repr__(self):
        return f"wxString({self._text!r})"


def _text(value):
    return value._text if isinstance(value, wxString) else str(value)


def _iterator(items, position):
    return SwigPyIterator(items, position)


_PROTOTYPES = "Wrong number or type of arguments for overloaded function '{name}'.\n  Possible C/C++ prototypes are:\n    {template}::{short}(std::less< {key} > const &)\n    {template}::{short}()\n    {template}::{short}({template} const &)\n"


class _SwigAssociative:
    thisown = True
    _name = ""
    _template = ""
    _short = ""
    _key_name = "wxString"
    _key_type = ""

    def __init__(self, *arguments):
        self._data = {}
        if len(arguments) > 1:
            raise TypeError(f"new_{self._name} expected at most 1 arguments, got {len(arguments)}\nAdditional information:\n" + self._prototypes())
        if arguments:
            if not isinstance(arguments[0], type(self)):
                raise TypeError(f"in method 'new_{self._name}', argument 1 of type '{self._template} const &'\nAdditional information:\n" + self._prototypes())
            self._data = dict(arguments[0]._data)

    def _prototypes(self):
        return _PROTOTYPES.format(name="new_" + self._name, template=self._template, short=self._short, key=self._key_name)

    def _key(self, key, method):
        if self._key_name == "int":
            if isinstance(key, bool) or not isinstance(key, int):
                raise TypeError(f"in method '{self._name}_{method}', argument 2 of type '{self._key_type}'")
            return key
        return _text(key)

    def _key_out(self, key):
        return wxString._of(key) if self._key_name == "wxString" else key

    def _sorted_keys(self):
        return sorted(self._data)

    __hash__ = object.__hash__

    def __eq__(self, other):
        return self is other

    def __ne__(self, other):
        return self is not other

    def __len__(self):
        return len(self._data)

    def __bool__(self):
        return len(self._data) != 0

    __nonzero__ = __bool__

    def __contains__(self, key):
        return self._key(key, "__contains__") in self._data

    def __repr__(self):
        return f"<pcbnew.{self._name}; proxy of <Swig Object of type '{self._template} *' at 0x{id(self):x}> >"

    __str__ = __repr__

    def size(self):
        return len(self._data)

    def empty(self):
        return len(self._data) == 0

    def clear(self):
        self._data.clear()

    def swap(self, other):
        self._data, other._data = other._data, self._data

    def count(self, key):
        return 1 if self._key(key, "count") in self._data else 0

    def _entries(self):
        raise NotImplementedError

    def iterator(self):
        return _iterator(self._entries(), 0)

    def begin(self):
        return _iterator(self._entries(), 0)

    def end(self):
        return _iterator(self._entries(), len(self._data))

    def rbegin(self):
        return _iterator(list(reversed(self._entries())), 0)

    def rend(self):
        return _iterator(list(reversed(self._entries())), len(self._data))

    def find(self, key):
        key = self._key(key, "find")
        if key in self._data:
            return _iterator(self._entries(), self._sorted_keys().index(key))
        return self.end()

    def lower_bound(self, key):
        key = self._key(key, "lower_bound")
        position = sum(1 for item in self._sorted_keys() if item < key)
        return _iterator(self._entries(), position)

    def upper_bound(self, key):
        key = self._key(key, "upper_bound")
        position = sum(1 for item in self._sorted_keys() if item <= key)
        return _iterator(self._entries(), position)

    def _pop(self, key):
        key = self._key(key, "erase")
        if key not in self._data:
            return 0
        del self._data[key]
        return 1

    def _erase_at(self, iterator, last):
        keys = self._sorted_keys()
        first = iterator._position
        stop = last._position if last is not None else first + 1
        for key in keys[first:stop]:
            del self._data[key]


class STRINGSET(_SwigAssociative):
    _name = "STRINGSET"
    _template = "std::set< wxString >"
    _short = "set"

    def _entries(self):
        return [wxString._of(key) for key in self._sorted_keys()]

    def __iter__(self):
        return iter(self._entries())

    def __getitem__(self, index):
        if isinstance(index, slice):
            raise TypeError("in method 'STRINGSET___getitem__', argument 2 of type 'std::set< wxString >::difference_type'")
        keys = self._sorted_keys()
        try:
            return keys[index]
        except IndexError:
            raise IndexError("index out of range")

    def add(self, value):
        self._data[_text(value)] = None

    append = add

    def discard(self, value):
        self._data.pop(_text(value), None)

    def insert(self, value):
        text = _text(value)
        created = text not in self._data
        self._data[text] = None
        return (self.find(text), created)

    def erase(self, target, last=None):
        if isinstance(target, SwigPyIterator):
            self._erase_at(target, last)
            return None
        return self._pop(target)

    def equal_range(self, key):
        return (self.lower_bound(key), self.upper_bound(key))


class _SwigMap(_SwigAssociative):
    def _value_in(self, value):
        return value

    def _value_get(self, value):
        return value

    def _value_out(self, value):
        return value

    def _entries(self):
        return [(self._key_out(key), self._value_out(self._data[key])) for key in self._sorted_keys()]

    def __iter__(self):
        return iter([self._key_out(key) for key in self._sorted_keys()])

    def __getitem__(self, key):
        try:
            return self._value_get(self._data[self._key(key, "__getitem__")])
        except KeyError:
            raise IndexError("key not found")

    def __setitem__(self, key, value):
        self._data[self._key(key, "__setitem__")] = self._value_in(value)

    def __delitem__(self, key):
        try:
            del self._data[self._key(key, "__delitem__")]
        except KeyError:
            raise IndexError("key not found")

    def has_key(self, key):
        return self._key(key, "has_key") in self._data

    def keys(self):
        return [self._key_out(key) for key in self._sorted_keys()]

    def values(self):
        return [self._value_out(self._data[key]) for key in self._sorted_keys()]

    def items(self):
        return self._entries()

    def asdict(self):
        return dict(self._entries())

    def iterkeys(self):
        return iter(self.keys())

    def itervalues(self):
        return iter(self.values())

    def iteritems(self):
        return iter(self._entries())

    def key_iterator(self):
        return _iterator(self.keys(), 0)

    def value_iterator(self):
        return _iterator(self.values(), 0)

    def get_allocator(self):
        return object()

    def erase(self, target, last=None):
        if isinstance(target, SwigPyIterator):
            self._erase_at(target, last)
            return None
        return self._pop(target)

    @classmethod
    def _from_pairs(cls, pairs):
        instance = cls()
        for key, value in pairs:
            instance._data[instance._key(key, "__setitem__")] = value
        return instance


class MAP_STRING_STRING(_SwigMap):
    _name = "MAP_STRING_STRING"
    _template = "std::map< wxString,wxString >"
    _short = "map"

    def _value_in(self, value):
        return _text(value)

    def _value_out(self, value):
        return wxString._of(value)


class NETNAMES_MAP(_SwigMap):
    _name = "NETNAMES_MAP"
    _template = "std::map< wxString,NETINFO_ITEM * >"
    _short = "map"


class NETCODES_MAP(_SwigMap):
    _name = "NETCODES_MAP"
    _template = "std::map< int,NETINFO_ITEM * >"
    _short = "map"
    _key_name = "int"
    _key_type = "std::map< int,NETINFO_ITEM * >::key_type"


class netclasses_map(_SwigMap):
    _name = "netclasses_map"
    _template = "std::map< wxString,std::shared_ptr< NETCLASS > >"
    _short = "map"

    def _value_in(self, value):
        from ._netclass import NETCLASS

        if not isinstance(value, NETCLASS):
            raise TypeError("in method 'netclasses_map___setitem__', argument 3 of type 'std::map< wxString,std::shared_ptr< NETCLASS > >::mapped_type const &'")
        return value
