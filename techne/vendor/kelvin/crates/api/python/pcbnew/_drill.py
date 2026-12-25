import json
import os
import shutil
import tempfile

from . import _constants as C
from . import _files, _host
from ._geometry import VECTOR2I
from ._layers import canonical_layer_name
from ._swig import _swig_int

MAP_FORMATS = {
    C.PLOT_FORMAT_PDF: "pdf",
    C.PLOT_FORMAT_POST: "ps",
    C.PLOT_FORMAT_DXF: "dxf",
    C.PLOT_FORMAT_SVG: "svg",
    C.PLOT_FORMAT_GERBER: "gerberx2",
}
ZEROS_FORMATS = {0: "decimal", 1: "suppressleading", 2: "suppresstrailing", 3: "keep"}


class GENDRILL_WRITER_BASE:
    DECIMAL_FORMAT = 0
    SUPPRESS_LEADING = 1
    SUPPRESS_TRAILING = 2
    KEEP_ZEROS = 3
    PTH_FILE = 0
    NPTH_FILE = 1
    MIXED_FILE = 2

    _drill_extension = "drl"
    _format = "excellon"

    def __init__(self, board):
        self._board = board
        self._offset = VECTOR2I(0, 0)
        self._merge = False
        self._map_format = C.PLOT_FORMAT_PDF
        self._page_info = None

    def SetMergeOption(self, merge):
        self._merge = bool(merge)

    def SetPageInfo(self, page_info):
        self._page_info = page_info

    def SetMapFileFormat(self, map_format):
        self._map_format = _swig_int(map_format, "GENDRILL_WRITER_BASE_SetMapFileFormat", 2, "PLOT_FORMAT")

    def GetDrillFileExt(self):
        return self._drill_extension

    def GetOffset(self):
        return self._offset

    def _arguments(self, generate_map):
        arguments = ["--format", self._format]
        arguments += ["--drill-offset", f"{self._offset.x},{self._offset.y}"]
        if generate_map:
            arguments += ["--generate-map", "--map-format", MAP_FORMATS[self._map_format]]
        return arguments

    def _run(self, arguments, target_directory, drill_files, map_files, report_target=None):
        _files.allow(target_directory)
        source = self._board._export_path()
        folder = tempfile.mkdtemp(prefix="pcbnew-drill-")
        try:
            command = [_host.program(), "pcb", "drill"] + arguments + ["--output", folder, source]
            result = _host.run(command)
            if result.returncode != 0:
                raise RuntimeError(f"drill export failed ({result.returncode}): {result.stderr.strip() or result.stdout.strip()}")
            os.makedirs(target_directory, exist_ok=True)
            for name in sorted(os.listdir(folder)):
                is_map = "_map" in name
                if (is_map and map_files) or (not is_map and drill_files):
                    _files.copy(os.path.join(folder, name), os.path.join(target_directory, name))
        finally:
            shutil.rmtree(folder, ignore_errors=True)
        return True

    def CreateMapFilesSet(self, plot_directory, reporter=None):
        return self._run(self._arguments(True), plot_directory, False, True)

    def GenDrillReportFile(self, full_file_name, reporter=None):
        source = self._board._export_path()
        folder = tempfile.mkdtemp(prefix="pcbnew-drill-")
        try:
            command = [_host.program(), "pcb", "drill"] + self._arguments(False) + ["--generate-report", "--report-path", full_file_name, "--output", folder, source]
            with _files.tracking(full_file_name):
                result = _host.run(command)
            return result.returncode == 0
        finally:
            shutil.rmtree(folder, ignore_errors=True)


