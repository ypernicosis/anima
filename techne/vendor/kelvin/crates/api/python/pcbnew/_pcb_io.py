import os
import tempfile
import uuid

from . import _files, _host
from . import _session as session_module
from ._board import _current
from ._items import BOARD_ITEM, FOOTPRINT, PAD, proto
from . import _formatter
from ._formatter import OUTPUTFORMATTER
from ._session import Session
from ._structs import SwigPyObject

__all__ = [
    "FP_CACHE",
    "FP_CACHE_ENTRY",
    "ExportFootprintsToLibrary",
    "FootprintDelete",
    "FootprintEnumerate",
    "FootprintIsWritable",
    "FootprintLibCreate",
    "FootprintLibDelete",
    "FootprintLoad",
    "FootprintSave",
    "GetFootprintLibraries",
    "GetFootprints",
    "GetPluginForPath",
    "PCB_IO",
    "PCB_IO_KICAD_SEXPR",
    "PCB_IO_MGR",
    "PRETTIFIED_FILE_OUTPUTFORMATTER",
]

_EXTENSION = ".kicad_mod"
_EMPTY_BOARD = '(kicad_pcb (version 20260206) (generator "pcbnew") (generator_version "10.0") (general (thickness 1.6) (legacy_teardrops no)) (paper "A4") (layers (0 "F.Cu" signal) (2 "B.Cu" signal)) (setup))\n'
_scratch = {}
_PLUGIN_NAMES = {
    1: "KiCad",
    2: "Legacy",
    3: "Allegro",
    4: "Altium Circuit Maker",
    5: "Altium Circuit Studio",
    6: "Altium Designer",
    7: "CADSTAR PCB Archive",
    8: "Eagle",
    9: "EasyEDA / JLCEDA Std",
    10: "EasyEDA / JLCEDA Pro",
    11: "Fabmaster",
    12: "gEDA / Lepton EDA",
    13: "P-Cad",
    14: "Solidworks PCB",
    15: "IPC-2581",
    16: "ODB++",
    17: "PADS",
    19: "Table",
}
_PRETTIFIED_PROTOTYPES = (
    "Wrong number or type of arguments for overloaded function 'new_PRETTIFIED_FILE_OUTPUTFORMATTER'.\n"
    "  Possible C/C++ prototypes are:\n"
    "    PRETTIFIED_FILE_OUTPUTFORMATTER::PRETTIFIED_FILE_OUTPUTFORMATTER(wxString const &,KICAD_FORMAT::FORMAT_MODE,wxChar const *,char)\n"
    "    PRETTIFIED_FILE_OUTPUTFORMATTER::PRETTIFIED_FILE_OUTPUTFORMATTER(wxString const &,KICAD_FORMAT::FORMAT_MODE,wxChar const *)\n"
    "    PRETTIFIED_FILE_OUTPUTFORMATTER::PRETTIFIED_FILE_OUTPUTFORMATTER(wxString const &,KICAD_FORMAT::FORMAT_MODE)\n"
    "    PRETTIFIED_FILE_OUTPUTFORMATTER::PRETTIFIED_FILE_OUTPUTFORMATTER(wxString const &)\n"
)


def _library_session():
    board = _current["board"]
    if board is not None and board._session is not None:
        return board._session
    if "session" not in _scratch:
        folder = tempfile.mkdtemp(prefix="pcbnew-library-")
        session_module._folders.append(folder)
        path = os.path.join(folder, "library.kicad_pcb")
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(_EMPTY_BOARD)
        _scratch["session"] = Session.serve(path)
    return _scratch["session"]


def _text(value, method, position, kind="wxString const &"):
    if isinstance(value, bytes):
        return value.decode("utf-8")
    if not isinstance(value, str) and not hasattr(value, "__str__"):
        raise TypeError(f"in method '{method}', argument {position} of type '{kind}'")
    return str(value)


def _renew_identifiers(message):
    message.id.value = str(uuid.uuid4())
    for packed in message.definition.items:
        child = Session.unpack(packed)
        if child is not None and hasattr(child, "id") and hasattr(child.id, "value"):
            child.id.value = str(uuid.uuid4())
            packed.Pack(child)


