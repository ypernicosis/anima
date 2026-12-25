import contextlib
import gc
import importlib.abc
import importlib.machinery
import io
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import time
import types
import unittest
from unittest import mock

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
sys.dont_write_bytecode = True


class _Stub(types.ModuleType):
    def __getattr__(self, name):
        if name.startswith("__"):
            raise AttributeError(name)
        value = mock.MagicMock(name=f"{self.__name__}.{name}")
        setattr(self, name, value)
        return value


class _WithoutKipy(importlib.abc.MetaPathFinder, importlib.abc.Loader):
    def find_spec(self, name, path=None, target=None):
        if name == "kipy" or name.startswith("kipy.") or name in ("pcbnew._kelvin", "pcbnew._table_proto"):
            return importlib.machinery.ModuleSpec(name, self, is_package=True)

    def create_module(self, spec):
        return _Stub(spec.name)

    def exec_module(self, module):
        module.__path__ = []


try:
    import kipy  # noqa: F401
except ImportError:
    sys.meta_path.insert(0, _WithoutKipy())

import pcbnew  # noqa: E402
from pcbnew import _board, _files, _host, _pcb_io, _session  # noqa: E402


class FakeSession:
    def __init__(self, path):
        self.filename = path
        self.shown_filename = None
        self.selection = set()
        self.process = object()
        self.saved = []
        self.closed = False

    def close(self):
        self.closed = True

    def save_as(self, path):
        self.saved.append(path)
        with open(path, "w", encoding="utf-8") as handle:
            handle.write("(kicad_pcb (version 20260206) (layers))\n")


class FakeExportBoard:
    def __init__(self, source):
        self.source = source

    def _export_path(self):
        return self.source


class Scratch(unittest.TestCase):
    def setUp(self):
        self.folder = os.path.realpath(tempfile.mkdtemp(prefix="pcbnew-test-"))
        self.addCleanup(shutil.rmtree, self.folder, True)
        self.addCleanup(os.chdir, os.getcwd())
        environment = mock.patch.dict(os.environ)
        environment.start()
        self.addCleanup(environment.stop)
        for name in ("KELVIN_BINARY", "KELVIN_RUN_DEADLINE", "KICAD_API_SOCKET"):
            os.environ.pop(name, None)
        _files._changes.clear()
        _host._said.clear()

    def path(self, *parts):
        return os.path.join(self.folder, *parts)

    def put(self, name, data=b"old"):
        with open(self.path(name), "wb") as handle:
            handle.write(data)
        return self.path(name)

    def read(self, *parts):
        with open(self.path(*parts), "rb") as handle:
            return handle.read()

    def fake_kelvin(self, verb, body):
        self.put(verb, ("import os, sys, time\n" + body).encode())
        os.chdir(self.folder)
        os.environ["KELVIN_BINARY"] = sys.executable


