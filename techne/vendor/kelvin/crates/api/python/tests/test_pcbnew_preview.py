import contextlib
import io
import os
import shutil
import tempfile
import unittest
from unittest import mock

import test_plugin_worker
from test_pcbnew_life import FakeExportBoard, Scratch, _board, _files, _host, _pcb_io

import pcbnew

REFUSED = r"pcbnew did not write .*: this is a preview\. Run without preview"


def snapshot(folder):
    found = {}
    for base, folders, names in os.walk(folder):
        for name in folders:
            found[os.path.join(base, name)] = None
        for name in names:
            with open(os.path.join(base, name), "rb") as handle:
                found[os.path.join(base, name)] = handle.read()
    return found


class Preview(Scratch):
    def setUp(self):
        super().setUp()
        self.real = self.path("project")
        self.scratch = self.path("scratch")
        os.makedirs(os.path.join(self.real, "old.pretty"))
        os.mkdir(os.path.join(self.real, "empty.pretty"))
        os.mkdir(self.scratch)
        for name in ("notes.txt", "board.kicad_pcb", "board.kicad_pro", os.path.join("old.pretty", "R.kicad_mod")):
            self.put(os.path.join("project", name), name.encode())
        os.environ["KELVIN_PREVIEW"] = self.scratch

    def in_real(self, *parts):
        return os.path.join(self.real, *parts)

    def child_that_writes(self):
        def run(command):
            for flag in ("--output", "--report-path"):
                if flag in command:
                    target = command[command.index(flag) + 1]
                    if not os.path.isdir(target):
                        with open(target, "w", encoding="utf-8") as handle:
                            handle.write("child\n")
                    elif flag == "--output":
                        with open(os.path.join(target, "board-PTH.drl"), "w", encoding="utf-8") as handle:
                            handle.write("child\n")
            return mock.MagicMock(returncode=0, stdout="", stderr="")

        for name, value in (("run", run), ("program", lambda: "kelvin")):
            patcher = mock.patch.object(_host, name, value)
            patcher.start()
            self.addCleanup(patcher.stop)

    def publishers(self, folder):
        at = lambda name: os.path.join(folder, name)
        source = FakeExportBoard("b.kicad_pcb")
        library = pcbnew.PCB_IO_KICAD_SEXPR()
        footprint = pcbnew.FOOTPRINT(None)
        footprint.GetFPID = lambda: mock.MagicMock(GetLibItemName=lambda: "R")
        saving = mock.MagicMock()
        saving._session.save_as.side_effect = lambda path: _write(path, "saved")
        plotting = pcbnew.PLOT_CONTROLLER(mock.MagicMock(GetFileName=lambda: at("board.kicad_pcb")))
        plotting.GetPlotOptions().SetOutputDirectory("plots")

        def formatter(kind):
            out = kind(at("notes.txt"))
            out.Print("new")
            out.Finish()

        def footprint_save():
            session = mock.MagicMock()
            session.query.return_value = {"text": "new"}
            with mock.patch.object(_pcb_io, "_library_session", return_value=session), mock.patch.object(_pcb_io, "_footprint_message"):
                library.FootprintSave(at("old.pretty"), footprint)

        def footprint_delete():
            session = mock.MagicMock()
            session.query.return_value = {"names": ["R"], "errors": [], "found": True}
            with mock.patch.object(_pcb_io, "_library_session", return_value=session):
                library.FootprintDelete(at("old.pretty"), "R")

        def save_board():
            with mock.patch.object(_board, "_save_project_files"):
                pcbnew.SaveBoard(at("board.kicad_pcb"), saving, True)

        return {
            "formatter": lambda: formatter(pcbnew.FILE_OUTPUTFORMATTER),
            "footprint formatter": lambda: pcbnew.PRETTIFIED_FILE_OUTPUTFORMATTER(at("notes.txt")),
            "SaveBoard": save_board,
            "board.Save through project files": lambda: _files.write(at("board.kicad_pro"), "new"),
            "FootprintSave": footprint_save,
            "FootprintDelete": footprint_delete,
            "CreateLibrary": lambda: library.CreateLibrary(at("new.pretty")),
            "DeleteLibrary": lambda: library.DeleteLibrary(at("old.pretty")),
            "DeleteLibrary of an empty one": lambda: library.DeleteLibrary(at("empty.pretty")),
            "IPC-D-356": lambda: pcbnew.IPC356D_WRITER(source).Write(at("board.d356")),
            "drill report": lambda: pcbnew.EXCELLON_WRITER(source).GenDrillReportFile(at("drill.rpt")),
            "drill files": lambda: pcbnew.EXCELLON_WRITER(source)._run([], at("fab"), True, False),
            "gerber job": lambda: pcbnew.GERBER_JOBFILE_WRITER(source).CreateJobFile(at("job.gbrjob")),
            "VRML": lambda: pcbnew.EXPORTER_VRML(source).ExportVRML_File(source, None, at("a.wrl"), 1.0, True, True, False, False, "", 0.0, 0.0),
            "OpenPlotfile": lambda: plotting.OpenPlotfile("x", pcbnew.PLOT_FORMAT_GERBER),
        }

    def test_contract_a_preview_publishes_through_no_pcbnew_writer(self):
        self.child_that_writes()
        before = snapshot(self.real)
        for name, publish in self.publishers(self.real).items():
            with self.subTest(name):
                with self.assertRaisesRegex(PermissionError, REFUSED):
                    publish()
                self.assertEqual(snapshot(self.real), before)
                self.assertEqual(_files.report(), {"files_written": [], "files_removed": []})

    def test_contract_the_same_writers_work_on_scratch_files_and_outside_a_preview(self):
        self.child_that_writes()
        for preview, folder in ((True, self.scratch), (False, self.real)):
            os.environ["KELVIN_PREVIEW"] = self.scratch if preview else ""
            for name, publish in self.publishers(folder).items():
                with self.subTest(name, preview=preview):
                    shutil.rmtree(os.path.join(folder, "new.pretty"), ignore_errors=True)
                    os.makedirs(os.path.join(folder, "old.pretty"), exist_ok=True)
                    os.makedirs(os.path.join(folder, "empty.pretty"), exist_ok=True)
                    _write(os.path.join(folder, "old.pretty", "R.kicad_mod"), "old")
                    _write(os.path.join(folder, "notes.txt"), "old")
                    before = snapshot(folder)
                    publish()
                    if name not in ("footprint formatter", "OpenPlotfile"):
                        self.assertNotEqual(snapshot(folder), before)

    def test_contract_a_link_in_scratch_does_not_reach_a_real_file_and_a_real_link_into_scratch_stays(self):
        if os.name == "nt":
            self.skipTest("symlinks need a privilege")
        linked = os.path.join(self.scratch, "linked")
        os.symlink(self.in_real("notes.txt"), linked)
        shared = os.path.join(self.scratch, "shared")
        _write(shared, "kept")
        outward = self.in_real("outward")
        os.symlink(shared, outward)
        for name, call in (("write through a link", lambda: _files.write(linked, "new")), ("write a real link", lambda: _files.write(outward, "new")), ("remove a real link", lambda: _files.remove(outward))):
            with self.subTest(name), self.assertRaisesRegex(PermissionError, REFUSED):
                call()
        with open(self.in_real("notes.txt"), "rb") as handle:
            self.assertEqual(handle.read(), b"notes.txt")
        self.assertTrue(os.path.islink(outward))

    def test_contract_a_formatter_made_before_the_preview_writes_nothing_when_it_finishes(self):
        os.environ["KELVIN_PREVIEW"] = ""
        out = pcbnew.FILE_OUTPUTFORMATTER(self.in_real("notes.txt"))
        out.Print("new")
        os.environ["KELVIN_PREVIEW"] = self.scratch
        with self.assertRaisesRegex(PermissionError, REFUSED):
            out.Finish()
        with open(self.in_real("notes.txt"), "rb") as handle:
            self.assertEqual(handle.read(), b"notes.txt")

    def test_contract_a_refused_step_model_save_never_asks_the_server_to_write(self):
        model = object.__new__(pcbnew.UTILS_STEP_MODEL)
        model._path, model._scale, model._offset = "m.step", 1.0, [0.0, 0.0, 0.0]
        with mock.patch("pcbnew._step_model.session") as session, mock.patch.object(model, "_loaded", create=True):
            with self.assertRaisesRegex(PermissionError, REFUSED):
                model.SaveSTEP(self.in_real("out.step"))
            session.return_value.query.assert_not_called()

    def test_contract_a_drc_or_dsn_call_keeps_its_false_answer_and_names_the_preview(self):
        self.child_that_writes()
        board = mock.MagicMock()
        board._export_path.return_value = "b.kicad_pcb"
        board._session.export_specctra_dsn.return_value = "(pcb)"
        before = snapshot(self.real)
        with mock.patch.object(pcbnew._export_functions, "BOARD", mock.MagicMock), mock.patch.object(_host, "run", lambda command: (_write(command[command.index("--output") + 1], "a\nb\n"), mock.MagicMock(returncode=0))[1]):
            for call in (lambda: pcbnew.WriteDRCReport(board, self.in_real("notes.txt"), 1, False), lambda: pcbnew.ExportSpecctraDSN(board, self.in_real("out.dsn"))):
                said = io.StringIO()
                with contextlib.redirect_stderr(said):
                    self.assertIs(call(), False)
                self.assertRegex(said.getvalue(), REFUSED)
        self.assertEqual(snapshot(self.real), before)


