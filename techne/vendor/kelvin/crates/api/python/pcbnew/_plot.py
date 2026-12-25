import re

from . import _constants as C
from ._color import COLOR4D
from ._layers import is_copper_layer
from ._lset import LSEQ, LSET
from ._structs import SwigPyObject
from ._swig import _swig_int

SVG_PRECISION_MIN = 3
SVG_PRECISION_MAX = 6
SVG_PRECISION_DEFAULT = 4
GERBER_DEFAULT_PRECISION = 6
LAYER_SET_BITS = 128

LEGACY_LAYER_NAMES = (
    ["F_Cu"]
    + [f"In{index}_Cu" for index in range(1, 31)]
    + ["B_Cu", "B_Adhes", "F_Adhes", "B_Paste", "F_Paste", "B_SilkS", "F_SilkS", "B_Mask", "F_Mask"]
    + ["Dwgs_User", "Cmts_User", "Eco1_User", "Eco2_User", "Edge_Cuts", "Margin", "B_CrtYd", "F_CrtYd", "B_Fab", "F_Fab"]
    + [f"User_{index}" for index in range(1, 10)]
    + ["Rescue"]
)

BOOLEAN_TOKENS = {
    "disableapertmacros": "_gerber_disable_apert_macros",
    "usegerberextensions": "_use_gerber_protel_extensions",
    "usegerberattributes": "_use_gerber_x2_format",
    "usegerberadvancedattributes": "_include_gerber_netlist_info",
    "creategerberjobfile": "_create_gerber_job_file",
    "psa4output": "_a4_output",
    "plotframeref": "_plot_drawing_sheet",
    "viasonmask": "_plot_via_on_mask_layer",
    "useauxorigin": "_use_aux_origin",
    "pdf_front_fp_property_popups": "m_PDFFrontFPPropertyPopups",
    "pdf_back_fp_property_popups": "m_PDFBackFPPropertyPopups",
    "pdf_metadata": "m_PDFMetadata",
    "pdf_single_document": "m_PDFSingle",
    "dxfpolygonmode": "_dxf_polygon_mode",
    "psnegative": "_negative",
    "plot_black_and_white": "_black_and_white",
    "sketchpadsonfab": "_sketch_pads_on_fab_layers",
    "plotpadnumbers": "_plot_pad_numbers",
    "hidednponfab": "_hide_dnp_fps_on_fab_layers",
    "sketchdnponfab": "_sketch_dnp_fps_on_fab_layers",
    "crossoutdnponfab": "_crossout_dnp_fps_on_fab_layers",
    "subtractmaskfromsilk": "_subtract_mask_from_silk",
    "mirror": "_mirror",
}
IGNORED_BOOLEAN_TOKENS = ("svguseinch", "plotinvisibletext")
IGNORED_INTEGER_TOKENS = ("mode", "hpglpennumber", "hpglpenspeed", "hpglpenoverlay")


COLOR4D_UNSPECIFIED = (0.0, 0.0, 0.0, 0.0)


def tokenize(text, start):
    tokens = []
    index = start
    length = len(text)
    while index < length:
        char = text[index]
        if char.isspace():
            index += 1
        elif char in "()":
            tokens.append(char)
            index += 1
        elif char == '"':
            index += 1
            value = []
            while index < length and text[index] != '"':
                if text[index] == "\\" and index + 1 < length:
                    index += 1
                    value.append({"n": "\n", "r": "\r", "t": "\t"}.get(text[index], text[index]))
                else:
                    value.append(text[index])
                index += 1
            index += 1
            tokens.append(("string", "".join(value)))
        else:
            end = index
            while end < length and not text[end].isspace() and text[end] not in "()":
                end += 1
            tokens.append(("symbol", text[index:end]))
            index = end
        if tokens and tokens[-1] == ")" and _depth(tokens) == 0:
            break
    return tokens


def _depth(tokens):
    return sum(1 for token in tokens if token == "(") - sum(1 for token in tokens if token == ")")


