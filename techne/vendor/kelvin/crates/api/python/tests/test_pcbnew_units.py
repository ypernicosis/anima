import unittest

import test_pcbnew_life  # noqa: F401
import pcbnew


class Rounding(unittest.TestCase):
    def test_kiround_accepts_the_point_returned_by_simple(self):
        vector = pcbnew.VECTOR2I
        simple = pcbnew.SHAPE_SIMPLE(pcbnew.SHAPE_LINE_CHAIN([vector(11, 19), vector(31, -70), vector(0, 0)], True))
        self.assertEqual(tuple(pcbnew.KiROUND(simple.CDPoint(1))), (31, -70))

    def test_kicad_windows_rounding_at_long_long_limits(self):
        for value, result in ((2**63 - 1024, 2**63 - 1024), (2**63, -(2**63)), (2**63 + 2048, 0), (-2**63 - 2048, 0)):
            self.assertEqual(pcbnew.ValueFromString(str(value)), result)
        self.assertEqual(pcbnew.ValueFromString(pcbnew.pcbIUScale, pcbnew.EDA_UNITS_INCH, "1788", pcbnew.EDA_DATA_TYPE_VOLUME), 0)

    def test_kiround_refuses_a_scalar_as_swig_does(self):
        for arguments in ((1.5,), (2.0,), (3,), (None,), (pcbnew.VECTOR2I(1, 2),), (), (1, 2, 3), ("1", 2), (10**400, 0)):
            with self.subTest(arguments=arguments), self.assertRaisesRegex(TypeError, "overloaded function 'KiROUND'"):
                pcbnew.KiROUND(*arguments)

    def test_kiround_of_two_doubles_rounds_halves_away_from_zero(self):
        point = pcbnew.KiROUND(2.5, -2.5)
        self.assertIs(type(point), pcbnew.VECTOR2I)
        self.assertEqual((point.x, point.y), (3, -3))
        self.assertEqual(tuple(pcbnew.KiROUND(0.49999999999999994, True)), (0, 1))

    def test_kiround_clamps_to_int32_and_returns_zero_beyond_int64(self):
        low, high = -(2**31), 2**31 - 1
        self.assertEqual(tuple(pcbnew.KiROUND(1e10, -1e10)), (high, low))
        self.assertEqual(tuple(pcbnew.KiROUND(float("nan"), float("inf"))), (0, 0))
        self.assertEqual(tuple(pcbnew.KiROUND(1e30, float("-inf"))), (0, 0))

    def test_board_geometry_still_rounds_a_scalar_inside_the_package(self):
        self.assertEqual(tuple(pcbnew.VECTOR2I(5, -5) / 2), (3, -3))


class Conversions(unittest.TestCase):
    def test_mm_and_mils_convert_to_a_rounded_int(self):
        for name, value, expected in (("Mm2mils", 1, 39), ("Mm2mils", -0.0127, -1), ("Mils2mm", 1000, 25), ("Mils2mm", -100, -3)):
            result = getattr(pcbnew, name)(aVal=value)
            self.assertIs(type(result), int)
            self.assertEqual(result, expected, (name, value))
        self.assertEqual(pcbnew.Mm2mils(1e10), 2**31 - 1)

    def test_mm_and_mils_report_the_swig_argument_errors(self):
        for name in ("Mm2mils", "Mils2mm"):
            with self.assertRaisesRegex(TypeError, f"in method '{name}', argument 1 of type 'double'"):
                getattr(pcbnew, name)("1")
            with self.assertRaisesRegex(OverflowError, f"in method '{name}', argument 1 of type 'double'"):
                getattr(pcbnew, name)(10**400)

    def test_mils_to_iu_uses_the_scale_it_is_given(self):
        self.assertEqual(pcbnew.Mils2IU(pcbnew.pcbIUScale, 100), 2540000)
        self.assertEqual(pcbnew.Mils2IU(aIuScale=pcbnew.schIUScale, mils=-100), -25400)
        self.assertEqual(pcbnew.Mils2IU(pcbnew.pcbIUScale, 2**31 - 1), -(2**31))

    def test_mils_to_iu_refuses_what_swig_refuses(self):
        for scale, mils, error, message in (
            (None, 1, ValueError, "invalid null reference"),
            (1e6, 1, TypeError, "argument 1 of type 'EDA_IU_SCALE const &'"),
            (pcbnew.pcbIUScale, 1.5, TypeError, "argument 2 of type 'int'"),
            (pcbnew.pcbIUScale, 2**31, OverflowError, "argument 2 of type 'int'"),
        ):
            with self.subTest(mils=mils), self.assertRaisesRegex(error, message):
                pcbnew.Mils2IU(scale, mils)


class Helpers(unittest.TestCase):
    def test_a_coordinate_pair_converts_to_a_plain_tuple(self):
        for kind in (pcbnew.VECTOR2I, pcbnew.VECTOR2L, pcbnew.wxPoint, pcbnew.wxSize):
            with self.subTest(kind=kind.__name__):
                self.assertEqual(pcbnew.FromMM(kind(1, -2)), (1000000, -2000000))
                self.assertEqual(pcbnew.FromMils(kind(1, -2)), (25400, -50800))
                self.assertEqual(pcbnew.ToMM(kind(1000000, -2000000)), (1.0, -2.0))
                self.assertEqual(pcbnew.ToMils(kind(25400, -50800)), (1.0, -2.0))

    def test_a_tuple_list_bool_or_float_subclass_is_refused(self):
        class Measured(float):
            pass

        for name in ("FromMM", "ToMM", "FromMils", "ToMils"):
            for value in ((1, 2), [1], True, Measured(1), None):
                with self.subTest(name=name, value=value), self.assertRaisesRegex(TypeError, rf"{name}\(\) expects int, float"):
                    getattr(pcbnew, name)(value)

    def test_helpers_take_kicad_keyword_names(self):
        self.assertEqual(pcbnew.FromMM(mm=1.5), 1500000)
        self.assertEqual(pcbnew.FromMils(mils=1.5), 38100)
        self.assertEqual(pcbnew.ToMM(iu=500000), 0.5)
        self.assertEqual(pcbnew.ToMils(iu=12700), 0.5)
        for name in ("VECTOR2I_MM", "wxPointMM", "wxSizeMM"):
            self.assertEqual(tuple(getattr(pcbnew, name)(mmx=1, mmy=2)), (1000000, 2000000), name)
        for name in ("VECTOR2I_Mils", "wxPointMils", "wxSizeMils"):
            self.assertEqual(tuple(getattr(pcbnew, name)(mmx=1, mmy=2)), (25400, 50800), name)
        for name, unit in (("wxRectMM", 1000000), ("wxRectMils", 25400)):
            box = getattr(pcbnew, name)(x=1, y=2, wx=3, wy=4)
            self.assertEqual((box.x, box.y, box.width, box.height), (unit, 2 * unit, 3 * unit, 4 * unit), name)


if __name__ == "__main__":
    unittest.main()
