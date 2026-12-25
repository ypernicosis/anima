import hashlib
import json
import os
import tempfile
import weakref
from collections import OrderedDict

from ._geometry import BOX2I, EDA_ANGLE, VECTOR2I
from ._seg import SEG
from ._shape_base import INT_MAX, INT_MIN

_EMPTY_BOARD = '(kicad_pcb (version 20260206) (generator "pcbnew") (generator_version "10.0"))\n'
_stateless = {"session": None}
_CACHE_ENTRIES = 16384
_CACHE_BYTES = 4 << 20
_ANSWER_BYTES = 64 << 10
_reads = {"owner": None, "answers": OrderedDict(), "bytes": 0}


def session():
    from . import _board

    board = _board._current["board"]
    if board is not None and getattr(board, "_session", None) is not None:
        return board._session
    if _stateless["session"] is None:
        from ._session import Session, _folders

        folder = tempfile.mkdtemp(prefix="pcbnew-shape-")
        _folders.append(folder)
        path = os.path.join(folder, "empty.kicad_pcb")
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(_EMPTY_BOARD)
        _stateless["session"] = Session.serve(path)
    return _stateless["session"]


def _answers_of(engine):
    if _reads["owner"] is None or _reads["owner"]() is not engine:
        _reads["owner"], _reads["bytes"] = weakref.ref(engine), 0
        _reads["answers"].clear()
    return _reads["answers"]


def _remember(answers, key, text):
    if len(text) > _ANSWER_BYTES:
        return
    answers[key] = text
    _reads["bytes"] += len(text)
    while len(answers) > _CACHE_ENTRIES or _reads["bytes"] > _CACHE_BYTES:
        _reads["bytes"] -= len(answers.popitem(last=False)[1])


def call(engine_class, method, state, *arguments):
    engine = session()
    request = {"class": engine_class, "method": method, "state": state, "args": list(arguments)}
    answers = _answers_of(engine)
    key = hashlib.sha256(json.dumps(request).encode()).digest()
    text = answers.get(key)
    if text is None:
        answer = engine.query("shape.call", **request)
        if answer["state"] is None:
            _remember(answers, key, json.dumps(answer))
    else:
        answers.move_to_end(key)
        answer = json.loads(text)
    return answer["state"], answer["result"]


def encode(value):
    if isinstance(value, VECTOR2I):
        return [value.x, value.y]
    if isinstance(value, SEG):
        return [value.A.x, value.A.y, value.B.x, value.B.y]
    if isinstance(value, EDA_ANGLE):
        return value.AsDegrees()
    if hasattr(value, "_state"):
        return value._state()
    if isinstance(value, (list, tuple)):
        return [encode(item) for item in value]
    return value


def vector(pair):
    return VECTOR2I(pair[0], pair[1])


def seg(parts):
    return SEG(VECTOR2I(parts[0], parts[1]), VECTOR2I(parts[2], parts[3]))


def box(parts):
    result = BOX2I()
    result._origin = VECTOR2I(parts[0], parts[1])
    result._size = VECTOR2I(parts[2], parts[3])
    result._valid = bool(parts[4])
    return result


def engine_nearest_points(a, b, point_this, point_other):
    answer = call("shape", "NearestPoints", None, descriptor(a), descriptor(b))[1]
    if not answer["found"]:
        return False
    for target, value in ((point_this, answer["a"]), (point_other, answer["b"])):
        target.x, target.y = value
    return True


def _is_int(value):
    return isinstance(value, int)


