import fnmatch
import os

from ._textvars import expand_text_vars

_WINDOWS = os.name == "nt"
_PREDEFINED_ENV_VARS = (
    "KIPRJMOD",
    "KICAD10_SYMBOL_DIR",
    "KICAD10_3DMODEL_DIR",
    "KICAD10_FOOTPRINT_DIR",
    "KICAD10_TEMPLATE_DIR",
    "KICAD_USER_TEMPLATE_DIR",
    "KICAD_PTEMPLATES",
    "KICAD10_3RD_PARTY",
)
_WHITESPACE = " \t\n\r"


def _is_versioned_env_var(name, base_name):
    suffix = "_" + base_name
    if not name.startswith("KICAD") or not name.endswith(suffix):
        return False
    version = name[len("KICAD") : len(name) - len(suffix)]
    return bool(version) and all(character in "0123456789" for character in version)


def _versioned_env_var(pattern):
    for name in _PREDEFINED_ENV_VARS:
        if fnmatch.fnmatchcase(name, pattern):
            value = os.environ.get(name)
            if value is not None:
                return value
    return None


def _is_alnum(character):
    return character.isalnum()


def _expand_env_vars(text, seen=None, allow_escapes=True):
    if seen is not None:
        if text in seen:
            return text
        seen.add(text)
    length = len(text)
    result = []
    n = 0
    while n < length:
        current = text[n]
        if current == "$" or (_WINDOWS and current == "%"):
            closing = None
            if _WINDOWS and current == "%":
                closing = "%"
            elif n == length - 1:
                closing = None
            elif text[n + 1] == "(":
                closing = ")"
                n += 1
                current = text[n]
            elif text[n + 1] == "{":
                closing = "}"
                n += 1
                current = text[n]
            m = n + 1
            if m >= length:
                n += 1
                continue
            following = text[m]
            while _is_alnum(following) or following in "_:":
                m += 1
                if m == length:
                    following = ""
                    break
                following = text[m]
            name = text[n + 1 : m]
            expanded = False
            value = os.environ.get(name)
            if value is not None:
                result.append(value)
                expanded = True
            else:
                versioned = None
                wildcard = False
                if "KISYS3DMOD" in name or _is_versioned_env_var(name, "3DMODEL_DIR"):
                    wildcard, versioned = True, _versioned_env_var("KICAD*_3DMODEL_DIR")
                elif name == "KICAD_SYMBOL_DIR" or _is_versioned_env_var(name, "SYMBOL_DIR"):
                    wildcard, versioned = True, _versioned_env_var("KICAD*_SYMBOL_DIR")
                elif _is_versioned_env_var(name, "FOOTPRINT_DIR"):
                    wildcard, versioned = True, _versioned_env_var("KICAD*_FOOTPRINT_DIR")
                elif _is_versioned_env_var(name, "3RD_PARTY"):
                    wildcard, versioned = True, _versioned_env_var("KICAD*_3RD_PARTY")
                if versioned is not None:
                    result.append(versioned)
                    expanded = True
                if not expanded and (closing is not None or not wildcard):
                    if closing is not None and not (_WINDOWS and closing == "%"):
                        result.append(text[n - 1])
                    result.append(current)
                    result.append(name)
            if closing is not None:
                if m == length or following != closing:
                    pass
                else:
                    if not expanded:
                        result.append(closing)
                    m += 1
            n = m - 1
        elif current == "\\":
            if allow_escapes and n < length - 1 and text[n + 1] in "%$":
                n += 1
                result.append(text[n])
            else:
                result.append(current)
        else:
            result.append(current)
        n += 1
    expanded_text = "".join(result)
    first = min((expanded_text.find(character) for character in "{(%" if expanded_text.find(character) >= 0), default=-1)
    last = max((expanded_text.rfind(character) for character in "})%"), default=-1)
    if first != -1 and last != -1 and first != last:
        expanded_text = _expand_env_vars(expanded_text, seen if seen is not None else set(), allow_escapes)
    return expanded_text


def ExpandEnvVarSubstitutions(aString, aProject=None, aAllowEscapes=True):
    return _expand_env_vars(aString, None, aAllowEscapes)


def ExpandTextVars(aSource, aProject=None, aFlags=0, aDepth=0):
    from ._structs import SwigPyObject
    from ._textvars import project_resolver

    if isinstance(aProject, SwigPyObject) and aProject.__type_name__ == "PROJECT *":
        return expand_text_vars(aSource, project_resolver(aProject), 0)
    if aProject is not None and not callable(aProject):
        raise TypeError("Wrong number or type of arguments for overloaded function 'ExpandTextVars'.")
    return expand_text_vars(aSource, lambda token: False, aDepth)


def GetGeneratedFieldDisplayName(aSource):
    return expand_text_vars(aSource, lambda token: True)


def ExpandPathVariables(aPath, aProject=None, aTextResolver=None):
    path = aPath.replace("\\${", "/${").replace("\\@{", "/@{")
    path = ExpandEnvVarSubstitutions(path, aProject)
    if path == "~" or path.startswith("~/") or path.startswith("~\\"):
        path = os.path.expanduser("~") + path[1:]
    return path


def ResolveProjectPath(aPath, aProject=None, aTextResolver=None):
    return ExpandPathVariables(aPath, aProject, aTextResolver)