def _write(path, text):
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(text)


class PreviewWorker(Scratch):
    BODY = """
        import os, subprocess, sys, tempfile
        sys.path[:0] = {paths!r}
        import test_pcbnew_life
        import pcbnew
        def write(path):
            try:
                out = pcbnew.FILE_OUTPUTFORMATTER(path)
                out.Print("new")
                out.Finish()
                return "written"
            except PermissionError:
                return "refused"
        child = subprocess.run([sys.executable, "-c", "import os, tempfile; print(tempfile.gettempdir()); print(os.environ.get('KELVIN_PREVIEW'))"], capture_output=True, text=True).stdout.split()
        work = tempfile.mkdtemp(dir=os.environ["TMP"]) if os.environ.get("TMP") else tempfile.mkdtemp()
        answer = [write({real!r}), write(os.path.join(work, "scratch.txt")), os.environ.get("KELVIN_PREVIEW"), tempfile.gettempdir(), child]
        if os.environ.get("KELVIN_PREVIEW") is None:
            os.remove(os.path.join(work, "scratch.txt"))
            os.rmdir(work)
        return answer
    """

    def answer(self, request):
        here = os.path.dirname(os.path.abspath(__file__))
        real = self.put("real.txt")
        body = self.BODY.format(paths=[here, os.path.dirname(here)], real=real)
        said, _ = test_plugin_worker.Worker.run_plugin(self, body, request=request)
        self.assertIn("done", said, said)
        with open(real, "rb") as handle:
            return said["done"], handle.read()

    def test_contract_a_preview_run_keeps_real_files_and_gives_plugin_and_children_one_scratch_folder(self):
        scratch = os.path.join(self.folder, "scratch")
        os.mkdir(scratch)
        os.mkdir(self.path("site"))
        _write(self.path("site", "sitecustomize.py"), "import tempfile\ntempfile.gettempdir()\n")
        os.environ["PYTHONPATH"] = self.path("site")
        (real, inside, variable, temporary, child), kept = self.answer({"preview": scratch})
        self.assertEqual((real, inside, kept), ("refused", "written", b"old"))
        self.assertEqual((variable, temporary, child), (scratch, scratch, [scratch, scratch]))

    def test_contract_a_run_that_is_not_a_preview_ignores_an_inherited_preview_variable(self):
        os.environ["KELVIN_PREVIEW"] = self.folder + "-elsewhere"
        (real, inside, variable, _, child), kept = self.answer({"preview": None})
        self.assertEqual((real, inside, variable, child[1], kept), ("written", "written", None, "None", b"new"))


if __name__ == "__main__":
    unittest.main()
