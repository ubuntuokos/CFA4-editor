"""Tools ▸ Video Tools ▸ Media Operations… (CFA4-FFMPEG-SKILL-PLAN-001 F4): the window starts ``cfa4-cli media-ops``
and asks the engine's task queue (``tasks.check``) before it does. A fake ``cfa4-cli`` (a script) and a fake engine
check what is sent and every way a run can end; the real program checks the catalog and a refusal."""

from __future__ import annotations

import json
import os
import stat
import sys
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from PySide6 import QtCore, QtWidgets  # noqa: E402

from cfa4_qt.engine import locate_engine  # noqa: E402
from cfa4_qt.media_ops_dialog import MediaOpsDialog, elapsed_text  # noqa: E402

CATALOG = {
    "operations": [
        {"operation": "probe", "role": "analysis", "inputs": [1, 16], "output": "none", "params": [{"key": "analyze", "flag": "--analyze", "type": "flag"}]},
        {
            "operation": "cut",
            "role": "execution",
            "inputs": [1, 1],
            "output": "required",
            "params": [
                {"key": "start", "flag": "--start", "type": "time"},
                {"key": "tolerance", "flag": "--tolerance", "type": {"number": [-1.0, 60.0]}},
                {"key": "vfrGuard", "flag": "--vfr-guard", "type": {"oneOf": ["average", "sampled", "off"]}},
                {"key": "accurate", "flag": "--accurate", "type": "flag"},
            ],
        },
        {
            "operation": "silence",
            "role": "execution",
            "inputs": [1, 1],
            "output": {"requiredUnless": "list"},
            "params": [{"key": "list", "flag": "--list", "type": "flag"}, {"key": "edl", "flag": "--edl", "type": {"newFile": ["edl", "txt"]}}],
        },
    ]
}

# the stand-in for `cfa4-cli`: the scenario of a run is the text of its first input file
FAKE_CLI = '''#!{python}
import json, os, sys
args = sys.argv[1:]
CATALOG = {catalog}
if args[:2] == ["media-ops", "list"]:
    print(json.dumps(CATALOG))
    sys.exit(0)
if args[:2] == ["media-ops", "doctor"]:
    print(json.dumps({{"ok": True, "checks": [{{"id": "skill.dir", "status": "ok", "detail": "/x"}}, {{"id": "skill.review", "status": "warn", "detail": "late"}}]}}))
    sys.exit(0)
assert args[:3] == ["media-ops", "run", "--cancel-on-stdin"], args
text = args[-1]
req = json.loads(text)
with open(os.environ["FAKE_LOG"], "a", encoding="utf-8") as log:
    log.write(text + "\\n")
mode = open(req["inputs"][0], encoding="utf-8").read().strip()
done = {{"outcome": {{"completed": True, "message": ""}}, "committed": [req.get("output", "")]}}
if mode == "ok":
    print(json.dumps({{"status": "done", "report": done}}))
elif mode == "reject":
    print(json.dumps({{"status": "rejected", "error": {{"kind": "bad_param", "message": "cut: parameter `start`: not a time", "op": "cut", "key": "start"}}}}))
    sys.exit(2)
elif mode == "fail":
    print(json.dumps({{"status": "failed", "report": {{"outcome": {{"completed": False, "kind": "source_changed", "message": "changed"}}, "committed": [], "stderrTail": "tail"}}}}))
    sys.exit(1)
elif mode == "garbage":
    print("this is not json")
elif mode == "crash":
    sys.stderr.write("boom \\x1b[31m\\x00 " + "x" * 9000)
    sys.exit(139)
elif mode == "hang":
    open(req["workDir"] + "/started", "w").write("1")
    how = "eof"
    for line in sys.stdin:
        if line.strip() == "cancel":
            how = "line"
            break
    open(req["workDir"] + "/ended", "w").write(how)
    print(json.dumps({{"status": "failed", "report": {{"outcome": {{"completed": False, "kind": "cancelled", "message": "stopped"}}, "committed": []}}}}))
    sys.exit(1)
'''


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


class FakeEngine:
    """Answers ``tasks.check`` with the configured verdict at once."""

    def __init__(self) -> None:
        self.verdict: dict[str, Any] = {"verdict": "start", "reasons": [], "ahead": 0}
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.fail = False

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.calls.append((command, params or {}))
        if self.fail:
            if on_error:
                on_error("boom: raw engine text")
        elif on_reply:
            on_reply(self.verdict, None)
        return 1