def _matches(code, value):
    from ._shape_arc import SHAPE_ARC
    from ._shape_chain import SHAPE_LINE_CHAIN
    from ._shape_poly import SHAPE_POLY_SET

    if code == "i":
        return _is_int(value) and INT_MIN <= value <= INT_MAX
    if code == "u":
        return _is_int(value) and 0 <= value <= (1 << 64) - 1
    if code == "b":
        return isinstance(value, bool)
    if code == "n":
        return value is None
    if code == "f":
        return isinstance(value, (int, float))
    if code == "v":
        return isinstance(value, VECTOR2I)
    if code == "s":
        return isinstance(value, SEG)
    if code == "e":
        return isinstance(value, EDA_ANGLE)
    if code == "c":
        return isinstance(value, SHAPE_LINE_CHAIN)
    if code == "a":
        return isinstance(value, SHAPE_ARC)
    if code == "p":
        return isinstance(value, SHAPE_POLY_SET)
    raise AssertionError(code)


_TYPE_NAMES = {
    "i": "int",
    "u": "size_t",
    "b": "bool",
    "f": "double",
    "v": "VECTOR2I const &",
    "s": "SEG const &",
    "e": "EDA_ANGLE const &",
    "c": "SHAPE_LINE_CHAIN const &",
    "a": "SHAPE_ARC const &",
    "p": "SHAPE_POLY_SET &",
}


def select(owner, name, overloads, arguments):
    for overload in overloads:
        required = sum(1 for code in overload if not code.endswith("?"))
        if not required <= len(arguments) <= len(overload):
            continue
        if all(_matches(code.rstrip("?"), value) for code, value in zip(overload, arguments)):
            return overload
    if len(overloads) == 1:
        overload = overloads[0]
        required = sum(1 for code in overload if not code.endswith("?"))
        if len(arguments) > len(overload):
            raise TypeError(f"{owner}_{name} expected at most {len(overload) + 1} arguments, got {len(arguments) + 1}")
        if len(arguments) < required:
            raise TypeError(f"{owner}_{name} expected at least {required + 1} arguments, got {len(arguments) + 1}")
        for position, (code, value) in enumerate(zip(overload, arguments), start=2):
            bare = code.rstrip("?")
            if not _matches(bare, value):
                if bare in "iu" and _is_int(value):
                    raise OverflowError(f"in method '{owner}_{name}', argument {position} of type '{_TYPE_NAMES[bare]}'")
                raise TypeError(f"in method '{owner}_{name}', argument {position} of type '{_TYPE_NAMES[bare]}'")
    for overload in overloads:
        if len(arguments) <= len(overload):
            for code, value in zip(overload, arguments):
                if code.rstrip("?") in "iu" and _is_int(value) and not _matches(code.rstrip("?"), value):
                    raise OverflowError(f"in method '{owner}_{name}', argument of type '{_TYPE_NAMES[code.rstrip('?')]}'")
    raise TypeError(f"Wrong number or type of arguments for overloaded function '{owner}_{name}'.")


def descriptor(shape):
    from . import _constants as C

    kind = shape.Type()
    if kind == C.SH_RECT:
        return {"t": "rect", "v": [shape._p0.x, shape._p0.y, shape._w, shape._h, shape._radius]}
    if kind == C.SH_CIRCLE:
        return {"t": "circle", "v": [shape._center.x, shape._center.y, shape._radius]}
    if kind == C.SH_SEGMENT:
        return {"t": "segment", "v": [shape._seg.A.x, shape._seg.A.y, shape._seg.B.x, shape._seg.B.y, shape._width]}
    if kind == C.SH_LINE_CHAIN:
        return {"t": "chain", "v": shape._state()}
    if kind == C.SH_SIMPLE:
        return {"t": "simple", "v": shape._state()}
    if kind == C.SH_ARC:
        return {"t": "arc", "v": shape._state()}
    if kind == C.SH_POLY_SET:
        return {"t": "poly", "v": shape._state()}
    raise NotImplementedError(f"{type(shape).__name__} has no engine form")


def engine_transform_to_polygon(shape, buffer, error, error_loc):
    from ._shape_poly import SHAPE_POLY_SET

    if not isinstance(buffer, SHAPE_POLY_SET):
        raise TypeError(f"in method '{type(shape).__name__}_TransformToPolygon', argument 2 of type 'SHAPE_POLY_SET &'")
    buffer._append_polygons(call("shape", "TransformToPolygon", None, descriptor(shape), error, error_loc)[1])


