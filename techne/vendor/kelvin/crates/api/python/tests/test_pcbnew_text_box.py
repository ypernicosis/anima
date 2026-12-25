import sys
import unittest
from unittest import mock

import test_pcbnew_life  # noqa: F401
from pcbnew._eda_text_set import EDA_TEXT_SET
from pcbnew._geometry import EDA_ANGLE


class RotatedText(EDA_TEXT_SET):
    def __init__(self, class_name, text="R1", override=None):
        self._class_name = class_name
        self.text = text
        self.queries = []
        self.board = mock.MagicMock()
        self.footprint = mock.MagicMock()
        variant = self.footprint.GetVariant.return_value
        variant.HasFieldValue.return_value = override is not None
        variant.GetFieldValue.return_value = override

    def GetDrawRotation(self):
        return EDA_ANGLE(90.0)

    def GetBoundingBox(self):
        raise AssertionError("the bounding box is rotated")

    def GetText(self):
        return self.text

    def GetName(self):
        return "Reference"

    def GetParentFootprint(self):
        return self.footprint

    def _query_board(self):
        return self.board

    def _text_message(self):
        return "message"

    def _item_query(self, name, method, **arguments):
        self.queries.append((name, arguments))
        return {"box": [1, 2, 30, 40]}


def numbers(box):
    return box.GetX(), box.GetY(), box.GetWidth(), box.GetHeight()


class TextBox(unittest.TestCase):
    def field_box(self, item):
        commands, types = mock.MagicMock(), mock.MagicMock()
        answer = item.board._session.send.return_value
        answer.position.x_nm, answer.position.y_nm = 5, 6
        answer.size.x_nm, answer.size.y_nm = 70, 80
        modules = {"kipy.proto.common.commands": commands, "kipy.proto.common.types": types}
        with mock.patch.dict(sys.modules, modules):
            box = numbers(item.GetTextBox(None))
        return box, commands.base_commands_pb2.GetTextExtents.return_value

    def test_rotated_text_takes_the_unrotated_line_box(self):
        for line in (-1, 1):
            item = RotatedText("PCB_TEXT")
            self.assertEqual(numbers(item.GetTextBox(None, line)), (1, 2, 30, 40))
            self.assertEqual(item.queries, [("item.text_line_box", {"line": line})])

    def test_rotated_field_is_measured_at_angle_zero_with_the_variant_value(self):
        for override, measured in ((None, "R1"), ("R100", "R100")):
            box, command = self.field_box(RotatedText("PCB_FIELD", override=override))
            self.assertEqual(box, (5, 6, 70, 80))
            self.assertEqual(command.text.text, measured)
            self.assertEqual(command.text.attributes.angle.value_degrees, 0.0)

    def test_field_that_the_server_would_expand_differently_is_refused(self):
        for text in ("${REFERENCE}", "@{1+1}", "a{slash}b"):
            with self.assertRaises(NotImplementedError):
                self.field_box(RotatedText("PCB_FIELD", text=text))

    def test_rotated_text_box_and_dimension_are_still_refused(self):
        for name in ("PCB_TEXTBOX", "PCB_DIM_ALIGNED"):
            with self.assertRaises(NotImplementedError):
                RotatedText(name).GetTextBox(None)


if __name__ == "__main__":
    unittest.main()
