import math
import re

from . import _constants as C
from ._geometry import EDA_ANGLE, VECTOR2I, _llround

GERB_IU_PER_MM = 1e5
PCB_IU_PER_MM = 1e6
PL_IU_PER_MM = 1e3
SCH_IU_PER_MM = 1e4

_INT_MIN = -(1 << 31)
_INT_MAX = (1 << 31) - 1


def _ki_round_int(value):
    return max(_INT_MIN, min(_INT_MAX, _llround(value)))


def _c_int(value):
    if value != value or value >= 2147483648.0 or value <= -2147483649.0:
        return _INT_MIN
    return int(value)


def _double_argument(value, method, position):
    if not isinstance(value, (int, float)):
        raise TypeError(f"in method '{method}', argument {position} of type 'double'")
    return float(value)


def _int_argument(value, method):
    if not isinstance(value, int):
        raise TypeError(f"in method '{method}', argument 2 of type 'int'")
    if not _INT_MIN <= value <= _INT_MAX:
        raise OverflowError(f"in method '{method}', argument 2 of type 'int'")
    return int(value)


class EDA_IU_SCALE:
    thisown = True

    def __init__(self, aIUPerMM):
        self._iu_per_mm = _double_argument(aIUPerMM, "new_EDA_IU_SCALE", 1)

    @property
    def IU_PER_MM(self):
        return self._iu_per_mm

    @property
    def IU_PER_MILS(self):
        return self._iu_per_mm * 0.0254

    @property
    def IU_PER_PS(self):
        return 1e6

    @property
    def IU_PER_PS_PER_MM(self):
        return 1e6

    @property
    def MM_PER_IU(self):
        return 1 / self._iu_per_mm if self._iu_per_mm else math.inf

    def IUTomm(self, iu):
        return _int_argument(iu, "EDA_IU_SCALE_IUTomm") / self.IU_PER_MM

    def mmToIU(self, mm):
        mm = _double_argument(mm, "EDA_IU_SCALE_mmToIU", 2)
        return _c_int(mm * self.IU_PER_MM - 0.5 if mm < 0 else mm * self.IU_PER_MM + 0.5)

    def MilsToIU(self, mils):
        x = _int_argument(mils, "EDA_IU_SCALE_MilsToIU") * self.IU_PER_MILS
        return _c_int(x - 0.5 if x < 0 else x + 0.5)

    def IUToMils(self, iu):
        mils = _int_argument(iu, "EDA_IU_SCALE_IUToMils") / self.IU_PER_MILS
        return _c_int(mils - 0.5 if mils < 0 else mils + 0.5)


gerbIUScale = EDA_IU_SCALE(GERB_IU_PER_MM)
pcbIUScale = EDA_IU_SCALE(PCB_IU_PER_MM)
drawSheetIUScale = EDA_IU_SCALE(PL_IU_PER_MM)
schIUScale = EDA_IU_SCALE(SCH_IU_PER_MM)
unityScale = EDA_IU_SCALE(1)


def _remove_trailing_zeros(text):
    length = len(text)
    remove_last = 0
    length -= 1
    while length > 0 and text[length] == "0":
        remove_last += 1
        length -= 1
    if length >= 0 and text[length] in ".,":
        remove_last += 1
    return text[: len(text) - remove_last] if remove_last else text


def IsImperialUnit(unit):
    return unit in (C.EDA_UNITS_INCH, C.EDA_UNITS_MILS)


def IsMetricUnit(unit):
    return unit in (C.EDA_UNITS_UM, C.EDA_UNITS_MM, C.EDA_UNITS_CM)


_UNIT_TEXT = {
    C.EDA_UNITS_UM: " µm",
    C.EDA_UNITS_MM: " mm",
    C.EDA_UNITS_CM: " cm",
    C.EDA_UNITS_DEGREES: "°",
    C.EDA_UNITS_MILS: " mils",
    C.EDA_UNITS_INCH: " in",
    C.EDA_UNITS_PERCENT: "%",
    C.EDA_UNITS_FS: " fs",
    C.EDA_UNITS_PS: " ps",
    C.EDA_UNITS_PS_PER_INCH: " ps/in",
    C.EDA_UNITS_PS_PER_CM: " ps/cm",
    C.EDA_UNITS_PS_PER_MM: " ps/mm",
    C.EDA_UNITS_UNSCALED: "",
}

