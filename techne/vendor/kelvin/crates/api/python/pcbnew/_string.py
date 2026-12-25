from ._maps import _SwigMap
from ._structs import SwigPyObject
from ._swig import SwigPyIterator
from ._utf8 import UTF8

_NPOS = 18446744073709551615
_CONSTRUCTORS = "Additional information:\nWrong number or type of arguments for overloaded function 'new_string'.\n  Possible C/C++ prototypes are:\n    std::basic_string< char >::basic_string(char const *,std::basic_string< char >::size_type)\n    std::basic_string< char >::basic_string()\n    std::basic_string< char >::basic_string(std::basic_string< char > const &)\n    std::basic_string< char >::basic_string(std::basic_string< char >::size_type,std::basic_string< char >::value_type)\n"
_ITERATOR = "std::basic_string< char >::iterator"


def _size_t(value, method, position):
    if isinstance(value, bool) or not isinstance(value, int):
        raise TypeError(f"in method 'string_{method}', argument {position} of type 'std::basic_string< char >::size_type'")
    if value < 0 or value > _NPOS:
        raise OverflowError(f"in method 'string_{method}', argument {position} of type 'std::basic_string< char >::size_type'")
    return value


def _chars(value, method, position):
    if isinstance(value, string):
        return value._text
    if isinstance(value, str):
        return value
    raise TypeError(f"in method 'string_{method}', argument {position} of type 'std::basic_string< char > const &'")


def _char(value, method, position):
    if isinstance(value, int) and not isinstance(value, bool) and 0 <= value <= 255:
        return chr(value)
    if isinstance(value, str) and len(value) == 1:
        return value
    raise TypeError(f"in method 'string_{method}', argument {position} of type 'std::basic_string< char >::value_type'")


def _position(value, size):
    if value < 0:
        value += size
    return value


