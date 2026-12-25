import unittest
from unittest import mock

import test_pcbnew_life  # noqa: F401
import pcbnew
from pcbnew._eda_text_set import EDA_TEXT_SET
from pcbnew._geometry import BOX2I, EDA_ANGLE, VECTOR2I


def box(x, y, width, height):
    return BOX2I(VECTOR2I(x, y), VECTOR2I(width, height))


class Text(EDA_TEXT_SET):
    def __init__(self, degrees, class_name="PCB_TEXT", knockout=False, bounding=None):
        self._class_name = class_name
        self._proto = mock.Mock(knockout=knockout)
        self.degrees = degrees
        self.bounding = bounding

    def GetDrawRotation(self):
        return EDA_ANGLE(self.degrees)

    def GetBoundingBox(self):
        if self.bounding is None:
            raise AssertionError("the bounding box is not the text frame")
        return box(*self.bounding)

    def GetTextPos(self):
        return VECTOR2I(0, 0)

    def GetTextSize(self):
        return VECTOR2I(900, 900)

    def GetEffectiveTextPenWidth(self):
        return 100

    def _text_box(self, line=-1):
        if self._class_name == "PCB_TEXTBOX" and self.degrees:
            raise NotImplementedError("rotated text box")
        return box(0, -100, 1000, 200)


def hit(item, x, y, *arguments):
    return item.TextHitTest(VECTOR2I(x, y), *arguments)


class PointHit(unittest.TestCase):
    def test_vertical_text_is_hit_along_the_direction_it_reads(self):
        self.assertTrue(hit(Text(90.0), 0, -400))
        self.assertFalse(hit(Text(90.0), 0, 400))
        self.assertFalse(hit(Text(90.0), 400, 0))

    def test_empty_corner_of_a_diagonal_text_is_a_miss(self):
        self.assertTrue(hit(Text(45.0), 500, -500))
        self.assertFalse(hit(Text(45.0), 0, -700))

    def test_knockout_text_adds_its_margin_once_to_the_text_box(self):
        item = Text(0.0, knockout=True, bounding=(-100, -200, 1200, 400))
        self.assertTrue(hit(item, 1100, 0))
        self.assertFalse(hit(item, 1101, 0))
        self.assertTrue(hit(item, 1105, 0, 5))

    def test_unrotated_text_keeps_the_box_that_expands_its_variables(self):
        item = Text(0.0, bounding=(0, 0, 3000, 100))
        self.assertTrue(hit(item, 2500, 50))


class BoxHit(unittest.TestCase):
    def test_contains_is_read_without_an_accuracy(self):
        item = Text(0.0, bounding=(0, 0, 100, 100))
        overlap = box(50, 50, 100, 100)
        self.assertTrue(item.TextHitTest(overlap))
        self.assertFalse(item.TextHitTest(overlap, True))

    def test_rotated_text_box_is_refused_not_guessed(self):
        item = Text(30.0, class_name="PCB_TEXTBOX", bounding=(0, 0, 100, 100))
        with self.assertRaises(NotImplementedError):
            hit(item, 0, 0)
        with self.assertRaises(NotImplementedError):
            item.TextHitTest(box(0, 0, 10, 10), False)


class Lineage(unittest.TestCase):
    def test_target_polygons_come_from_the_board(self):
        target = pcbnew.PCB_TARGET(None)
        buffer = pcbnew.SHAPE_POLY_SET()
        answer = {"polygons": [{"outline": {"points": [[0, 0], [10, 0], [10, 10]], "arcs": [], "shapes": [], "closed": True}, "holes": []}]}
        with mock.patch.object(target, "_item_query", return_value=answer) as query, mock.patch("pcbnew._shape_json.polygons_to_outlines", return_value=["outline"]):
            target.TransformShapeToPolygon(buffer, pcbnew.F_Cu, 5, 3, pcbnew.ERROR_INSIDE)
            with self.assertRaises(NotImplementedError):
                target.TransformShapeToPolygon(buffer, pcbnew.F_Cu, 5, 3, pcbnew.ERROR_INSIDE, True)
        query.assert_called_once_with("item.polygon", "TransformShapeToPolygon", layer=pcbnew.F_Cu, clearance=5, error=3, error_loc=pcbnew.ERROR_INSIDE)
        self.assertEqual(buffer._outlines, ["outline"])

    def test_table_is_shown_without_a_view_except_where_kicad_needs_one(self):
        table = pcbnew.PCB_TABLE.__new__(pcbnew.PCB_TABLE)
        self.assertEqual(table.ViewGetLOD(pcbnew.F_Cu, None), 0.0)
        for layer, view in ((pcbnew.LAYER_LOCKED_ITEM_SHADOW, None), (pcbnew.F_Cu, object())):
            with self.assertRaises(TypeError):
                table.ViewGetLOD(layer, view)


if __name__ == "__main__":
    unittest.main()