def _build_footprint(message, keep_uuid):
    if not keep_uuid:
        _renew_identifiers(message)
    footprint = FOOTPRINT(message)
    for packed in message.definition.items:
        child = Session.unpack(packed)
        if isinstance(child, proto.Pad):
            pad = PAD(child, None)
            pad._parent = footprint
            footprint._pads.append(pad)
    return footprint


def _footprint_message(footprint):
    message = proto.FootprintInstance()
    message.CopyFrom(footprint._proto)
    kept = [packed for packed in message.definition.items if not isinstance(Session.unpack(packed), proto.Pad)]
    del message.definition.items[:]
    message.definition.items.extend(kept)
    for pad in footprint._pads:
        message.definition.items.add().Pack(pad._proto)
    return message


def _illegal_file_name(name):
    return "".join("_" if character in '\\/:*?"<>|' or ord(character) < 32 else character for character in name)


def _writable_directory(path):
    return os.path.isdir(path) and os.access(path, os.W_OK)


class PRETTIFIED_FILE_OUTPUTFORMATTER(OUTPUTFORMATTER):
    def __init__(self, *arguments):
        if len(arguments) not in (1, 2, 3, 4):
            raise TypeError(_PRETTIFIED_PROTOTYPES)
        if len(arguments) > 1:
            raise TypeError("in method 'new_PRETTIFIED_FILE_OUTPUTFORMATTER', argument 2 of type 'KICAD_FORMAT::FORMAT_MODE'\nAdditional information:\n" + _PRETTIFIED_PROTOTYPES)
        self._quote_char = '"'
        self._pending = _formatter._PendingFile(_text(arguments[0], "new_PRETTIFIED_FILE_OUTPUTFORMATTER", 1))

    def _write(self, text):
        self._pending.parts.append(text)

    def Finish(self):
        if self._pending is not None:
            text = _library_session().query("library.prettify", text="".join(self._pending.parts))["text"]
            self._pending._write_pending(text)
            self._pending = None
        return True

    def __repr__(self):
        return f"<pcbnew.PRETTIFIED_FILE_OUTPUTFORMATTER; proxy of <Swig Object of type 'PRETTIFIED_FILE_OUTPUTFORMATTER *' at 0x{id(self):x}> >"


class FP_CACHE_ENTRY:
    thisown = True

    def __init__(self, aFootprint, aFileName):
        if not isinstance(aFootprint, FOOTPRINT):
            raise TypeError("in method 'new_FP_CACHE_ENTRY', argument 1 of type 'FOOTPRINT *'")
        if not isinstance(aFileName, SwigPyObject):
            raise TypeError("in method 'new_FP_CACHE_ENTRY', argument 2 of type 'WX_FILENAME const &'")
        self._footprint = aFootprint
        self._file_name = aFileName

    def GetFileName(self):
        return SwigPyObject("WX_FILENAME *")

    def SetFilePath(self, aFilePath):
        self._file_name = aFilePath

    def GetFootprint(self):
        return SwigPyObject("std::unique_ptr< FOOTPRINT > *")

    def __repr__(self):
        return f"<pcbnew.FP_CACHE_ENTRY; proxy of <Swig Object of type 'FP_CACHE_ENTRY *' at 0x{id(self):x}> >"


class FP_CACHE:
    thisown = True

    def __init__(self, aOwner, aLibraryPath):
        if not isinstance(aOwner, PCB_IO_KICAD_SEXPR):
            raise TypeError("in method 'new_FP_CACHE', argument 1 of type 'PCB_IO_KICAD_SEXPR *'")
        self._owner = aOwner
        self._path = _text(aLibraryPath, "new_FP_CACHE", 2)
        self._entries = {}

    def GetPath(self):
        return self._path

    def IsWritable(self):
        return _writable_directory(self._path)

    def Exists(self):
        return os.path.isdir(self._path)

    def GetFootprints(self):
        return SwigPyObject("boost::ptr_map< wxString,FP_CACHE_ENTRY > *")

    def Save(self, aFootprintFilter=None):
        if not os.path.isdir(self._path):
            _files.make_folder(self._path)
        if not self.IsWritable():
            raise IOError(f"Footprint library '{self._path}' is read only.")

    def Load(self):
        if not os.path.isdir(self._path):
            raise IOError(f"Footprint library '{self._path}' not found.")
        self._entries = {name: None for name in _enumerate(self._path)[0]}

    def Remove(self, aFootprintName):
        _remove_footprint(self._path, _text(aFootprintName, "FP_CACHE_Remove", 2))

    @staticmethod
    def GetTimestamp(aLibPath):
        return _timestamp(_text(aLibPath, "FP_CACHE_GetTimestamp", 1))

    def IsModified(self):
        return True

    def IsPath(self, aPath):
        return _text(aPath, "FP_CACHE_IsPath", 2) == self._path

    def SetPath(self, aPath):
        self._path = _text(aPath, "FP_CACHE_SetPath", 2)

    def __repr__(self):
        return f"<pcbnew.FP_CACHE; proxy of <Swig Object of type 'FP_CACHE *' at 0x{id(self):x}> >"


