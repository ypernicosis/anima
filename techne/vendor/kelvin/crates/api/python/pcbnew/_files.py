import contextlib
import io
import os
import shutil
import stat
import uuid

_WRITTEN = "written"
_REMOVED = "removed"
_changes = {}
_listeners = []


def listen(callback):
    _listeners.append(callback)


def report():
    return {
        "files_written": [path for path, kind in _changes.items() if kind == _WRITTEN],
        "files_removed": [path for path, kind in _changes.items() if kind == _REMOVED],
    }


def allow(*paths):
    scratch = os.environ.get("KELVIN_PREVIEW")
    if not scratch:
        return
    inside = os.path.normcase(os.path.join(os.path.realpath(scratch), ""))
    for path in paths:
        path = os.fsdecode(path)
        entry = os.path.join(os.path.realpath(os.path.dirname(path) or "."), os.path.basename(path))
        for place in (entry, os.path.realpath(path)):
            if not os.path.normcase(os.path.join(place, "")).startswith(inside):
                raise PermissionError(f"pcbnew did not write {os.path.abspath(path)}: this is a preview. Run without preview to write it; a scratch file goes under tempfile.mkdtemp().")


def _record(kind, path):
    path = os.path.abspath(os.fsdecode(path))
    _changes.pop(path, None)
    _changes[path] = kind
    for callback in _listeners:
        callback(kind, path)


def record_written(path):
    _record(_WRITTEN, path)


def record_removed(path):
    _record(_REMOVED, path)


def remove(path):
    allow(path)
    os.remove(path)
    record_removed(path)


def remove_folder(path):
    allow(path)
    os.rmdir(path)
    record_removed(path)


def make_folder(path):
    allow(path)
    os.makedirs(path)
    record_written(path)


def write(path, data, newline=None):
    allow(path)
    binary = isinstance(data, bytes)
    target = os.path.realpath(path)
    try:
        mode = os.stat(target).st_mode
    except FileNotFoundError:
        mode = None
    if mode is not None and not stat.S_ISREG(mode):
        with open(target, "wb" if binary else "w", **({} if binary else {"encoding": "utf-8", "newline": newline})) as handle:
            handle.write(data)
        record_written(path)
        return
    if mode is not None:
        os.close(os.open(target, os.O_WRONLY))
    temporary = os.path.join(os.path.dirname(target), f".kelvin-save-{uuid.uuid4().hex}")
    descriptor = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_EXCL | getattr(os, "O_BINARY", 0), 0o666)
    try:
        raw = io.FileIO(descriptor, "w")
        with io.BufferedWriter(raw) if binary else io.TextIOWrapper(io.BufferedWriter(raw), encoding="utf-8", newline=newline) as handle:
            handle.write(data)
            handle.flush()
            os.fsync(descriptor)
        if mode is not None:
            os.chmod(temporary, stat.S_IMODE(mode))
        os.replace(temporary, target)
    except BaseException:
        with contextlib.suppress(OSError):
            os.remove(temporary)
        raise
    record_written(path)


def copy(source, target):
    if os.path.isdir(target):
        target = os.path.join(target, os.path.basename(source))
    with open(source, "rb") as handle:
        write(target, handle.read())


def move(source, target):
    copy(source, target)
    with contextlib.suppress(OSError):
        os.remove(source)


def _stamp(path):
    info = os.stat(path)
    return info.st_mtime_ns, info.st_size, info.st_ino


def _stamps(path):
    found = {}
    if os.path.isdir(path):
        for folder, _, names in os.walk(path):
            for name in names:
                file = os.path.join(folder, name)
                with contextlib.suppress(OSError):
                    found[file] = _stamp(file)
    else:
        with contextlib.suppress(OSError):
            found[path] = _stamp(path)
    return found


@contextlib.contextmanager
def tracking(*paths):
    allow(*paths)
    paths = [os.path.abspath(os.fsdecode(path)) for path in paths]
    before = {}
    for path in paths:
        before.update(_stamps(path))
    try:
        yield
    finally:
        after = {}
        for path in paths:
            after.update(_stamps(path))
        for path, stamp in after.items():
            if before.get(path) != stamp:
                record_written(path)
        for path in before.keys() - after.keys():
            record_removed(path)
