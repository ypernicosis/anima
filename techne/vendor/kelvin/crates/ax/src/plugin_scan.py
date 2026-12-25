import sys

if sys.path and sys.path[0] == "":
    del sys.path[0]

import ast
import json
import os

SKIPPED = {"__pycache__", "pcbnew", "venv", "site-packages"}
ENTRIES, BYTES, DEPTH, SHOWN = 500, 1 << 20, 3, 20


def parse(path):
    try:
        with open(path, "rb") as file:
            return ast.parse(file.read())
    except (OSError, SyntaxError, ValueError, RecursionError):
        return None


def always_raises(function, errors):
    body = function.body[1:] if ast.get_docstring(function) is not None else function.body
    if not body or not isinstance(body[-1], ast.Raise):
        return None
    if any(isinstance(node, (ast.Return, ast.Yield, ast.YieldFrom)) for node in ast.walk(function)):
        return None
    call = body[-1].exc
    if not isinstance(call, ast.Call) or not isinstance(call.func, ast.Name):
        return None
    if call.func.id in errors:
        return "TypeError for every argument in Kelvin's pcbnew"
    if call.func.id != "NotImplementedError":
        return None
    said = call.args[0] if call.args else None
    return "NotImplementedError: " + said.value if isinstance(said, ast.Constant) else "NotImplementedError"


def definitions(node, scope=""):
    for child in node.body:
        if isinstance(child, ast.ClassDef):
            yield from definitions(child, scope + child.name + ".")
        elif isinstance(child, ast.FunctionDef) and not child.name.startswith("_"):
            if not any(isinstance(mark, ast.Attribute) and mark.attr == "setter" for mark in child.decorator_list):
                yield scope + child.name, child


def makes_type_error(node):
    last = node.body[-1] if isinstance(node, ast.FunctionDef) else None
    value = last.value if isinstance(last, ast.Return) else None
    return isinstance(value, ast.Call) and isinstance(value.func, ast.Name) and value.func.id == "TypeError"


def raising(package):
    trees = [(name, parse(os.path.join(package, name))) for name in sorted(os.listdir(package)) if name.endswith(".py")]
    errors = {"TypeError"} | {node.name for _, tree in trees if tree for node in tree.body if makes_type_error(node)}
    rows = []
    for name, tree in trees:
        for origin, function in definitions(tree) if tree else ():
            reason = always_raises(function, errors)
            if reason:
                rows.append(f"R\t{name}\t{origin}\t{reason}\n")
    return "".join(rows)


def sources(folder):
    budget = ENTRIES
    for root, folders, files in os.walk(folder):
        deep = os.path.relpath(root, folder).count(os.sep) + (root != folder) >= DEPTH
        folders[:] = [] if deep else sorted(name for name in folders if name not in SKIPPED and not name.startswith("."))
        for name in sorted(files):
            budget -= 1
            if budget < 0:
                return
            path = os.path.join(root, name)
            if name.endswith(".py") and not os.path.islink(path) and os.path.getsize(path) <= BYTES:
                yield os.path.relpath(path, folder).replace(os.sep, "/"), path


class Tables:
    def __init__(self, text):
        self.functions, self.classes, self.methods, self.raises = {}, {}, {}, {}
        for row in text.splitlines():
            cells = row.split("\t")
            if cells[0] == "F":
                self.functions[cells[1]] = (cells[3], cells[4])
            elif cells[0] == "C":
                self.classes[cells[1]] = cells[2].split(",")
            elif cells[0] == "M":
                self.methods[cells[1], cells[2]] = (cells[5], cells[6])
            elif cells[0] == "R":
                self.raises[cells[1], cells[2]] = cells[3]

    def export(self, name):
        if name in self.classes:
            return "class", name
        return ("function", name) if name in self.functions else None


def calls(tree, tables, replaced):
    bound, assigned, stars = {}, {}, set()

    def bind(name, meaning=None):
        bound.setdefault(name, set()).add(meaning)

    def resolve(node):
        if isinstance(node, ast.Name):
            if node.id in bound:
                meanings = bound[node.id]
                return next(iter(meanings)) if len(meanings) == 1 else None
            return tables.export(node.id) if stars == {"pcbnew"} else None
        if isinstance(node, ast.Call):
            made = resolve(node.func)
            return ("instance", made[1]) if made and made[0] == "class" else None
        if not isinstance(node, ast.Attribute):
            return None
        base = resolve(node.value)
        if base is None:
            return None
        if base[0] == "module":
            return tables.export(node.attr)
        return ("method", base[1], node.attr) if base[0] in ("class", "instance") else None

    stored = []
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for alias in node.names:
                bind(alias.asname or alias.name.split(".")[0], ("module",) if alias.name == "pcbnew" else None)
        elif isinstance(node, ast.ImportFrom):
            ours = node.module == "pcbnew" and not node.level
            for alias in node.names:
                if alias.name == "*":
                    stars.add("pcbnew" if ours else "other")
                else:
                    bind(alias.asname or alias.name, tables.export(alias.name) if ours else None)
        elif isinstance(node, ast.Assign) and all(isinstance(target, ast.Name) for target in node.targets):
            assigned.update((id(target), node.value) for target in node.targets)
        elif isinstance(node, ast.AnnAssign) and node.value is not None:
            assigned[id(node.target)] = node.value
        elif isinstance(node, ast.Name) and isinstance(node.ctx, ast.Store):
            stored.append(node)
        elif isinstance(node, ast.arg):
            bind(node.arg)
        elif isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef, ast.ExceptHandler)):
            bind(node.name)
        elif type(node).__name__ in ("MatchAs", "MatchStar"):
            bind(node.name)
        elif type(node).__name__ == "MatchMapping":
            bind(node.rest)

    stored.sort(key=lambda node: (id(node) in assigned, node.lineno, node.col_offset))
    for node in stored:
        value = assigned.get(id(node))
        meaning = resolve(value) if isinstance(value, ast.Call) else None
        bind(node.id, meaning if meaning and meaning[0] == "instance" else None)

    for node in ast.walk(tree):
        if not isinstance(node, ast.Call):
            continue
        target = resolve(node.func)
        if not target or target[0] not in ("function", "method") or target[-1] in replaced:
            continue
        if target[0] == "function":
            called, key = target[1], tables.functions[target[1]]
        else:
            _, held, method = target
            called = f"{held}.{method}"
            key = next((tables.methods[owner, method] for owner in tables.classes[held] if (owner, method) in tables.methods), None)
        if key in tables.raises:
            yield node.lineno, f"pcbnew.{called} raises {tables.raises[key]}"


def scan(folder, tables):
    if any(os.path.exists(os.path.join(folder, name)) for name in ("pcbnew", "pcbnew.py")):
        return []
    trees = [(name, tree) for name, path in sources(folder) for tree in [parse(path)] if tree]
    replaced = {node.attr for _, tree in trees for node in ast.walk(tree) if isinstance(node, ast.Attribute) and isinstance(node.ctx, ast.Store)}
    found = []
    for name, tree in trees:
        try:
            found += [f"{name}:{line}: {said}" for line, said in sorted(set(calls(tree, tables, replaced)))]
        except RecursionError:
            continue
    return found[:SHOWN] + ([f"{len(found) - SHOWN} more"] if len(found) > SHOWN else [])


if sys.argv[1] == "--list":
    sys.stdout.buffer.write(raising(sys.argv[2]).encode())
else:
    print(json.dumps(scan(sys.argv[1], Tables(sys.stdin.buffer.read().decode()))))