class EXCELLON_WRITER(GENDRILL_WRITER_BASE):
    def __init__(self, board):
        super().__init__(board)
        self._mirror = False
        self._minimal_header = False
        self._metric = True
        self._zeros = GENDRILL_WRITER_BASE.DECIMAL_FORMAT
        self._route_oval = True

    def SetRouteModeForOvalHoles(self, use_route_mode):
        self._route_oval = bool(use_route_mode)

    def SetFormat(self, metric, zeros_format=GENDRILL_WRITER_BASE.DECIMAL_FORMAT, left_digits=0, right_digits=0):
        zeros = _swig_int(zeros_format, "EXCELLON_WRITER_SetFormat", 3, "GENDRILL_WRITER_BASE::ZEROS_FMT")
        _swig_int(left_digits, "EXCELLON_WRITER_SetFormat", 4)
        _swig_int(right_digits, "EXCELLON_WRITER_SetFormat", 5)
        self._metric = bool(metric)
        self._zeros = zeros

    def SetOptions(self, mirror, minimal_header, offset, merge_pth_npth):
        self._mirror = bool(mirror)
        self._offset = VECTOR2I(offset.x, offset.y)
        self._minimal_header = bool(minimal_header)
        self._merge = bool(merge_pth_npth)

    def _arguments(self, generate_map):
        arguments = super()._arguments(generate_map)
        arguments += ["--excellon-units", "mm" if self._metric else "in"]
        arguments += ["--excellon-zeros-format", ZEROS_FORMATS[self._zeros]]
        arguments += ["--excellon-oval-format", "route" if self._route_oval else "alternate"]
        if self._mirror:
            arguments.append("--excellon-mirror-y")
        if self._minimal_header:
            arguments.append("--excellon-min-header")
        if not self._merge:
            arguments.append("--excellon-separate-th")
        return arguments

    def CreateDrillandMapFilesSet(self, plot_directory, generate_drill, generate_map, reporter=None):
        return self._run(self._arguments(generate_map), plot_directory, generate_drill, generate_map)


class GERBER_WRITER(GENDRILL_WRITER_BASE):
    _drill_extension = "gbr"
    _format = "gerber"

    def __init__(self, board):
        super().__init__(board)
        self._precision = None

    def SetFormat(self, right_digits=6):
        self._precision = _swig_int(right_digits, "GERBER_WRITER_SetFormat")

    def SetOptions(self, offset):
        self._offset = VECTOR2I(offset.x, offset.y)
        self._merge = False

    def _arguments(self, generate_map):
        if self._precision is None:
            return super()._arguments(generate_map) + ["--gerber-format-unset"]
        return super()._arguments(generate_map) + ["--gerber-precision", str(self._precision)]

    def CreateDrillandMapFilesSet(self, plot_directory, generate_drill, generate_map, generate_tenting, reporter=None):
        arguments = self._arguments(generate_map)
        if generate_tenting:
            arguments.append("--generate-tenting")
        return self._run(arguments, plot_directory, generate_drill, generate_map)


class IPC356D_WRITER:
    def __init__(self, board):
        if not hasattr(board, "_export_path"):
            raise TypeError("in method 'new_IPC356D_WRITER', argument 1 of type 'BOARD *'")
        self._board = board
        self._skip_unconnected = False

    def SetDoNotExportUnconnectedPads(self, aDoNotExportUnconnectedPads):
        if not isinstance(aDoNotExportUnconnectedPads, bool):
            raise TypeError("in method 'IPC356D_WRITER_SetDoNotExportUnconnectedPads', argument 2 of type 'bool'")
        self._skip_unconnected = aDoNotExportUnconnectedPads

    def Write(self, full_file_name):
        if not isinstance(full_file_name, str):
            return True
        source = self._board._export_path()
        command = [_host.program(), "pcb", "export", "ipcd356", "--output", full_file_name] + (["--do-not-export-unconnected-pads"] if self._skip_unconnected else []) + [source]
        with _files.tracking(full_file_name):
            result = _host.run(command)
        if result.returncode != 0:
            raise RuntimeError(f"IPC-D-356 export failed ({result.returncode}): {result.stderr.strip() or result.stdout.strip()}")
        return True


