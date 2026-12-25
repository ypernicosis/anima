from google.protobuf import descriptor_pb2, descriptor_pool, message_factory
from kipy.proto.board import board_types_pb2


def _build():
    pool = descriptor_pool.Default()
    file = descriptor_pb2.FileDescriptorProto()
    file.name = "kelvin/table.proto"
    file.package = "kiapi.board.types"
    file.syntax = "proto3"
    file.dependency.extend(["board/board_types.proto", "common/types/base_types.proto"])
    mode = file.enum_type.add()
    mode.name = "TableStrokeMode"
    for number, name in enumerate(("TSM_UNKNOWN", "TSM_DISABLED", "TSM_ENABLED")):
        value = mode.value.add()
        value.name, value.number = name, number

    def field(message, name, number, kind, type_name=None, repeated=False):
        entry = message.field.add()
        entry.name, entry.number = name, number
        entry.label = descriptor_pb2.FieldDescriptorProto.LABEL_REPEATED if repeated else descriptor_pb2.FieldDescriptorProto.LABEL_OPTIONAL
        entry.type = kind
        if type_name:
            entry.type_name = type_name

    kinds = descriptor_pb2.FieldDescriptorProto
    cell = file.message_type.add()
    cell.name = "TableCell"
    field(cell, "text_box", 1, kinds.TYPE_MESSAGE, ".kiapi.board.types.BoardTextBox")
    field(cell, "column_span", 2, kinds.TYPE_INT32)
    field(cell, "row_span", 3, kinds.TYPE_INT32)
    table = file.message_type.add()
    table.name = "Table"
    field(table, "id", 1, kinds.TYPE_MESSAGE, ".kiapi.common.types.KIID")
    field(table, "column_count", 2, kinds.TYPE_INT32)
    field(table, "column_widths", 3, kinds.TYPE_INT32, repeated=True)
    field(table, "row_heights", 4, kinds.TYPE_INT32, repeated=True)
    field(table, "layer", 5, kinds.TYPE_ENUM, ".kiapi.board.types.BoardLayer")
    field(table, "locked", 6, kinds.TYPE_ENUM, ".kiapi.common.types.LockedState")
    field(table, "cells", 7, kinds.TYPE_MESSAGE, ".kiapi.board.types.TableCell", repeated=True)
    field(table, "external_border", 8, kinds.TYPE_ENUM, ".kiapi.board.types.TableStrokeMode")
    field(table, "header_separator", 9, kinds.TYPE_ENUM, ".kiapi.board.types.TableStrokeMode")
    field(table, "border_stroke", 10, kinds.TYPE_MESSAGE, ".kiapi.common.types.StrokeAttributes")
    field(table, "row_separators", 11, kinds.TYPE_ENUM, ".kiapi.board.types.TableStrokeMode")
    field(table, "column_separators", 12, kinds.TYPE_ENUM, ".kiapi.board.types.TableStrokeMode")
    field(table, "separators_stroke", 13, kinds.TYPE_MESSAGE, ".kiapi.common.types.StrokeAttributes")
    field(table, "parent", 14, kinds.TYPE_MESSAGE, ".kiapi.common.types.KIID")
    pool.Add(file)
    return (
        message_factory.GetMessageClass(pool.FindMessageTypeByName("kiapi.board.types.Table")),
        message_factory.GetMessageClass(pool.FindMessageTypeByName("kiapi.board.types.TableCell")),
        pool.FindEnumTypeByName("kiapi.board.types.TableStrokeMode"),
    )


if hasattr(board_types_pb2, "Table"):
    Table, TableCell, TableStrokeMode = board_types_pb2.Table, board_types_pb2.TableCell, board_types_pb2.TableStrokeMode
else:
    Table, TableCell, _MODE = _build()

    class TableStrokeMode:
        TSM_UNKNOWN = 0
        TSM_DISABLED = 1
        TSM_ENABLED = 2