class FakeWin(QtWidgets.QWidget):
    def __init__(self, engine: Any, cli: str) -> None:
        super().__init__()
        self.engine = engine
        self.media_ops_cli = cli


class Setup:
    def __init__(self, app: Any, tmp: Path, monkeypatch: pytest.MonkeyPatch) -> None:
        self.app = app
        self.tmp = tmp
        cli = tmp / "cfa4-cli"
        cli.write_text(FAKE_CLI.format(python=sys.executable, catalog=json.dumps(CATALOG)), encoding="utf-8")
        cli.chmod(cli.stat().st_mode | stat.S_IXUSR)
        self.log = tmp / "requests.log"
        monkeypatch.setenv("FAKE_LOG", str(self.log))
        self.engine = FakeEngine()
        self.d = MediaOpsDialog(FakeWin(self.engine, str(cli)))
        self.until(lambda: self.d.operation.count() == 3)

    def until(self, condition: Callable[[], bool], seconds: float = 20.0) -> None:
        end = time.monotonic() + seconds
        while not condition():
            assert time.monotonic() < end, "timed out"
            self.app.processEvents()
            time.sleep(0.01)

    def clip(self, mode: str, name: str = "in.mov") -> str:
        path = self.tmp / "media" / name
        path.parent.mkdir(exist_ok=True)
        path.write_text(mode, encoding="utf-8")
        return str(path)

    def fill(self, mode: str, operation: int = 1, name: str = "in.mov") -> None:
        self.d.operation.setCurrentIndex(operation)
        self.d.add_inputs([self.clip(mode, name)])
        self.d.work_dir.setText(str(self.tmp))
        self.d.output.setText("out.mov")

    def cell(self, row: int, column: int) -> str:
        item = self.d.table.item(row, column)
        assert item is not None
        return item.text()

    def requests(self) -> list[dict[str, Any]]:
        return [json.loads(line) for line in self.log.read_text(encoding="utf-8").splitlines()] if self.log.exists() else []


