import itertools
import os
import weakref

from . import _files
from ._maps import wxString
from ._string import string

_NEST_WIDTH = 2
_QUOTE_THESE = "\t ()%{}"
_PRINT_PROTOTYPES = "Additional information:\nWrong number or type of arguments for overloaded function 'OUTPUTFORMATTER_Print'.\n  Possible C/C++ prototypes are:\n    OUTPUTFORMATTER::Print(int,char const *,...)\n    OUTPUTFORMATTER::Print(char const *,...)\n"


def _text_argument(value, method, position, kind="char const *"):
    if isinstance(value, string):
        return str(value)
    if not isinstance(value, str):
        raise TypeError(f"in method 'OUTPUTFORMATTER_{method}', argument {position} of type '{kind}'")
    return value


class OUTPUTFORMATTER:
    thisown = True

    def __init__(self, *arguments):
        raise AttributeError("No constructor defined - class is abstract")

    def Print(self, *arguments):
        if len(arguments) > 2:
            raise TypeError(f"OUTPUTFORMATTER_Print expected at most 3 arguments, got {len(arguments) + 1}\n" + _PRINT_PROTOTYPES)
        if len(arguments) == 2:
            nest, fmt = arguments
            if isinstance(nest, bool) or not isinstance(nest, int):
                raise TypeError("in method 'OUTPUTFORMATTER_Print', argument 2 of type 'int'\n" + _PRINT_PROTOTYPES)
            text = " " * (_NEST_WIDTH * max(nest, 0)) + self._format(_text_argument(fmt, "Print", 3))
        elif len(arguments) == 1:
            text = self._format(_text_argument(arguments[0], "Print", 2))
        else:
            raise TypeError("Wrong number or type of arguments for overloaded function 'OUTPUTFORMATTER_Print'.\n" + _PRINT_PROTOTYPES)
        self._write(text)
        return len(text.encode("utf-8"))

    @staticmethod
    def _format(fmt):
        return fmt.replace("%%", "%")

    def Finish(self):
        return True

    def GetQuoteChar(self, wrapee):
        wrapee = _text_argument(wrapee, "GetQuoteChar", 2)
        if wrapee == "" or wrapee[0] == "#":
            return self._quote_char
        for index, character in enumerate(wrapee):
            if character in _QUOTE_THESE or (index > 0 and character == "-"):
                return self._quote_char
        return ""

    def Quotes(self, wrapee):
        wrapee = _text_argument(wrapee, "Quotes", 2, "std::string const &")
        escaped = []
        for character in wrapee:
            if character == "\n":
                escaped.append(chr(92) + "n")
            elif character == "\r":
                escaped.append(chr(92) + "r")
            elif character == chr(92):
                escaped.append(chr(92) * 2)
            elif character == '"':
                escaped.append(chr(92) + '"')
            else:
                escaped.append(character)
        return '"' + "".join(escaped) + '"'

    def Quotew(self, wrapee):
        if isinstance(wrapee, bytes):
            wrapee = wrapee.decode("utf-8")
        return self.Quotes(str(wrapee))


class STRING_FORMATTER(OUTPUTFORMATTER):
    def __init__(self, *arguments):
        if len(arguments) > 2:
            raise TypeError(f"new_STRING_FORMATTER expected at most 2 arguments, got {len(arguments)}")
        if arguments:
            if not isinstance(arguments[0], int):
                raise TypeError("in method 'new_STRING_FORMATTER', argument 1 of type 'int'")
            if not -(2**31) <= arguments[0] < 2**31:
                raise OverflowError("in method 'new_STRING_FORMATTER', argument 1 of type 'int'")
        quote_char = '"'
        if len(arguments) == 2:
            argument = arguments[1]
            if isinstance(argument, int) and not isinstance(argument, bool):
                quote_char = chr(argument)
            elif isinstance(argument, str) and len(argument) == 1:
                quote_char = argument
            else:
                raise TypeError("in method 'new_STRING_FORMATTER', argument 2 of type 'char'")
        self._quote_char = quote_char
        self._buffer = string()

    def _write(self, text):
        self._buffer.__iadd__(text)

    def GetString(self):
        return str(self._buffer)

    def MutableString(self):
        return self._buffer

    def Clear(self):
        self._buffer = string()

    def StripUseless(self):
        kept = [character for character in str(self._buffer) if not character.isspace() and character not in '()"']
        self._buffer = string("".join(kept))

    def __repr__(self):
        return f"<pcbnew.STRING_FORMATTER; proxy of <Swig Object of type 'STRING_FORMATTER *' at 0x{id(self):x}> >"


