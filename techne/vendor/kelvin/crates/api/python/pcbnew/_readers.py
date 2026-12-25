DEFAULT_MAX_LINE_LENGTH = 16000000
_UNSIGNED_MAX = 2**32


def _wx_text(value):
    if isinstance(value, bytes):
        return value.decode("utf-8")
    return str(value)


def _c_string(raw):
    cut = raw.find(b"\0")
    return (raw if cut < 0 else raw[:cut]).decode("utf-8")


def _unsigned(value, constructor, position):
    if isinstance(value, bool) or not isinstance(value, int):
        raise TypeError(f"in method '{constructor}', argument {position} of type 'unsigned int'")
    if value < 0:
        raise OverflowError(f"in method '{constructor}', argument {position} of type 'unsigned int'")
    if value >= _UNSIGNED_MAX:
        raise OverflowError(f"in method '{constructor}', argument {position} of type 'unsigned int'")
    return value


class LINE_READER:
    thisown = True

    def __init__(self, *arguments):
        raise AttributeError("No constructor defined - class is abstract")

    def ReadLine(self):
        raise NotImplementedError

    def GetSource(self):
        return self._source

    def Line(self):
        return _c_string(self._line)

    def LineNumber(self):
        return self._line_number

    def Length(self):
        return len(self._line)

    def _start(self, source, line_number, max_line_length):
        self._source = source
        self._line = b""
        self._line_number = line_number
        self._max_line_length = max_line_length

    def __repr__(self):
        return f"<pcbnew.{type(self).__name__}; proxy of <Swig Object of type '{type(self).__name__} *' at 0x{id(self):x}> >"


class STRING_LINE_READER(LINE_READER):
    def __init__(self, *arguments):
        if len(arguments) == 1:
            other = arguments[0]
            if not isinstance(other, STRING_LINE_READER):
                raise TypeError("in method 'new_STRING_LINE_READER', argument 1 of type 'STRING_LINE_READER const &'")
            self._start(other._source, other._line_number, DEFAULT_MAX_LINE_LENGTH)
            self._lines = other._lines
            self._index = other._index
            return
        if len(arguments) != 2:
            raise TypeError("Wrong number or type of arguments for overloaded function 'new_STRING_LINE_READER'.")
        text, source = arguments
        if not isinstance(text, str):
            raise TypeError("in method 'new_STRING_LINE_READER', argument 1 of type 'std::string const &'")
        self._start(_wx_text(source), 0, DEFAULT_MAX_LINE_LENGTH)
        self._lines = text.encode("utf-8")
        self._index = 0

    def ReadLine(self):
        newline = self._lines.find(b"\n", self._index)
        length = len(self._lines) - self._index if newline < 0 else newline - self._index + 1
        if length:
            if length >= self._max_line_length:
                raise RuntimeError("Line length exceeded")
            self._line = self._lines[self._index:self._index + length]
            self._index += length
        else:
            self._line = b""
        self._line_number += 1
        return _c_string(self._line) if self._line else None


class FILE_LINE_READER(LINE_READER):
    def __init__(self, *arguments):
        if not 1 <= len(arguments) <= 3:
            raise TypeError("Wrong number or type of arguments for overloaded function 'new_FILE_LINE_READER'.")
        name = arguments[0]
        if not isinstance(name, (str, bytes)):
            raise TypeError("in method 'new_FILE_LINE_READER', argument 1 of type 'FILE *'")
        name = _wx_text(name)
        line_number = 0
        max_line_length = DEFAULT_MAX_LINE_LENGTH
        if len(arguments) >= 2:
            value = arguments[1]
            if isinstance(value, bool) or not isinstance(value, int) or not 0 <= value < _UNSIGNED_MAX:
                raise TypeError("in method 'new_FILE_LINE_READER', argument 1 of type 'FILE *'")
            line_number = value
        if len(arguments) == 3:
            max_line_length = _unsigned(arguments[2], "new_FILE_LINE_READER", 3)
        try:
            handle = open(name, "rb")
        except OSError:
            raise RuntimeError(f"Unable to open {name} for reading.") from None
        self._handle = handle
        self._start(name, line_number, max_line_length)

    def __del__(self):
        handle = getattr(self, "_handle", None)
        if handle is not None:
            handle.close()

    def ReadLine(self):
        self._line = b""
        while True:
            if len(self._line) >= self._max_line_length:
                raise RuntimeError("Maximum line length exceeded")
            chunk = self._handle.readline(self._max_line_length - len(self._line))
            if not chunk:
                break
            self._line += chunk
            if chunk.endswith(b"\n"):
                break
        self._line_number += 1
        return _c_string(self._line) if self._line else None

    def Rewind(self):
        self._handle.seek(0)
        self._line_number = 0

    def FileLength(self):
        length = self._handle.seek(0, 2)
        self._handle.seek(0)
        return length

    def CurPos(self):
        return self._handle.tell()


class INPUTSTREAM_LINE_READER(LINE_READER):
    def __init__(self, aStream, aSource):
        if aStream is not None:
            raise TypeError("in method 'new_INPUTSTREAM_LINE_READER', argument 1 of type 'wxInputStream *'")
        self._start(_wx_text(aSource), 0, DEFAULT_MAX_LINE_LENGTH)

    def ReadLine(self):
        self._line_number += 1
        return None