def _timestamp(path):
    total = 0
    try:
        for name in os.listdir(path):
            if name.lower().endswith(_EXTENSION):
                total += int(os.stat(os.path.join(path, name)).st_mtime)
    except OSError:
        return 0
    return total


def _enumerate(path):
    answer = _library_session().query("library.footprints", path=path)
    return answer["names"], answer["errors"], answer["found"]


def _remove_footprint(path, name):
    names, _, _ = _enumerate(path)
    if name not in names:
        raise IOError(f"Library '{path}' has no footprint '{name}'.")
    for entry in os.listdir(path):
        if entry.lower().endswith(_EXTENSION) and entry[: -len(_EXTENSION)] == name:
            _files.remove(os.path.join(path, entry))
            return


class PCB_IO:
    thisown = True

    def __init__(self, *arguments, **keywords):
        raise AttributeError("No constructor defined - class is abstract")

    @classmethod
    def _make(cls, plugin_type):
        plugin = object.__new__(cls)
        plugin._type = plugin_type
        return plugin

    def _kicad(self):
        if self._type != PCB_IO_MGR.KICAD_SEXP:
            raise NotImplementedError(f"the {_PLUGIN_NAMES.get(self._type, 'unknown')} plugin has no library reader in Kelvin")

    def GetBoardFileDesc(self):
        return SwigPyObject("IO_BASE::IO_FILE_DESC *")

    def IsPCB_IO(self):
        return True

    def CanReadBoard(self, aFileName):
        name = _text(aFileName, "PCB_IO_CanReadBoard", 2)
        return self._type == PCB_IO_MGR.KICAD_SEXP and name.lower().endswith(".kicad_pcb") and os.path.isfile(name) and _header(name)

    def CanReadFootprint(self, aFileName):
        return self._type == PCB_IO_MGR.KICAD_SEXP and _text(aFileName, "PCB_IO_CanReadFootprint", 2).lower().endswith(_EXTENSION)

    def SetQueryUserCallback(self, aCallback):
        return None

    def LoadBoard(self, aFileName, aAppendToMe, aProperties=None, aProject=None):
        raise NotImplementedError("PCB_IO.LoadBoard returns a board without a server: use pcbnew.LoadBoard")

    def GetImportedCachedLibraryFootprints(self):
        return SwigPyObject("std::vector< FOOTPRINT *,std::allocator< FOOTPRINT * > > *")

    def SaveBoard(self, aFileName, aBoard, aProperties=None):
        raise NotImplementedError("PCB_IO.SaveBoard: use pcbnew.SaveBoard")

    def GetLibraryTimestamp(self, aLibraryPath):
        return _timestamp(_text(aLibraryPath, "PCB_IO_GetLibraryTimestamp", 2))

    def ImportFootprint(self, aFootprintPath, aFootprintNameOut, aProperties=None):
        self._kicad()
        path = _text(aFootprintPath, "PCB_IO_ImportFootprint", 2)
        folder, name = os.path.split(path)
        if not os.path.isfile(path):
            return None
        return self.FootprintLoad(folder, os.path.splitext(name)[0], True)

    def FootprintLoad(self, aLibraryPath, aFootprintName, aKeepUUID=False, aProperties=None):
        self._kicad()
        path, name = _text(aLibraryPath, "PCB_IO_FootprintLoad", 2), _text(aFootprintName, "PCB_IO_FootprintLoad", 3)
        if not isinstance(aKeepUUID, bool):
            raise TypeError("in method 'PCB_IO_FootprintLoad', argument 4 of type 'bool'")
        answer = _library_session().query("library.footprint_load", path=path, item=name)
        if answer["footprint"] is None:
            return None
        footprint = _build_footprint(proto.FootprintInstance.FromString(bytes.fromhex(answer["footprint"])), aKeepUUID)
        footprint._origin = answer["origin"]
        return footprint

    def GetEnumeratedFootprint(self, aLibraryPath, aFootprintName, aProperties=None):
        return self.FootprintLoad(aLibraryPath, aFootprintName, True)

    def CachesEnumeratedFootprints(self):
        return True

    def FootprintExists(self, aLibraryPath, aFootprintName, aProperties=None):
        return os.path.isfile(os.path.join(_text(aLibraryPath, "PCB_IO_FootprintExists", 2), _text(aFootprintName, "PCB_IO_FootprintExists", 3) + _EXTENSION))

    def FootprintSave(self, aLibraryPath, aFootprint, aProperties=None):
        self._kicad()
        if not isinstance(aFootprint, FOOTPRINT):
            raise TypeError("in method 'PCB_IO_FootprintSave', argument 3 of type 'FOOTPRINT const *'")
        path = _text(aLibraryPath, "PCB_IO_FootprintSave", 2)
        single = path.lower().endswith(_EXTENSION)
        library, name = (os.path.dirname(path), os.path.basename(path)[: -len(_EXTENSION)]) if single else (path, str(aFootprint.GetFPID().GetLibItemName()))
        if not _writable_directory(library):
            if not os.path.isdir(library):
                return None
            raise IOError(f"Library '{library}' is read only.")
        text = _library_session().query("library.footprint_format", footprint=_footprint_message(aFootprint).SerializeToString().hex(), origin=getattr(aFootprint, "_origin", None) or "")["text"]
        _files.write(os.path.join(library, _illegal_file_name(name) + _EXTENSION), text)

    def FootprintDelete(self, aLibraryPath, aFootprintName, aProperties=None):
        self._kicad()
        path = _text(aLibraryPath, "PCB_IO_FootprintDelete", 2)
        if not os.access(path, os.W_OK):
            raise IOError(f"Library '{path}' is read only.")
        _remove_footprint(path, _text(aFootprintName, "PCB_IO_FootprintDelete", 3))

    def ClearCachedFootprints(self, aLibraryPath):
        return None

    def GetLibraryOptions(self, aListToAppendTo):
        return None

    def footprintPyEnumerate(self, aLibraryPath, aExitOnError):
        self._kicad()
        path = _text(aLibraryPath, "PCB_IO_footprintPyEnumerate", 2)
        names, errors, found = _enumerate(path)
        if aExitOnError and (errors or not found):
            raise IOError("\n\n".join(errors) if errors else f"Footprint library '{path}' not found.")
        return names

    def FootprintEnumerate(self, libname):
        return self.footprintPyEnumerate(libname, True)

    def FootprintLibCreate(self, aLibraryPath, aProperties=None):
        self.CreateLibrary(aLibraryPath, aProperties)

    def FootprintLibDelete(self, aLibraryPath, aProperties=None):
        return self.DeleteLibrary(aLibraryPath, aProperties)

    def IsFootprintLibWritable(self, aLibraryPath):
        return self.IsLibraryWritable(aLibraryPath)

    def __repr__(self):
        return f"<pcbnew.PCB_IO; proxy of <Swig Object of type 'PCB_IO *' at 0x{id(self):x}> >"