_sibling_counter = itertools.count()


class _PendingFile:
    def __init__(self, path):
        self.path = os.path.join(os.getcwd(), path)
        _files.allow(self.path)
        self.temp = None
        target = os.path.realpath(self.path)
        for _attempt in range(32):
            candidate = f"{target}.kicad-save-{os.getpid()}-{next(_sibling_counter)}"
            try:
                os.close(os.open(candidate, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o666))
            except FileExistsError:
                continue
            except OSError:
                break
            self.temp = candidate
            break
        if self.temp is None:
            raise RuntimeError(f"Unable to open {path} for writing.")
        self._discard = weakref.finalize(self, _remove_if_present, self.temp)
        self.parts = []

    def _write_pending(self, text):
        try:
            _files.write(self.path, text)
        finally:
            self._discard()


def _remove_if_present(path):
    try:
        os.remove(path)
    except FileNotFoundError:
        pass


class FILE_OUTPUTFORMATTER(OUTPUTFORMATTER):
    def __init__(self, *arguments):
        if len(arguments) == 0:
            raise TypeError("Wrong number or type of arguments for overloaded function 'new_FILE_OUTPUTFORMATTER'.")
        if len(arguments) > 1:
            raise TypeError("in method 'new_FILE_OUTPUTFORMATTER', argument 2 of type 'wxChar const *'")
        name = arguments[0]
        if isinstance(name, wxString):
            raise TypeError("in method 'new_FILE_OUTPUTFORMATTER', argument 1 of type 'wxString const &'")
        self._quote_char = '"'
        self._pending = _PendingFile(name.decode("utf-8") if isinstance(name, bytes) else str(name))

    def _write(self, text):
        self._pending.parts.append(text)

    def Finish(self):
        if self._pending is not None:
            self._pending._write_pending("".join(self._pending.parts))
            self._pending = None
        return True

    def __repr__(self):
        return f"<pcbnew.FILE_OUTPUTFORMATTER; proxy of <Swig Object of type 'FILE_OUTPUTFORMATTER *' at 0x{id(self):x}> >"


class KI_PARAM_ERROR:
    thisown = True

    def __init__(self, *arguments):
        if len(arguments) > 1:
            raise TypeError(f"new_KI_PARAM_ERROR expected at most 1 arguments, got {len(arguments)}")
        if arguments and not isinstance(arguments[0], wxString):
            raise TypeError("in method 'new_KI_PARAM_ERROR', argument 1 of type 'wxString const &'")
        self._message = str(arguments[0]) if arguments else ""

    def What(self):
        return wxString._of(self._message)

    def __repr__(self):
        return f"<pcbnew.KI_PARAM_ERROR; proxy of <Swig Object of type 'KI_PARAM_ERROR *' at 0x{id(self):x}> >"


class IO_ERROR:
    thisown = True

    def __init__(self, *arguments):
        self._problem = ""
        self._where = ""
        if arguments:
            if len(arguments) != 4:
                raise TypeError("Wrong number or type of arguments for overloaded function 'new_IO_ERROR'.")
            self.init(*arguments)

    def init(self, aProblem, aThrowersFile, aThrowersFunction, aThrowersLineNumber):
        if not isinstance(aProblem, wxString):
            raise TypeError("in method 'IO_ERROR_init', argument 2 of type 'wxString const &'")
        if not isinstance(aThrowersFile, str):
            raise TypeError("in method 'IO_ERROR_init', argument 3 of type 'char const *'")
        if not isinstance(aThrowersFunction, str):
            raise TypeError("in method 'IO_ERROR_init', argument 4 of type 'char const *'")
        if isinstance(aThrowersLineNumber, bool) or not isinstance(aThrowersLineNumber, int):
            raise TypeError("in method 'IO_ERROR_init', argument 5 of type 'int'")
        self._problem = str(aProblem)
        self._where = f"from {aThrowersFile.rsplit('/', 1)[-1]} : {aThrowersFunction}() line {aThrowersLineNumber}"

    def Problem(self):
        return wxString._of(self._problem)

    def Where(self):
        return wxString._of(self._where)

    def What(self):
        return wxString._of(self._problem)

    def what(self):
        return self._problem

    def __repr__(self):
        return f"<pcbnew.IO_ERROR; proxy of <Swig Object of type 'IO_ERROR *' at 0x{id(self):x}> >"