class _DiskFull(io.TextIOWrapper):
    def write(self, text):
        super().write(text[: len(text) // 2])
        self.flush()
        raise OSError("disk full")


class AtomicWrite(Scratch):
    def test_contract_a_write_that_dies_midway_keeps_the_old_file_and_leaves_no_temporary(self):
        target = self.put("board.kicad_pro", b"the user's settings")
        with mock.patch.object(_files.io, "TextIOWrapper", _DiskFull), self.assertRaisesRegex(OSError, "disk full"):
            _files.write(target, "a new and longer project file", newline="")
        self.assertEqual(self.read("board.kicad_pro"), b"the user's settings")
        self.assertEqual(os.listdir(self.folder), ["board.kicad_pro"])
        self.assertEqual(_files.report()["files_written"], [])

    def test_contract_save_board_project_files_survive_a_failed_write(self):
        self.put("b.kicad_pro", b"project")
        self.put("b.kicad_prl", b"local")
        board = mock.MagicMock()
        board._visible_layers_hex.return_value = ("", False)
        board._session.query.return_value = {"project": "new project", "local_settings": "new local"}
        with mock.patch.object(_board, "legacy_project_overrides", return_value={}), mock.patch.object(_files.io, "TextIOWrapper", _DiskFull), self.assertRaises(OSError):
            _board._save_project_files(board, self.path("b"))
        self.assertEqual((self.read("b.kicad_pro"), self.read("b.kicad_prl")), (b"project", b"local"))

    def test_contract_the_bytes_equal_those_of_a_plain_open(self):
        text = "(a\n  µ\r\n)\n"
        for newline in (None, "", "\r\n"):
            with open(self.path("plain"), "w", encoding="utf-8", newline=newline) as handle:
                handle.write(text)
            _files.write(self.path("atomic"), text, newline=newline)
            self.assertEqual(self.read("atomic"), self.read("plain"), repr(newline))
        _files.write(self.path("atomic"), b"\x00\r\n\xff")
        self.assertEqual(self.read("atomic"), b"\x00\r\n\xff")

    def test_contract_a_read_only_file_is_refused_and_kept(self):
        target = self.put("locked.kicad_mod")
        os.chmod(target, stat.S_IREAD)
        self.addCleanup(os.chmod, target, stat.S_IREAD | stat.S_IWRITE)
        if os.access(target, os.W_OK):
            self.skipTest("this account writes read-only files")
        with self.assertRaises(PermissionError):
            _files.write(target, "new")
        self.assertEqual(self.read("locked.kicad_mod"), b"old")

    @unittest.skipIf(os.name == "nt", "POSIX modes and symbolic links")
    def test_contract_a_linked_file_stays_a_link_and_the_mode_stays(self):
        target = self.put("real")
        os.chmod(target, 0o640)
        os.symlink(target, self.path("link"))
        _files.write(self.path("link"), "new")
        self.assertTrue(os.path.islink(self.path("link")))
        self.assertEqual((self.read("real"), stat.S_IMODE(os.stat(target).st_mode)), (b"new", 0o640))
        old = os.umask(0o022)
        self.addCleanup(os.umask, old)
        _files.write(self.path("fresh"), "x")
        self.assertEqual(stat.S_IMODE(os.stat(self.path("fresh")).st_mode), 0o644)

    def test_contract_a_plot_moved_from_scratch_keeps_the_old_output_when_the_copy_fails(self):
        target, source = self.put("out.gbr"), self.put("scratch.gbr", b"new")
        with mock.patch.object(_files.os, "replace", side_effect=OSError("disk full")), self.assertRaises(OSError):
            _files.move(source, target)
        self.assertEqual((self.read("out.gbr"), os.path.exists(source)), (b"old", True))


class Formatters(Scratch):
    def setUp(self):
        super().setUp()
        session = mock.MagicMock()
        session.query.side_effect = lambda name, text: {"text": text}
        patcher = mock.patch.object(_pcb_io, "_library_session", return_value=session)
        patcher.start()
        self.addCleanup(patcher.stop)

    KINDS = (pcbnew.FILE_OUTPUTFORMATTER, pcbnew.PRETTIFIED_FILE_OUTPUTFORMATTER)

    def existing(self, kind):
        target = self.put(kind.__name__)
        os.chmod(target, 0o750)
        return target

    def kept(self, target):
        with open(target, "rb") as handle:
            return handle.read(), stat.S_IMODE(os.stat(target).st_mode)

    @unittest.skipIf(os.name == "nt", "POSIX modes")
    def test_contract_a_formatter_keeps_the_mode_of_the_file_it_replaces(self):
        for kind in self.KINDS:
            with self.subTest(kind.__name__):
                target = self.existing(kind)
                formatter = kind(target)
                formatter.Print("(new)")
                formatter.Finish()
                self.assertEqual(self.kept(target), (b"(new)", 0o750))
                self.assertIn(target, _files.report()["files_written"])

    @unittest.skipIf(os.name == "nt", "POSIX modes")
    def test_contract_a_formatter_that_fails_before_the_rename_keeps_the_old_file(self):
        for step in ("fsync", "replace"):
            for kind in self.KINDS:
                with self.subTest(kind.__name__, step=step):
                    _files._changes.clear()
                    target = self.existing(kind)
                    before = sorted(os.listdir(self.folder))
                    formatter = kind(target)
                    formatter.Print("(new)")
                    with mock.patch.object(os, step, side_effect=OSError("disk full")), self.assertRaisesRegex(OSError, "disk full"):
                        formatter.Finish()
                    self.assertEqual(self.kept(target), (b"old", 0o750))
                    self.assertEqual(sorted(os.listdir(self.folder)), before)
                    self.assertEqual(_files.report()["files_written"], [])
                    formatter.Finish()
                    self.assertEqual(self.kept(target), (b"(new)", 0o750))

    def test_contract_a_formatter_that_cannot_write_says_so_when_it_is_made(self):
        for kind in self.KINDS:
            with self.subTest(kind.__name__), self.assertRaisesRegex(RuntimeError, "Unable to open .* for writing"):
                kind(self.path("missing", "file"))


class Report(Scratch):
    def test_contract_library_calls_list_what_they_wrote_and_removed(self):
        library = self.path("lib.pretty")
        plugin = pcbnew.PCB_IO_KICAD_SEXPR()
        plugin.CreateLibrary(library)
        session = mock.MagicMock()
        session.query.side_effect = lambda name, **arguments: (
            {"text": "(footprint)\n"} if name == "library.footprint_format" else {"names": ["R"], "errors": [], "found": True}
        )
        footprint = pcbnew.FOOTPRINT(None)
        footprint.GetFPID = lambda: mock.MagicMock(GetLibItemName=lambda: "R")
        with mock.patch("pcbnew._pcb_io._library_session", return_value=session), mock.patch("pcbnew._pcb_io._footprint_message"):
            plugin.FootprintSave(library, footprint)
            saved = os.path.join(library, "R.kicad_mod")
            self.assertEqual(_files.report(), {"files_written": [library, saved], "files_removed": []})
            plugin.FootprintDelete(library, "R")
        self.assertEqual(_files.report(), {"files_written": [library], "files_removed": [saved]})
        plugin.DeleteLibrary(library)
        self.assertEqual(_files.report(), {"files_written": [], "files_removed": [saved, library]})

    def test_contract_an_output_that_a_child_wrote_is_listed_and_an_untouched_one_is_not(self):
        self.put("kept", b"kept")
        self.fake_kelvin("pcb", "open(sys.argv[sys.argv.index('--output') + 1], 'w').write('net')\n")
        heard = []
        _files.listen(lambda kind, path: heard.append((kind, path)))
        self.addCleanup(_files._listeners.clear)
        self.assertTrue(pcbnew.IPC356D_WRITER(FakeExportBoard("b.kicad_pcb")).Write(self.path("out.d356")))
        self.assertEqual(heard, [("written", self.path("out.d356"))])
        with _files.tracking(self.folder):
            os.remove(self.path("kept"))
        self.assertEqual(_files.report()["files_removed"], [self.path("kept")])


class Serve(Scratch):
    def test_contract_a_server_that_does_not_start_says_why(self):
        self.fake_kelvin("api", "print('kelvin api serve: cannot open b: expecting )', file=sys.stderr)\nsys.exit(3)\n")
        with self.assertRaisesRegex(RuntimeError, r"exit 3\):\nkelvin api serve: cannot open b: expecting \)"):
            _session.Session.serve(self.path("b.kicad_pcb"))

    def test_contract_a_server_that_never_answers_ends_with_the_run(self):
        self.fake_kelvin("api", "time.sleep(30)\n")
        os.environ["KELVIN_RUN_DEADLINE"] = str(time.time() + 1)
        started = time.monotonic()
        with self.assertRaisesRegex(RuntimeError, "did not print its socket"):
            _session.Session.serve(self.path("b.kicad_pcb"))
        self.assertLess(time.monotonic() - started, 10)

    def test_contract_close_ends_the_process_and_removes_its_folder(self):
        process = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(30)"])
        self.addCleanup(process.kill)
        folder = tempfile.mkdtemp(dir=self.folder)
        session = _session.Session(mock.MagicMock(), mock.MagicMock(), process)
        session.socket_folder = folder
        _session._servers.append(process)
        session.close()
        self.assertEqual((process.poll() is not None, os.path.exists(folder), process in _session._servers), (True, False, False))


class Program(Scratch):
    def executable(self, *parts):
        os.makedirs(self.path(*parts[:-1]), exist_ok=True)
        path = self.path(*parts)
        with open(path, "w"):
            pass
        os.chmod(path, 0o755)
        return path

    def test_contract_the_program_comes_from_the_variable_then_path_then_beside_the_package(self):
        name = "kelvin.exe" if os.name == "nt" else "kelvin"
        on_path = self.executable("on-path", name)
        beside = self.executable("install", name)
        os.environ["PATH"] = self.path("on-path")
        said = io.StringIO()
        with mock.patch.object(_host, "__file__", self.path("install", "python", "pcbnew", "_host.py")), contextlib.redirect_stderr(said):
            self.assertEqual(os.path.normcase(_host.program()), os.path.normcase(on_path))
            os.environ["PATH"] = ""
            with mock.patch.object(_host.shutil, "which", return_value=os.path.join(".", name)):
                self.assertEqual(_host.program(), beside)
            os.environ["KELVIN_BINARY"] = "chosen"
            self.assertEqual(_host.program(), "chosen")
            os.environ.pop("KELVIN_BINARY")
            os.remove(beside)
            with self.assertRaisesRegex(RuntimeError, "KELVIN_BINARY.*on PATH.*beside"):
                _host.program()
        self.assertIn(beside, said.getvalue())


class Lifetime(Scratch):
    def load(self, sessions):
        def serve(path):
            sessions.append(FakeSession(path))
            return sessions[-1]

        for patch in (mock.patch.object(_session.Session, "serve", side_effect=serve), mock.patch.object(pcbnew.BOARD, "_visible_items")):
            patch.start()
            self.addCleanup(patch.stop)
        self.addCleanup(_board._current.__setitem__, "board", _board._current["board"])

    def test_contract_boards_that_no_name_holds_stop_their_servers(self):
        sessions = []
        self.load(sessions)
        for _ in range(20):
            pcbnew.LoadBoard(self.path("b.kicad_pcb"))
        self.assertLessEqual(sum(not session.closed for session in sessions), 2)

    def test_contract_an_item_keeps_the_server_of_its_board(self):
        sessions = []
        self.load(sessions)
        footprint = pcbnew.FOOTPRINT(pcbnew.LoadBoard(self.path("a.kicad_pcb")))
        pcbnew.LoadBoard(self.path("b.kicad_pcb"))
        pcbnew.LoadBoard(self.path("c.kicad_pcb"))
        gc.collect()
        self.assertFalse(sessions[0].closed)
        del footprint
        gc.collect()
        self.assertTrue(sessions[0].closed)

    def test_contract_a_new_board_writes_nothing_of_the_user_and_reads_the_project_beside_it(self):
        sessions = []
        self.load(sessions)
        self.put("new.kicad_pro", b"the user's settings")
        current = _board._current["board"]
        board = pcbnew.NewBoard(self.path("new.kicad_pcb"))
        served = sessions[0].filename
        self.assertEqual(os.listdir(self.folder), ["new.kicad_pro"])
        self.assertEqual(board.GetFileName(), self.path("new.kicad_pcb"))
        self.assertNotEqual(os.path.dirname(served), self.folder)
        with open(os.path.splitext(served)[0] + ".kicad_pro", "rb") as handle:
            self.assertEqual(handle.read(), b"the user's settings")
        with open(served, encoding="utf-8") as handle:
            self.assertEqual(handle.read(), "(kicad_pcb (version 20260206) (layers))\n")
        self.assertEqual(len(sessions[0].saved), 1)
        self.assertNotEqual(sessions[0].saved[0], served)
        self.assertEqual((board._edited, _board._current["board"] is current), (True, True))


    def test_contract_save_board_lists_what_the_server_wrote_and_not_what_it_left(self):
        self.put("b.kicad_pro", b"project")
        board = mock.MagicMock()
        board._session.save_as.side_effect = lambda path: self.put(os.path.basename(path), b"board")
        with mock.patch.object(_board, "_save_project_files"):
            pcbnew.SaveBoard(self.path("b.kicad_pcb"), board, True)
        self.assertEqual(_files.report(), {"files_written": [self.path("b.kicad_pcb")], "files_removed": []})


class Exports(Scratch):
    def quietly(self, call):
        said = io.StringIO()
        with contextlib.redirect_stderr(said):
            result = call()
        return result, said.getvalue()

    def test_contract_editor_only_calls_keep_kicads_answer_and_name_the_reason(self):
        self.addCleanup(_board._current.__setitem__, "board", _board._current["board"])
        _board._current["board"] = None
        vrml = self.path("a.wrl")
        for call, answer, reason in (
            (lambda: pcbnew.ExportVRML(vrml, 1.0, True, True, False, False, "", 0.0, 0.0), False, "ExportVRML: no board in an editor"),
            (lambda: pcbnew.ExportSpecctraDSN(self.path("a.dsn")), False, "ExportSpecctraDSN: no board in an editor"),
            (lambda: pcbnew.ImportSpecctraSES(self.path("a.ses")), False, "ImportSpecctraSES: no board in an editor"),
            (lambda: pcbnew.FocusOnItem(None), None, "FocusOnItem"),
            (lambda: pcbnew.IsActionRunning(), False, "IsActionRunning"),
            (lambda: list(pcbnew.GetCurrentSelection()), [], "GetCurrentSelection"),
            (lambda: pcbnew.GetFootprintLibraries(), [], "GetFootprintLibraries"),
        ):
            result, said = self.quietly(call)
            self.assertEqual(result, answer, reason)
            self.assertIn(f"pcbnew: {reason}", said)
            self.assertEqual(said.count("\n"), 1, said)
        self.assertEqual(self.quietly(lambda: pcbnew.FocusOnItem(None))[1], "")

    def report(self, script):
        self.fake_kelvin("pcb", script)
        scratch = tempfile.mkdtemp(dir=self.folder)
        target = self.put("drc.rpt")
        board = pcbnew.BOARD()
        board._export_path = lambda: self.path("missing.kicad_pcb")
        with mock.patch.object(tempfile, "tempdir", scratch):
            result, said = self.quietly(lambda: pcbnew.WriteDRCReport(board, target, pcbnew.EDA_UNITS_MM, False))
        self.assertEqual(os.listdir(scratch), [])
        return result, said, self.read("drc.rpt")

    def test_contract_a_drc_that_fails_returns_false_names_the_cause_and_keeps_the_old_report(self):
        script = "open(sys.argv[sys.argv.index('--output') + 1], 'w').write('a\\nb\\n')\nprint('cannot open the board', file=sys.stderr)\nsys.exit(3)\n"
        result, said, report = self.report(script)
        self.assertEqual((result, report), (False, b"old"))
        self.assertIn("exited with 3: cannot open the board", said)

    def test_contract_a_drc_report_is_written_and_its_folder_removed(self):
        result, _, report = self.report("open(sys.argv[sys.argv.index('--output') + 1], 'w', newline='').write('a\\nb\\nc\\n')\n")
        self.assertTrue(result)
        self.assertRegex(report, rb"^\*\* Drc report for  \*\*\n\*\* Created on .* \*\*\nc\n$")

    def test_contract_a_child_that_hangs_raises_with_its_command_and_error_output(self):
        self.fake_kelvin("pcb", "print('stuck on layer F.Cu', file=sys.stderr, flush=True)\ntime.sleep(30)\n")
        os.environ["KELVIN_RUN_DEADLINE"] = str(time.time() + 3)
        started = time.monotonic()
        with self.assertRaisesRegex(TimeoutError, r"(?s)pcb export ipcd356.*stuck on layer F\.Cu"):
            pcbnew.IPC356D_WRITER(FakeExportBoard("b.kicad_pcb")).Write(self.path("out.d356"))
        self.assertLess(time.monotonic() - started, 15)
        os.environ["KELVIN_RUN_DEADLINE"] = str(time.time() - 1)
        with self.assertRaisesRegex(TimeoutError, "no time left"):
            _host.run([sys.executable, "-c", "raise SystemExit(0)"])


if __name__ == "__main__":
    unittest.main()
