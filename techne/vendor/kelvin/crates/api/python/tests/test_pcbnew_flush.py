import contextlib
import sys
import types
import unittest
from unittest import mock

import test_pcbnew_life  # noqa: F401
from pcbnew import _board, _session
from pcbnew._items_board_extra import BOARD_ITEM_EXTRA

OK, EXISTING, NONEXISTENT, INVALID_TYPE = 1, 3, 4, 2
COMMIT, DROP = 1, 2


class Value:
    def __init__(self, value=""):
        self.value = value


class Message:
    def __init__(self, ident, value):
        self.id, self.value = Value(ident), value

    def CopyFrom(self, other):
        self.id, self.value = Value(other.id.value), other.value


class Item:
    def __init__(self, ident, value="new"):
        self._proto, self._graphics = Message(ident, value), []

    @property
    def m_Uuid(self):
        return types.SimpleNamespace(AsString=lambda: self._proto.id.value)


class Items(list):
    def add(self):
        slot = types.SimpleNamespace()
        slot.Pack = lambda message: setattr(slot, "message", message)
        self.append(slot)
        return slot


class Write:
    def __init__(self):
        self.items, self.item_ids = Items(), []


class CreateItems(Write):
    pass


class UpdateItems(Write):
    pass


class DeleteItems(Write):
    pass


class BeginCommit:
    def MergeFromString(self, _bytes):
        pass


class EndCommit(BeginCommit):
    def __init__(self):
        self.id = types.SimpleNamespace(CopyFrom=lambda _other: None)
        self.action = None


EDITOR = types.SimpleNamespace(
    CreateItems=CreateItems,
    UpdateItems=UpdateItems,
    DeleteItems=DeleteItems,
    BeginCommit=BeginCommit,
    EndCommit=EndCommit,
    CreateItemsResponse=None,
    UpdateItemsResponse=None,
    DeleteItemsResponse=None,
    BeginCommitResponse=None,
    EndCommitResponse=None,
    CommitAction=types.SimpleNamespace(CMA_COMMIT=COMMIT, CMA_DROP=DROP),
    ItemStatusCode=types.SimpleNamespace(ISC_OK=OK, ISC_NONEXISTENT=NONEXISTENT),
)


class Header:
    def __init__(self):
        self.document = types.SimpleNamespace(CopyFrom=lambda _other: None)

    def SerializeToString(self):
        return b"header"


TYPES = types.SimpleNamespace(ItemHeader=Header, KIID=Value)


class KelvinQuery:
    name = arguments = ""


class Server:
    def __init__(self, **board):
        self.board, self.undo, self.staged = dict(board), [], None
        self.fail, self.refuse = None, set()
        self.queries = 0

    def send(self, command, _response_type):
        if isinstance(command, KelvinQuery):
            self.queries += 1
            return types.SimpleNamespace(result='{"points": [%d]}' % self.queries)
        if type(command).__name__ == self.fail:
            raise ConnectionError(self.fail)
        if isinstance(command, EndCommit):
            staged, self.staged = self.staged, None
            if command.action == COMMIT:
                self.apply(staged)
            return None
        if isinstance(command, BeginCommit):
            assert self.staged is None, "a commit is already open"
            self.staged = []
            return types.SimpleNamespace(id=None)
        if not isinstance(command, Write):
            return None
        edits, results = [], []
        for slot in command.items:
            ident, known = slot.message.id.value, slot.message.id.value in self.board
            code = OK
            if ident in self.refuse:
                code = INVALID_TYPE
            elif isinstance(command, CreateItems) and known:
                code = EXISTING
            elif isinstance(command, UpdateItems) and not known:
                code = NONEXISTENT
            if code == OK:
                edits.append((ident, slot.message.value))
            results.append(types.SimpleNamespace(status=types.SimpleNamespace(code=code, error_message="refused"), item=slot.message))
        edits.extend((kiid.value, None) for kiid in command.item_ids)
        if self.staged is None:
            self.apply(edits)
        else:
            self.staged.extend(edits)
        return types.SimpleNamespace(created_items=results, updated_items=results)

    def apply(self, edits):
        if not edits:
            return
        self.undo.append(dict(self.board))
        for ident, value in edits:
            if value is None:
                self.board.pop(ident, None)
            else:
                self.board[ident] = value


class Fake(unittest.TestCase):
    def setUp(self):
        kelvin = types.ModuleType("pcbnew._kelvin")
        kelvin.KelvinQuery, kelvin.KelvinQueryResponse = KelvinQuery, None
        common = types.ModuleType("kipy.proto.common.types")
        common.base_types_pb2 = TYPES
        for patch in (
            mock.patch.dict(sys.modules, {"pcbnew._kelvin": kelvin, "kipy.proto.common.types": common}),
            mock.patch.object(_session, "editor_commands_pb2", EDITOR),
            mock.patch.object(_session, "base_types_pb2", TYPES),
            mock.patch.object(_session.Session, "unpack", staticmethod(lambda message: message)),
            mock.patch.object(_board.Session, "unpack", staticmethod(lambda message: message)),
        ):
            patch.start()
            self.addCleanup(patch.stop)

    def session(self, server, served=True):
        kipy_board = types.SimpleNamespace(_kicad=types.SimpleNamespace(send=server.send), _doc=None)
        return _session.Session(None, kipy_board, object() if served else None)

    def board(self, server):
        board = _board.BOARD(self.session(server))
        self.pool = []
        board._pool_for = lambda _item: self.pool
        self.titles = []
        board._session.set_title_block = self.titles.append
        return board