_TYPE_TEXT = {
    C.EDA_DATA_TYPE_VOLUME: "³",
    C.EDA_DATA_TYPE_AREA: "²",
    C.EDA_DATA_TYPE_DISTANCE: "",
    C.EDA_DATA_TYPE_TIME: "",
    C.EDA_DATA_TYPE_LENGTH_DELAY: "",
}


def GetText(units, type=C.EDA_DATA_TYPE_DISTANCE):
    return _UNIT_TEXT.get(units, "") + _TYPE_TEXT.get(type, "")


def GetLabel(units, type=C.EDA_DATA_TYPE_DISTANCE):
    return GetText(units, type).lstrip(" \t\n\r")


def FormatAngle(angle):
    return format(angle.AsDegrees(), ".10g")


def GetScaleForInternalUnitType(iu_scale, data_type):
    if data_type == C.EDA_DATA_TYPE_TIME:
        return iu_scale.IU_PER_PS
    if data_type == C.EDA_DATA_TYPE_LENGTH_DELAY:
        return iu_scale.IU_PER_PS_PER_MM
    if data_type == C.EDA_DATA_TYPE_UNITLESS:
        return 1.0
    return iu_scale.IU_PER_MM


def FormatInternalUnits(iu_scale, value, data_type=C.EDA_DATA_TYPE_DISTANCE):
    if isinstance(value, VECTOR2I):
        return FormatInternalUnits(iu_scale, value.x) + " " + FormatInternalUnits(iu_scale, value.y)
    eng_units = float(value) / GetScaleForInternalUnitType(iu_scale, data_type)
    if eng_units != 0.0 and abs(eng_units) <= 0.0001:
        buf = format(eng_units, ".10f").rstrip("0")
        if buf.endswith("."):
            buf = buf[:-1]
        return buf
    return format(eng_units, ".10g")


def ToUserUnit(iu_scale, unit, value):
    value = float(value)
    mm = value / iu_scale.IU_PER_MM
    if unit == C.EDA_UNITS_UM:
        return mm * 1000
    if unit == C.EDA_UNITS_MM:
        return mm
    if unit == C.EDA_UNITS_CM:
        return mm / 10
    if unit == C.EDA_UNITS_MILS:
        return value / iu_scale.IU_PER_MILS
    if unit == C.EDA_UNITS_INCH:
        return value / iu_scale.IU_PER_MILS / 1000
    if unit == C.EDA_UNITS_DEGREES:
        return value
    if unit == C.EDA_UNITS_FS:
        return value / iu_scale.IU_PER_PS * 1000.0
    if unit == C.EDA_UNITS_PS:
        return value / iu_scale.IU_PER_PS
    if unit == C.EDA_UNITS_PS_PER_INCH:
        return value / iu_scale.IU_PER_PS_PER_MM * 25.4
    if unit == C.EDA_UNITS_PS_PER_CM:
        return value / iu_scale.IU_PER_PS_PER_MM * 10
    if unit == C.EDA_UNITS_PS_PER_MM:
        return value / iu_scale.IU_PER_PS_PER_MM
    return value


def FromUserUnit(iu_scale, unit, value):
    value = float(value)
    if unit == C.EDA_UNITS_UM:
        return value / 1000.0 * iu_scale.IU_PER_MM
    if unit == C.EDA_UNITS_MM:
        return value * iu_scale.IU_PER_MM
    if unit == C.EDA_UNITS_CM:
        return value * 10 * iu_scale.IU_PER_MM
    if unit == C.EDA_UNITS_MILS:
        return value * iu_scale.IU_PER_MILS
    if unit == C.EDA_UNITS_INCH:
        return value * iu_scale.IU_PER_MILS * 1000
    if unit == C.EDA_UNITS_FS:
        return value / 1000.0 * iu_scale.IU_PER_PS
    if unit == C.EDA_UNITS_PS:
        return value * iu_scale.IU_PER_PS
    if unit == C.EDA_UNITS_PS_PER_INCH:
        return value / 25.4 * iu_scale.IU_PER_PS_PER_MM
    if unit == C.EDA_UNITS_PS_PER_CM:
        return value / 10 * iu_scale.IU_PER_PS_PER_MM
    if unit == C.EDA_UNITS_PS_PER_MM:
        return value * iu_scale.IU_PER_PS_PER_MM
    return value