def _header(path):
    try:
        with open(path, "rb") as handle:
            return handle.read(200).lstrip().startswith(b"(kicad_pcb")
    except OSError:
        return False


class PCB_IO_KICAD_SEXPR(PCB_IO):
    def __init__(self):
        self._type = PCB_IO_MGR.KICAD_SEXP

    def GetLibraryFileDesc(self):
        return SwigPyObject("IO_BASE::IO_FILE_DESC *")

    def GetLibraryDesc(self):
        return SwigPyObject("IO_BASE::IO_FILE_DESC *")

    def CreateLibrary(self, aLibraryPath, aProperties=None):
        path = _text(aLibraryPath, "PCB_IO_KICAD_SEXPR_CreateLibrary", 2)
        if os.path.isdir(path):
            raise IOError(f"Cannot overwrite library path '{path}'.")
        _files.make_folder(path)

    def DeleteLibrary(self, aLibraryPath, aProperties=None):
        path = _text(aLibraryPath, "PCB_IO_KICAD_SEXPR_DeleteLibrary", 2)
        if not os.path.isdir(path):
            return False
        if not os.access(path, os.W_OK):
            raise IOError(f"Insufficient permissions to delete folder '{path}'.")
        entries = os.listdir(path)
        if any(os.path.isdir(os.path.join(path, entry)) for entry in entries):
            raise IOError(f"Library folder '{path}' has unexpected sub-folders.")
        for entry in entries:
            if not entry.lower().endswith(_EXTENSION):
                raise IOError(f"Unexpected file '{os.path.join(path, entry)}' found in library path '{path}'.")
        for entry in entries:
            _files.remove(os.path.join(path, entry))
        _files.remove_folder(path)
        return True

    def IsLibraryWritable(self, aLibraryPath):
        return _writable_directory(_text(aLibraryPath, "PCB_IO_KICAD_SEXPR_IsLibraryWritable", 2))

    def GetStringOutput(self, doClear):
        return ""

    def SetOutputFormatter(self, aFormatter):
        if not isinstance(aFormatter, OUTPUTFORMATTER):
            raise TypeError("in method 'PCB_IO_KICAD_SEXPR_SetOutputFormatter', argument 2 of type 'OUTPUTFORMATTER *'")
        self._formatter = aFormatter

    def Format(self, aItem):
        if not isinstance(aItem, BOARD_ITEM):
            raise TypeError("in method 'PCB_IO_KICAD_SEXPR_Format', argument 2 of type 'BOARD_ITEM const *'")
        if getattr(self, "_formatter", None) is not None:
            raise NotImplementedError("PCB_IO_KICAD_SEXPR.Format to an output formatter is not provided: the package has no single-item formatter")

    def Parse(self, aClipboardSourceInput):
        raise NotImplementedError("PCB_IO_KICAD_SEXPR.Parse is not provided: the package has no single-item parser")

    def DoLoad(self, aReader, aAppendToMe, aProperties, aProgressReporter, aLineCount):
        raise NotImplementedError("PCB_IO_KICAD_SEXPR.DoLoad is not provided: the package loads a board through LoadBoard")

    def FormatBoardToFormatter(self, aOut, aBoard, aProperties=None):
        raise NotImplementedError("PCB_IO_KICAD_SEXPR.FormatBoardToFormatter is not provided: the package saves a board through SaveBoard")

    def FootprintEnumerate(self, *arguments):
        if len(arguments) == 1:
            return super().FootprintEnumerate(*arguments)
        raise NotImplementedError("PCB_IO_KICAD_SEXPR.FootprintEnumerate with an output list")

    def __repr__(self):
        return f"<pcbnew.PCB_IO_KICAD_SEXPR; proxy of <Swig Object of type 'PCB_IO_KICAD_SEXPR *' at 0x{id(self):x}> >"


