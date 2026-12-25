import json
import sys
import traceback

from . import _offline

OPTIONS = ("--bundle", "--user", "--thirdparty")


def _parse(arguments):
    options = {}
    rest = []
    iterator = iter(arguments)
    for argument in iterator:
        if argument in OPTIONS:
            options[argument[2:]] = next(iterator, "")
        else:
            rest.append(argument)
    return options, rest


def _registered(options):
    from . import plugins

    plugins.LoadPlugins(options.get("bundle") or None, options.get("user") or None, options.get("thirdparty") or None)
    return plugins.PYTHON_ACTION_PLUGINS.registered


def _entry(index, plugin):
    return {
        "index": index,
        "name": plugin.GetName(),
        "category": plugin.GetCategoryName(),
        "class_name": plugin.GetClassName(),
        "description": plugin.GetDescription(),
        "show_toolbar_button": bool(plugin.show_toolbar_button),
        "icon": plugin.icon_file_name,
        "path": plugin.GetPluginPath(),
    }


def list_plugins(options):
    from . import plugins

    entries = []
    for index, plugin in enumerate(_registered(options)):
        try:
            entries.append(_entry(index, plugin))
        except Exception:
            traceback.print_exc(file=sys.stderr)
    print(json.dumps({"trace": plugins.GetWizardsBackTrace()}))
    print(json.dumps(entries))
    return 0


def _wx_application():
    try:
        import wx
    except ImportError:
        return None
    return wx.GetApp() or wx.App(False)


def _keep_windows_open(application):
    import wx

    if any(window.IsShown() for window in wx.GetTopLevelWindows()):
        application.MainLoop()


def run_plugin(options, rest):
    import pcbnew

    index = int(rest[0])
    path = rest[1] if len(rest) == 2 else None
    application = _wx_application()
    plugins = _registered(options)
    if not 0 <= index < len(plugins):
        print(f"no plugin with index {index}", file=sys.stderr)
        return 2
    board = pcbnew.LoadBoard(path) if path else pcbnew.GetBoard()
    plugin = plugins[index]
    try:
        plugin.Run()
    except Exception:
        traceback.print_exc(file=sys.stderr)
        return 1
    if path:
        pcbnew.SaveBoard(path, board, True)
    else:
        board._flush()
        board._push_selection()
    print("KELVIN-PLUGIN-RETURNED", file=sys.stderr, flush=True)
    if application is not None:
        _keep_windows_open(application)
    return 0


def main(argv):
    _offline.guard()
    options, rest = _parse(argv[1:])
    if not rest:
        print("usage: python -m pcbnew._runner list|run [--bundle DIR] [--user DIR] [--thirdparty DIR] INDEX [BOARD]", file=sys.stderr)
        return 2
    if rest[0] == "list":
        return list_plugins(options)
    if rest[0] == "run" and len(rest) in (2, 3):
        return run_plugin(options, rest[1:])
    print(f"unknown command {rest[0]}", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