def _scaled(iu_scale, units, value, type):
    if type == C.EDA_DATA_TYPE_VOLUME:
        value = ToUserUnit(iu_scale, units, value)
    if type in (C.EDA_DATA_TYPE_VOLUME, C.EDA_DATA_TYPE_AREA):
        value = ToUserUnit(iu_scale, units, value)
    if type in (C.EDA_DATA_TYPE_VOLUME, C.EDA_DATA_TYPE_AREA, C.EDA_DATA_TYPE_DISTANCE, C.EDA_DATA_TYPE_TIME, C.EDA_DATA_TYPE_LENGTH_DELAY):
        value = ToUserUnit(iu_scale, units, value)
    return value


def _from_scaled(iu_scale, units, value, type):
    if type == C.EDA_DATA_TYPE_VOLUME:
        value = FromUserUnit(iu_scale, units, value)
    if type in (C.EDA_DATA_TYPE_VOLUME, C.EDA_DATA_TYPE_AREA):
        value = FromUserUnit(iu_scale, units, value)
    if type in (C.EDA_DATA_TYPE_VOLUME, C.EDA_DATA_TYPE_AREA, C.EDA_DATA_TYPE_DISTANCE, C.EDA_DATA_TYPE_TIME, C.EDA_DATA_TYPE_LENGTH_DELAY):
        value = FromUserUnit(iu_scale, units, value)
    return value


def StringFromValue(iu_scale, units, value, addUnitsText=False, type=C.EDA_DATA_TYPE_DISTANCE):
    is_eeschema = iu_scale.IU_PER_MM == SCH_IU_PER_MM
    value_to_print = _scaled(iu_scale, units, value, type)
    if units == C.EDA_UNITS_MILS:
        digits = 3 if is_eeschema else 5
    elif units == C.EDA_UNITS_INCH:
        digits = 6 if is_eeschema else 8
    elif units == C.EDA_UNITS_DEGREES or units == C.EDA_UNITS_PS_PER_INCH:
        digits = 4
    elif units in (C.EDA_UNITS_PS_PER_CM, C.EDA_UNITS_PS_PER_MM):
        digits = 3
    else:
        digits = 10
    text = _remove_trailing_zeros("%.*f" % (digits, value_to_print))
    if value_to_print != 0.0 and text in ("0", "-0"):
        text = _remove_trailing_zeros("%.10f" % value_to_print)
    if addUnitsText:
        text += GetText(units, type)
    return text


_MESSAGE_DIGITS = {
    C.EDA_UNITS_UM: (0, 1),
    C.EDA_UNITS_MM: (3, 4),
    C.EDA_UNITS_CM: (3, 5),
    C.EDA_UNITS_MILS: (0, 2),
    C.EDA_UNITS_INCH: (3, 4),
}

_MESSAGE_FIXED = {
    C.EDA_UNITS_DEGREES: 3,
    C.EDA_UNITS_UNSCALED: 0,
    C.EDA_UNITS_FS: 4,
    C.EDA_UNITS_PS: 2,
    C.EDA_UNITS_PS_PER_INCH: 2,
    C.EDA_UNITS_PS_PER_CM: 2,
    C.EDA_UNITS_PS_PER_MM: 2,
}


def _message_text_from_value(iu_scale, units, value, addUnitsText, type):
    short_form = iu_scale.IU_PER_MM == SCH_IU_PER_MM or type in (C.EDA_DATA_TYPE_VOLUME, C.EDA_DATA_TYPE_AREA)
    value = _scaled(iu_scale, units, value, type)
    if units in _MESSAGE_FIXED:
        digits = _MESSAGE_FIXED[units]
    else:
        short_digits, long_digits = _MESSAGE_DIGITS.get(units, _MESSAGE_DIGITS[C.EDA_UNITS_UM])
        digits = short_digits if short_form else long_digits
    text = "%.*f" % (digits, value)
    if value != 0.0 and not any("1" <= ch <= "9" for ch in text):
        text = "%.3e" % value
    if short_form and units == C.EDA_UNITS_MM:
        length = len(text)
        if length > 4 and text[length - 4] == "." and text[length - 1] == "0":
            text = text[: length - 1]
    if addUnitsText:
        text += GetText(units, type)
    return text


def MessageTextFromValue(*args):
    if len(args) >= 1 and isinstance(args[0], EDA_ANGLE):
        angle = args[0]
        add_label = args[1] if len(args) > 1 else True
        return "%.1f°" % angle.AsDegrees() if add_label else "%.1f" % angle.AsDegrees()
    if len(args) < 3 or not isinstance(args[0], EDA_IU_SCALE):
        raise TypeError("Wrong number or type of arguments for overloaded function 'MessageTextFromValue'.")
    iu_scale, units, value = args[:3]
    add_label = args[3] if len(args) > 3 else True
    type = args[4] if len(args) > 4 else C.EDA_DATA_TYPE_DISTANCE
    return _message_text_from_value(iu_scale, units, float(value), add_label, type)


