import math
import re

from ._geometry import KiROUND
from ._structs import SwigPyObject, _int, _Struct
from ._swig import _swig_int

COLOR_REFS = (
    (0, 0, 0, 0),
    (72, 72, 72, 1),
    (132, 132, 132, 2),
    (194, 194, 194, 3),
    (255, 255, 255, 4),
    (194, 255, 255, 5),
    (191, 229, 255, 30),
    (72, 0, 0, 6),
    (0, 72, 0, 7),
    (72, 72, 0, 8),
    (0, 0, 72, 9),
    (72, 0, 72, 10),
    (0, 72, 72, 11),
    (0, 77, 128, 31),
    (132, 0, 0, 12),
    (0, 132, 0, 13),
    (132, 132, 0, 14),
    (0, 0, 132, 15),
    (132, 0, 132, 16),
    (0, 132, 132, 17),
    (0, 102, 204, 32),
    (194, 0, 0, 18),
    (0, 194, 0, 19),
    (194, 194, 0, 20),
    (0, 0, 194, 21),
    (194, 0, 194, 22),
    (0, 194, 194, 23),
    (0, 133, 221, 33),
    (255, 0, 0, 24),
    (0, 255, 0, 25),
    (255, 255, 0, 26),
    (0, 0, 255, 27),
    (255, 0, 255, 28),
    (0, 255, 255, 29),
    (0, 153, 255, 34),
)

_RGB_FUNCTION = re.compile(r"^\s*(rgba?)\s*\(([^)]*)\)\s*$", re.IGNORECASE)


def _channel(value):
    return int(value * 255 + 0.5) & 0xFF


def _parse_wx_colour(text):
    match = _RGB_FUNCTION.match(text)
    if match:
        parts = [part.strip() for part in match.group(2).split(",")]
        want = 4 if match.group(1).lower() == "rgba" else 3
        if len(parts) != want:
            return None
        try:
            channels = [int(part) for part in parts[:3]]
            alpha = float(parts[3]) if want == 4 else 1.0
        except ValueError:
            return None
        channels = [max(0, min(255, channel)) for channel in channels]
        alpha = max(0.0, min(1.0, alpha))
        return channels[0], channels[1], channels[2], int(alpha * 255 + 0.5)
    if text.startswith("#") and len(text) in (7, 9):
        try:
            value = int(text[1:], 16)
        except ValueError:
            return None
        if len(text) == 9:
            return (value >> 24) & 0xFF, (value >> 16) & 0xFF, (value >> 8) & 0xFF, value & 0xFF
        return (value >> 16) & 0xFF, (value >> 8) & 0xFF, value & 0xFF, 255
    return None


def _channel_property(name):
    slot = "_" + name

    def getter(self):
        return self.__dict__[slot]

    def setter(self, value):
        if not isinstance(value, (int, float)):
            raise TypeError(f"in method 'COLOR4D_{name}_set', argument 2 of type 'double'")
        self.__dict__[slot] = float(value)

    return property(getter, setter)


LEGACY_COLORS = [(0, 0, 0), (72, 72, 72), (132, 132, 132), (194, 194, 194), (255, 255, 255), (255, 255, 194), (0, 0, 72), (0, 72, 0), (0, 72, 72), (72, 0, 0), (72, 0, 72), (72, 72, 0), (0, 0, 132), (0, 132, 0), (0, 132, 132), (132, 0, 0), (132, 0, 132), (132, 132, 0), (0, 0, 194), (0, 194, 0), (0, 194, 194), (194, 0, 0), (194, 0, 194), (194, 194, 0), (0, 0, 255), (0, 255, 0), (0, 255, 255), (255, 0, 0), (255, 0, 255), (255, 255, 0), (255, 229, 191), (128, 77, 0), (204, 102, 0), (221, 133, 0), (255, 153, 0)]


