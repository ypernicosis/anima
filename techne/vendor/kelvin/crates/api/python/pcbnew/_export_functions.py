import os
import platform
import shutil
import sys
import tempfile
import time

from . import _files, _host
from ._board import BOARD, GetBuildDate, GetBuildVersion, _current
from ._constants import EDA_UNITS_INCH, EDA_UNITS_MILS, EDA_UNITS_MM, UNDEFINED_LAYER
from ._items import EDA_ITEM
from ._paths import ExpandEnvVarSubstitutions, ExpandTextVars
from ._settings import SETTINGS_MANAGER

_FOR_URI = 2

__all__ = [
    "EnsureFileDirectoryExists",
    "ExportSpecctraDSN",
    "ExportVRML",
    "FocusOnItem",
    "GetColorSettings",
    "GetPlatformGetBitnessName",
    "GetSettingsManager",
    "GetVersionInfoData",
    "ImportSpecctraSES",
    "InvokeCopperZonesEditor",
    "InvokeNonCopperZonesEditor",
    "InvokeRuleAreaEditor",
    "MessageTextFromMinOptMax",
    "PlotDrawingSheet",
    "ResolveTextVars",
    "ResolveUriByEnvVars",
    "SearchHelpFileFullPath",
    "WriteDRCReport",
]


def _overload_error(name):
    return TypeError(f"Wrong number or type of arguments for overloaded function '{name}'.")


def _arity(name, arguments, low, high):
    if not low <= len(arguments) <= high:
        raise TypeError(f"{name}() takes from {low} to {high} positional arguments but {len(arguments)} were given")


def _bool(value, name):
    if not isinstance(value, bool):
        raise TypeError(f"in method '{name}', argument is not a bool")
    return value


def _double(value, name):
    if isinstance(value, str) or not hasattr(value, "__float__"):
        raise TypeError(f"in method '{name}', argument is not a double")
    return float(value)


def _frame_board():
    if _current["board"] is None and not os.environ.get("KICAD_API_SOCKET"):
        return None
    board = _current["board"]
    if board is None or board._session.process is not None:
        return None
    return board


def GetSettingsManager():
    return SETTINGS_MANAGER()


def GetColorSettings(aName):
    return SETTINGS_MANAGER().GetColorSettings(aName)


def GetPlatformGetBitnessName(*arguments):
    _arity("GetPlatformGetBitnessName", arguments, 0, 0)
    return "64 bit" if sys.maxsize > 2**32 else "32 bit"


def GetVersionInfoData(aTitle, aHtml=False, aBrief=False):
    _bool(aHtml, "GetVersionInfoData")
    _bool(aBrief, "GetVersionInfoData")
    eol = "<br>" if aHtml else "\n"
    indent4 = "&nbsp;&nbsp;&nbsp;&nbsp;" if aHtml else "\t"
    architecture = platform.machine().lower()
    message = f"Application: {aTitle} {architecture} on {architecture}{eol}{eol}"
    message += f"Version: {GetBuildVersion()}, release build{eol}{eol}"
    message += f"Platform: {platform.platform()}, {GetPlatformGetBitnessName()}, {sys.byteorder.capitalize()} endian{eol}{eol}"
    if not aBrief:
        message += f"Build Info:{eol}{indent4}Date: {GetBuildDate()}{eol}"
    return message


def EnsureFileDirectoryExists(*arguments):
    raise _overload_error("EnsureFileDirectoryExists")


def MessageTextFromMinOptMax(*arguments):
    raise _overload_error("MessageTextFromMinOptMax")


def ResolveTextVars(*arguments):
    raise _overload_error("ResolveTextVars")


def ResolveUriByEnvVars(aUri, aProject):
    if aProject is not None:
        raise TypeError("in method 'ResolveUriByEnvVars', argument 2 of type 'PROJECT const *'")
    uri = ExpandTextVars(str(aUri), None, _FOR_URI)
    return ExpandEnvVarSubstitutions(uri, None, False)


def SearchHelpFileFullPath(aBaseName):
    str(aBaseName)
    return ""


def FocusOnItem(aItem, aLayer=UNDEFINED_LAYER):
    if aItem is not None and not isinstance(aItem, EDA_ITEM):
        raise TypeError("in method 'FocusOnItem', argument 1 of type 'BOARD_ITEM *'")
    if isinstance(aLayer, bool) or not isinstance(aLayer, int):
        raise TypeError("in method 'FocusOnItem', argument 2 of type 'PCB_LAYER_ID'")
    _host.warn_once("FocusOnItem", "Kelvin cannot move the editor view from pcbnew; nothing was focused")
    return None