class string:
    npos = _NPOS
    thisown = True

    def __init__(self, *arguments):
        if len(arguments) > 2:
            raise TypeError(f"new_string expected at most 2 arguments, got {len(arguments)}\n" + _CONSTRUCTORS)
        self._text = ""
        if len(arguments) == 1:
            argument = arguments[0]
            if not isinstance(argument, (str, string)):
                raise TypeError("in method 'new_string', argument 1 of type 'std::basic_string< char > const &'\n" + _CONSTRUCTORS)
            self._text = _chars(argument, "new_string", 1)
        elif len(arguments) == 2:
            first, second = arguments
            if isinstance(first, int) and not isinstance(first, bool) and first >= 0:
                self._text = _char(second, "new_string", 2) * first
            elif isinstance(first, str) and isinstance(second, int) and not isinstance(second, bool) and second >= 0:
                self._text = first[:second]
            else:
                raise TypeError("in method 'new_string', argument 1 of type 'char const *'\n" + _CONSTRUCTORS)

    def __str__(self):
        return self._text

    def __repr__(self):
        return f"<pcbnew.string; proxy of <Swig Object of type 'std::basic_string< char > *' at 0x{id(self):x}> >"

    __hash__ = None

    def _other(self, other):
        if isinstance(other, string):
            return other._text
        if isinstance(other, str):
            return other
        return None

    def __eq__(self, other):
        text = self._other(other)
        return self._text == text if text is not None else False

    def __ne__(self, other):
        return not self.__eq__(other)

    def __lt__(self, other):
        text = self._other(other)
        return NotImplemented if text is None else self._text < text

    def __le__(self, other):
        text = self._other(other)
        return NotImplemented if text is None else self._text <= text

    def __gt__(self, other):
        text = self._other(other)
        return NotImplemented if text is None else self._text > text

    def __ge__(self, other):
        text = self._other(other)
        return NotImplemented if text is None else self._text >= text

    def __len__(self):
        return len(self._text)

    def __bool__(self):
        return len(self._text) != 0

    __nonzero__ = __bool__

    def __iter__(self):
        return iter(list(self._text))

    def __contains__(self, value):
        return isinstance(value, str) and len(value) == 1 and value in self._text

    def __getitem__(self, index):
        if isinstance(index, slice):
            return string(self._text[index])
        if isinstance(index, bool) or not isinstance(index, int):
            raise TypeError("in method 'string___getitem__', argument 2 of type 'std::basic_string< char >::difference_type'")
        try:
            return self._text[index]
        except IndexError:
            raise IndexError("index out of range")

    def __setitem__(self, index, value):
        characters = list(self._text)
        if isinstance(index, slice):
            replacement = list(_chars(value, "__setitem__", 3))
            characters[index] = replacement
        else:
            if isinstance(index, bool) or not isinstance(index, int):
                raise TypeError("in method 'string___setitem__', argument 2 of type 'std::basic_string< char >::difference_type'")
            character = _char(value, "__setitem__", 3)
            try:
                characters[index] = character
            except IndexError:
                raise IndexError("index out of range")
        self._text = "".join(characters)

    def __delitem__(self, index):
        characters = list(self._text)
        try:
            del characters[index]
        except IndexError:
            raise IndexError("index out of range")
        self._text = "".join(characters)

    def __add__(self, other):
        text = self._other(other)
        if text is None:
            return NotImplemented
        return string(self._text + text)

    def __radd__(self, other):
        if not isinstance(other, str):
            return NotImplemented
        return string(other + self._text)

    def __iadd__(self, other):
        self._text += _chars(other, "__iadd__", 2)
        return self

    def size(self):
        return len(self._text)

    length = size

    def empty(self):
        return self._text == ""

    def max_size(self):
        return 9223372036854775807

    def capacity(self):
        return max(len(self._text), getattr(self, "_capacity", 0))

    def reserve(self, count=0):
        self._capacity = max(_size_t(count, "reserve", 2), getattr(self, "_capacity", 0))

    def shrink_to_fit(self):
        self._capacity = 0

    def c_str(self):
        return self._text.split("\0", 1)[0]

    def swap(self, other):
        self._text, other._text = other._text, self._text

    def resize(self, count, character=None):
        count = _size_t(count, "resize", 2)
        fill = "\0" if character is None else _char(character, "resize", 3)
        self._text = self._text[:count] + fill * max(0, count - len(self._text))

    def assign(self, *arguments):
        if len(arguments) == 1:
            self._text = _chars(arguments[0], "assign", 2)
        elif len(arguments) == 2:
            self._text = _char(arguments[1], "assign", 3) * _size_t(arguments[0], "assign", 2)
        elif len(arguments) == 3:
            source = _chars(arguments[0], "assign", 2)
            start = _size_t(arguments[1], "assign", 3)
            self._text = source[start : start + _size_t(arguments[2], "assign", 4)]
        else:
            raise TypeError("Wrong number or type of arguments for overloaded function 'string_assign'.")

    def _find_arguments(self, method, target, position):
        needle = _chars(target, method, 2) if not isinstance(target, int) else None
        return needle, _size_t(position, method, 3)

    def find(self, target, position=0):
        needle, position = self._find_arguments("find", target, position)
        if needle is None or needle == "":
            return _NPOS
        index = self._text.find(needle, position)
        return _NPOS if index < 0 else index

    def rfind(self, target, position=_NPOS):
        needle, position = self._find_arguments("rfind", target, position)
        if needle is None or needle == "":
            return _NPOS
        end = min(len(self._text), position + len(needle))
        index = self._text.rfind(needle, 0, end)
        return _NPOS if index < 0 else index

    def find_first_of(self, characters, position=0):
        wanted = _chars(characters, "find_first_of", 2)
        position = _size_t(position, "find_first_of", 3)
        for index in range(position, len(self._text)):
            if self._text[index] in wanted:
                return index
        return _NPOS

    def find_first_not_of(self, characters, position=0):
        unwanted = _chars(characters, "find_first_not_of", 2)
        position = _size_t(position, "find_first_not_of", 3)
        for index in range(position, len(self._text)):
            if self._text[index] not in unwanted:
                return index
        return _NPOS

    def find_last_of(self, characters, position=_NPOS):
        wanted = _chars(characters, "find_last_of", 2)
        position = _size_t(position, "find_last_of", 3)
        for index in range(min(position, len(self._text) - 1), -1, -1):
            if self._text[index] in wanted:
                return index
        return _NPOS

    def find_last_not_of(self, characters, position=_NPOS):
        unwanted = _chars(characters, "find_last_not_of", 2)
        position = _size_t(position, "find_last_not_of", 3)
        for index in range(min(position, len(self._text) - 1), -1, -1):
            if self._text[index] not in unwanted:
                return index
        return _NPOS

    def substr(self, position=0, count=_NPOS):
        position = _size_t(position, "substr", 2)
        count = _size_t(count, "substr", 3)
        return self._text[position : position + count]

    def insert(self, where, *arguments):
        if isinstance(where, SwigPyIterator):
            self._text = self._text[: where._position] + _char(arguments[0], "insert", 3) + self._text[where._position :]
            return self
        position = _size_t(where, "insert", 2)
        if len(arguments) == 1:
            self._text = self._text[:position] + _chars(arguments[0], "insert", 3) + self._text[position:]
        else:
            self._text = self._text[:position] + _char(arguments[1], "insert", 4) * _size_t(arguments[0], "insert", 3) + self._text[position:]
        return self

    def erase(self, first, count=None):
        if isinstance(first, SwigPyIterator):
            stop = count._position if count is not None else first._position + 1
            self._text = self._text[: first._position] + self._text[stop:]
            return self
        position = _size_t(first, "erase", 2)
        count = _NPOS if count is None else _size_t(count, "erase", 3)
        self._text = self._text[:position] + self._text[position + count :]
        return self

    def replace(self, position, count, *arguments):
        position = _size_t(position, "replace", 2)
        count = _size_t(count, "replace", 3)
        if len(arguments) == 1:
            replacement = _chars(arguments[0], "replace", 4)
        else:
            replacement = _char(arguments[1], "replace", 5) * _size_t(arguments[0], "replace", 4)
        self._text = self._text[:position] + replacement + self._text[position + count :]
        return self

    def copy(self, _string__s, _string__n, _string__pos=0):
        raise TypeError("in method 'string_copy', argument 2 of type 'std::basic_string< char >::value_type *'")

    def iterator(self):
        return SwigPyIterator(list(self._text), 0)

    def begin(self):
        return SwigPyObject(_ITERATOR)

    end = begin
    rbegin = begin
    rend = begin

    def get_allocator(self):
        return SwigPyObject("std::allocator< char >")


class str_utf8_Map(_SwigMap):
    _name = "str_utf8_Map"
    _template = "std::map< std::basic_string< char,std::char_traits< char >,std::allocator< char > >,UTF8 >"
    _short = "map"
    _key_name = "std::string"

    def _key(self, key, method):
        if isinstance(key, string):
            return key._text
        if isinstance(key, str):
            return key
        raise TypeError(f"in method 'str_utf8_Map_{method}', argument 2 of type '{self._template}::key_type'")

    def _key_out(self, key):
        return string(key)

    def _value_get(self, value):
        return UTF8._ref(value._cell)

    def _value_out(self, value):
        return UTF8._ref(value._cell)

    def _value_get(self, value):
        return UTF8._ref(value._cell)

    def _value_out(self, value):
        return UTF8._ref(value._cell)

    def _value_in(self, value):
        if not isinstance(value, UTF8):
            raise TypeError(f"in method 'str_utf8_Map___setitem__', argument 3 of type '{self._template}::mapped_type const &'")
        return UTF8(value)

    def asdict(self):
        raise SystemError("<built-in function str_utf8_Map_asdict> returned a result with an exception set")
