from ._utf8 import UTF8

_ILLEGAL_ITEM_CHARACTERS = ":\t\n\r\\<>\""
_ILLEGAL_LIBRARY_CHARACTERS = "\\:"
_BMP_MASK = 0xFFFF


def _utf8_argument(value, method, position):
    if isinstance(value, UTF8):
        return value._text
    if value is None:
        raise TypeError(f"invalid null reference in method 'LIB_ID_{method}', argument {position} of type 'UTF8 const &'")
    raise TypeError(f"in method 'LIB_ID_{method}', argument {position} of type 'UTF8 const &'")


def _bool_argument(value, method, position):
    if not isinstance(value, bool):
        raise TypeError(f"in method 'LIB_ID_{method}', argument {position} of type 'bool'")
    return value


def _wx_text(value):
    if isinstance(value, bytes):
        return value.decode("utf-8")
    return str(value)


def _byte_offset(text, index):
    return len(text[:index].encode("utf-8"))


def _check_lib_nickname(text):
    index = text.find(":")
    return -1 if index < 0 else _byte_offset(text, index)


def _is_legal_char(character):
    return character not in _ILLEGAL_ITEM_CHARACTERS


def _is_legal_library_name_char(character):
    return ord(character) >= 32 and character not in _ILLEGAL_LIBRARY_CHARACTERS


def _compare(left, right):
    left, right = left.encode("utf-8"), right.encode("utf-8")
    return (left > right) - (left < right)


class LIB_ID:
    thisown = True

    def __init__(self, *arguments):
        if len(arguments) > 2:
            raise TypeError(f"new_LIB_ID expected at most 2 arguments, got {len(arguments)}")
        if len(arguments) == 1:
            raise TypeError("Wrong number or type of arguments for overloaded function 'new_LIB_ID'.")
        self._library = UTF8("")
        self._item = UTF8("")
        self._sub_library = ""
        if arguments:
            self._library._text = _wx_text(arguments[0])
            self._item._text = _wx_text(arguments[1])

    @classmethod
    def _from_message(cls, message):
        instance = cls()
        instance._library._text = message.library_nickname
        instance._item._text = message.entry_name
        return instance

    def _format(self):
        return f"{self._library._text}:{self._item._text}" if self._library._text else self._item._text

    def Parse(self, aId, aFix=False):
        text = _utf8_argument(aId, "Parse", 2)
        _bool_argument(aFix, "Parse", 3)
        self.clear()
        offset = -1
        position = text.find(":")
        if position >= 0:
            offset = self.SetLibNickname(UTF8(text[:position]))
            if offset > -1:
                return offset
            position += 1
        else:
            position = 0
        name = text[position:]
        if aFix:
            name = self._fixed(name, False)
        else:
            offset = self._first_illegal_offset(name)
        if offset > -1:
            return offset
        self.SetLibItemName(UTF8(name))
        return -1

    def GetLibNickname(self):
        return self._library

    def GetUniStringLibNickname(self):
        return self._library._text

    def SetLibNickname(self, aLibNickname):
        text = _utf8_argument(aLibNickname, "SetLibNickname", 2)
        offset = _check_lib_nickname(text)
        if offset == -1:
            self._library._text = text
        return offset

    def GetLibItemName(self):
        return self._item

    def GetUniStringLibItemName(self):
        return self._item._text

    def SetLibItemName(self, aLibItemName):
        self._item._text = _utf8_argument(aLibItemName, "SetLibItemName", 2)
        return -1

    def GetSubLibraryName(self):
        return UTF8(self._sub_library)

    def SetSubLibraryName(self, aName):
        self._sub_library = _utf8_argument(aName, "SetSubLibraryName", 2)

    def GetUniStringSubLibraryName(self):
        return self._sub_library

    def GetFullLibraryName(self):
        if not self._sub_library:
            return self._library._text
        return f"{self._library._text} - {self._sub_library}"

    def GetUniStringLibId(self):
        return self._format()

    @staticmethod
    def Format(*arguments):
        if len(arguments) != 2:
            raise TypeError("Wrong number or type of arguments for overloaded function 'LIB_ID_Format'.")
        library = _utf8_argument(arguments[0], "Format", 1)
        item = _utf8_argument(arguments[1], "Format", 2)
        if library:
            if _check_lib_nickname(library) != -1:
                raise ValueError("Illegal character found in library nickname")
            return UTF8(library + ":" + item)
        return UTF8(item)

    def IsValid(self):
        return bool(self._library._text) and bool(self._item._text)

    def IsLegacy(self):
        return not self._library._text and bool(self._item._text)

    def clear(self):
        self._library._text = ""
        self._item._text = ""
        self._sub_library = ""

    def empty(self):
        return not self._library._text and not self._item._text

    def compare(self, aLibId):
        if aLibId is None:
            raise TypeError("invalid null reference in method 'LIB_ID_compare', argument 2 of type 'LIB_ID const &'")
        if not isinstance(aLibId, LIB_ID):
            raise TypeError("in method 'LIB_ID_compare', argument 2 of type 'LIB_ID const &'")
        if aLibId is self:
            return 0
        result = _compare(self._library._text, aLibId._library._text)
        if result != 0:
            return result
        return _compare(self._item._text, aLibId._item._text)

    @staticmethod
    def _first_illegal_offset(text):
        for index, character in enumerate(text):
            if not _is_legal_char(character):
                return _byte_offset(text, index)
        return -1

    @staticmethod
    def HasIllegalChars(aLibItemName):
        return LIB_ID._first_illegal_offset(_utf8_argument(aLibItemName, "HasIllegalChars", 1))

    @staticmethod
    def _fixed(text, library):
        legal = _is_legal_library_name_char if library else _is_legal_char
        fixed = []
        for character in text:
            if ord(character) > _BMP_MASK:
                character = chr(ord(character) & _BMP_MASK)
            fixed.append(character if legal(character) else "_")
        return "".join(fixed)

    @staticmethod
    def FixIllegalChars(aLibItemName, aLib):
        text = _utf8_argument(aLibItemName, "FixIllegalChars", 1)
        _bool_argument(aLib, "FixIllegalChars", 2)
        return UTF8(LIB_ID._fixed(text, aLib))

    @staticmethod
    def FindIllegalLibraryNameChar(aLibraryName):
        for byte in _utf8_argument(aLibraryName, "FindIllegalLibraryNameChar", 1).encode("utf-8"):
            if byte < 32 or byte in (92, 58):
                return byte
        return 0

    def __eq__(self, other):
        return isinstance(other, LIB_ID) and self.compare(other) == 0

    def __ne__(self, other):
        return not self == other

    def __lt__(self, other):
        if not isinstance(other, LIB_ID):
            return NotImplemented
        return self.compare(other) < 0

    def __gt__(self, other):
        if not isinstance(other, LIB_ID):
            return NotImplemented
        return self.compare(other) > 0

    __hash__ = None

    def __repr__(self):
        return f"<pcbnew.LIB_ID; proxy of <Swig Object of type 'LIB_ID *' at 0x{id(self):x}> >"
