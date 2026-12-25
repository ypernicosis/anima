import datetime

MAX_RESOLVE_DEPTH = 6
ESCAPED_DOLLAR = "<<<ESC_DOLLAR:"
ESCAPED_AT = "<<<ESC_AT:"

_UNESCAPE = {
    "dblquote": '"',
    "quote": "'",
    "lt": "<",
    "gt": ">",
    "backslash": "\\",
    "slash": "/",
    "bar": "|",
    "comma": ",",
    "colon": ":",
    "space": " ",
    "dollar": "$",
    "tab": "\t",
    "return": "\n",
    "brace": "{",
}


def unescape_string(source):
    size = len(source)
    if size <= 2:
        return source
    out = []
    ch = ""
    i = 0
    while i < size:
        prev = ch
        ch = source[i]
        if ch == "{":
            token = []
            depth = 1
            terminated = False
            i += 1
            while i < size:
                ch = source[i]
                if ch == "{":
                    depth += 1
                elif ch == "}":
                    depth -= 1
                if depth <= 0:
                    terminated = True
                    break
                token.append(ch)
                i += 1
            token = "".join(token)
            if not terminated:
                out.append("{" + unescape_string(token))
            elif prev in ("$", "~", "^", "_"):
                out.append("{" + unescape_string(token) + "}")
            elif token in _UNESCAPE:
                out.append(_UNESCAPE[token])
            else:
                out.append("{" + unescape_string(token) + "}")
        else:
            out.append(ch)
        i += 1
    return "".join(out)


def _copy_marker_body(source, i, target):
    braces = 1
    while i < len(source) and braces > 0:
        if source[i] == "{":
            braces += 1
        elif source[i] == "}":
            braces -= 1
        target.append(source[i])
        i += 1
    return i


def _marker_at(source, i):
    for marker in (ESCAPED_DOLLAR, ESCAPED_AT):
        if source.startswith(marker, i):
            return marker
    return None


def expand_text_vars(source, resolver, depth=0):
    size = len(source)
    out = []
    i = 0
    while i < size:
        marker = _marker_at(source, i)
        if marker:
            out.append(marker)
            i = _copy_marker_body(source, i + len(marker), out)
            continue
        if source[i] == "\\" and i + 2 < size and source[i + 1] in "$@" and source[i + 2] == "{":
            out.append(ESCAPED_DOLLAR if source[i + 1] == "$" else ESCAPED_AT)
            i = _copy_marker_body(source, i + 3, out)
            continue
        if source[i] in "$@" and i + 1 < size and source[i + 1] == "{":
            is_math = source[i] == "@"
            token = []
            braces = 1
            i += 2
            while i < size:
                marker = _marker_at(source, i)
                if marker:
                    token.append(marker)
                    i = _copy_marker_body(source, i + len(marker), token)
                    continue
                if source[i] == "{":
                    braces += 1
                    token.append("{")
                elif source[i] == "}":
                    braces -= 1
                    if braces == 0:
                        break
                    token.append("}")
                else:
                    token.append(source[i])
                i += 1
            token = "".join(token)
            if not token:
                i += 1
                continue
            if ("${" in token or "@{" in token) and depth < MAX_RESOLVE_DEPTH:
                token = expand_text_vars(token, resolver, depth + 1)
            if is_math:
                out.append("@{" + token + "}")
            elif token.startswith(("ERC_WARNING", "ERC_ERROR", "DRC_WARNING", "DRC_ERROR")):
                pass
            else:
                resolved = [token]
                if resolver(resolved):
                    out.append(resolved[0])
                else:
                    out.append("${" + token + "}")
        else:
            out.append(source[i])
        i += 1
    return "".join(out)


def resolve_text_vars(source, resolver, depth):
    text = source
    while "${" in text or "@{" in text:
        depth += 1
        if depth > MAX_RESOLVE_DEPTH:
            break
        text = expand_text_vars(text, resolver)
        if "@{" in text:
            break
    return text


def project_resolver(project):
    from ._board import TITLE_BLOCK

    board = getattr(project, "value", None)
    data = board._project_data() if board is not None and hasattr(board, "_project_data") else None
    fixed = {
        "CURRENT_DATE": TITLE_BLOCK.GetCurrentDate,
        "CURRENT_TIME_HH_MM_SS": TITLE_BLOCK.GetCurrentTimeHHMMSS,
        "CURRENT_TIME_LOCALE": TITLE_BLOCK.GetCurrentTimeLocale,
    }

    if data is None:
        data = {"name": "", "vcs_hash": "no hash", "vcs_short_hash": "no hash", "text_vars": {}}

    def resolve(token):
        if token[0] in fixed:
            token[0] = fixed[token[0]]()
            return True
        return _project_var(data, token)

    return resolve


