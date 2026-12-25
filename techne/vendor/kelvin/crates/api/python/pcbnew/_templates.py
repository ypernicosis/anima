from ._formatter import OUTPUTFORMATTER
from ._structs import SwigPyObject, TEMPLATE_FIELDNAME

_MANDATORY_FIELD_NAMES = ("reference", "value", "footprint", "datasheet", "description")
_KEYWORDS = ("field", "name", "templatefields", "url", "value", "visible")
_WHITESPACE = " \t\r\n\f\v"
_ESCAPES = {"a": "\a", "b": "\b", "f": "\f", "n": "\n", "r": "\r", "t": "\t", "v": "\v"}
_VECTOR_TYPE = "std::vector< TEMPLATE_FIELDNAME,std::allocator< TEMPLATE_FIELDNAME > > *"


class _ParseError(Exception):
    pass


class _Lexer:
    def __init__(self, text):
        self._text = text
        self._index = 0
        self.current = ""

    def next_token(self):
        text = self._text
        while self._index < len(text) and text[self._index] in _WHITESPACE:
            self._index += 1
        if self._index >= len(text):
            self.current = ""
            return "EOF"
        character = text[self._index]
        if character == "(":
            self._index += 1
            self.current = character
            return "LEFT"
        if character == ")":
            self._index += 1
            self.current = character
            return "RIGHT"
        if character == '"':
            return self._quoted()
        start = self._index
        while self._index < len(text) and text[self._index] not in _WHITESPACE and text[self._index] not in "()":
            self._index += 1
        self.current = text[start:self._index]
        return self.current if self.current in _KEYWORDS else "SYMBOL"

    def _quoted(self):
        text = self._text
        self._index += 1
        value = []
        while True:
            if self._index >= len(text):
                raise _ParseError("unterminated delimited string")
            character = text[self._index]
            self._index += 1
            if character == '"':
                break
            if character != "\\":
                value.append(character)
                continue
            if self._index >= len(text):
                raise _ParseError("unterminated delimited string")
            escaped = text[self._index]
            self._index += 1
            if escaped in _ESCAPES:
                value.append(_ESCAPES[escaped])
            elif escaped == "x":
                digits = ""
                while len(digits) < 2 and self._index < len(text) and text[self._index] in "0123456789abcdefABCDEF":
                    digits += text[self._index]
                    self._index += 1
                value.append(chr(int(digits, 16)) if digits else "x")
            elif escaped in "01234567":
                digits = escaped
                while len(digits) < 3 and self._index < len(text) and text[self._index] in "01234567":
                    digits += text[self._index]
                    self._index += 1
                value.append(chr(int(digits, 8)))
            else:
                value.append(escaped)
        self.current = "".join(value)
        return "STRING"

    def need(self, expected):
        if self.next_token() != expected:
            raise _ParseError(f"expecting {expected}")

    def need_symbol_or_number(self):
        if self.next_token() in ("LEFT", "RIGHT", "EOF"):
            raise _ParseError("expecting a symbol")


def _parse_field(lexer):
    field = TEMPLATE_FIELDNAME()
    lexer.need("LEFT")
    if lexer.next_token() != "name":
        raise _ParseError("expecting name")
    lexer.need_symbol_or_number()
    field.m_Name = lexer.current
    lexer.need("RIGHT")
    while True:
        token = lexer.next_token()
        if token in ("RIGHT", "EOF"):
            break
        if token == "LEFT":
            token = lexer.next_token()
        if token == "value":
            lexer.need_symbol_or_number()
            lexer.need("RIGHT")
        elif token == "visible":
            field.m_Visible = True
        elif token == "url":
            field.m_URL = True
        else:
            raise _ParseError("expecting value|url|visible")
    return field


