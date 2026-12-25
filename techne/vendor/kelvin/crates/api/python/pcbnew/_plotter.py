import os
import re
import shutil
import tempfile

from . import _constants as C
from . import _files, _host
from ._layers import canonical_layer_name, is_copper_layer, copper_layers_in_order
from ._plot import PCB_PLOT_PARAMS
from ._plotter_object import _INTERNAL, PLOTTER
from ._swig import _swig_int

FORBIDDEN_FILE_CHARACTERS = '<>:"/\\|?*%.'
DEFAULT_EXTENSIONS = {
    C.PLOT_FORMAT_GERBER: "gbr",
    C.PLOT_FORMAT_POST: "ps",
    C.PLOT_FORMAT_SVG: "svg",
    C.PLOT_FORMAT_PDF: "pdf",
    C.PLOT_FORMAT_DXF: "dxf",
}
VECTOR_FORMATS = {C.PLOT_FORMAT_SVG: "svg", C.PLOT_FORMAT_POST: "ps", C.PLOT_FORMAT_PDF: "pdf", C.PLOT_FORMAT_DXF: "dxf"}
OBJECT_FORMATS = {**VECTOR_FORMATS, C.PLOT_FORMAT_GERBER: "gerber"}
PROTEL_EXTENSIONS = {
    C.B_Adhes: "gba",
    C.F_Adhes: "gta",
    C.B_Paste: "gbp",
    C.F_Paste: "gtp",
    C.B_SilkS: "gbo",
    C.F_SilkS: "gto",
    C.B_Mask: "gbs",
    C.F_Mask: "gts",
    C.Edge_Cuts: "gm1",
}


