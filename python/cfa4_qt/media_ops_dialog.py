"""Tools ▸ Video Tools ▸ Media Operations… (CFA4-FFMPEG-SKILL-PLAN-001, phase F4).

A non-modal window with two tabs: **Operation** (choose one of the nine allow-listed operations, the input files,
the work folder, the output and the settings of the operation, then Run) and **Job Monitor** (every job of this
session with its state, the time it has run, Cancel and the details of how it ended).

The window runs ``cfa4-cli media-ops`` (``list``, ``doctor``, ``run --cancel-on-stdin '<request>'``) as separate
processes, the way the plan says ("through the ``cfa4-cli`` process"). It is not the engine that runs them: the
engine process is confined (Landlock) and may neither start the confining launcher nor read files outside the
project's media. Before a job starts, the window asks the engine's task queue whether the machine has room
(``tasks.check``, the preview made for tools that run outside the engine); a job without room waits, with the
engine's reasons in Details, and is asked again. **Cancel** writes ``cancel`` to the run's standard input, the
runner then stops the whole process group (AC-10); closing the application ends the input, which cancels too.

The window has one QTimer, running only while a job is unfinished, and no thread of its own: ``QProcess`` is driven by
the event loop (AC-09: the GUI's scheduling does not change). It never changes the project or the timeline. The
panel's texts are keys of the catalogs (``media_ops_model.py``); the tools' own words appear only in "Details",
unchanged. Every widget has an automation id (``mediaOps.*``) and the state is readable and settable as JSON.
"""

from __future__ import annotations

import json
import time
from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QLocale, QProcess, Qt, QTimer
from PySide6.QtWidgets import (
    QAbstractItemView,
    QApplication,
    QCheckBox,
    QComboBox,
    QDialog,
    QFileDialog,
    QFormLayout,
    QHBoxLayout,
    QHeaderView,
    QLabel,
    QLineEdit,
    QListWidget,
    QPlainTextEdit,
    QPushButton,
    QTableWidget,
    QTableWidgetItem,
    QTabWidget,
    QVBoxLayout,
    QWidget,
)

from . import media_ops_model as M
from .engine import locate_engine
from .i18n import fmt, tr

POLL_MS = 500
MAX_OUTPUT = 16 * 1024 * 1024  # the most of a run's answer that is read


def _kind(spec: Any) -> str:
    """The catalog's type of a parameter as one word."""
    if isinstance(spec, str):
        return {"flag": "flag", "time": "time", "segments": "segments", "COLSxROWS": "tiles"}.get(spec, "text")
    if isinstance(spec, dict):
        for name in ("integer", "number", "oneOf", "newFile"):
            if name in spec:
                return {"integer": "int", "number": "num", "oneOf": "choice", "newFile": "file"}[name]
    return "text"


def elapsed_text(seconds: float) -> str:
    total = max(0, int(seconds))
    return f"{total // 3600}:{total % 3600 // 60:02d}:{total % 60:02d}"