def _resolve(templates):
    if not templates._resolved_dirty:
        return
    resolved = [TEMPLATE_FIELDNAME(field) for field in templates._project]
    project_names = {field.m_Name for field in templates._project}
    resolved.extend(TEMPLATE_FIELDNAME(field) for field in templates._globals if field.m_Name not in project_names)
    templates._resolved = resolved
    templates._resolved_dirty = False


class TEMPLATES:
    thisown = True

    def __init__(self):
        self._globals = []
        self._project = []
        self._resolved = []
        self._resolved_dirty = True

    def Format(self, out, aGlobal):
        if not isinstance(out, OUTPUTFORMATTER):
            raise TypeError("in method 'TEMPLATES_Format', argument 2 of type 'OUTPUTFORMATTER *'")
        if not isinstance(aGlobal, bool):
            raise TypeError("in method 'TEMPLATES_Format', argument 3 of type 'bool'")
        out.Print("(templatefields")
        for field in self._globals if aGlobal else self._project:
            if field.m_Name:
                text = "(field (name %s)" % out.Quotew(field.m_Name).replace("%", "%%")
                if field.m_Visible:
                    text += " visible"
                if field.m_URL:
                    text += " url"
                out.Print(text + ")")
        out.Print(")")

    def AddTemplateFieldName(self, aFieldName, aGlobal):
        if not isinstance(aFieldName, TEMPLATE_FIELDNAME):
            raise TypeError("in method 'TEMPLATES_AddTemplateFieldName', argument 2 of type 'TEMPLATE_FIELDNAME const &'")
        if not isinstance(aGlobal, bool):
            raise TypeError("in method 'TEMPLATES_AddTemplateFieldName', argument 3 of type 'bool'")
        if aFieldName.m_Name.lower() in _MANDATORY_FIELD_NAMES:
            return
        target = self._globals if aGlobal else self._project
        for index, existing in enumerate(target):
            if existing.m_Name == aFieldName.m_Name:
                target[index] = TEMPLATE_FIELDNAME(aFieldName)
                self._resolved_dirty = True
                return
        target.append(TEMPLATE_FIELDNAME(aFieldName))
        self._resolved_dirty = True

    def AddTemplateFieldNames(self, aSerializedFieldNames):
        lexer = _Lexer(str(aSerializedFieldNames))
        try:
            while True:
                token = lexer.next_token()
                if token in ("RIGHT", "EOF"):
                    break
                if token == "LEFT":
                    token = lexer.next_token()
                if token == "templatefields":
                    continue
                if token != "field":
                    raise _ParseError("unexpected token")
                field = _parse_field(lexer)
                if field.m_Name:
                    self.AddTemplateFieldName(field, True)
        except _ParseError:
            pass

    def DeleteAllFieldNameTemplates(self, aGlobal):
        if not isinstance(aGlobal, bool):
            raise TypeError("in method 'TEMPLATES_DeleteAllFieldNameTemplates', argument 2 of type 'bool'")
        if aGlobal:
            self._globals = []
            self._resolved = [TEMPLATE_FIELDNAME(field) for field in self._project]
        else:
            self._project = []
            self._resolved = [TEMPLATE_FIELDNAME(field) for field in self._globals]
        self._resolved_dirty = False

    def GetTemplateFieldNames(self, *arguments):
        if len(arguments) > 1:
            raise TypeError("Wrong number or type of arguments for overloaded function 'TEMPLATES_GetTemplateFieldNames'.")
        if arguments and not isinstance(arguments[0], bool):
            raise TypeError("in method 'TEMPLATES_GetTemplateFieldNames', argument 2 of type 'bool'")
        if not arguments:
            _resolve(self)
        return SwigPyObject(_VECTOR_TYPE)

    def GetFieldName(self, aName):
        _resolve(self)
        name = str(aName)
        for field in self._resolved:
            if field.m_Name == name:
                return field
        return None

    def __repr__(self):
        return f"<pcbnew.TEMPLATES; proxy of <Swig Object of type 'TEMPLATES *' at 0x{id(self):x}> >"
