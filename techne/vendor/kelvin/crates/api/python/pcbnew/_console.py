import code
import json
import rlcompleter
import sys

from . import _offline

PROMPT_MARK = "\x01"
COMPLETE_MARK = "\x02"


def _prompt(more):
    print(PROMPT_MARK + ("... " if more else ">>> "), flush=True)


def _candidates(completer, text):
    found = set()
    for state in range(1000):
        match = completer.complete(text, state)
        if match is None:
            break
        found.add(match)
    return sorted(found)


def main():
    import pcbnew

    _offline.guard()

    namespace = {"__name__": "__console__", "pcbnew": pcbnew}
    exec("from pcbnew import *", namespace)
    try:
        namespace["board"] = pcbnew.GetBoard()
    except Exception as error:
        print(f"The open board is not reachable: {error}")
    sys.stderr = sys.stdout
    console = code.InteractiveConsole(namespace)
    print(f"Python {sys.version.split()[0]} with the pcbnew package of Kelvin. The open board is `board`.")
    _prompt(False)
    completer = rlcompleter.Completer(namespace)
    for line in sys.stdin:
        line = line.rstrip("\r\n")
        if line.startswith(COMPLETE_MARK):
            print(COMPLETE_MARK + json.dumps(_candidates(completer, line[1:])), flush=True)
            continue
        _prompt(console.push(line))
    return 0


if __name__ == "__main__":
    sys.exit(main())