class COLOR4D:
    r = _channel_property("r")
    g = _channel_property("g")
    b = _channel_property("b")
    a = _channel_property("a")

    @property
    def m_text(self):
        return SwigPyObject("std::shared_ptr< wxString > *")

    @m_text.setter
    def m_text(self, value):
        raise TypeError("in method 'COLOR4D_m_text_set', argument 2 of type 'std::shared_ptr< wxString > *'")

    def __init__(self, *arguments):
        self.r, self.g, self.b, self.a = 0.0, 0.0, 0.0, 1.0
        self._label = None
        if len(arguments) == 4:
            self.r, self.g, self.b, self.a = (float(value) for value in arguments)
        elif len(arguments) == 1 and isinstance(arguments[0], str):
            if not self.SetFromHexString(arguments[0]) and not self.SetFromWxString(arguments[0]):
                self._label = arguments[0]
        elif len(arguments) == 1 and isinstance(arguments[0], int):
            if 0 <= arguments[0] < len(LEGACY_COLORS):
                red, green, blue = LEGACY_COLORS[arguments[0]]
                self.r, self.g, self.b, self.a = red / 255.0, green / 255.0, blue / 255.0, 1.0
            else:
                self.r, self.g, self.b, self.a = 0.0, 0.0, 0.0, 0.0
        elif len(arguments) != 0:
            raise TypeError("Wrong number or type of arguments for overloaded function 'new_COLOR4D'.")

    def SetFromWxString(self, text):
        parsed = _parse_wx_colour(text)
        if parsed is None:
            return False
        self.r, self.g, self.b, self.a = (channel / 255.0 for channel in parsed)
        self._label = None
        return True

    def SetFromHexString(self, text):
        text = text.strip(" \t\r\n")
        if len(text) < 7 or not text.startswith("#"):
            return False
        match = re.match(r"[0-9a-fA-F]+", text[1:])
        if match is None:
            return False
        value = int(match.group(0), 16) & 0xFFFFFFFFFFFFFFFF
        if len(text) >= 9:
            self.r = ((value >> 24) & 0xFF) / 255.0
            self.g = ((value >> 16) & 0xFF) / 255.0
            self.b = ((value >> 8) & 0xFF) / 255.0
            self.a = (value & 0xFF) / 255.0
        else:
            self.r = ((value >> 16) & 0xFF) / 255.0
            self.g = ((value >> 8) & 0xFF) / 255.0
            self.b = (value & 0xFF) / 255.0
            self.a = 1.0
        self._label = None
        return True

    def ToHexString(self):
        return "#%02X%02X%02X%02X" % tuple(KiROUND(channel * 255.0) & 0xFFFFFFFF for channel in (self.r, self.g, self.b, self.a))

    def ToCSSString(self):
        red, green, blue, alpha = (_channel(self.r), _channel(self.g), _channel(self.b), _channel(self.a))
        if alpha == 255:
            return "rgb(%d, %d, %d)" % (red, green, blue)
        return "rgba(%d, %d, %d, %.3f)" % (red, green, blue, alpha / 255.0)

    def ToColour(self):
        raise NotImplementedError("wxColour is not provided")

    def FromCSSRGBA(self, red, green, blue, alpha=1.0):
        red, green, blue = (_swig_int(value, "COLOR4D_FromCSSRGBA", position) for position, value in enumerate((red, green, blue), 2))
        self.r = max(0, min(255, red)) / 255.0
        self.g = max(0, min(255, green)) / 255.0
        self.b = max(0, min(255, blue)) / 255.0
        self.a = max(0.0, min(1.0, float(alpha)))
        self._label = None
        return self

    def LegacyMix(self, other):
        return COLOR4D(
            ((int(255.0 * self.r) & 0xFFFFFFFF) | (int(255.0 * other.r) & 0xFFFFFFFF)) / 255.0,
            ((int(255.0 * self.g) & 0xFFFFFFFF) | (int(255.0 * other.g) & 0xFFFFFFFF)) / 255.0,
            ((int(255.0 * self.b) & 0xFFFFFFFF) | (int(255.0 * other.b) & 0xFFFFFFFF)) / 255.0,
            (other.a + self.a) / 2,
        )

    def FromHSL(self, hue, saturation, lightness):
        p = (1.0 - abs(2.0 * lightness - 1.0)) * saturation
        scaled_hue = hue / 60.0
        q = p * (1.0 - abs(math.fmod(scaled_hue, 2.0) - 1.0))
        self.r = self.g = self.b = lightness - p / 2.0
        if scaled_hue < 1.0:
            self.r += p
            self.g += q
        elif scaled_hue < 2.0:
            self.r += q
            self.g += p
        elif scaled_hue < 3.0:
            self.g += p
            self.b += q
        elif scaled_hue < 4.0:
            self.g += q
            self.b += p
        elif scaled_hue < 5.0:
            self.r += q
            self.b += p
        else:
            self.r += p
            self.b += q
        self._label = None

    def FromHSV(self, hue, saturation, value):
        if saturation <= 0.0:
            self.r = self.g = self.b = value
            return
        hh = hue
        while hh >= 360.0:
            hh -= 360.0
        hh /= 60.0
        i = int(hh)
        ff = hh - i
        p = value * (1.0 - saturation)
        q = value * (1.0 - (saturation * ff))
        t = value * (1.0 - (saturation * (1.0 - ff)))
        if i == 0:
            self.r, self.g, self.b = value, t, p
        elif i == 1:
            self.r, self.g, self.b = q, value, p
        elif i == 2:
            self.r, self.g, self.b = p, value, t
        elif i == 3:
            self.r, self.g, self.b = p, q, value
        elif i == 4:
            self.r, self.g, self.b = t, p, value
        else:
            self.r, self.g, self.b = value, p, q
        self._label = None

    def ToHSL(self, *outputs):
        raise TypeError("in method 'COLOR4D_ToHSL', argument 2 of type 'double &'")

    def ToHSV(self, *outputs):
        raise TypeError("in method 'COLOR4D_ToHSV', argument 2 of type 'double &'")

    def _hsl(self):
        low = min(self.r, min(self.g, self.b))
        high = max(self.r, max(self.g, self.b))
        diff = high - low
        lightness = (high + low) / 2.0
        saturation = 0.0 if lightness >= 1.0 else diff / (1.0 - abs(2.0 * lightness - 1.0))
        if diff <= 0.0:
            hue = 0.0
        elif high == self.r:
            hue = (self.g - self.b) / diff
        elif high == self.g:
            hue = (self.b - self.r) / diff + 2.0
        else:
            hue = (self.r - self.g) / diff + 4.0
        hue = hue * 60.0 if hue > 0.0 else hue * 60.0 + 360.0
        while hue < 0.0:
            hue += 360.0
        return hue, saturation, lightness

    def _hsv_hue(self):
        low = self.r if self.r < self.g else self.g
        low = low if low < self.b else self.b
        high = self.r if self.r > self.g else self.g
        high = high if high > self.b else self.b
        delta = high - low
        if not high > 0.0 or delta == 0.0:
            return 0.0
        if self.r >= high:
            hue = (self.g - self.b) / delta
        elif self.g >= high:
            hue = 2.0 + (self.b - self.r) / delta
        else:
            hue = 4.0 + (self.r - self.g) / delta
        hue *= 60.0
        if hue < 0.0:
            hue += 360.0
        return hue

    def Saturate(self, factor):
        if self.r == self.g and self.r == self.b:
            return self
        self.FromHSV(self._hsv_hue(), factor, 1.0)
        return self

    def Desaturate(self):
        if self.r == self.g and self.r == self.b:
            return self
        hue, _, lightness = self._hsl()
        self.FromHSL(hue, 0.0, lightness)
        return self

    def Brighten(self, factor):
        self.r = self.r * (1.0 - factor) + factor
        self.g = self.g * (1.0 - factor) + factor
        self.b = self.b * (1.0 - factor) + factor
        return self

    def Darken(self, factor):
        self.r = self.r * (1.0 - factor)
        self.g = self.g * (1.0 - factor)
        self.b = self.b * (1.0 - factor)
        return self

    def Invert(self):
        self.r = 1.0 - self.r
        self.g = 1.0 - self.g
        self.b = 1.0 - self.b
        return self

    def Brightened(self, factor):
        return COLOR4D(self.r * (1.0 - factor) + factor, self.g * (1.0 - factor) + factor, self.b * (1.0 - factor) + factor, self.a)

    def Darkened(self, factor):
        return COLOR4D(self.r * (1.0 - factor), self.g * (1.0 - factor), self.b * (1.0 - factor), self.a)

    def Mix(self, other, factor):
        return COLOR4D(other.r * (1.0 - factor) + self.r * factor, other.g * (1.0 - factor) + self.g * factor, other.b * (1.0 - factor) + self.b * factor, self.a)

    def WithAlpha(self, alpha):
        return COLOR4D(self.r, self.g, self.b, alpha)

    def Inverted(self):
        return COLOR4D(1.0 - self.r, 1.0 - self.g, 1.0 - self.b, self.a)

    def GetBrightness(self):
        return self.r * 0.299 + self.g * 0.587 + self.b * 0.117

    def Distance(self, other):
        return (self.r - other.r) * (self.r - other.r) + (self.g - other.g) * (self.g - other.g) + (self.b - other.b) * (self.b - other.b)

    def Compare(self, other):
        if self._label or other._label:
            return -1 if (self._label or "") < (other._label or "") else 1
        for mine, theirs in ((self.r, other.r), (self.g, other.g), (self.b, other.b), (self.a, other.a)):
            if mine != theirs:
                return -1 if mine < theirs else 1
        return 0

    def RelativeLuminance(self):
        def linear(value):
            return value / 12.92 if value <= 0.04045 else math.pow((value + 0.055) / 1.055, 2.4)

        return 0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)

    @staticmethod
    def ContrastRatio(left, right):
        left_luminance = left.RelativeLuminance()
        right_luminance = right.RelativeLuminance()
        if left_luminance > right_luminance:
            return (left_luminance + 0.05) / (right_luminance + 0.05)
        return (right_luminance + 0.05) / (left_luminance + 0.05)

    @staticmethod
    def FindNearestLegacyColor(red, green, blue):
        candidate = 0
        nearest = 255 * 255 * 3 + 1
        for trying, (cb, cg, cr, _) in enumerate(COLOR_REFS):
            distance = (red - cr) * (red - cr) + (green - cg) * (green - cg) + (blue - cb) * (blue - cb)
            if distance < nearest and cr >= red and cg >= green and cb >= blue:
                nearest = distance
                candidate = trying
        return candidate


