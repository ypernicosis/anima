import json
import os
import tempfile

from ._swig import _swig_int


def _json(value):
    if hasattr(value, "_outlines"):
        return [[[[point.x, point.y] for point in outline._points], [[[point.x, point.y] for point in hole._points] for hole in holes]] for outline, holes in value._outlines]
    if hasattr(value, "m_Halign") and hasattr(value, "m_StrokeWidth"):
        return [value.m_Angle.AsDegrees(), [value.m_Size.x, value.m_Size.y], value.m_Halign, value.m_Valign, value.m_StrokeWidth, value.m_Italic, value.m_Bold, value.m_Mirrored, value.m_Multiline]
    if hasattr(value, "GetOrigin") and hasattr(value, "GetSize"):
        return [value.GetX(), value.GetY(), value.GetWidth(), value.GetHeight()]
    if isinstance(value, (list, tuple)):
        return [_json(item) for item in value]
    if hasattr(value, "AsDegrees"):
        return value.AsDegrees()
    if hasattr(value, "r") and hasattr(value, "a"):
        return [value.r, value.g, value.b, value.a]
    if hasattr(value, "x") and hasattr(value, "y"):
        return [value.x, value.y]
    return value


def _pen(plume):
    return plume if isinstance(plume, str) else chr(plume)


_INTERNAL = object()


def _argument_error(method, argument, kind):
    return TypeError(f"in method 'PLOTTER_{method}', argument {argument} of type '{kind}'")