@pytest.fixture
def ui(app: Any, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Any:
    setup = Setup(app, tmp_path, monkeypatch)
    yield setup
    for proc in list(setup.d._procs):  # a run that is still going must not outlive its test
        proc.kill()
        proc.waitForFinished(3000)
    setup.d.win.deleteLater()
    setup.d.deleteLater()
    app.processEvents()


def test_the_window_lists_the_operations_and_the_settings_of_the_chosen_one(ui: Setup) -> None:
    d = ui.d
    assert [d.operation.itemData(i) for i in range(d.operation.count())] == ["probe", "cut", "silence"]
    assert d.operation.itemText(1) == "Cut"
    d.operation.setCurrentIndex(1)
    assert set(d._widgets) == {"start", "tolerance", "vfrGuard", "accurate"}
    assert d._widgets["start"].objectName() == "mediaOps.param.start"
    d.operation.setCurrentIndex(0)
    assert set(d._widgets) == {"analyze"}


def test_the_doctor_text_uses_the_labels_not_the_tools_words(ui: Setup) -> None:
    ui.d.run_doctor()
    ui.until(lambda: ui.d.status.text() != "")
    text = ui.d.doctor_view.toPlainText()
    assert "OK: Skill folder" in text and "Warning: Quarterly review of the skill version" in text
    assert "late" not in text and "/x" not in text
    assert ui.d.status.text() == "The installation is ready."


def test_missing_input_work_folder_and_output_are_said_before_anything_starts(ui: Setup) -> None:
    d = ui.d
    d.operation.setCurrentIndex(1)
    d.submit()
    assert d.status.text() == "Add at least one input file."
    d.add_inputs(["/m/a.mov"])
    d.work_dir.setText("")
    d.submit()
    assert d.status.text() == "Choose a work folder."
    d.work_dir.setText("/w")
    d.submit()
    assert d.status.text() == "Choose an output file name."
    assert ui.engine.calls == [] and d.jobs == []


def test_the_work_folder_defaults_to_the_folder_of_the_first_input(ui: Setup) -> None:
    ui.d.add_inputs(["/media/árvíz/klip.mov", "/media/b.mov"])
    assert ui.d.work_dir.text() == "/media/árvíz"
    assert ui.d.input_paths() == ["/media/árvíz/klip.mov", "/media/b.mov"]
    ui.d.add_inputs(["/media/b.mov"])
    assert ui.d.inputs.count() == 2


def test_a_hungarian_decimal_comma_reaches_the_program_as_a_point_and_names_as_they_are(ui: Setup) -> None:
    d = ui.d
    d._locale = QtCore.QLocale("hu_HU")
    ui.fill("ok", name="ékezetes név 日本語.mov")
    d.output.setText("kimenet ű.mov")
    d.edit("start").setText("1,5")
    d.edit("tolerance").setText("0,04")
    d.combo("vfrGuard").setCurrentIndex(d.combo("vfrGuard").findData("sampled"))
    d.check("accurate").setChecked(True)
    d.submit()
    ui.until(lambda: d.jobs[0].final())
    (request,) = ui.requests()
    media = str(ui.tmp / "media")
    assert request == {
        "operation": "cut",
        "inputs": [f"{media}/ékezetes név 日本語.mov"],
        "params": {"start": "1.5", "tolerance": 0.04, "vfrGuard": "sampled", "accurate": True},
        "readRoots": [media],
        "workDir": str(ui.tmp),
        "output": f"{ui.tmp}/kimenet ű.mov",
    }
    assert ui.cell(0, 1) == "Done"


def test_a_number_that_cannot_be_read_is_said_and_nothing_starts(ui: Setup) -> None:
    d = ui.d
    d._locale = QtCore.QLocale("en_US")
    ui.fill("ok")
    d.edit("tolerance").setText("0,04")
    d.submit()
    assert d.jobs == [] and ui.requests() == []
    assert "Cut tolerance (s)" in d.status.text() and "0,04" in d.status.text()


def test_a_file_name_that_is_not_utf8_is_refused_with_a_sentence(ui: Setup) -> None:
    ui.d.operation.setCurrentIndex(0)
    ui.d.add_inputs([os.fsdecode(b"/m/\xff.mov")])
    ui.d.submit()
    assert ui.d.status.text() == "A file name cannot be used. Rename the file and try again."
    assert ui.d.jobs == []


def test_the_output_is_not_needed_when_the_operation_says_so(ui: Setup) -> None:
    d = ui.d
    d.operation.setCurrentIndex(2)
    d.add_inputs(["/m/a.mov"])
    d.work_dir.setText("/w")
    d.check("list").setChecked(True)
    request, reason = d.request()
    assert reason == "" and request is not None and "output" not in request
    d.check("list").setChecked(False)
    assert d.request()[1] == "Choose an output file name."


def test_a_job_asks_the_queue_then_runs_and_the_timer_stops(ui: Setup) -> None:
    d = ui.d
    ui.fill("ok")
    assert not d._timer.isActive()
    d.submit()
    assert ui.engine.calls == [("tasks.check", {"class": "background", "ramBytes": 2048 << 20, "cpuMilli": 2000})]
    assert d.tabs.currentIndex() == 1
    ui.until(lambda: d.jobs[0].final())
    assert ui.cell(0, 1) == "Done" and ui.cell(0, 3) == "out.mov"
    assert not d._timer.isActive(), "no timer while no job is unfinished (AC-09)"
    assert d.ui_state()["jobs"] == [{"operation": "cut", "state": "done", "error": None}]


def test_an_analysis_asks_for_less(ui: Setup) -> None:
    ui.d.operation.setCurrentIndex(0)
    ui.d.add_inputs([ui.clip("ok")])
    ui.d.work_dir.setText(str(ui.tmp))
    ui.d.submit()
    assert ui.engine.calls[0][1]["cpuMilli"] == 1000 and ui.engine.calls[0][1]["ramBytes"] == 512 << 20
    ui.until(lambda: ui.d.jobs[0].final())


def test_a_job_without_room_waits_with_the_reasons_in_details_and_starts_when_there_is_room(ui: Setup) -> None:
    d = ui.d
    ui.engine.verdict = {"verdict": "wait", "reasons": ["not enough RAM", "1 task is ahead in the queue"], "ahead": 1}
    ui.fill("ok")
    d.submit()
    assert ui.cell(0, 1) == "Waiting" and d._timer.isActive()
    assert ui.requests() == [], "nothing starts while there is no room"
    d.table.selectRow(0)
    assert "not enough RAM; 1 task is ahead in the queue" in d.details_view.toPlainText()
    assert d.cancel_button.isEnabled()
    ui.engine.verdict = {"verdict": "start", "reasons": [], "ahead": 0}
    d._poll()
    ui.until(lambda: d.jobs[0].final())
    assert ui.cell(0, 1) == "Done" and len(ui.requests()) == 1


def test_a_waiting_job_can_be_cancelled_and_never_starts(ui: Setup) -> None:
    d = ui.d
    ui.engine.verdict = {"verdict": "wait", "reasons": ["busy"], "ahead": 0}
    ui.fill("ok")
    d.submit()
    d.table.selectRow(0)
    d.cancel_selected()
    assert ui.cell(0, 1) == "Canceled" and ui.requests() == []
    ui.engine.verdict = {"verdict": "start", "reasons": [], "ahead": 0}
    d._poll()
    assert ui.requests() == []


def test_a_job_the_machine_can_never_run_fails_with_the_limit_sentence(ui: Setup) -> None:
    ui.engine.verdict = {"verdict": "never", "reasons": ["not enough Ram on this machine"], "ahead": 0}
    ui.fill("ok")
    ui.d.submit()
    assert ui.cell(0, 1) == "Failed"
    assert ui.cell(0, 3) == "A limit was exceeded or something required is missing. See the details."
    assert ui.requests() == []


def test_a_refused_request_is_a_row_with_the_template_and_the_tools_text_only_in_details(ui: Setup) -> None:
    d = ui.d
    ui.fill("reject")
    d.submit()
    ui.until(lambda: d.jobs[0].final())
    assert ui.cell(0, 1) == "Refused"
    assert ui.cell(0, 3) == "The setting “Start” of “Cut” has an invalid value."
    d.table.selectRow(0)
    shown = d.details_view.toPlainText()
    assert shown.startswith("The setting “Start” of “Cut”") and "parameter `start`: not a time" in shown
    assert not d.cancel_button.isEnabled()


def test_a_failed_run_shows_the_template_of_its_kind(ui: Setup) -> None:
    ui.fill("fail")
    ui.d.submit()
    ui.until(lambda: ui.d.jobs[0].final())
    assert ui.cell(0, 1) == "Failed"
    assert ui.cell(0, 3) == "A source file changed during the run. Nothing was written."
    ui.d.table.selectRow(0)
    assert "changed\ntail" in ui.d.details_view.toPlainText()


def test_cancel_writes_a_line_and_the_run_ends_canceled(ui: Setup) -> None:
    d = ui.d
    ui.fill("hang")
    d.submit()
    ui.until(lambda: (ui.tmp / "started").exists())
    assert ui.cell(0, 1) == "Running"
    d.table.selectRow(0)
    assert d.cancel_button.isEnabled()
    d.cancel_selected()
    ui.until(lambda: d.jobs[0].final())
    assert (ui.tmp / "ended").read_text() == "line"
    assert ui.cell(0, 1) == "Canceled"
    assert ui.cell(0, 3) == "The operation was canceled. No output file was written."
    assert not d._timer.isActive()


def test_closing_the_application_ends_their_input_and_that_cancels(ui: Setup) -> None:
    ui.fill("hang")
    ui.d.submit()
    ui.until(lambda: (ui.tmp / "started").exists())
    ui.d.shutdown()
    ui.until(lambda: ui.d.jobs[0].final())
    assert (ui.tmp / "ended").read_text() == "eof"
    assert ui.cell(0, 1) == "Canceled"


def test_an_answer_that_is_not_json_is_the_generic_sentence(ui: Setup) -> None:
    ui.fill("garbage")
    ui.d.submit()
    ui.until(lambda: ui.d.jobs[0].final())
    assert ui.cell(0, 1) == "Failed" and ui.cell(0, 3) == "The operation failed. The source files are unchanged."


def test_a_crash_with_hostile_output_is_cut_and_clean_in_details_and_never_raises(ui: Setup) -> None:
    ui.fill("crash")
    ui.d.submit()
    ui.until(lambda: ui.d.jobs[0].final())
    assert ui.cell(0, 1) == "Failed"
    ui.d.table.selectRow(0)
    shown = ui.d.details_view.toPlainText()
    assert "\x1b" not in shown and "\x00" not in shown
    assert len(shown.encode("utf-8")) < 4096 + 400 and shown.endswith("…")


def test_the_engine_not_answering_is_a_generic_sentence_never_its_raw_text(ui: Setup) -> None:
    ui.engine.fail = True
    ui.fill("ok")
    ui.d.submit()
    assert ui.cell(0, 1) == "Failed"
    assert "boom" not in ui.d.status.text() and "boom" not in ui.d.details_view.toPlainText()
    assert ui.d.status.text() == "The operation did not complete." and ui.requests() == []


def test_without_the_program_the_window_says_so_and_does_not_crash(app: Any) -> None:
    class Win(QtWidgets.QWidget):
        engine = FakeEngine()
        media_ops_cli = "/nonexistent/cfa4-cli"

    win = Win()
    d = MediaOpsDialog(win)
    app.processEvents()
    d.cli_path = lambda: None  # type: ignore[method-assign]
    d._cli(["media-ops", "list"], lambda answer, _code, _err: d._got_catalog(answer))
    assert d.status.text() == "The operation did not complete." and d.operation.count() == 0


def test_the_window_has_no_thread_and_one_timer(app: Any) -> None:
    """AC-09: the GUI's scheduling does not change. The window starts processes with QProcess (the event loop drives
    them) and has one QTimer that runs only for unfinished jobs; no QThread, no Python thread, no blocking wait."""
    import inspect

    from cfa4_qt import media_ops_dialog

    source = inspect.getsource(media_ops_dialog)
    for forbidden in ("QThread", "threading", "subprocess", "QThreadPool", "QtConcurrent", "waitForFinished", "waitForReadyRead", ".sleep("):
        assert forbidden not in source, forbidden
    assert source.count("QTimer(") == 1


def test_elapsed_text() -> None:
    assert elapsed_text(0) == "0:00:00" and elapsed_text(3725.9) == "1:02:05" and elapsed_text(-4) == "0:00:00"


REAL = locate_engine()


def real_supports_cancel_flag() -> bool:
    import subprocess

    if REAL is None:
        return False
    out = subprocess.run([str(REAL), "media-ops", "bogus"], capture_output=True, text=True, timeout=30)
    return "--cancel-on-stdin" in out.stdout + out.stderr


REAL_SCRIPT = """
import json, os, sys, tempfile, time
from pathlib import Path
os.environ["QT_QPA_PLATFORM"] = "offscreen"
from PySide6 import QtWidgets
from cfa4_qt.media_ops_dialog import MediaOpsDialog
from cfa4_qt.media_ops_model import Job

app = QtWidgets.QApplication([])


class Win(QtWidgets.QWidget):
    class engine:
        @staticmethod
        def execute(*_a, **_k):
            return 1

    media_ops_cli = sys.argv[1]


def pump(done):
    end = time.monotonic() + 30
    while not done() and time.monotonic() < end:
        app.processEvents()
        time.sleep(0.01)


win = Win()
d = MediaOpsDialog(win)
pump(lambda: d.operation.count() >= 9)
names = [d.operation.itemData(i) for i in range(d.operation.count())]
tmp = Path(tempfile.mkdtemp())
clip = tmp / "a.mov"
clip.write_text("x")
d.operation.setCurrentIndex(d.operation.findData("probe"))
d.add_inputs([str(clip)])
d.work_dir.setText(str(tmp))
request, reason = d.request()
assert request is not None, reason
request["params"] = {"codec": "x"}
job = Job(op="probe", inputs=[str(clip)], output="", request=request)
d.jobs.append(job)
d._add_row(job)
d._start(job)
pump(job.final)
print(json.dumps({"names": names, "state": job.state, "kind": job.error_kind, "summary": job.summary()}))
"""


@pytest.mark.skipif(not real_supports_cancel_flag(), reason="no cfa4-cli with media-ops --cancel-on-stdin built")
def test_the_real_program_lists_the_catalog_and_refuses_a_bad_request() -> None:
    """The built ``cfa4-cli`` (run in a clean interpreter): the nine operations, and a key the catalog lacks is refused."""
    import subprocess

    done = subprocess.run([sys.executable, "-c", REAL_SCRIPT, str(REAL)], capture_output=True, text=True, timeout=120, check=False)
    assert done.returncode == 0, done.stderr
    result = json.loads(done.stdout.strip().splitlines()[-1])
    assert result["names"] == ["probe", "check", "scenes", "cropdetect", "look", "loudness", "cut", "silence", "export"]
    assert result["state"] == "rejected" and result["kind"] == "unknown_param"
    assert "Probe" in result["summary"]