class MediaOpsDialog(QDialog):
    def __init__(self, win: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.win = win
        self.engine = win.engine
        self.setObjectName("dialog.mediaOps")
        self.setWindowTitle(tr("Media Operations"))
        self.setModal(False)
        self.resize(720, 640)
        self.catalog: dict[str, dict[str, Any]] = {}
        self.jobs: list[M.Job] = []
        self._cells: list[list[QTableWidgetItem]] = []  # the table's items, one list per job
        self._paths: list[str] = []  # the input paths as given (the list widget would replace bad bytes)
        self._procs: list[QProcess] = []
        self._running: dict[int, QProcess] = {}  # job index → its run
        self._widgets: dict[str, QWidget] = {}
        self._locale = QLocale()
        self._timer = QTimer(self)
        self._timer.setInterval(POLL_MS)
        self._timer.timeout.connect(self._poll)

        root = QVBoxLayout(self)
        self.tabs = QTabWidget()
        self.tabs.setObjectName("mediaOps.tabs")
        root.addWidget(self.tabs)
        self.tabs.addTab(self._build_operation_tab(), tr("Operation"))
        self.tabs.addTab(self._build_monitor_tab(), tr("Job Monitor"))
        self.status = QLabel("")
        self.status.setObjectName("mediaOps.status")
        self.status.setWordWrap(True)
        root.addWidget(self.status)
        app = QApplication.instance()
        if app is not None:
            app.aboutToQuit.connect(self.shutdown)
        self._cli(["media-ops", "list"], lambda answer, _code, _err: self._got_catalog(answer))

    # ----- the cfa4-cli processes -----
    def cli_path(self) -> str | None:
        """The ``cfa4-cli`` this window starts: the window's own (tests), else the engine's program."""
        chosen = getattr(self.win, "media_ops_cli", None)
        found = chosen or locate_engine()
        return str(found) if found else None

    def _cli(self, args: list[str], done: Callable[[dict[str, Any] | None, int, bytes], None], keep_open: bool = False) -> QProcess | None:
        """Start ``cfa4-cli <args>``; ``done(answer, exit code, standard error)`` gets its standard output read as one
        JSON object (``None`` when it is not one, the program did not start or it was killed: the code is then -1). With
        ``keep_open`` the standard input stays open (``run --cancel-on-stdin``)."""
        program = self.cli_path()
        if program is None:
            done(None, -1, b"")
            return None
        proc = QProcess(self)
        proc.setProgram(program)
        proc.setArguments(args)
        self._procs.append(proc)
        finished = False

        def end(code: int) -> None:
            nonlocal finished
            if finished:
                return
            finished = True
            raw = bytes(proc.readAllStandardOutput().data())[:MAX_OUTPUT]
            stderr = bytes(proc.readAllStandardError().data())[:MAX_OUTPUT]
            if proc in self._procs:
                self._procs.remove(proc)
            proc.deleteLater()
            try:
                answer = json.loads(raw.decode("utf-8", "replace"))
            except ValueError:
                answer = None
            done(answer if isinstance(answer, dict) else None, code, stderr)

        proc.finished.connect(lambda code, _status: end(code))
        proc.errorOccurred.connect(lambda error: end(-1) if error == QProcess.ProcessError.FailedToStart else None)
        proc.start()
        if not keep_open:
            proc.closeWriteChannel()
        return proc

    def shutdown(self) -> None:
        """The application ends: the end of their input cancels the runs that are still going (AC-10)."""
        for proc in list(self._procs):
            proc.closeWriteChannel()

    # ----- the Operation tab -----
    def _build_operation_tab(self) -> QWidget:
        page = QWidget()
        outer = QVBoxLayout(page)
        form = QFormLayout()
        self.operation = QComboBox()
        self.operation.setObjectName("mediaOps.operation")
        self.operation.currentIndexChanged.connect(self._operation_changed)
        form.addRow(tr("Operation:"), self.operation)
        self.inputs = QListWidget()
        self.inputs.setObjectName("mediaOps.inputs")
        self.inputs.setSelectionMode(QAbstractItemView.SelectionMode.ExtendedSelection)
        self.inputs.setMaximumHeight(110)
        row = QHBoxLayout()
        row.addWidget(self.inputs, 1)
        buttons = QVBoxLayout()
        self.add_input = QPushButton(tr("Add…"))
        self.add_input.setObjectName("mediaOps.addInput")
        self.add_input.clicked.connect(self._choose_inputs)
        self.remove_input = QPushButton(tr("Remove"))
        self.remove_input.setObjectName("mediaOps.removeInput")
        self.remove_input.clicked.connect(self._remove_inputs)
        buttons.addWidget(self.add_input)
        buttons.addWidget(self.remove_input)
        buttons.addStretch(1)
        row.addLayout(buttons)
        form.addRow(tr("Input files:"), row)
        self.work_dir = QLineEdit()
        self.work_dir.setObjectName("mediaOps.workDir")
        browse_dir = QPushButton(tr("Browse…"))
        browse_dir.setObjectName("mediaOps.browseWorkDir")
        browse_dir.clicked.connect(self._choose_work_dir)
        row = QHBoxLayout()
        row.addWidget(self.work_dir, 1)
        row.addWidget(browse_dir)
        form.addRow(tr("Work folder:"), row)
        self.output = QLineEdit()
        self.output.setObjectName("mediaOps.output")
        self.output_row = QWidget()
        orow = QHBoxLayout(self.output_row)
        orow.setContentsMargins(0, 0, 0, 0)
        orow.addWidget(self.output, 1)
        self.output_label = QLabel(tr("Output file name:"))
        form.addRow(self.output_label, self.output_row)
        outer.addLayout(form)
        self.params_form = QFormLayout()
        self.params_box = QWidget()
        self.params_box.setObjectName("mediaOps.params")
        self.params_box.setLayout(self.params_form)
        outer.addWidget(self.params_box)
        outer.addStretch(1)
        self.doctor_view = QPlainTextEdit()
        self.doctor_view.setObjectName("mediaOps.doctor")
        self.doctor_view.setReadOnly(True)
        self.doctor_view.setMaximumHeight(120)
        outer.addWidget(self.doctor_view)
        bottom = QHBoxLayout()
        self.check_install = QPushButton(tr("Check Installation"))
        self.check_install.setObjectName("mediaOps.checkInstall")
        self.check_install.clicked.connect(self.run_doctor)
        self.run_button = QPushButton(tr("Run"))
        self.run_button.setObjectName("mediaOps.run")
        self.run_button.setDefault(True)
        self.run_button.clicked.connect(self.submit)
        bottom.addWidget(self.check_install)
        bottom.addStretch(1)
        bottom.addWidget(self.run_button)
        outer.addLayout(bottom)
        return page

    def _got_catalog(self, result: dict[str, Any] | None) -> None:
        ops = result.get("operations") if isinstance(result, dict) else None
        if not isinstance(ops, list):
            self.status.setText(M.error_text(None))
            return
        self.catalog = {o["operation"]: o for o in ops if isinstance(o, dict) and isinstance(o.get("operation"), str)}
        self.operation.blockSignals(True)
        self.operation.clear()
        for name in self.catalog:
            self.operation.addItem(M.operation_label(name), name)
        self.operation.blockSignals(False)
        self._operation_changed()

    def edit(self, key: str) -> QLineEdit:
        widget = self._widgets[key]
        assert isinstance(widget, QLineEdit)
        return widget

    def combo(self, key: str) -> QComboBox:
        widget = self._widgets[key]
        assert isinstance(widget, QComboBox)
        return widget

    def check(self, key: str) -> QCheckBox:
        widget = self._widgets[key]
        assert isinstance(widget, QCheckBox)
        return widget

    def current(self) -> dict[str, Any] | None:
        return self.catalog.get(self.operation.currentData())

    def _operation_changed(self) -> None:
        op = self.current()
        while self.params_form.rowCount():
            self.params_form.removeRow(0)
        self._widgets = {}
        if op is None:
            return
        needs_output = op.get("output") != "none"
        self.output_label.setVisible(needs_output)
        self.output_row.setVisible(needs_output)
        for p in op.get("params", []):
            key = p.get("key")
            kind = _kind(p.get("type"))
            if not isinstance(key, str):
                continue
            widget: QWidget
            if kind == "flag":
                widget = QCheckBox()
            elif kind == "choice":
                box = QComboBox()
                box.addItem("", "")
                for value in p["type"]["oneOf"]:
                    box.addItem(M.choice_label(value) if key != "platform" else value, value)
                widget = box
            else:
                widget = QLineEdit()
            widget.setObjectName(f"mediaOps.param.{key}")
            self._widgets[key] = widget
            label = M.param_label(op["operation"], key)
            if isinstance(widget, QCheckBox):
                widget.setText(label)
                self.params_form.addRow("", widget)
            else:
                self.params_form.addRow(label + ":", widget)
        # widgets added to a window that is already shown stay hidden until their parent is shown again
        self.params_box.hide()
        self.params_box.show()

    # ----- the inputs -----
    def _choose_inputs(self) -> None:
        paths, _filter = QFileDialog.getOpenFileNames(self, tr("Add…"))
        self.add_inputs(paths)

    def add_inputs(self, paths: list[str]) -> None:
        for path in paths:
            if path and path not in self._paths:
                self._paths.append(path)
                self.inputs.addItem(path)
        if not self.work_dir.text() and self.input_paths():
            self.work_dir.setText(self.input_paths()[0].rsplit("/", 1)[0] or "/")

    def input_paths(self) -> list[str]:
        return list(self._paths)

    def _remove_inputs(self) -> None:
        for item in self.inputs.selectedItems():
            row = self.inputs.row(item)
            self.inputs.takeItem(row)
            del self._paths[row]

    def _choose_work_dir(self) -> None:
        path = QFileDialog.getExistingDirectory(self, tr("Work folder:"), self.work_dir.text())
        if path:
            self.work_dir.setText(path)

    # ----- the installation -----
    def run_doctor(self) -> None:
        self._cli(["media-ops", "doctor"], lambda answer, _code, _err: self._got_doctor(answer))

    def _got_doctor(self, result: dict[str, Any] | None) -> None:
        checks = result.get("checks") if isinstance(result, dict) else None
        if not isinstance(checks, list):
            self.status.setText(M.error_text(None))
            return
        lines = [f"{M.doctor_status(c.get('status'))}: {M.doctor_label(c.get('id'))}" for c in checks if isinstance(c, dict)]
        ok = bool(result.get("ok")) if isinstance(result, dict) else False
        self.doctor_view.setPlainText("\n".join(lines))
        self.status.setText(tr("The installation is ready.") if ok else tr("The installation has a problem."))

    # ----- run -----
    def request(self) -> tuple[dict[str, Any] | None, str]:
        """The request of the form, or (None, the reason the user sees)."""
        op = self.current()
        if op is None:
            return None, tr("The list of operations is not available yet.")
        inputs = self.input_paths()
        minimum = op.get("inputs", [1, 1])[0]
        if len(inputs) < minimum:
            return None, tr("Add at least one input file.")
        work = self.work_dir.text().strip()
        if not work:
            return None, tr("Choose a work folder.")
        output = self.output.text().strip()
        paths = [*inputs, work, output]
        if not all(M.utf8_ok(p) for p in paths):
            return None, tr("A file name cannot be used. Rename the file and try again.")
        values: dict[str, Any] = {}
        for p in op.get("params", []):
            key = p.get("key")
            widget = self._widgets.get(key)
            kind = _kind(p.get("type"))
            if widget is None or not isinstance(key, str):
                continue
            try:
                value = self._value(kind, widget, work)
            except M.NumberError as exc:
                return None, fmt(tr("“{value}” is not a valid number for “{name}”."), value=str(exc), name=M.param_label(op["operation"], key))
            if value not in (None, "", False):
                values[key] = value
        spec = op.get("output")
        unless = spec.get("requiredUnless") if isinstance(spec, dict) else None
        needs_output = spec == "required" or (isinstance(spec, dict) and not values.get(unless if isinstance(unless, str) else ""))
        if needs_output and not output:
            return None, tr("Choose an output file name.")
        out_path = f"{work.rstrip('/')}/{output}" if output and needs_output else ""
        return M.build_request(op, inputs, work, out_path, values), ""

    def _value(self, kind: str, widget: QWidget, work: str) -> Any:
        if isinstance(widget, QCheckBox):
            return widget.isChecked()
        if isinstance(widget, QComboBox):
            return widget.currentData()
        text = widget.text().strip() if isinstance(widget, QLineEdit) else ""
        if not text:
            return None
        if kind in ("int", "num"):
            return M.canonical_number(M.parse_number(text, self._locale))
        if kind == "time":
            return M.canonical_time(text, self._locale)
        if kind == "file":
            return f"{work.rstrip('/')}/{text}"
        return text

    def submit(self) -> None:
        request, reason = self.request()
        if request is None:
            self.status.setText(reason)
            return
        op = self.current() or {}
        job = M.Job(op=request["operation"], inputs=request["inputs"], output=request.get("output", ""), started=time.monotonic())
        job.request = request
        job.role = str(op.get("role", ""))
        self.jobs.append(job)
        self._add_row(job)
        self.tabs.setCurrentIndex(1)
        self._timer.start()
        self._gate(job)

    def _gate(self, job: M.Job) -> None:
        """Ask the task queue whether the machine has room (``tasks.check``, nothing is reserved): start, wait with
        the engine's reasons in Details, or never (this machine cannot run it)."""
        ram, cpu = M.need_for(job.role)

        def answered(result: Any, _blob: bytes | None = None) -> None:
            verdict = result.get("verdict") if isinstance(result, dict) else None
            if job.final() or job.id is not None:
                return
            if verdict == "start":
                self._start(job)
                return
            reasons = result.get("reasons") if isinstance(result, dict) else None
            text = "; ".join(str(r) for r in reasons) if isinstance(reasons, list) else ""
            job.detail = M.details(text)
            if verdict == "never":
                job.apply({"status": "failed", "error": {"kind": "limit", "message": text}}, time.monotonic())
            elif verdict == "wait":
                job.state = "waiting"
            else:
                self._failed(job)
            self._refresh_row(job)

        if self.engine is None:
            self._start(job)
            return
        self.engine.execute(
            "tasks.check", {"class": "background", "ramBytes": ram, "cpuMilli": cpu}, on_reply=answered, on_error=lambda _m: self._failed(job)
        )

    def _start(self, job: M.Job) -> None:
        """Start ``cfa4-cli media-ops run`` for the job."""
        text = json.dumps(job.request, ensure_ascii=False)
        job.id = len(self.jobs)  # started: the row is no longer asked about its room
        job.state = "running"
        job.started = time.monotonic()
        index = self.jobs.index(job)

        def done(answer: dict[str, Any] | None, code: int, stderr: bytes) -> None:
            self._running.pop(index, None)
            self._finish(job, answer, code, stderr)

        proc = self._cli(["media-ops", "run", "--cancel-on-stdin", text], done, keep_open=True)
        if proc is not None:
            self._running[index] = proc
        self._refresh_row(job)

    def _finish(self, job: M.Job, answer: dict[str, Any] | None, code: int, stderr: bytes) -> None:
        """The run ended: its answer is the tool's JSON (exit 0 done, 1 failed, 2 refused); anything else is a failure
        shown as the generic sentence, the program's own words only in Details (I18N-6)."""
        now = time.monotonic()
        if answer is not None and code in (0, 1, 2) and isinstance(answer.get("status"), str):
            job.apply(answer, now)
        else:
            job.apply({"status": "failed", "error": {"kind": "failed", "message": stderr.decode("utf-8", "replace")}}, now)
        self._refresh_row(job)
        if not self.active():
            self._timer.stop()
            self.status.setText("")

    def _failed(self, job: M.Job | None = None) -> None:
        """The engine or the program could not be asked or answered unusably: a generic sentence, never raw text."""
        if job is not None:
            job.apply({"status": "failed", "error": {"kind": "failed", "message": ""}}, time.monotonic())
            self._refresh_row(job)
        self.status.setText(M.error_text(None))

    # ----- the Job Monitor tab -----
    def _build_monitor_tab(self) -> QWidget:
        page = QWidget()
        outer = QVBoxLayout(page)
        self.table = QTableWidget(0, 4)
        self.table.setObjectName("mediaOps.jobs")
        self.table.setHorizontalHeaderLabels([tr("Operation"), tr("State"), tr("Elapsed"), tr("Result")])
        self.table.horizontalHeader().setSectionResizeMode(QHeaderView.ResizeMode.Stretch)
        self.table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
        self.table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.table.itemSelectionChanged.connect(self._show_details)
        outer.addWidget(self.table, 1)
        self.cancel_button = QPushButton(tr("Cancel"))
        self.cancel_button.setObjectName("mediaOps.cancel")
        self.cancel_button.setEnabled(False)
        self.cancel_button.clicked.connect(self.cancel_selected)
        outer.addWidget(self.cancel_button, 0, Qt.AlignmentFlag.AlignRight)
        outer.addWidget(QLabel(tr("Details")))
        self.details_view = QPlainTextEdit()
        self.details_view.setObjectName("mediaOps.details")
        self.details_view.setReadOnly(True)
        self.details_view.setMaximumHeight(140)
        outer.addWidget(self.details_view)
        return page

    def _add_row(self, job: M.Job) -> None:
        """One row per job, in the order the jobs were started (the table is never sorted)."""
        row = self.table.rowCount()
        self.table.insertRow(row)
        items = [QTableWidgetItem("") for _ in range(4)]
        for column, item in enumerate(items):
            self.table.setItem(row, column, item)
        self._cells.append(items)
        self._refresh_row(job)

    def _refresh_row(self, job: M.Job) -> None:
        if job not in self.jobs:
            return
        cells = self._cells[self.jobs.index(job)]
        end = job.finished if job.final() else time.monotonic()
        cells[0].setText(M.operation_label(job.op))
        cells[1].setText(M.state_label(job.state))
        cells[2].setText(elapsed_text(end - job.started))
        cells[3].setText(job.summary() or (job.committed[0].rsplit("/", 1)[-1] if job.committed else ""))
        self._show_details()

    def selected_job(self) -> M.Job | None:
        model = self.table.selectionModel()
        rows = model.selectedRows() if model else []
        if not rows:
            return None
        index = rows[0].row()
        return self.jobs[index] if 0 <= index < len(self.jobs) else None

    def _show_details(self) -> None:
        job = self.selected_job()
        self.cancel_button.setEnabled(job is not None and not job.final())
        if job is None:
            self.details_view.setPlainText("")
            return
        self.details_view.setPlainText("\n".join([job.summary(), *job.committed, job.detail]).strip())

    def cancel_selected(self) -> None:
        """Cancel the selected job: a run still going is told on its standard input; a job that waits just ends."""
        job = self.selected_job()
        if job is None or job.final():
            return
        index = self.jobs.index(job)
        proc = self._running.get(index)
        if proc is not None:
            proc.write(b"cancel\n")
            self.status.setText(tr("Stopping…"))
        elif job.state == "waiting":
            job.apply({"status": "cancelled"}, time.monotonic())
            self._refresh_row(job)

    def active(self) -> list[M.Job]:
        return [j for j in self.jobs if not j.final()]

    def _poll(self) -> None:
        """Every half second, while a job is unfinished: ask again for the jobs that wait, show the time of the rest."""
        jobs = self.active()
        if not jobs:
            self._timer.stop()
            return
        for job in jobs:
            if job.state == "waiting" and job.id is None:
                self._gate(job)
            self._refresh_row(job)

    # ----- automation -----
    def ui_state(self) -> dict[str, Any]:
        return {
            "operation": self.operation.currentData(),
            "inputs": self.input_paths(),
            "workDir": self.work_dir.text(),
            "output": self.output.text(),
            "jobs": [{"operation": j.op, "state": j.state, "error": j.error_kind} for j in self.jobs],
        }

    def set_ui_state(self, state: dict[str, Any]) -> None:
        op = state.get("operation")
        if isinstance(op, str) and (i := self.operation.findData(op)) >= 0:
            self.operation.setCurrentIndex(i)
        if isinstance(state.get("inputs"), list):
            self.inputs.clear()
            self._paths = []
            self.add_inputs([p for p in state["inputs"] if isinstance(p, str)])
        if isinstance(state.get("workDir"), str):
            self.work_dir.setText(state["workDir"])
        if isinstance(state.get("output"), str):
            self.output.setText(state["output"])


def open_media_operations(win: Any) -> MediaOpsDialog:
    """Shows the window (one per main window); the installation is checked each time it opens."""
    dlg = getattr(win, "media_operations", None)
    if dlg is None:
        dlg = MediaOpsDialog(win, win)
        win.media_operations = dlg
    dlg.show()
    dlg.raise_()
    dlg.activateWindow()
    dlg.run_doctor()
    return dlg

