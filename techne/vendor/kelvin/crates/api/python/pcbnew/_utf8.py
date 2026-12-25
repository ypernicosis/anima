from ._swig import SwigPyIterator

_NPOS = 18446744073709551615
_SIZE_MAX = _NPOS
_CONSTRUCTORS = "Additional information:\nWrong number or type of arguments for overloaded function 'new_UTF8'.\n  Possible C/C++ prototypes are:\n    UTF8::UTF8(wxString const &)\n    UTF8::UTF8(char const *)\n    UTF8::UTF8(wchar_t const *)\n    UTF8::UTF8(std::string const &)\n    UTF8::UTF8(UTF8 const &)\n    UTF8::UTF8()\n"


def _size_t(value, method, position):
    if not isinstance(value, int) or isinstance(value, bool):
        raise TypeError(f"in method 'UTF8_{method}', argument {position} of type 'size_t'")
    if value < 0 or value > _SIZE_MAX:
        raise OverflowError(f"in method 'UTF8_{method}', argument {position} of type 'size_t'")
    return value


def _string_argument(value, method):
    if isinstance(value, bytes):
        return value.decode("utf-8")
    if not isinstance(value, str):
        raise TypeError(f"in method 'UTF8_{method}', argument 2 of type 'std::string const &'")
    return value


class UTF8:
    npos = _NPOS
    thisown = True

    def __init__(self, *arguments):
        if len(arguments) > 1:
            raise TypeError(f"new_UTF8 expected at most 1 arguments, got {len(arguments)}\n" + _CONSTRUCTORS)
        text = ""
        if arguments:
            argument = arguments[0]
            if isinstance(argument, UTF8):
                text = argument._text
            elif isinstance(argument, bytes):
                text = argument.decode("utf-8")
            elif isinstance(argument, str):
                text = argument
            else:
                raise TypeError("in method 'new_UTF8', argument 1 of type 'std::string const &'\n" + _CONSTRUCTORS)
        self._cell = [text.split("\0", 1)[0]]

    @property
    def _text(self):
        return self._cell[0]

    @_text.setter
    def _text(self, value):
        self._cell[0] = value

    @classmethod
    def _ref(cls, cell):
        instance = cls.__new__(cls)
        instance._cell = cell
        return instance

    def _bytes(self):
        return self._text.encode("utf-8")

    def __str__(self):
        return self._text

    def __repr__(self):
        return f"<pcbnew.UTF8; proxy of <Swig Object of type 'UTF8 *' at 0x{id(self):x}> >"

    __hash__ = None

    def __eq__(self, other):
        if isinstance(other, UTF8):
            return self._text == other._text
        if isinstance(other, str):
            return self._text == other
        return NotImplemented

    def __ne__(self, other):
        result = self.__eq__(other)
        return result if result is NotImplemented else not result

    def __lt__(self, other):
        if isinstance(other, UTF8):
            return self._bytes() < other._bytes()
        return NotImplemented

    def __iadd__(self, other):
        if isinstance(other, UTF8):
            self._text += other._text
        elif isinstance(other, str):
            self._text += other.split("\0", 1)[0]
        return self

    def c_str(self):
        return self._text

    GetChars = c_str
    Cast_to_CChar = c_str
    utf8_to_string = c_str
    utf8_to_wxstring = c_str
    wx_str = c_str

    def length(self):
        return len(self._bytes())

    size = length

    def empty(self):
        return self._text == ""

    def clear(self):
        self._text = ""

    def compare(self, other):
        left, right = self._bytes(), _string_argument(other, "compare").encode("utf-8")
        return (left > right) - (left < right)

    def find(self, character, position=0):
        if isinstance(character, int) and not isinstance(character, bool) and 0 <= character <= 255:
            target = bytes([character])
        elif isinstance(character, str) and len(character) == 0:
            target = b"\0"
        elif isinstance(character, str) and len(character.encode("utf-8")) == 1:
            target = character.encode("utf-8")
        else:
            raise TypeError("in method 'UTF8_find', argument 2 of type 'char'\nAdditional information:\nWrong number or type of arguments for overloaded function 'UTF8_find'.\n  Possible C/C++ prototypes are:\n    UTF8::find(char) const\n    UTF8::find(char,size_t) const\n")
        position = _size_t(position, "find", 3)
        return self._index(self._bytes().find(target, position))

    def find_first_of(self, characters, position=0):
        if not isinstance(characters, str):
            raise TypeError("in method 'UTF8_find_first_of', argument 2 of type 'std::string const &'\nAdditional information:\nWrong number or type of arguments for overloaded function 'UTF8_find_first_of'.\n  Possible C/C++ prototypes are:\n    UTF8::find_first_of(std::string const &,std::string::size_type) const\n    UTF8::find_first_of(std::string const &) const\n")
        position = _size_t(position, "find_first_of", 3)
        data = self._bytes()
        wanted = set(characters.encode("utf-8"))
        for index in range(position, len(data)):
            if data[index] in wanted:
                return index
        return _NPOS

    def substr(self, position=0, count=_NPOS):
        position = _size_t(position, "substr", 2)
        count = _size_t(count, "substr", 3)
        data = self._bytes()
        return data[position : position + count].decode("utf-8", "replace")

    @staticmethod
    def _index(index):
        return _NPOS if index < 0 else index

    def begin(self):
        return SwigPyIterator(list(self._text), 0)

    def end(self):
        return SwigPyIterator(list(self._text), len(self._text))