class Flush(Fake):
    def setUp(self):
        super().setUp()
        self.server = Server(edited="old", removed="old")
        self.target = self.board(self.server)
        self.edited, self.removed, self.created = Item("edited"), Item("removed"), Item("created")
        self.target._mark_changed(self.edited)
        self.target.Remove(self.removed)
        self.target.Add(self.created)
        self.target._title_block_changed("title")

    def assert_untouched(self):
        self.assertEqual(self.server.board, {"edited": "old", "removed": "old"})
        self.assertEqual((self.server.undo, self.server.staged, self.titles), ([], None, []))

    def assert_all_applied(self):
        self.assertEqual(self.server.board, {"edited": "new", "created": "new"})
        self.assertEqual((len(self.server.undo), self.titles), (1, ["title"]))

    def test_one_flush_is_one_undo_step(self):
        self.target._flush()
        self.assert_all_applied()

    def test_a_refused_create_leaves_the_board_unchanged_and_the_next_flush_resends_all(self):
        self.server.refuse = {"created"}
        with self.assertRaisesRegex(RuntimeError, "refused"):
            self.target._flush()
        self.assert_untouched()
        with self.assertRaises(RuntimeError):
            self.target._flush()
        self.server.refuse = set()
        self.target._flush()
        self.assert_all_applied()

    def test_a_failed_request_at_any_step_leaves_the_board_unchanged(self):
        for step in ("BeginCommit", "UpdateItems", "CreateItems", "DeleteItems"):
            with self.subTest(step):
                self.server.fail = step
                with self.assertRaisesRegex(ConnectionError, step):
                    self.target._flush()
                self.assert_untouched()
        self.server.fail = None
        self.target._flush()
        self.assert_all_applied()

    def test_an_update_of_an_item_that_is_gone_does_not_block_the_flush(self):
        del self.server.board["edited"]
        self.target._flush()
        self.assertEqual(self.server.board, {"created": "new"})

    def test_remove_then_add_keeps_the_item(self):
        self.target.Add(self.removed)
        self.target._flush()
        self.assertEqual(self.server.board, {"edited": "new", "created": "new", "removed": "new"})

    def test_a_failed_temporary_item_does_not_stay_queued(self):
        self.target._flush()
        detached = BOARD_ITEM_EXTRA()
        detached._proto, detached._graphics = Message("", "temporary"), []
        detached._query_board = lambda: self.target
        type(detached).m_Uuid = Item.m_Uuid
        self.addCleanup(delattr, BOARD_ITEM_EXTRA, "m_Uuid")
        self.server.refuse = mock.MagicMock(__contains__=lambda _self, _ident: True)
        with self.assertRaises(RuntimeError):
            with detached._present():
                self.fail("the item was never on the board")
        self.assertEqual((self.target._added, self.target._removed, detached._proto.id.value), ([], [], ""))


class Reads(Fake):
    def setUp(self):
        super().setUp()
        self.server = Server()

    def test_a_repeated_read_costs_one_request_and_callers_cannot_alter_it(self):
        session = self.session(self.server)
        first = session.query("item.polygon", item="a", layer=0)
        first["points"].append(99)
        self.assertEqual(session.query("item.polygon", item="a", layer=0), {"points": [1]})
        self.assertEqual(session.query("item.polygon", item="a", layer=2), {"points": [2]})
        self.assertEqual(self.server.queries, 2)

    def test_every_other_request_makes_the_next_read_fresh(self):
        session = self.session(self.server)
        writes = (lambda: session.client.send(object(), None), lambda: session.create_items([Message("b", "new")]))
        for write in writes:
            before = session.query("pad.bbox", data="00")
            write()
            self.assertNotEqual(session.query("pad.bbox", data="00"), before)

    def test_a_failed_write_still_drops_cached_reads(self):
        session = self.session(self.server)
        session.query("track.shape_polygon", data="00")
        self.server.fail = "CreateItems"
        with contextlib.suppress(ConnectionError):
            session.create_items([Message("b", "new")])
        session.query("track.shape_polygon", data="00")
        self.assertEqual(self.server.queries, 2)

    def test_boards_that_others_can_edit_and_file_backed_reads_are_never_cached(self):
        for served, name in ((False, "item.polygon"), (True, "library.footprints"), (True, "footprint.needs_update")):
            with self.subTest(name, served=served):
                session = self.session(self.server, served)
                self.assertNotEqual(session.query(name, item="a"), session.query(name, item="a"))


if __name__ == "__main__":
    unittest.main()