_NUMBER = re.compile(r"[+-]?(?:\d+\.?\d*|\.\d+)")
_WHITESPACE = " \t\n\r"


def _numeric_part(text):
    buf = text.strip(_WHITESPACE).replace(",", ".")
    brk_point = 0
    while brk_point < len(buf) and (("0" <= buf[brk_point] <= "9") or buf[brk_point] in ".-+"):
        brk_point += 1
    return buf, brk_point


def _to_double(text):
    match = _NUMBER.match(text)
    return float(match.group()) if match else 0.0


def _double_value_from_text(text):
    buf, brk_point = _numeric_part(text)
    return _to_double(buf[:brk_point])


def _double_value_from_string_units(iu_scale, units, text, type):
    buf, brk_point = _numeric_part(text)
    dtmp = _to_double(buf[:brk_point])
    unit = buf[brk_point:].lstrip(_WHITESPACE)[:2].lower()
    if units in (C.EDA_UNITS_UM, C.EDA_UNITS_MM, C.EDA_UNITS_CM, C.EDA_UNITS_MILS, C.EDA_UNITS_INCH):
        if unit in ("um", "µm", "μm"):
            units = C.EDA_UNITS_UM
        elif unit == "mm":
            units = C.EDA_UNITS_MM
        elif unit == "cm":
            units = C.EDA_UNITS_CM
        elif unit in ("mi", "th"):
            units = C.EDA_UNITS_MILS
        elif unit in ("in", '"'):
            units = C.EDA_UNITS_INCH
        elif unit == "oz":
            units = C.EDA_UNITS_MILS
            dtmp *= 1.37
    elif units == C.EDA_UNITS_DEGREES:
        if unit == "ra":
            dtmp *= 180.0 / math.pi
    elif units in (C.EDA_UNITS_FS, C.EDA_UNITS_PS, C.EDA_UNITS_PS_PER_INCH, C.EDA_UNITS_PS_PER_CM, C.EDA_UNITS_PS_PER_MM):
        time_unit = buf[brk_point:].lstrip(_WHITESPACE)[:5].lower()
        if time_unit == "fs":
            units = C.EDA_UNITS_FS
        if time_unit == "ps":
            units = C.EDA_UNITS_PS
        elif time_unit == "ps/in":
            units = C.EDA_UNITS_PS_PER_INCH
        elif time_unit == "ps/cm":
            units = C.EDA_UNITS_PS_PER_CM
        elif time_unit == "ps/mm":
            units = C.EDA_UNITS_PS_PER_MM
    if type == C.EDA_DATA_TYPE_UNITLESS:
        return dtmp
    return _from_scaled(iu_scale, units, dtmp, type)


def DoubleValueFromString(*args):
    if len(args) == 1:
        return _double_value_from_text(args[0])
    if len(args) in (3, 4) and isinstance(args[0], EDA_IU_SCALE) and not isinstance(args[1], str):
        return _double_value_from_string_units(args[0], args[1], args[2], args[3] if len(args) > 3 else C.EDA_DATA_TYPE_DISTANCE)
    raise TypeError("Wrong number or type of arguments for overloaded function 'DoubleValueFromString'.")


def ValueFromString(*args):
    if len(args) == 1:
        return _llround(_double_value_from_text(args[0]))
    if len(args) in (3, 4) and isinstance(args[0], EDA_IU_SCALE):
        return _llround(_double_value_from_string_units(args[0], args[1], args[2], args[3] if len(args) > 3 else C.EDA_DATA_TYPE_DISTANCE))
    raise TypeError("Wrong number or type of arguments for overloaded function 'ValueFromString'.")


def FetchUnitsFromString(*args):
    raise TypeError("Wrong number or type of arguments for overloaded function 'FetchUnitsFromString'.")


def GetUserUnits():
    return -1


from ._structs import SwigPyObject


