import json
import os
import re
import struct
import subprocess
import sys
import textwrap
import unittest
from unittest import mock

from test_pcbnew_life import Scratch, _board, _session

HERE = os.path.dirname(os.path.abspath(__file__))
PLUGINS = os.path.normpath(os.path.join(HERE, "..", "..", "..", "plugins", "src"))


def read(name):
    with open(os.path.join(PLUGINS, name), encoding="utf-8") as handle:
        return handle.read()


class Worker(Scratch):
    def run_plugin(self, body, reply=lambda op, args: {"ok": None}, request={}):
        with open(self.path("p.py"), "w", encoding="utf-8") as handle:
            handle.write("def run(kelvin, params):\n" + textwrap.indent(textwrap.dedent(body), "    "))
        worker = subprocess.Popen([sys.executable, "-B", "-u", "-c", read("worker.py"), self.folder], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        self.addCleanup(worker.stdout.close)
        self.addCleanup(worker.wait)
        self.addCleanup(worker.stdin.close)

        def send(message):
            data = json.dumps(message).encode()
            worker.stdin.write(struct.pack(">I", len(data)) + data)
            worker.stdin.flush()

        send({"run": {"entry": "p.py", "params": {}, **request}})
        calls = []
        while True:
            message = json.loads(worker.stdout.read(struct.unpack(">I", worker.stdout.read(4))[0]))
            if "call" in message:
                calls.append((message["call"], message["args"]))
                send(reply(message["call"], message["args"]))
            elif "done" in message or "error" in message:
                return message, calls

    def test_each_added_method_sends_an_op_that_the_host_handles(self):
        said, calls = self.run_plugin("""
            kelvin.item("a"); kelvin.rules(); kelvin.review(); kelvin.datasheet(path="d.pdf")
            kelvin.checkpoint("c"); kelvin.changes("disk"); kelvin.try_copper(candidates=[])
            kelvin.fab(); kelvin.fab.check(folder="f"); kelvin.export.layers(layers="F.Cu"); kelvin.sim.run()
            kelvin.lib.find("x"); kelvin.lib.symbol("L:S"); kelvin.lib.footprint("L:F"); kelvin.lib.pick("r")
            kelvin.lib.libraries("Dev"); kelvin.measure("R1", "R2"); kelvin.measure.neck("GND"); kelvin.measure.coverage()
            kelvin.parts.spec_from_datasheet(path="d.pdf"); kelvin.find("pad", ref="U1")
            kelvin.try_labels(labels=[{"text": "OUT", "layer": "F.SilkS", "positions_mm": [[10, 5], [10.5, 8]]}])
            kelvin.try_labels(candidates=[[{"text": "IN"}]])
        """)
        self.assertIn("done", said, said)
        handled = set(re.findall(r'^\s*"([a-z0-9_]+)" =>', read("host.rs"), re.M))
        self.assertEqual([op for op, _ in calls if op not in handled], [])
        sent = dict(calls[:-2])
        self.assertEqual(sent["export_fab"], {"house": "kicad"})
        self.assertEqual(sent["export_layers"], {"layers": ["F.Cu"]})
        self.assertEqual(sent["changes"], {})
        self.assertEqual(sent["find"], {"kind": "pad", "ref": "U1"})
        labels, layouts = calls[-2:]
        self.assertEqual(labels[0], "label_positions")
        self.assertEqual([one["args"]["at"] for one in labels[1]["candidates"][0]], [[10_000_000, 5_000_000], [10_500_000, 8_000_000]])
        self.assertEqual(layouts, ("try_labels", {"candidates": [[{"command": "board.add_text", "args": {"text": "IN"}}]]}))

    def test_a_missing_method_says_what_to_call_instead(self):
        for body, expected in (
            ("kelvin.board.zonesAt([])", "the Python name is kelvin.board.zones_at"),
            ("kelvin.tryCopper()", "the Python name is kelvin.try_copper"),
            ("kelvin.board.pour({})", 'kelvin.apply("board.add_zone"'),
            ("kelvin.setup()", "kelvin.rules()"),
            ("kelvin.lib.build()", "kelvin.lib has: find, footprint, libraries, pick, symbol"),
        ):
            said, calls = self.run_plugin(body)
            self.assertIn(expected, said["error"]["hint"], body)
            self.assertEqual(calls, [], body)

    def test_a_python_without_kicad_python_is_told_how_to_get_it(self):
        with open(self.path("kipy.py"), "w", encoding="utf-8") as handle:
            handle.write("raise ModuleNotFoundError(\"No module named 'kipy'\", name='kipy')\n")
        said, _ = self.run_plugin("import kipy")
        self.assertIn(f'"{sys.executable}" -m pip install kicad-python', said["error"]["hint"])

    def test_a_length_converted_twice_is_refused(self):
        said, _ = self.run_plugin("return kelvin.mm(kelvin.mm(12.5))")
        self.assertEqual(said["error"]["target"], "kelvin.mm, p.py:2")
        self.assertIn("12500000 mm is outside the coordinate range", said["error"]["cause"])
        self.assertEqual(self.run_plugin("return kelvin.mm(2147.483647)")[0]["done"], 2147483647)

    def test_a_refusal_keeps_the_fields_the_host_sent(self):
        refusal = {"error": "refused", "cause": "no", "reason": "bad_argument", "next": "kelvin.help()"}
        said, _ = self.run_plugin("""
            try:
                kelvin.apply("item.move")
            except kelvin.KelvinError as error:
                return [error.reason, error.next, error.problems]
        """, lambda op, args: {"err": refusal})
        self.assertEqual(said["done"], ["bad_argument", "kelvin.help()", None])


class NoEditor(Scratch):
    def attach(self):
        with mock.patch.dict(_board._current, {"board": None}), mock.patch.object(_session.Session, "attach", side_effect=ConnectionError("refused")):
            with self.assertRaises(ConnectionError) as raised:
                _board.GetBoard()
        return getattr(raised.exception, "kelvin_hint", "")

    def test_get_board_without_an_editor_points_at_load_board(self):
        self.assertIn("pcbnew.LoadBoard(path)", self.attach())

    def test_get_board_with_a_socket_keeps_the_connection_error_alone(self):
        os.environ["KICAD_API_SOCKET"] = "ipc:///nowhere"
        self.assertEqual(self.attach(), "")


if __name__ == "__main__":
    unittest.main()