class PLOTTER:
    thisown = True
    DO_NOT_SET_LINE_WIDTH = -2
    USE_DEFAULT_LINE_WIDTH = -1
    MARKER_COUNT = 58

    def __init__(self, internal=None, controller=None):
        if internal is not _INTERNAL:
            raise AttributeError("No constructor defined - class is abstract")
        self._controller = controller
        self._layer = -1
        self._plotted_footprints = set()

    def _record(self, name, *args):
        self._controller._ops.append({"op": name, "args": [_json(arg) for arg in args]})

    def _run(self, ops, target=None):
        from ._plotter import _layer_names, _plot_arguments, _run_plot

        controller = self._controller
        arguments = _plot_arguments(controller._options, _layer_names([controller._layer]), controller._open_color, *controller._sheet)
        handle = tempfile.NamedTemporaryFile("w", suffix=".json", delete=False)
        with handle:
            json.dump(ops, handle)
        try:
            output = _run_plot(controller._board, arguments + ["--script", handle.name], target or controller._plot_file, must_write=False)
        finally:
            os.unlink(handle.name)
        return json.loads(output)

    def _query(self, name, *args):
        ops = self._controller._ops + [{"op": name, "args": [_json(arg) for arg in args]}]
        return self._run(ops)[-1]

    def StartPlot(self, page_number):
        self._record("StartPlot", page_number)
        return True

    def EndPlot(self):
        self._record("EndPlot")
        return True

    def SetNegative(self, negative):
        self._record("SetNegative", bool(negative))

    def SetColorMode(self, color_mode):
        self._record("SetColorMode", bool(color_mode))

    def GetColorMode(self):
        return self._query("GetColorMode")

    def SetPlotMirrored(self, mirror):
        self._record("SetPlotMirrored", bool(mirror))

    def GetPlotMirrored(self):
        return self._query("GetPlotMirrored")

    def SetCurrentLineWidth(self, width, data=None):
        self._record("SetCurrentLineWidth", width)

    def GetCurrentLineWidth(self):
        return self._query("GetCurrentLineWidth")

    def SetColor(self, color):
        self._record("SetColor", color)

    def SetDash(self, line_width, line_style):
        self._record("SetDash", _swig_int(line_width, "PLOTTER_SetDash"), _swig_int(line_style, "PLOTTER_SetDash", 3, "LINE_STYLE"))

    def SetCreator(self, creator):
        self._record("SetCreator", creator)

    def SetTitle(self, title):
        self._record("SetTitle", title)

    def SetAuthor(self, author):
        self._record("SetAuthor", author)

    def SetSubject(self, subject):
        self._record("SetSubject", subject)

    def GetPlotterType(self):
        return self._query("GetPlotterType")

    def GetIUsPerDecimil(self):
        return self._query("GetIUsPerDecimil")

    def GetPlotterArcLowDef(self):
        return self._query("GetPlotterArcLowDef")

    def GetPlotterArcHighDef(self):
        return self._query("GetPlotterArcHighDef")

    def GetPlotOffsetUserUnits(self):
        from ._geometry import VECTOR2I

        return VECTOR2I(*self._query("GetPlotOffsetUserUnits"))

    def SetLayerPolarity(self, positive):
        self._record("SetLayerPolarity", bool(positive))

    def Rect(self, p1, p2, fill, width, corner_radius=0):
        self._record("Rect", p1, p2, _swig_int(fill, "PLOTTER_Rect", 4, "FILL_T"), _swig_int(width, "PLOTTER_Rect", 5), _swig_int(corner_radius, "PLOTTER_Rect", 6))

    def Circle(self, pos, diametre, fill, width):
        self._record("Circle", pos, _swig_int(diametre, "PLOTTER_Circle", 3), _swig_int(fill, "PLOTTER_Circle", 4, "FILL_T"), _swig_int(width, "PLOTTER_Circle", 5))

    def Arc(self, *arguments):
        self._record("Arc3" if len(arguments) == 5 else "Arc", *arguments)

    def BezierCurve(self, start, control1, control2, end, tolerance, line_thickness):
        self._record("BezierCurve", start, control1, control2, end, tolerance, line_thickness)

    def PenTo(self, pos, plume):
        self._record("PenTo", pos, _pen(plume))

    def MoveTo(self, pos):
        self._record("MoveTo", pos)

    def LineTo(self, pos):
        self._record("LineTo", pos)

    def FinishTo(self, pos):
        self._record("FinishTo", pos)

    def PenFinish(self):
        self._record("PenFinish")

    def PlotPoly(self, corners, fill, width=0, data=None):
        if not (isinstance(fill, int) and isinstance(width, int)):
            raise TypeError("Wrong number or type of arguments for overloaded function 'PLOTTER_PlotPoly'.")
        self._record("PlotPoly", list(corners), _swig_int(fill, "PLOTTER_PlotPoly", 3, "FILL_T"), _swig_int(width, "PLOTTER_PlotPoly", 4))

    def ThickSegment(self, start, end, width, data=None):
        self._record("ThickSegment", start, end, width)

    def ThickArc(self, centre, start_angle, angle, radius, width, data=None):
        self._record("ThickArc", centre, start_angle, angle, radius, width)

    def ThickRect(self, p1, p2, width, data=None):
        self._record("ThickRect", p1, p2, width)

    def ThickCircle(self, pos, diametre, width, data=None):
        self._record("ThickCircle", pos, diametre, width)

    def FilledCircle(self, pos, diametre, data=None):
        self._record("FilledCircle", pos, diametre)

    def ThickOval(self, pos, size, orient, width, data=None):
        self._record("ThickOval", pos, size, orient, width)

    def FlashPadCircle(self, pos, diameter, data=None):
        self._record("FlashPadCircle", pos, diameter)

    def FlashPadOval(self, pos, size, orient, data=None):
        self._record("FlashPadOval", pos, size, orient)

    def FlashPadRect(self, pos, size, orient, data=None):
        self._record("FlashPadRect", pos, size, orient)

    def FlashPadRoundRect(self, pos, size, corner_radius, orient, data=None):
        self._record("FlashPadRoundRect", pos, size, corner_radius, orient)

    def FlashPadTrapez(self, pos, corners, orient, data=None):
        self._record("FlashPadTrapez", pos, list(corners), orient)

    def FlashRegularPolygon(self, pos, diameter, corner_count, orient, data=None):
        self._record("FlashRegularPolygon", pos, diameter, corner_count, orient)

    def Marker(self, position, diametre, shape_id):
        self._record("Marker", position, diametre, shape_id)

    def Text(self, pos, color, text, orient, size, h_justify, v_justify, pen_width, italic, bold, multiline, font=None, metrics=None, data=None):
        self._record("Text", pos, color, text, orient, size, _swig_int(h_justify, "PLOTTER_Text", 7, "GR_TEXT_H_ALIGN_T"), _swig_int(v_justify, "PLOTTER_Text", 8, "GR_TEXT_V_ALIGN_T"), _swig_int(pen_width, "PLOTTER_Text", 9), bool(italic), bool(bold), bool(multiline))

    def GetLayer(self):
        return self._layer

    def SetLayer(self, layer):
        if isinstance(layer, bool) or not isinstance(layer, int):
            raise _argument_error("SetLayer", 2, "PCB_LAYER_ID")
        self._layer = int(layer)

    def PageSettings(self):
        from ._structs import SwigPyObject

        return SwigPyObject("PAGE_INFO *")

    def RenderSettings(self):
        from ._structs import SwigPyObject

        return SwigPyObject("KIGFX::RENDER_SETTINGS *")

    def SetPageSettings(self, page_settings):
        raise _argument_error("SetPageSettings", 2, "PAGE_INFO const &")

    def SetRenderSettings(self, settings):
        raise _argument_error("SetRenderSettings", 2, "KIGFX::RENDER_SETTINGS *")

    def SetLayersToExport(self, layers):
        raise _argument_error("SetLayersToExport", 2, "std::vector< std::pair< PCB_LAYER_ID,wxString >,std::allocator< std::pair< PCB_LAYER_ID,wxString > > > const &")

    def PlotImage(self, image, position, scale_factor):
        raise _argument_error("PlotImage", 2, "wxImage const &")

    def AddLineToHeader(self, extra_string):
        self._record("AddLineToHeader", str(extra_string))

    def ClearHeaderLinesList(self):
        self._record("ClearHeaderLinesList")

    def Bookmark(self, box, name, group_name=""):
        self._record("Bookmark", box, str(name), str(group_name))

    def HyperlinkBox(self, box, destination_url):
        self._record("HyperlinkBox", box, str(destination_url))

    def HyperlinkMenu(self, box, destination_urls):
        raise _argument_error("HyperlinkMenu", 3, "std::vector< wxString,std::allocator< wxString > > const &")

    def MarkFootprintPlotted(self, footprint):
        self._plotted_footprints.add(footprint.m_Uuid.AsString())

    def WasFootprintPlotted(self, footprint):
        return footprint.m_Uuid.AsString() in self._plotted_footprints

    def ClearPlottedFootprints(self):
        self._plotted_footprints.clear()

    def StartBlock(self, data=None):
        self._record("StartBlock")

    def EndBlock(self, data=None):
        self._record("EndBlock")

    def SetTextMode(self, mode):
        self._record("SetTextMode", _swig_int(mode, "PLOTTER_SetTextMode", 2, "PLOT_TEXT_MODE"))

    def SetSvgCoordinatesFormat(self, precision):
        self._record("SetSvgCoordinatesFormat", _swig_int(precision, "PLOTTER_SetSvgCoordinatesFormat", 2, "unsigned int"))

    def SetGerberCoordinatesFormat(self, resolution, use_inches=False):
        self._record("SetGerberCoordinatesFormat", _swig_int(resolution, "PLOTTER_SetGerberCoordinatesFormat"), bool(use_inches))

    def SetViewport(self, offset, ius_per_decimil, scale, mirror):
        self._record("SetViewport", offset, float(ius_per_decimil), float(scale), bool(mirror))

    def OpenFile(self, full_filename):
        return True

    def ThickPoly(self, poly, width, data=None):
        self._record("ThickPoly", poly, width)

    def FlashPadCustom(self, pad_position, size, orientation, polygons, data=None):
        self._record("FlashPadCustom", pad_position, size, orientation, polygons)

    def PlotText(self, position, color, text, attributes, font=None, metrics=None, data=None):
        self._record("PlotText", position, color, str(text), attributes)