class PCB_IO_MGR:
    thisown = True
    PCB_FILE_UNKNOWN = 0
    KICAD_SEXP = 1
    LEGACY = 2
    ALLEGRO = 3
    ALTIUM_CIRCUIT_MAKER = 4
    ALTIUM_CIRCUIT_STUDIO = 5
    ALTIUM_DESIGNER = 6
    CADSTAR_PCB_ARCHIVE = 7
    EAGLE = 8
    EASYEDA = 9
    EASYEDAPRO = 10
    FABMASTER = 11
    GEDA_PCB = 12
    PCAD = 13
    SOLIDWORKS_PCB = 14
    IPC2581 = 15
    ODBPP = 16
    PADS = 17
    FILE_TYPE_NONE = 18
    NESTED_TABLE = 19

    @staticmethod
    def ShowType(aFileType):
        return _PLUGIN_NAMES.get(aFileType, f"UNKNOWN ({aFileType})")

    @staticmethod
    def EnumFromStr(aFileType):
        wanted = _text(aFileType, "PCB_IO_MGR_EnumFromStr", 1).lower()
        for number, name in _PLUGIN_NAMES.items():
            if name.lower() == wanted:
                return number
        return PCB_IO_MGR.PCB_FILE_UNKNOWN

    @staticmethod
    def FindPlugin(aFileType):
        if isinstance(aFileType, bool) or not isinstance(aFileType, int):
            raise TypeError("in method 'PCB_IO_MGR_FindPlugin', argument 1 of type 'PCB_IO_MGR::PCB_FILE_T'")
        if aFileType not in _PLUGIN_NAMES or aFileType == PCB_IO_MGR.NESTED_TABLE:
            return None
        return PCB_IO._make(aFileType)

    @staticmethod
    def GuessPluginTypeFromLibPath(aLibPath, aCtl=0):
        path = _text(aLibPath, "PCB_IO_MGR_GuessPluginTypeFromLibPath", 1)
        if os.path.isdir(path) and any(entry.lower().endswith(_EXTENSION) for entry in os.listdir(path)):
            return PCB_IO_MGR.KICAD_SEXP
        if os.path.splitext(path)[1].lower() in (".mod", ".emp"):
            return PCB_IO_MGR.LEGACY
        return PCB_IO_MGR.FILE_TYPE_NONE

    @staticmethod
    def FindPluginTypeFromBoardPath(aFileName, aCtl=0):
        name = _text(aFileName, "PCB_IO_MGR_FindPluginTypeFromBoardPath", 1)
        if name.lower().endswith(".kicad_pcb") and os.path.isfile(name) and _header(name):
            return PCB_IO_MGR.KICAD_SEXP
        return PCB_IO_MGR.FILE_TYPE_NONE

    @staticmethod
    def Load(aFileType, aFileName, aAppendToMe=None, aProperties=None, aProject=None, aProgressReporter=None):
        raise NotImplementedError("PCB_IO_MGR.Load returns a board without a server: use pcbnew.LoadBoard")

    @staticmethod
    def Save(aFileType, aFileName, aBoard, aProperties=None):
        raise NotImplementedError("PCB_IO_MGR.Save: use pcbnew.SaveBoard")

    @staticmethod
    def ConvertLibrary(aOldFileProps, aOldFilePath, aNewFilePath, aReporter):
        raise NotImplementedError("PCB_IO_MGR.ConvertLibrary needs the library plugins of other formats")

    def __repr__(self):
        return f"<pcbnew.PCB_IO_MGR; proxy of <Swig Object of type 'PCB_IO_MGR *' at 0x{id(self):x}> >"