def parse_tree(tokens):
    stack = [[]]
    for token in tokens:
        if token == "(":
            stack.append([])
        elif token == ")":
            done = stack.pop()
            stack[-1].append(done)
        else:
            stack[-1].append(token[1])
    return stack[0][0] if stack[0] else []


def clamp(value, low, high):
    return max(low, min(high, value))


def parse_bool(value):
    if value in ("false", "no"):
        return False
    if value in ("true", "yes"):
        return True
    raise ValueError("Expecting true, false, yes, or no")


def parse_int(value, low, high):
    if not re.fullmatch(r"[+-]?\d+(\.\d+)?", value):
        raise ValueError("Expecting number")
    match = re.match(r"[+-]?\d+", value)
    return clamp(int(match.group()), low, high)


def parse_hex_layers(text):
    value = 0
    bit_count = 0
    for char in reversed(text):
        if char == "_":
            continue
        if char not in "0123456789abcdefABCDEF":
            break
        value |= int(char, 16) << bit_count
        bit_count += 4
        if bit_count >= LAYER_SET_BITS:
            break
    return {bit for bit in range(LAYER_SET_BITS) if value >> bit & 1}


def remap_legacy_layers(bits):
    return {getattr(C, name) for index, name in enumerate(LEGACY_LAYER_NAMES) if index in bits}


def layers_from_hex(token, board_file_version):
    digits = token[2:]
    bits = parse_hex_layers(digits)
    if board_file_version < 20240819:
        return remap_legacy_layers(bits)
    return bits


def seq_stackup_for_plotting(layers):
    present = set(layers)

    def pick(names):
        return [getattr(C, name) for name in names if getattr(C, name) in present]

    copper = sorted(layer for layer in present if is_copper_layer(layer))
    non_copper = sorted(layer for layer in present if not is_copper_layer(layer))
    sequence = pick(["B_Cu", "B_Mask", "B_Paste", "B_SilkS", "B_Adhes", "B_CrtYd", "B_Fab"])
    sequence.extend(reversed([layer for layer in copper if layer != C.B_Cu]))
    sequence.extend(pick(["F_Mask", "F_Paste", "F_SilkS", "F_Adhes", "F_CrtYd", "F_Fab"]))
    sequence.extend(pick(["Dwgs_User", "Cmts_User", "Eco1_User", "Eco2_User"]))
    sequence.extend(reversed([layer for layer in non_copper if layer >= C.User_1]))
    sequence.extend(pick(["Margin", "Edge_Cuts"]))
    return LSEQ(sequence)


def _bool_field(name):
    storage = "_" + name

    def fget(self):
        return getattr(self, storage)

    def fset(self, value):
        if not isinstance(value, bool):
            raise TypeError(f"in method 'PCB_PLOT_PARAMS_{name}_set', argument 2 of type 'bool'")
        setattr(self, storage, value)

    return property(fget, fset)


def _color_field(name):
    storage = "_" + name

    def fget(self):
        return getattr(self, storage)

    def fset(self, value):
        if not isinstance(value, COLOR4D):
            raise TypeError(f"in method 'PCB_PLOT_PARAMS_{name}_set', argument 2 of type 'COLOR4D'")
        setattr(self, storage, COLOR4D(value.r, value.g, value.b, value.a))

    return property(fget, fset)


def format_double_2_str(value):
    if value != 0.0 and abs(value) <= 0.0001:
        text = f"{value:.16f}".rstrip("0")
        return text[:-1] if text.endswith(".") else text
    text = f"{value:.10g}"
    if "e" in text:
        mantissa, exponent = text.split("e")
        text = f"{mantissa}e{exponent[0]}{exponent[1:].lstrip('0').rjust(2, '0')}"
    return text