def title_block_resolve(block, token, project):
    from ._board import TITLE_BLOCK

    if token == "ISSUE_DATE":
        value = block.GetDate()
    elif token == "CURRENT_DATE":
        value = TITLE_BLOCK.GetCurrentDate()
    elif token == "CURRENT_TIME_HH_MM_SS":
        value = TITLE_BLOCK.GetCurrentTimeHHMMSS()
    elif token == "CURRENT_TIME_LOCALE":
        value = TITLE_BLOCK.GetCurrentTimeLocale()
    elif token == "REVISION":
        value = block.GetRevision()
    elif token == "TITLE":
        value = block.GetTitle()
    elif token == "COMPANY":
        value = block.GetCompany()
    elif len(token) == 8 and token[:7] == "COMMENT" and token[7] in "123456789":
        value = block.GetComment(int(token[7]) - 1)
    else:
        return None
    if project is not None and token != "CURRENT_DATE":
        value = expand_text_vars(value, project_resolver(project))
    if value == "${" + token + "}":
        return None
    return value


def _project_var(project, cell):
    token = cell[0]
    if token == "PROJECTNAME":
        cell[0] = project["name"]
    elif token == "VCSHASH":
        cell[0] = project["vcs_hash"]
    elif token == "VCSSHORTHASH":
        cell[0] = project["vcs_short_hash"]
    elif token in project["text_vars"]:
        cell[0] = project["text_vars"][token]
    else:
        return False
    return True


def board_resolve(board, token, depth):
    if board is None:
        return None
    if ":" in token:
        reference, _, remainder = token.partition(":")
        footprint = next((fp for fp in board.GetFootprints() if fp.m_Uuid.AsString() == reference), None)
        if footprint is not None:
            resolved = footprint_resolve(board, footprint, remainder, depth + 1)
            if resolved is not None:
                return resolved
        else:
            lower = reference.lower()
            footprint = next((fp for fp in board.GetFootprints() if fp.GetReference().lower() == lower), None)
            if footprint is None:
                return f"<Unknown reference: {reference}>"
            resolved = footprint_resolve(board, footprint, remainder, depth + 1)
            if resolved is None:
                return f"<Unresolved: {footprint.GetReference()}:{remainder}>"
            return resolved
    filename = board.GetFileName()
    if token == "FILENAME":
        return filename.replace("\\", "/").rsplit("/", 1)[-1]
    if token == "FILEPATH":
        return filename
    if token == "VARIANT":
        return board.GetCurrentVariant()
    if token == "VARIANT_DESC":
        return board.GetVariantDescription(board.GetCurrentVariant())
    from ._board_extra import pointer

    project = pointer("PROJECT *", board)
    value = title_block_resolve(board.GetTitleBlock(), token, project)
    if value is not None:
        return value
    cell = [token]
    if project_resolver(project)(cell):
        return cell[0]
    properties = board.GetProperties()
    return properties[token] if token in properties else None


def footprint_resolve(board, footprint, token, depth):
    if token == "REFERENCE":
        return field_shown_text(board, footprint, footprint.Reference(), depth + 1)
    if token == "VALUE":
        return field_shown_text(board, footprint, footprint.Value(), depth + 1)
    if token == "LAYER":
        return footprint.GetLayerName()
    if token == "FOOTPRINT_LIBRARY":
        return str(footprint.GetFPID().GetLibNickname())
    if token == "FOOTPRINT_NAME":
        return str(footprint.GetFPID().GetLibItemName())
    for prefix in ("SHORT_NET_NAME(", "NET_NAME(", "NET_CLASS(", "PIN_NAME("):
        if token.startswith(prefix):
            number = token.partition("(")[2].rpartition(")")[0]
            for pad in footprint.Pads():
                if pad.GetNumber() == number:
                    if prefix == "SHORT_NET_NAME(":
                        return pad.GetShortNetname()
                    if prefix == "NET_NAME(":
                        return pad.GetNetname()
                    if prefix == "NET_CLASS(":
                        return pad.GetNetClassName()
                    return pad.GetPinFunction()
            return board_resolve(board, token, depth + 1)
    field = footprint.GetField(token)
    if field is not None:
        return field_shown_text(board, footprint, field, depth + 1)
    return board_resolve(board, token, depth + 1)


def _resolve(board, footprint, layer_name, text, depth):
    def resolver(cell):
        token = cell[0]
        if token == "LAYER":
            cell[0] = layer_name
            return True
        if footprint is not None:
            resolved = footprint_resolve(board, footprint, token, depth + 1)
            if resolved is not None:
                cell[0] = resolved
                return True
        if board is not None:
            resolved = board_resolve(board, token, depth + 1)
            if resolved is not None:
                cell[0] = resolved
                return True
        return False

    return resolve_text_vars(text, resolver, depth)


def _restore(text):
    return text.replace(ESCAPED_DOLLAR, "${").replace(ESCAPED_AT, "@{")


def field_shown_text(board, footprint, field, depth=0):
    shown = unescape_string(field._text_proto.text)
    if "${" in shown or "@{" in shown:
        shown = _resolve(board, footprint, field.GetLayerName(), shown, depth)
    return _restore(shown)


def shown_text(board, footprint, item, depth=0):
    shown = unescape_string(item._text_proto.text)
    if "${" in shown or "@{" in shown:
        shown = _resolve(board, footprint, item.GetLayerName(), shown, depth)
    return _restore(shown)