def InvokeCopperZonesEditor(aCaller, aZone, aSettings, aConvertSettings=None):
    raise NotImplementedError("InvokeCopperZonesEditor needs the zone dialog of the editor window")


def InvokeNonCopperZonesEditor(aParent, aSettings, aConvertSettings=None):
    raise NotImplementedError("InvokeNonCopperZonesEditor needs the zone dialog of the editor window")


def InvokeRuleAreaEditor(aCaller, aSettings, aBoard=None, aConvertSettings=None):
    raise NotImplementedError("InvokeRuleAreaEditor needs the zone dialog of the editor window")


def PlotDrawingSheet(*arguments):
    _arity("PlotDrawingSheet", arguments, 10, 14)
    raise NotImplementedError("PlotDrawingSheet needs a PLOTTER that draws into the engine")


def _export_dsn(board, path):
    board._flush()
    try:
        text = board._session.export_specctra_dsn(path)
        _files.write(path, text)
    except Exception as error:
        _host.warn(f"ExportSpecctraDSN: {error}")
        return False
    return True


def _import_ses(board, path):
    try:
        with open(path, "rb") as handle:
            text = handle.read().decode("utf-8", "replace")
        board._flush()
        board._session.import_specctra_session(text)
    except Exception as error:
        _host.warn(f"ImportSpecctraSES: {error}")
        return False
    board._edited = True
    for key in [key for key in board._cache if key in ("footprints", "pads", "tracks", "net_classes")]:
        board._cache.pop(key, None)
    board._refresh()
    return True


def ExportSpecctraDSN(*arguments):
    if len(arguments) == 1:
        board = _frame_board()
        if board is None:
            _host.warn("ExportSpecctraDSN: no board in an editor; pass the board from LoadBoard as the first argument")
            return False
        return _export_dsn(board, str(arguments[0]))
    if len(arguments) == 2 and isinstance(arguments[0], BOARD):
        return _export_dsn(arguments[0], str(arguments[1]))
    raise _overload_error("ExportSpecctraDSN")


def ImportSpecctraSES(*arguments):
    if len(arguments) == 1:
        board = _frame_board()
        if board is None:
            _host.warn("ImportSpecctraSES: no board in an editor; pass the board from LoadBoard as the first argument")
            return False
        return _import_ses(board, str(arguments[0]))
    if len(arguments) == 2 and isinstance(arguments[0], BOARD):
        return _import_ses(arguments[0], str(arguments[1]))
    raise _overload_error("ImportSpecctraSES")


def ExportVRML(aFullFileName, aMMtoWRMLunit, aIncludeUnspecified, aIncludeDNP, aExport3DFiles, aUseRelativePaths, a3D_Subdir, aXRef, aYRef):
    path, subdirectory = str(aFullFileName), str(a3D_Subdir)
    scale = _double(aMMtoWRMLunit, "ExportVRML")
    flags = [_bool(value, "ExportVRML") for value in (aIncludeUnspecified, aIncludeDNP, aExport3DFiles, aUseRelativePaths)]
    x_ref, y_ref = _double(aXRef, "ExportVRML"), _double(aYRef, "ExportVRML")
    board = _frame_board()
    if board is None:
        _host.warn("ExportVRML: no board in an editor; pass the board from LoadBoard to EXPORTER_VRML")
        return False
    from ._drill import EXPORTER_VRML

    return EXPORTER_VRML(board).ExportVRML_File(board, None, path, scale, *flags, subdirectory, x_ref, y_ref)


_DRC_UNITS = {EDA_UNITS_MM: "mm", EDA_UNITS_MILS: "mils", EDA_UNITS_INCH: "in"}


def WriteDRCReport(aBoard, aFileName, aUnits, aReportAllTrackErrors):
    if aBoard is not None and not isinstance(aBoard, BOARD):
        raise TypeError("in method 'WriteDRCReport', argument 1 of type 'BOARD *'")
    name = str(aFileName)
    if isinstance(aUnits, bool) or not isinstance(aUnits, int):
        raise TypeError("in method 'WriteDRCReport', argument 3 of type 'EDA_UNITS'")
    _bool(aReportAllTrackErrors, "WriteDRCReport")
    if aBoard is None:
        return False
    source = aBoard._export_path()
    folder = tempfile.mkdtemp(prefix="pcbnew-drc-")
    try:
        report = os.path.join(folder, "report.rpt")
        command = [_host.program(), "pcb", "drc", "--format", "report", "--units", _DRC_UNITS.get(aUnits, "mm"), "--severity-all", "--severity-exclusions", "--output", report]
        if aReportAllTrackErrors:
            command.append("--all-track-errors")
        result = _host.run(command + [source])
        if result.returncode != 0:
            _host.warn(f"WriteDRCReport: kelvin pcb drc exited with {result.returncode}: {result.stderr.strip() or result.stdout.strip()}")
            return False
        try:
            with open(report, encoding="utf-8", newline="") as handle:
                lines = handle.read().split("\n")
            lines[0] = f"** Drc report for {aBoard.GetFileName()} **"
            lines[1] = f"** Created on {time.strftime('%Y-%m-%d %H:%M:%S')} **"
            _files.write(name, "\n".join(lines).encode("utf-8"))
        except OSError as error:
            _host.warn(f"WriteDRCReport: {error}")
            return False
        return True
    finally:
        shutil.rmtree(folder, ignore_errors=True)