class PCB_PLOT_PARAMS:
    thisown = True
    m_PDFFrontFPPropertyPopups = _bool_field("m_PDFFrontFPPropertyPopups")
    m_PDFBackFPPropertyPopups = _bool_field("m_PDFBackFPPropertyPopups")
    m_PDFMetadata = _bool_field("m_PDFMetadata")
    m_PDFSingle = _bool_field("m_PDFSingle")
    m_PDFBackgroundColor = _color_field("m_PDFBackgroundColor")

    def __init__(self):
        self._m_PDFFrontFPPropertyPopups = True
        self._m_PDFBackFPPropertyPopups = True
        self._m_PDFMetadata = True
        self._m_PDFSingle = False
        self._m_PDFBackgroundColor = COLOR4D(*COLOR4D_UNSPECIFIED)
        self._use_gerber_protel_extensions = False
        self._gerber_disable_apert_macros = False
        self._use_gerber_x2_format = True
        self._include_gerber_netlist_info = True
        self._create_gerber_job_file = True
        self._gerber_precision = GERBER_DEFAULT_PRECISION
        self._dashed_line_dash_ratio = 12.0
        self._dashed_line_gap_ratio = 3.0
        self._svg_precision = SVG_PRECISION_DEFAULT
        self._svg_fit_page_to_board = False
        self._plot_drawing_sheet = False
        self._dxf_plot_mode = C.FILLED
        self._dxf_polygon_mode = True
        self._dxf_units = C.DXF_UNITS_INCH
        self._use_aux_origin = False
        self._negative = False
        self._a4_output = False
        self._plot_reference = True
        self._plot_value = True
        self._plot_fp_text = True
        self._sketch_pads_on_fab_layers = False
        self._hide_dnp_fps_on_fab_layers = False
        self._sketch_dnp_fps_on_fab_layers = True
        self._crossout_dnp_fps_on_fab_layers = True
        self._plot_pad_numbers = False
        self._subtract_mask_from_silk = False
        self._format = C.PLOT_FORMAT_GERBER
        self._mirror = False
        self._drill_marks = C.DRILL_MARKS_SMALL_DRILL_SHAPE
        self._auto_scale = False
        self._scale = 1.0
        self._scale_selection = 1
        self._fine_scale_adjust_x = 1.0
        self._fine_scale_adjust_y = 1.0
        self._width_adjust = 0
        self._text_mode = C.PLOT_TEXT_MODE_DEFAULT
        self._output_directory = ""
        self._layer_selection = {C.F_SilkS, C.B_SilkS, C.F_Mask, C.B_Mask, C.F_Paste, C.B_Paste, C.Edge_Cuts} | set(LSET.AllCuMask()._layers)
        self._plot_on_all_layers_sequence = LSEQ()
        self._skip_npth_pads = False
        self._sketch_pad_line_width = 100000
        self._black_and_white = True
        self._dxf_export_as_multi_layered_file = False
        self._plot_via_on_mask_layer = None
        self._layers_to_export = []
        self._layer = 0

    def ColorSettings(self):
        return SwigPyObject("COLOR_SETTINGS *")

    def SetColorSettings(self, aSettings):
        if aSettings is not None and not isinstance(aSettings, SwigPyObject):
            raise TypeError("in method 'PCB_PLOT_PARAMS_SetColorSettings', argument 2 of type 'COLOR_SETTINGS *'")

    def Parse(self, aParser):
        raise TypeError("in method 'PCB_PLOT_PARAMS_Parse', argument 2 of type 'PCB_PLOT_PARAMS_PARSER *'")

    def Format(self, aFormatter):
        from ._formatter import OUTPUTFORMATTER

        if not isinstance(aFormatter, OUTPUTFORMATTER):
            raise TypeError("in method 'PCB_PLOT_PARAMS_Format', argument 2 of type 'OUTPUTFORMATTER *'")

        def emit(text):
            aFormatter.Print(text.replace("%", "%%"))

        def flag(name, value):
            emit(f"({name} {'yes' if value else 'no'})")

        emit("(pcbplotparams")
        emit(f"(layerselection 0x{LSET._from(self._layer_selection).FmtHex()})")
        emit(f"(plot_on_all_layers_selection 0x{LSET._from(self._plot_on_all_layers_sequence).FmtHex()})")
        flag("disableapertmacros", self._gerber_disable_apert_macros)
        flag("usegerberextensions", self._use_gerber_protel_extensions)
        flag("usegerberattributes", self._use_gerber_x2_format)
        flag("usegerberadvancedattributes", self._include_gerber_netlist_info)
        flag("creategerberjobfile", self._create_gerber_job_file)
        if self._gerber_precision != GERBER_DEFAULT_PRECISION:
            emit(f"(gerberprecision {self._gerber_precision})")
        emit(f"(dashed_line_dash_ratio {format_double_2_str(self._dashed_line_dash_ratio)})")
        emit(f"(dashed_line_gap_ratio {format_double_2_str(self._dashed_line_gap_ratio)})")
        emit(f"(svgprecision {self._svg_precision})")
        flag("plotframeref", self._plot_drawing_sheet)
        emit(f"(mode {2 if self._dxf_plot_mode == C.SKETCH else 1})")
        flag("useauxorigin", self._use_aux_origin)
        flag("pdf_front_fp_property_popups", self._m_PDFFrontFPPropertyPopups)
        flag("pdf_back_fp_property_popups", self._m_PDFBackFPPropertyPopups)
        flag("pdf_metadata", self._m_PDFMetadata)
        flag("pdf_single_document", self._m_PDFSingle)
        flag("dxfpolygonmode", self._dxf_polygon_mode)
        flag("dxfimperialunits", self._dxf_units == C.DXF_UNITS_INCH)
        flag("dxfusepcbnewfont", self._text_mode != C.PLOT_TEXT_MODE_NATIVE)
        flag("psnegative", self._negative)
        flag("psa4output", self._a4_output)
        flag("plot_black_and_white", self._black_and_white)
        flag("sketchpadsonfab", self._sketch_pads_on_fab_layers)
        flag("plotpadnumbers", self._plot_pad_numbers)
        flag("hidednponfab", self._hide_dnp_fps_on_fab_layers)
        flag("sketchdnponfab", self._sketch_dnp_fps_on_fab_layers)
        flag("crossoutdnponfab", self._crossout_dnp_fps_on_fab_layers)
        flag("subtractmaskfromsilk", self._subtract_mask_from_silk)
        emit(f"(outputformat {int(self._format)})")
        flag("mirror", self._mirror)
        emit(f"(drillshape {int(self._drill_marks)})")
        emit(f"(scaleselection {self._scale_selection})")
        emit(f"(outputdirectory {aFormatter.Quotew(self._output_directory)})")
        emit(")")

    @classmethod
    def _from_board_file(cls, path):
        parameters = cls()
        try:
            with open(path, encoding="utf-8") as handle:
                text = handle.read()
        except OSError:
            return parameters
        version_match = re.search(r"\(version\s+(\d+)\)", text[:2000])
        version = int(version_match.group(1)) if version_match else 0
        marker = text.find("(pcbplotparams")
        if marker < 0:
            return parameters
        parameters._parse(parse_tree(tokenize(text, marker)), version)
        return parameters

    def _parse(self, tree, board_file_version):
        for entry in tree[1:]:
            if not isinstance(entry, list) or not entry:
                continue
            name, values = entry[0], entry[1:]
            first = values[0] if values else ""
            if name == "layerselection":
                if re.fullmatch(r"[+-]?\d+", first):
                    self._layer_selection = {C.F_SilkS, C.B_SilkS} | set(LSET.AllCuMask()._layers)
                elif first.startswith("0x"):
                    self._layer_selection = layers_from_hex(first, board_file_version)
                else:
                    raise ValueError("Expecting integer or hex layerSelection")
            elif name == "plot_on_all_layers_selection":
                if not first.startswith("0x"):
                    raise ValueError("Expecting hex plot_on_all_layers_selection")
                self._plot_on_all_layers_sequence = seq_stackup_for_plotting(layers_from_hex(first, board_file_version))
            elif name in BOOLEAN_TOKENS:
                setattr(self, BOOLEAN_TOKENS[name], parse_bool(first))
            elif name in IGNORED_BOOLEAN_TOKENS:
                parse_bool(first)
            elif name == "gerberprecision":
                self._gerber_precision = parse_int(first, GERBER_DEFAULT_PRECISION - 1, GERBER_DEFAULT_PRECISION)
            elif name == "dashed_line_dash_ratio":
                self._dashed_line_dash_ratio = float(first)
            elif name == "dashed_line_gap_ratio":
                self._dashed_line_gap_ratio = float(first)
            elif name == "svgprecision":
                self._svg_precision = parse_int(first, SVG_PRECISION_MIN, SVG_PRECISION_MAX)
            elif name == "excludeedgelayer":
                if not parse_bool(first):
                    self._plot_on_all_layers_sequence.append(C.Edge_Cuts)
            elif name in IGNORED_INTEGER_TOKENS:
                parse_int(first, -(2**31), 2**31 - 1)
            elif name == "dxfimperialunits":
                self._dxf_units = C.DXF_UNITS_INCH if parse_bool(first) else C.DXF_UNITS_MM
            elif name == "dxfusepcbnewfont":
                self._text_mode = C.PLOT_TEXT_MODE_DEFAULT if parse_bool(first) else C.PLOT_TEXT_MODE_NATIVE
            elif name == "outputformat":
                self._format = parse_int(first, C.PLOT_FORMAT_FIRST_FORMAT, C.PLOT_FORMAT_LAST_FORMAT)
            elif name == "drillshape":
                self._drill_marks = parse_int(first, 0, 2)
            elif name == "scaleselection":
                self._scale_selection = parse_int(first, 0, 4)
            elif name == "outputdirectory":
                self._output_directory = first

    def GetTextMode(self):
        return self._text_mode

    def SetTextMode(self, value):
        self._text_mode = _swig_int(value, "PCB_PLOT_PARAMS_SetTextMode", 2, "PLOT_TEXT_MODE")

    def GetDXFPlotMode(self):
        return self._dxf_plot_mode

    def SetDXFPlotMode(self, value):
        self._dxf_plot_mode = _swig_int(value, "PCB_PLOT_PARAMS_SetDXFPlotMode", 2, "DXF_OUTLINE_MODE")

    def GetDXFPlotUnits(self):
        return self._dxf_units

    def SetDXFPlotUnits(self, value):
        self._dxf_units = _swig_int(value, "PCB_PLOT_PARAMS_SetDXFPlotUnits", 2, "DXF_UNITS")

    def GetDrillMarksType(self):
        return self._drill_marks

    def SetDrillMarksType(self, value):
        self._drill_marks = _swig_int(value, "PCB_PLOT_PARAMS_SetDrillMarksType", 2, "DRILL_MARKS")

    def GetFormat(self):
        return self._format

    def SetFormat(self, value):
        self._format = _swig_int(value, "PCB_PLOT_PARAMS_SetFormat", 2, "PLOT_FORMAT")

    def GetLayer(self):
        return self._layer

    def SetLayer(self, layer):
        self._layer = _swig_int(layer, "PCB_PLOT_PARAMS_SetLayer", 2, "PCB_LAYER_ID")

    def GetScaleSelection(self):
        return self._scale_selection

    def SetScaleSelection(self, value):
        self._scale_selection = _swig_int(value, "PCB_PLOT_PARAMS_SetScaleSelection")

    def GetWidthAdjust(self):
        return self._width_adjust

    def SetWidthAdjust(self, value):
        self._width_adjust = _swig_int(value, "PCB_PLOT_PARAMS_SetWidthAdjust")

    def GetSketchPadLineWidth(self):
        return self._sketch_pad_line_width

    def SetSketchPadLineWidth(self, value):
        self._sketch_pad_line_width = _swig_int(value, "PCB_PLOT_PARAMS_SetSketchPadLineWidth")

    def GetGerberPrecision(self):
        return self._gerber_precision

    def SetGerberPrecision(self, precision):
        self._gerber_precision = GERBER_DEFAULT_PRECISION - 1 if precision == GERBER_DEFAULT_PRECISION - 1 else GERBER_DEFAULT_PRECISION

    def GetSvgPrecision(self):
        return self._svg_precision

    def SetSvgPrecision(self, precision):
        self._svg_precision = clamp(_swig_int(precision, "PCB_PLOT_PARAMS_SetSvgPrecision", 2, "unsigned int"), SVG_PRECISION_MIN, SVG_PRECISION_MAX)

    def GetOutputDirectory(self):
        return self._output_directory

    def SetOutputDirectory(self, directory):
        self._output_directory = str(directory)

    def GetLayerSelection(self):
        return LSET._from(self._layer_selection)

    def SetLayerSelection(self, selection):
        self._layer_selection = set(selection._layers)

    def GetPlotOnAllLayersSequence(self):
        return LSEQ(self._plot_on_all_layers_sequence)

    def SetPlotOnAllLayersSequence(self, sequence):
        self._plot_on_all_layers_sequence = LSEQ(sequence)

    def GetLayersToExport(self):
        return list(self._layers_to_export)

    def SetLayersToExport(self, value):
        self._layers_to_export = list(value)

    def GetPDFBackgroundColor(self):
        return self.m_PDFBackgroundColor

    def SetPDFBackgroundColor(self, color):
        self.m_PDFBackgroundColor = color

    def GetLegacyPlotViaOnMaskLayer(self):
        return self._plot_via_on_mask_layer

    def IsSameAs(self, other):
        return self._same_as(other)

    def _same_as(self, other):
        if self._layer_selection != other._layer_selection:
            return False
        if list(self._plot_on_all_layers_sequence) != list(other._plot_on_all_layers_sequence):
            return False
        pairs = [
            (self._dashed_line_dash_ratio, other._dashed_line_dash_ratio),
            (self._dashed_line_gap_ratio, other._dashed_line_gap_ratio),
            (self._plot_drawing_sheet, other._plot_drawing_sheet),
            (self._svg_precision, other._svg_precision),
            (self._plot_reference, other._plot_reference),
            (self._plot_value, other._plot_value),
            (self._plot_fp_text, other._plot_fp_text),
            (self._sketch_pads_on_fab_layers, other._sketch_pads_on_fab_layers),
            (self._plot_pad_numbers, other._plot_pad_numbers),
            (self._hide_dnp_fps_on_fab_layers, other._hide_dnp_fps_on_fab_layers),
            (self._sketch_dnp_fps_on_fab_layers, other._sketch_dnp_fps_on_fab_layers),
            (self._crossout_dnp_fps_on_fab_layers, other._crossout_dnp_fps_on_fab_layers),
            (self._subtract_mask_from_silk, other._subtract_mask_from_silk),
            (self._format, other._format),
            (self._text_mode, other._text_mode),
            (self._black_and_white, other._black_and_white),
            (self._output_directory, other._output_directory),
        ]
        if any(left != right for left, right in pairs):
            return False
        gerber = self._format == C.PLOT_FORMAT_GERBER
        if gerber and any(
            getattr(self, name) != getattr(other, name)
            for name in (
                "_use_gerber_protel_extensions",
                "_gerber_disable_apert_macros",
                "_use_gerber_x2_format",
                "_include_gerber_netlist_info",
                "_create_gerber_job_file",
                "_gerber_precision",
            )
        ):
            return False
        if self._format == C.PLOT_FORMAT_DXF and any(
            getattr(self, name) != getattr(other, name) for name in ("_dxf_plot_mode", "_dxf_polygon_mode", "_dxf_units", "_dxf_export_as_multi_layered_file")
        ):
            return False
        if self._format != C.PLOT_FORMAT_POST and self._use_aux_origin != other._use_aux_origin:
            return False
        if self._format in (C.PLOT_FORMAT_POST, C.PLOT_FORMAT_SVG, C.PLOT_FORMAT_PDF) and (
            self._negative != other._negative or self._mirror != other._mirror
        ):
            return False
        if self._format == C.PLOT_FORMAT_PDF and any(
            getattr(self, name) != getattr(other, name) for name in ("m_PDFFrontFPPropertyPopups", "m_PDFBackFPPropertyPopups", "m_PDFMetadata")
        ):
            return False
        if not gerber and any(
            getattr(self, name) != getattr(other, name) for name in ("_drill_marks", "_scale_selection", "_auto_scale", "_scale")
        ):
            return False
        if self._format == C.PLOT_FORMAT_POST and any(
            getattr(self, name) != getattr(other, name) for name in ("_a4_output", "_fine_scale_adjust_x", "_fine_scale_adjust_y", "_width_adjust")
        ):
            return False
        return True