def GetGerberProtelExtension(layer):
    if is_copper_layer(layer):
        if layer == C.F_Cu:
            return "gtl"
        if layer == C.B_Cu:
            return "gbl"
        return "g" + str((int(layer) - C.In1_Cu) // 2 + 1)
    return PROTEL_EXTENSIONS.get(layer, "gbr")


def GetDefaultPlotExtension(plot_format):
    return DEFAULT_EXTENSIONS.get(plot_format, "")


def BuildPlotFileName(filename, output_directory, suffix, extension):
    stem = os.path.splitext(os.path.basename(filename))[0]
    suffix = suffix.strip()
    for character in FORBIDDEN_FILE_CHARACTERS:
        suffix = suffix.replace(character, "_")
    name = stem + "-" + suffix if suffix else stem
    return os.path.join(output_directory, name + "." + extension)


class PLOT_CONTROLLER:
    def __init__(self, board):
        self._board = board
        self._layer = C.UNDEFINED_LAYER
        self._options = PCB_PLOT_PARAMS()
        self._plot_file = ""
        self._open = False
        self._color_mode = False
        self._plotted = False
        self._sheet = ("", "")
        self._plotter = None
        self._ops = []
        self._open_color = False

    def GetPlotOptions(self):
        return self._options

    def SetLayer(self, layer):
        self._layer = _swig_int(layer, "PLOT_CONTROLLER_SetLayer")

    def GetLayer(self):
        return self._layer

    def IsPlotOpen(self):
        return self._open

    def GetPlotFileName(self):
        return self._plot_file

    def GetPlotDirName(self):
        return os.path.dirname(self._plot_file) + os.sep if self._plot_file else ""

    def SetColorMode(self, color_mode):
        if self._open:
            self._color_mode = bool(color_mode)
            self._ops.append({"op": "@set_color_mode", "args": [self._color_mode]})

    def GetColorMode(self):
        return self._color_mode if self._open else False

    def GetPlotter(self):
        if not self._open or self._options.GetFormat() not in OBJECT_FORMATS:
            return None
        if self._plotter is None:
            self._plotter = PLOTTER(_INTERNAL, self)
        return self._plotter

    def ClosePlot(self):
        if self._open and self._plotter is not None:
            self._plotter._run(self._ops + [{"op": "@close", "args": []}], self._plot_file)
        self._plotter = None
        self._open = False
        self._color_mode = False

    def OpenPlotfile(self, suffix, plot_format, sheet_name="", sheet_path=""):
        self._options.SetFormat(plot_format)
        self.ClosePlot()
        board_file = self._board.GetFileName()
        directory = self._options.GetOutputDirectory()
        board_directory = os.path.dirname(os.path.abspath(board_file))
        output_directory = os.path.normpath(os.path.join(board_directory, directory)) if directory else board_directory
        _files.allow(output_directory)
        os.makedirs(output_directory, exist_ok=True)
        extension = GetDefaultPlotExtension(plot_format)
        if plot_format == C.PLOT_FORMAT_GERBER and self._options.GetUseGerberProtelExtensions():
            extension = GetGerberProtelExtension(self._layer)
        self._plot_file = BuildPlotFileName(board_file, output_directory, suffix, extension)
        self._sheet = (sheet_name, sheet_path)
        self._open = True
        self._color_mode = not self._options.GetBlackAndWhite()
        self._plotted = False
        self._plotter = None
        self._ops = []
        self._open_color = self._color_mode
        return True

    def PlotLayer(self):
        return self._plot([self._layer], True)

    def PlotLayers(self, layers):
        return self._plot(layers, False)

    def _plot(self, layers, single_layer):
        if not self._open:
            return False
        layers = list(layers)
        if not layers:
            return False
        plot_format = self._options.GetFormat()
        self._ops.append({"op": "@plot_layer", "args": [[int(layer) for layer in layers], single_layer]})
        if self._plotter is None:
            if plot_format == C.PLOT_FORMAT_GERBER:
                _plot_gerber_layer(self._board, self._options, layers[0], self._plot_file, layers[1:])
            elif plot_format in VECTOR_FORMATS:
                _plot_vector_layers(self._board, self._options, layers, self._plot_file, self._color_mode, single_layer, *self._sheet)
            else:
                raise NotImplementedError("PLOT_CONTROLLER plots Gerber, SVG, PDF, PostScript and DXF in the Kelvin package")
        self._plotted = True
        return True


def _plot_gerber_layer(board, options, layer, target, common=()):
    name = canonical_layer_name(layer)
    if not name:
        raise ValueError(f"no plot layer {layer}")
    source = board._export_path()
    arguments = [_host.program(), "pcb", "export", "gerbers", "--layers", name, "--no-protel-ext"]
    names = [canonical_layer_name(item) for item in (layer, *common)]
    if not all(names):
        raise ValueError(f"no plot layer in {list(common)}")
    arguments += ["--plot-sequence", ",".join(names)]
    if not options.GetUseGerberX2format():
        arguments.append("--no-x2")
    if not options.GetIncludeGerberNetlistInfo():
        arguments.append("--no-netlist")
    if options.GetSubtractMaskFromSilk():
        arguments.append("--subtract-soldermask")
    if options.GetDisableGerberMacros():
        arguments.append("--disable-aperture-macros")
    if options.GetUseAuxOrigin():
        arguments.append("--use-drill-file-origin")
    if not options.GetPlotReference():
        arguments.append("--exclude-refdes")
    if not options.GetPlotValue():
        arguments.append("--exclude-value")
    if options.GetPlotFrameRef():
        arguments.append("--include-border-title")
    if options.GetSketchPadsOnFabLayers():
        arguments.append("--sketch-pads-on-fab-layers")
    if options.GetHideDNPFPsOnFabLayers():
        arguments.append("--hide-DNP-footprints-on-fab-layers")
    if options.GetSketchDNPFPsOnFabLayers():
        arguments.append("--sketch-DNP-footprints-on-fab-layers")
    if options.GetCrossoutDNPFPsOnFabLayers():
        arguments.append("--crossout-DNP-footprints-on-fab-layers")
    arguments += ["--precision", str(options.GetGerberPrecision())]
    folder = tempfile.mkdtemp(prefix="pcbnew-plot-")
    try:
        arguments += ["--output", folder, source]
        result = _host.run(arguments)
        produced = [entry for entry in os.listdir(folder) if entry.endswith(".gbr")]
        if result.returncode != 0 or len(produced) != 1:
            raise RuntimeError(f"gerber export failed ({result.returncode}): {result.stderr.strip() or result.stdout.strip()}")
        _files.move(os.path.join(folder, produced[0]), target)
    finally:
        shutil.rmtree(folder, ignore_errors=True)


VECTOR_FLAGS = (
    "a4_output", "auto_scale", "black_and_white", "crossout_dnp_fps_on_fab_layers", "dxf_polygon_mode", "hide_dnp_fps_on_fab_layers",
    "mirror", "negative", "plot_drawing_sheet", "plot_fp_text", "plot_pad_numbers", "plot_reference", "plot_value", "sketch_dnp_fps_on_fab_layers",
    "sketch_pads_on_fab_layers", "subtract_mask_from_silk", "svg_fit_page_to_board", "use_aux_origin",
)
VECTOR_NUMBERS = ("scale", "fine_scale_adjust_x", "fine_scale_adjust_y")


def _plot_arguments(options, names, color_mode, sheet_name, sheet_path):
    settings = [("format", OBJECT_FORMATS[options.GetFormat()])]
    settings += [(name, str(bool(getattr(options, "_" + name))).lower()) for name in VECTOR_FLAGS]
    settings += [(name, repr(getattr(options, "_" + name))) for name in VECTOR_NUMBERS]
    settings += [
        ("drill_marks", str(options.GetDrillMarksType())),
        ("width_adjust", str(options.GetWidthAdjust())),
        ("svg_precision", str(options.GetSvgPrecision())),
        ("dxf_units_inch", str(options.GetDXFPlotUnits() == C.DXF_UNITS_INCH).lower()),
        ("dxf_sketch", str(options.GetDXFPlotMode() == C.SKETCH).lower()),
    ]
    arguments = [_host.program(), "pcb", "plot", "--layers", ",".join(names), "--sheet-name", sheet_name, "--sheet-path", sheet_path]
    arguments += ["--color-mode", "on" if color_mode else "off", "--no-kicad-version"]
    for name, value in settings:
        arguments += ["--set", f"{name}={value}"]
    return arguments


def _layer_names(layers):
    names = []
    for layer in layers:
        name = canonical_layer_name(layer)
        if not name:
            raise ValueError(f"no plot layer {layer}")
        names.append(name)
    return names


def _run_plot(board, arguments, target, must_write=True):
    folder = tempfile.mkdtemp(prefix="pcbnew-plot-")
    try:
        produced = os.path.join(folder, os.path.basename(target))
        result = _host.run(arguments + ["--output", produced, board._export_path()])
        written = os.path.isfile(produced)
        if result.returncode != 0 or (must_write and not written):
            raise RuntimeError(f"plot failed ({result.returncode}): {result.stderr.strip() or result.stdout.strip()}")
        if written:
            _files.move(produced, target)
        return result.stdout
    finally:
        shutil.rmtree(folder, ignore_errors=True)


def _plot_vector_layers(board, options, layers, target, color_mode, single_layer, sheet_name, sheet_path):
    arguments = _plot_arguments(options, _layer_names(layers), color_mode, sheet_name, sheet_path)
    if single_layer:
        arguments.append("--single-layer")
    _run_plot(board, arguments, target)