GetPlatformGetBitnessName.__doc__ = "GetPlatformGetBitnessName() -> wxString"
GetVersionInfoData.__doc__ = "GetVersionInfoData(wxString aTitle, bool aHtml=False, bool aBrief=False) -> wxString"
EnsureFileDirectoryExists.__doc__ = "EnsureFileDirectoryExists(wxFileName * aTargetFullFileName, wxString aBaseFilename, REPORTER * aReporter=None) -> bool"
MessageTextFromMinOptMax.__doc__ = "MessageTextFromMinOptMax(EDA_IU_SCALE aIuScale, EDA_UNITS aUnits, MINOPTMAX< int > const & aValue) -> wxString"
ResolveTextVars.__doc__ = "ResolveTextVars(wxString aSource, std::function< bool (wxString *) > const * aResolver, int & aDepth) -> wxString"
ResolveUriByEnvVars.__doc__ = "ResolveUriByEnvVars(wxString aUri, PROJECT const * aProject) -> wxString"
SearchHelpFileFullPath.__doc__ = "SearchHelpFileFullPath(wxString aBaseName) -> wxString"
FocusOnItem.__doc__ = "FocusOnItem(BOARD_ITEM aItem, PCB_LAYER_ID aLayer=UNDEFINED_LAYER)"
InvokeCopperZonesEditor.__doc__ = "InvokeCopperZonesEditor(PCB_BASE_FRAME * aCaller, ZONE aZone, ZONE_SETTINGS aSettings, CONVERT_SETTINGS * aConvertSettings=None) -> int"
InvokeNonCopperZonesEditor.__doc__ = "InvokeNonCopperZonesEditor(PCB_BASE_FRAME * aParent, ZONE_SETTINGS aSettings, CONVERT_SETTINGS * aConvertSettings=None) -> int"
InvokeRuleAreaEditor.__doc__ = "InvokeRuleAreaEditor(PCB_BASE_FRAME * aCaller, ZONE_SETTINGS aSettings, BOARD aBoard=None, CONVERT_SETTINGS * aConvertSettings=None) -> int"
ExportSpecctraDSN.__doc__ = "\n    ExportSpecctraDSN(wxString aFullFilename) -> bool\n    ExportSpecctraDSN(BOARD aBoard, wxString aFullFilename) -> bool\n    "
ImportSpecctraSES.__doc__ = "\n    ImportSpecctraSES(wxString aFullFilename) -> bool\n    ImportSpecctraSES(BOARD aBoard, wxString aFullFilename) -> bool\n    "
ExportVRML.__doc__ = "ExportVRML(wxString aFullFileName, double aMMtoWRMLunit, bool aIncludeUnspecified, bool aIncludeDNP, bool aExport3DFiles, bool aUseRelativePaths, wxString a3D_Subdir, double aXRef, double aYRef) -> bool"
WriteDRCReport.__doc__ = "WriteDRCReport(BOARD aBoard, wxString aFileName, EDA_UNITS aUnits, bool aReportAllTrackErrors) -> bool"
PlotDrawingSheet.__doc__ = "PlotDrawingSheet(PLOTTER plotter, PROJECT const * aProject, TITLE_BLOCK aTitleBlock, PAGE_INFO const & aPageInfo, MAP_STRING_STRING aProperties, wxString aSheetNumber, int aSheetCount, wxString aSheetName, wxString aSheetPath, wxString aFilename, COLOR4D aColor=UNSPECIFIED, bool aIsFirstPage=True, wxString aVariantName=wxEmptyString, wxString aVariantDesc=wxEmptyString)"
GetSettingsManager.__doc__ = "GetSettingsManager() -> SETTINGS_MANAGER"
GetColorSettings.__doc__ = "GetColorSettings(wxString aName) -> COLOR_SETTINGS *"