class PLACE_FILE_EXPORTER:
    def __init__(self, board, units_mm, only_smd, exclude_all_th, exclude_dnp, exclude_bom, top_side, bottom_side, format_csv, use_aux_origin, negate_bottom_x):
        self._board = board
        self._arguments = ["--units", "mm" if units_mm else "in"]
        for flag, name in (
            (only_smd, "--only-smd"), (exclude_all_th, "--exclude-th"), (exclude_dnp, "--exclude-dnp"), (exclude_bom, "--exclude-bom"),
            (top_side, "--top"), (bottom_side, "--bottom"), (format_csv, "--csv"), (use_aux_origin, "--aux-origin"), (negate_bottom_x, "--negate-bottom-x"),
        ):
            if flag:
                self._arguments.append(name)
        self._variant = ""
        self._count = 0

    def SetVariant(self, variant):
        self._variant = str(variant)

    def GetFootprintCount(self):
        return self._count

    def _run(self, extra):
        command = [_host.program(), "pcb", "place"] + self._arguments + extra
        if self._variant:
            command += ["--variant", self._variant]
        result = _host.run(command + [self._board._export_path()])
        if result.returncode != 0:
            raise RuntimeError(f"place file export failed ({result.returncode}): {result.stderr.strip() or result.stdout.strip()}")
        return json.loads(result.stdout)

    def GenPositionData(self):
        data = self._run([])
        self._count = data["count"]
        return data["text"]

    def GenReportData(self):
        return self._run(["--report"])["text"]

    @staticmethod
    def GetFrontSideName():
        return "top"

    @staticmethod
    def GetBackSideName():
        return "bottom"

    @staticmethod
    def DecorateFilename(base_name, front, back):
        if front and back:
            return f"{base_name}-all"
        if front:
            return f"{base_name}-top"
        if back:
            return f"{base_name}-bottom"
        return base_name


class GERBER_JOBFILE_WRITER:
    def __init__(self, board, reporter=None):
        self._board = board
        self._files = []

    def AddGbrFile(self, layer, file_name):
        name = canonical_layer_name(layer)
        if not name:
            raise ValueError(f"no layer {layer}")
        self._files.append((name, str(file_name)))

    def CreateJobFile(self, full_file_name):
        command = [_host.program(), "pcb", "jobfile"]
        for name, file_name in self._files:
            command += ["--gerber", f"{name}={file_name}"]
        with _files.tracking(full_file_name):
            result = _host.run(command + ["--output", full_file_name, self._board._export_path()])
        return result.returncode == 0

    WriteJSONJobFile = CreateJobFile


class EXPORTER_VRML:
    def __init__(self, board):
        self._board = board

    def ExportVRML_File(self, project, messages, full_file_name, mm_to_wrml_unit, include_unspecified, include_dnp, export_3d_files, use_relative_paths, subdir, x_ref, y_ref):
        if project is None:
            _host.warn("ExportVRML_File: no board was passed, nothing was exported")
            return False
        command = [_host.program(), "pcb", "vrml", "--scale", repr(float(mm_to_wrml_unit)), "--origin", f"{float(x_ref)!r},{float(y_ref)!r}", "--force"]
        if not include_unspecified:
            command.append("--no-unspecified")
        if not include_dnp:
            command.append("--no-dnp")
        if export_3d_files:
            command += ["--models-dir", str(subdir)]
        if use_relative_paths:
            command.append("--models-relative")
        written = [full_file_name]
        if export_3d_files and str(subdir):
            written.append(os.path.join(os.path.dirname(os.path.abspath(full_file_name)), str(subdir)))
        with _files.tracking(*written):
            result = _host.run(command + ["--output", full_file_name, self._board._export_path()])
        if result.returncode != 0:
            _host.warn(f"ExportVRML_File: kelvin pcb vrml exited with {result.returncode}: {result.stderr.strip() or result.stdout.strip()}")
        return result.returncode == 0