def GetPluginForPath(libname):
    return PCB_IO_MGR.FindPlugin(PCB_IO_MGR.GuessPluginTypeFromLibPath(libname))


def FootprintEnumerate(libname):
    return GetPluginForPath(libname).FootprintEnumerate(libname)


def FootprintLoad(libname, name, preserveUUID=False):
    return GetPluginForPath(libname).FootprintLoad(libname, name, preserveUUID)


def FootprintSave(libname, module):
    return GetPluginForPath(libname).FootprintSave(libname, module)


def FootprintDelete(libname, name):
    GetPluginForPath(libname).FootprintDelete(libname, name)


def FootprintLibCreate(libname):
    GetPluginForPath(libname).CreateLibrary(libname)


def FootprintLibDelete(libname):
    GetPluginForPath(libname).DeleteLibrary(libname)


def FootprintIsWritable(libname):
    GetPluginForPath(libname).FootprintLibIsWritable(libname)


def _frame_session():
    board = _current["board"]
    if board is None or board._session is None or board._session.process is not None:
        return None
    return board._session


def _editor_only(name):
    session = _frame_session()
    if session is None:
        _host.warn_once(name, "no board in an editor, so the editor's library table is not reachable")
    return session


def GetFootprintLibraries():
    session = _editor_only("GetFootprintLibraries")
    return [] if session is None else list(session.query("library.nicknames")["names"])


def GetFootprints(aNickName):
    session = _editor_only("GetFootprints")
    return [] if session is None else list(session.query("library.nickname_footprints", nickname=_text(aNickName, "GetFootprints", 1))["names"])


def ExportFootprintsToLibrary(aStoreInNewLib, aLibName="", aLibPath=None):
    if not isinstance(aStoreInNewLib, bool):
        raise TypeError("in method 'ExportFootprintsToLibrary', argument 1 of type 'bool'")
    board = _current["board"]
    if _editor_only("ExportFootprintsToLibrary") is None:
        return False
    library = _text(aLibName, "ExportFootprintsToLibrary", 2)
    path = os.path.join(aLibPath or os.path.dirname(board._session.filename), library + ".pretty") if aStoreInNewLib else library
    plugin = PCB_IO_KICAD_SEXPR()
    if aStoreInNewLib and not os.path.isdir(path):
        plugin.CreateLibrary(path)
    for footprint in board.GetFootprints():
        plugin.FootprintSave(path, footprint)
    return True