COLOR4D.UNSPECIFIED = COLOR4D(0, 0, 0, 0)
COLOR4D.WHITE = COLOR4D(1, 1, 1, 1)
COLOR4D.BLACK = COLOR4D(0, 0, 0, 1)
COLOR4D.CLEAR = COLOR4D(1, 0, 1, 0)


def _unsigned_char(field):
    def convert(value):
        if not isinstance(value, int):
            raise TypeError(f"in method 'StructColors_{field}_set', argument 2 of type 'unsigned char'")
        if not 0 <= value <= 255:
            raise OverflowError(f"in method 'StructColors_{field}_set', argument 2 of type 'unsigned char'")
        return int(value)

    return convert


def _color_name(value):
    if value is None:
        raise TypeError("invalid null reference in method 'StructColors_m_ColorName_set', argument 2 of type 'std::string const &'")
    if not isinstance(value, str):
        raise TypeError("in method 'StructColors_m_ColorName_set', argument 2 of type 'std::string const &'")
    return value


class StructColors(_Struct):
    _converters = {
        "m_Blue": _unsigned_char("m_Blue"),
        "m_Green": _unsigned_char("m_Green"),
        "m_Red": _unsigned_char("m_Red"),
        "m_Numcolor": _int("StructColors", "m_Numcolor", "EDA_COLOR_T"),
        "m_ColorName": _color_name,
        "m_LightColor": _int("StructColors", "m_LightColor", "EDA_COLOR_T"),
    }

    def __init__(self):
        self.m_Blue = 0
        self.m_Green = 0
        self.m_Red = 0
        self.m_Numcolor = 0
        self.m_ColorName = ""
        self.m_LightColor = 0

    def __repr__(self):
        return f"<pcbnew.StructColors; proxy of <Swig Object of type 'StructColors *' at 0x{id(self):x}> >"


def colorRefs():
    entry = StructColors()
    entry.m_ColorName = "Black"
    entry.m_LightColor = 1
    return entry