def _boolean_accessor(attribute, getter, setter):
    def get(self):
        return getattr(self, attribute)

    def set_value(self, value):
        setattr(self, attribute, bool(value))

    get.__name__, set_value.__name__ = getter, setter
    setattr(PCB_PLOT_PARAMS, getter, get)
    setattr(PCB_PLOT_PARAMS, setter, set_value)


def _float_accessor(attribute, getter, setter):
    def get(self):
        return getattr(self, attribute)

    def set_value(self, value):
        setattr(self, attribute, float(value))

    get.__name__, set_value.__name__ = getter, setter
    setattr(PCB_PLOT_PARAMS, getter, get)
    setattr(PCB_PLOT_PARAMS, setter, set_value)


for _attribute, _suffix in (
    ("_a4_output", "A4Output"),
    ("_auto_scale", "AutoScale"),
    ("_black_and_white", "BlackAndWhite"),
    ("_create_gerber_job_file", "CreateGerberJobFile"),
    ("_crossout_dnp_fps_on_fab_layers", "CrossoutDNPFPsOnFabLayers"),
    ("_dxf_export_as_multi_layered_file", "DXFMultiLayeredExportOption"),
    ("_dxf_polygon_mode", "DXFPlotPolygonMode"),
    ("_gerber_disable_apert_macros", "DisableGerberMacros"),
    ("_hide_dnp_fps_on_fab_layers", "HideDNPFPsOnFabLayers"),
    ("_include_gerber_netlist_info", "IncludeGerberNetlistInfo"),
    ("_mirror", "Mirror"),
    ("_negative", "Negative"),
    ("_plot_fp_text", "PlotFPText"),
    ("_plot_drawing_sheet", "PlotFrameRef"),
    ("_plot_pad_numbers", "PlotPadNumbers"),
    ("_plot_reference", "PlotReference"),
    ("_plot_value", "PlotValue"),
    ("_sketch_dnp_fps_on_fab_layers", "SketchDNPFPsOnFabLayers"),
    ("_sketch_pads_on_fab_layers", "SketchPadsOnFabLayers"),
    ("_skip_npth_pads", "SkipPlotNPTH_Pads"),
    ("_subtract_mask_from_silk", "SubtractMaskFromSilk"),
    ("_svg_fit_page_to_board", "SvgFitPagetoBoard"),
    ("_use_aux_origin", "UseAuxOrigin"),
    ("_use_gerber_protel_extensions", "UseGerberProtelExtensions"),
    ("_use_gerber_x2_format", "UseGerberX2format"),
):
    _boolean_accessor(_attribute, "Get" + _suffix, "Set" + _suffix)

for _attribute, _suffix in (
    ("_dashed_line_dash_ratio", "DashedLineDashRatio"),
    ("_dashed_line_gap_ratio", "DashedLineGapRatio"),
    ("_fine_scale_adjust_x", "FineScaleAdjustX"),
    ("_fine_scale_adjust_y", "FineScaleAdjustY"),
    ("_scale", "Scale"),
):
    _float_accessor(_attribute, "Get" + _suffix, "Set" + _suffix)

PCB_PLOT_PARAMS.SetSvgFitPageToBoard = PCB_PLOT_PARAMS.SetSvgFitPagetoBoard
del PCB_PLOT_PARAMS.SetSvgFitPagetoBoard
PCB_PLOT_PARAMS.SetUseGerberAttributes = PCB_PLOT_PARAMS.SetUseGerberX2format