def engine_collide(a, b, clearance, want_actual, want_location, want_mtv):
    if want_mtv:
        raise NotImplementedError("the minimum translation vector of this pair is not ported")
    answer = call("shape", "Collide", None, descriptor(a), descriptor(b), clearance, want_actual, want_location)[1]
    if not answer["hit"]:
        return False, None, None, None
    return True, answer["actual"] if (want_actual or want_location) else None, vector(answer["location"]) if want_location else None, None


def convert(kind, value):
    from ._shape_arc import SHAPE_ARC
    from ._shape_chain import SHAPE_LINE_CHAIN
    from ._shape_poly import SHAPE_POLY_SET

    if kind in ("n", "i", "b", "f", "s", "raw"):
        return value
    if kind == "v":
        return vector(value)
    if kind == "seg":
        return seg(value)
    if kind == "box":
        return box(value)
    if kind == "chain":
        return SHAPE_LINE_CHAIN._from_state(value)
    if kind == "arc":
        return SHAPE_ARC._from_state(value)
    if kind == "poly":
        return SHAPE_POLY_SET._from_state(value)
    if kind == "angle":
        return EDA_ANGLE(value)
    raise AssertionError(kind)


def S(overloads, result="n", mutates=False, engine=None, variants=None, defaults=None):
    return {"overloads": overloads, "result": result, "mutates": mutates, "engine": engine, "variants": variants, "defaults": defaults or {}}


def method(owner, name, engine_class, spec):
    overloads, result, mutates, variants, defaults = spec["overloads"], spec["result"], spec["mutates"], spec["variants"], spec["defaults"]
    engine_name = spec["engine"] or name

    def function(self, *arguments):
        overload = select(owner, name, overloads, arguments)
        engine_method = engine_name if variants is None else variants[overloads.index(overload)]
        sent = [encode(argument) for argument in arguments]
        for position in range(len(sent), len(overload)):
            sent.append(encode(defaults[position]))
        state, value = call(self._engine_class if engine_class is None else engine_class, engine_method, self._state(), *sent)
        if mutates and state is not None:
            self._load(state)
        return convert(result, value)

    function.__name__ = name
    function.__qualname__ = f"{owner}.{name}"
    function._shape_signature = overloads, defaults, result
    return function


def install(klass, owner, engine_class, table):
    for name, spec in table.items():
        setattr(klass, name, method(owner, name, engine_class, spec))


def collide(self, owner, engine_class, arguments, forms=("point", "seg")):
    from ._seg import SEG as SegClass

    if not arguments or len(arguments) > 4:
        raise TypeError(f"Wrong number or type of arguments for overloaded function '{owner}_Collide'.")
    first = arguments[0]
    if isinstance(first, VECTOR2I) and "point" in forms:
        method_name = "CollidePoint"
    elif isinstance(first, SegClass) and "seg" in forms:
        method_name = "CollideSeg"
    else:
        raise TypeError(f"Wrong number or type of arguments for overloaded function '{owner}_Collide'.")
    rest = arguments[1:]
    clearance = rest[0] if rest else 0
    if not _matches("i", clearance):
        raise TypeError(f"Wrong number or type of arguments for overloaded function '{owner}_Collide'.")
    if len(rest) > 1 and rest[1] is not None:
        raise TypeError(f"Wrong number or type of arguments for overloaded function '{owner}_Collide'.")
    location = rest[2] if len(rest) > 2 else None
    if location is not None and not isinstance(location, VECTOR2I):
        raise TypeError(f"Wrong number or type of arguments for overloaded function '{owner}_Collide'.")
    answer = call(engine_class, method_name, self._state(), encode(first), clearance)[1]
    if answer["hit"] and location is not None:
        location.x, location.y = answer["location"]
    return answer["hit"]
