import os
import shutil
import subprocess
import sys
import tempfile
import time

_DEADLINE = "KELVIN_RUN_DEADLINE"
_LONGEST_RUN = 900.0
_ERROR_LINES = 12
_said = set()


def warn(message):
    print(f"pcbnew: {message}", file=sys.stderr, flush=True)


def warn_once(name, reason):
    if name not in _said:
        _said.add(name)
        warn(f"{name}: {reason}")


def _beside_package(name):
    folder = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    candidate = os.path.join(os.path.dirname(folder), name)
    return candidate if os.path.isfile(candidate) and os.access(candidate, os.X_OK) else None


def program():
    binary = os.environ.get("KELVIN_BINARY")
    if binary:
        return binary
    name = "kelvin.exe" if os.name == "nt" else "kelvin"
    found = shutil.which("kelvin")
    if not found or not os.path.isabs(found):
        found = _beside_package(name)
    if not found:
        raise RuntimeError(
            f"pcbnew needs the Kelvin program: set KELVIN_BINARY. It is not set, there is no `kelvin` on PATH, "
            f"and there is no {name} beside the folder of the pcbnew package of this plugin"
        )
    if found not in _said:
        _said.add(found)
        warn(f"KELVIN_BINARY is not set, using {found}")
    return found


def time_left():
    deadline = os.environ.get(_DEADLINE)
    if deadline is None:
        return _LONGEST_RUN
    try:
        return float(deadline) - time.time()
    except ValueError:
        return _LONGEST_RUN


def last_lines(data):
    lines = [line for line in data.decode("utf-8", "replace").splitlines() if line.strip()]
    return "\n".join(lines[-_ERROR_LINES:])


def _contents(handle):
    handle.seek(0)
    return handle.read()


def run(command):
    budget = time_left()
    shown = subprocess.list2cmdline(command)
    if budget <= 0:
        raise TimeoutError(f"the run has no time left to start: {shown}")
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as error:
        process = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=out, stderr=error)
        try:
            process.wait(budget)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            raise TimeoutError(f"no answer within {budget:.1f} s, the time left for this run: {shown}\n{last_lines(_contents(error))}".rstrip()) from None
        except BaseException:
            process.kill()
            process.wait()
            raise
        return subprocess.CompletedProcess(command, process.returncode, _contents(out).decode("utf-8", "replace"), _contents(error).decode("utf-8", "replace"))