class UNITS_PROVIDER:
    thisown = True
    NullUiString = ""

    def __init__(self, aIuScale, aUnits):
        if not isinstance(aIuScale, EDA_IU_SCALE):
            raise TypeError("Wrong number or type of arguments for overloaded function 'new_UNITS_PROVIDER'.")
        self._iu_scale = aIuScale
        self._units = aUnits

    def GetUserUnits(self):
        return self._units

    def SetUserUnits(self, units):
        self._units = units

    def GetIuScale(self):
        return self._iu_scale

    def GetUnitsFromType(self, type):
        if type == C.EDA_DATA_TYPE_TIME:
            return C.EDA_UNITS_PS
        if type == C.EDA_DATA_TYPE_LENGTH_DELAY:
            return C.EDA_UNITS_PS_PER_CM if IsMetricUnit(self._units) else C.EDA_UNITS_PS_PER_INCH
        return self._units

    @staticmethod
    def GetTypeFromUnits(units):
        if units in (C.EDA_UNITS_INCH, C.EDA_UNITS_MM, C.EDA_UNITS_UM, C.EDA_UNITS_CM, C.EDA_UNITS_MILS):
            return C.EDA_DATA_TYPE_DISTANCE
        if units in (C.EDA_UNITS_DEGREES, C.EDA_UNITS_PERCENT, C.EDA_UNITS_UNSCALED):
            return C.EDA_DATA_TYPE_UNITLESS
        if units in (C.EDA_UNITS_FS, C.EDA_UNITS_PS):
            return C.EDA_DATA_TYPE_TIME
        if units in (C.EDA_UNITS_PS_PER_INCH, C.EDA_UNITS_PS_PER_CM, C.EDA_UNITS_PS_PER_MM):
            return C.EDA_DATA_TYPE_LENGTH_DELAY
        return C.EDA_DATA_TYPE_UNITLESS

    def StringFromValue(self, value, addUnitLabel=False, type=C.EDA_DATA_TYPE_DISTANCE):
        if isinstance(value, EDA_ANGLE):
            return StringFromValue(unityScale, C.EDA_UNITS_DEGREES, value.AsDegrees(), addUnitLabel, C.EDA_DATA_TYPE_DISTANCE)
        return StringFromValue(self._iu_scale, self.GetUnitsFromType(type), value, addUnitLabel, type)

    def MessageTextFromValue(self, value, addUnitLabel=True, type=C.EDA_DATA_TYPE_DISTANCE):
        if isinstance(value, EDA_ANGLE):
            return _message_text_from_value(unityScale, C.EDA_UNITS_DEGREES, value.AsDegrees(), addUnitLabel, C.EDA_DATA_TYPE_DISTANCE)
        return _message_text_from_value(self._iu_scale, self.GetUnitsFromType(type), float(value), addUnitLabel, type)

    def MessageTextFromUnscaledValue(self, value, addUnitLabel=True, type=C.EDA_DATA_TYPE_DISTANCE):
        return _message_text_from_value(unityScale, C.EDA_UNITS_UNSCALED, float(value), addUnitLabel, type)

    def ValueFromString(self, text, type=C.EDA_DATA_TYPE_DISTANCE):
        return _ki_round_int(_double_value_from_string_units(self._iu_scale, self.GetUnitsFromType(type), text, type))

    def OptionalValueFromString(self, aTextValue, aType=C.EDA_DATA_TYPE_DISTANCE):
        text = aTextValue.decode("utf-8") if isinstance(aTextValue, bytes) else str(aTextValue)
        if text == "":
            return None
        return self.ValueFromString(text, aType)

    def StringFromOptionalValue(self, aValue, aAddUnitLabel=False, aType=C.EDA_DATA_TYPE_DISTANCE):
        if aValue is None:
            return self.NullUiString
        if isinstance(aValue, bool) or not isinstance(aValue, int):
            raise TypeError("in method 'UNITS_PROVIDER_StringFromOptionalValue', argument 2 of type 'std::optional< int >'")
        return self.StringFromValue(aValue, aAddUnitLabel, aType)

    def GetOriginTransforms(self):
        return SwigPyObject("ORIGIN_TRANSFORMS *")

    def GetUnitPair(self, aPrimaryUnit, aSecondaryUnits):
        raise TypeError("in method 'UNITS_PROVIDER_GetUnitPair', argument 2 of type 'EDA_UNITS &'")

    def MessageTextFromMinOptMax(self, aValue, aType=C.EDA_DATA_TYPE_DISTANCE):
        raise TypeError("in method 'UNITS_PROVIDER_MessageTextFromMinOptMax', argument 2 of type 'MINOPTMAX< int > const &'")

    def AngleValueFromString(self, text):
        return EDA_ANGLE(_double_value_from_string_units(self._iu_scale, C.EDA_UNITS_DEGREES, text, C.EDA_DATA_TYPE_DISTANCE), C.DEGREES_T)
