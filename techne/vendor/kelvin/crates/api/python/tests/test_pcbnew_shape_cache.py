import unittest
from unittest import mock

import test_pcbnew_life  # noqa: F401
import pcbnew
from pcbnew import _shape_engine
from pcbnew._geometry import VECTOR2I


class Engine:
    def __init__(self, scale=1):
        self.requests = []
        self.scale = scale

    def query(self, name, **request):
        self.requests.append(request["method"])
        method, state, args = request["method"], request["state"], request["args"]
        if method == "Move":
            moved = dict(state, p=[[x + args[0][0], y + args[0][1]] for x, y in state["p"]])
            return {"state": moved, "result": None}
        if method == "BBox":
            return {"state": None, "result": [state["p"][0][0] - args[0], 0, 2 * args[0], 0, True]}
        if method == "Format":
            return {"state": None, "result": "x" * state["p"][0][0]}
        return {"state": None, "result": self.scale * sum(x for x, _ in state["p"])}


def chain(*xs):
    return pcbnew.SHAPE_LINE_CHAIN([VECTOR2I(x, 0) for x in xs])


class ShapeCache(unittest.TestCase):
    def setUp(self):
        self.engine = Engine()
        patcher = mock.patch.object(_shape_engine, "session", side_effect=lambda: self.engine)
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_round_trips_for_length_over_1000_chains(self):
        chains = [chain(0, index) for index in range(1000)]
        self.assertEqual([one.Length() for one in chains], list(range(1000)))
        self.assertEqual(len(self.engine.requests), 1000)
        self.assertEqual([one.Length() for one in chains], list(range(1000)))
        self.assertEqual(len(self.engine.requests), 1000)

    def test_equal_chains_share_one_round_trip(self):
        self.assertEqual([chain(3, 4).Length() for _ in range(1000)], [7] * 1000)
        self.assertEqual(len(self.engine.requests), 1)

    def test_engine_mutation_invalidates_the_answer(self):
        one = chain(1, 2)
        self.assertEqual(one.Length(), 3)
        one.Move(VECTOR2I(10, 0))
        self.assertEqual(one.Length(), 23)
        self.assertEqual(self.engine.requests, ["Length", "Move", "Length"])

    def test_local_mutation_invalidates_the_answer(self):
        one = chain(1, 2)
        self.assertEqual(one.Length(), 3)
        one._points[0].x = 100
        self.assertEqual(one.Length(), 102)

    def test_mutating_calls_always_reach_the_engine(self):
        first, second = chain(1), chain(1)
        first.Move(VECTOR2I(5, 0))
        second.Move(VECTOR2I(5, 0))
        self.assertEqual(self.engine.requests, ["Move", "Move"])
        self.assertEqual([first.CPoint(0).x, second.CPoint(0).x], [6, 6])

    def test_arguments_are_part_of_the_key(self):
        one = chain(50)
        self.assertEqual(one.BBox(1).GetWidth(), 2)
        self.assertEqual(one.BBox(7).GetWidth(), 14)

    def test_changing_a_returned_list_leaves_the_cache_intact(self):
        state = chain(50)._state()
        for _ in range(2):
            answer = _shape_engine.call("chain", "BBox", state, 1)[1]
            self.assertEqual(answer[2], 2)
            answer[2] = 999
        self.assertEqual(len(self.engine.requests), 1)

    def test_another_session_does_not_reuse_answers(self):
        one = chain(1, 2)
        self.assertEqual(one.Length(), 3)
        self.engine = Engine(scale=10)
        self.assertEqual(one.Length(), 30)

    def test_entry_limit_drops_the_least_recently_used(self):
        a, b, c = chain(1), chain(2), chain(3)
        with mock.patch.object(_shape_engine, "_CACHE_ENTRIES", 2):
            for one in (a, b, a, c):
                one.Length()
            del self.engine.requests[:]
            a.Length()
            self.assertEqual(self.engine.requests, [])
            b.Length()
            self.assertEqual(self.engine.requests, ["Length"])

    def test_answer_bytes_stay_under_the_limit(self):
        with mock.patch.object(_shape_engine, "_CACHE_BYTES", 500):
            for size in range(100, 140):
                chain(size).Format()
            held = sum(len(text) for text in _shape_engine._reads["answers"].values())
            self.assertLessEqual(held, 500)
            self.assertEqual(_shape_engine._reads["bytes"], held)
            self.assertGreater(held, 0)

    def test_oversized_answer_is_not_kept(self):
        one = chain(_shape_engine._ANSWER_BYTES)
        one.Format()
        one.Format()
        self.assertEqual(self.engine.requests, ["Format", "Format"])


if __name__ == "__main__":
    unittest.main()
