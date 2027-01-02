"""CFA4 Qt 6 Task Manager panel (ACS-5): background jobs, exports and the shared task queue in one
place, with why a task waits before it starts, time left while it runs and cancel."""

from __future__ import annotations

import os
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtCore = pytest.importorskip("PySide6.QtCore")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.panels import tasks as tm  # noqa: E402

GIB = 1 << 30


@pytest.fixture(scope="module")
def app() -> Iterator[Any]:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def child(group: Any, i: int) -> Any:
    item = group.child(i)
    assert item is not None
    return item


class FakeEngine:
    running = True

    def __init__(self) -> None:
        self.pending: list[tuple[str, dict[str, Any], Any, Any]] = []

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.pending.append((command, params or {}, on_reply, on_error))
        return len(self.pending)

    def take(self, command: str) -> tuple[Any, Any]:
        for i, (c, _p, ok, err) in enumerate(self.pending):
            if c == command:
                del self.pending[i]
                return ok, err
        raise AssertionError(f"no pending {command}")


JOBS = [
    {"id": 1, "label": "Proxy", "progress": 0.5, "etaSeconds": 75, "status": "", "finished": False},
    {"id": 2, "label": "Scene detection", "progress": 0, "status": "Waiting: not enough memory (needs 2.0 GiB)", "finished": False},
    {"id": 3, "label": "Transcode", "finished": True, "result": {"error": "cancelled"}},
]
EXPORTS = {"items": [
    {"id": 7, "sequenceName": "Main", "status": "encoding", "etaSeconds": 3700},
    {"id": 8, "sequenceName": "Trailer", "status": "ready", "waitingFor": ["VRAM: needs 6.0 GiB"]},
    {"id": 9, "sequenceName": "Old", "status": "done"},
]}
TASKS = [
    {"id": "export-1", "label": "Export: Main", "state": "running", "class": "finalRender", "ramBytes": 4 * GIB, "cpuMilli": 4000, "waitingFor": []},
    {"id": "job-2", "state": "waiting", "class": "background", "ramBytes": 2 * GIB, "cpuMilli": 1000, "waitingFor": ["not enough memory"]},
]


def test_rows_from_hostile_replies_never_raise() -> None:
    for bad in (None, 3, "x", [None, 1, "a"], {"items": "no"}, [{"progress": "nan", "etaSeconds": float("inf")}]):
        tm.job_rows(bad)
        tm.export_rows(bad)
        tm.task_rows(bad)
    row = tm.job_rows([{"id": 1, "progress": 1e300, "etaSeconds": float("nan")}])[0]
    assert (row["state"], row["eta"]) == ("running", "")
    assert len(tm.job_rows([{"id": i} for i in range(tm.MAX_ROWS + 50)])) == tm.MAX_ROWS


def test_rows_say_why_a_task_waits_and_how_long_one_runs() -> None:
    jobs = tm.job_rows(JOBS)
    assert [(r["state"], r["eta"]) for r in jobs] == [("running", "1:15"), ("waiting", ""), ("cancelled", "")]
    assert jobs[1]["detail"] == "not enough memory (needs 2.0 GiB)"
    assert [a[3:] for a in jobs[0]["actions"]] == [("jobs.cancel", {"job": 1})] and jobs[2]["actions"] == []
    exports = tm.export_rows(EXPORTS)
    assert [(r["state"], r["eta"]) for r in exports] == [("encoding", "1:01:40"), ("waiting", ""), ("done", "")]
    assert exports[1]["detail"] == "VRAM: needs 6.0 GiB" and [a[3:] for a in exports[1]["actions"]] == [("export.queue.cancel", {"id": 8})]
    queue = tm.task_rows(TASKS)
    assert queue[0]["detail"] == "Final render · 4.0 GiB · 4 CPU" and queue[1]["detail"] == "not enough memory"
    assert [r["name"] for r in queue] == ["Export: Main", "job-2"], "the label, else the id"
    text = tm.summary(jobs + exports)
    assert text.startswith("2 running · 2 waiting") and "Scene detection waits: not enough memory" in text


def test_panel_shows_three_sources_cancels_and_survives_an_engine_without_the_queue(app: Any, tmp_path: Path) -> None:
    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    engine = FakeEngine()
    panel = tm.TaskManagerPanel(engine)
    panel.attach_settings(settings)
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    panel.resize(800, 400)
    panel.show()
    panel.watch(True)
    assert panel.poll.isActive()
    panel.refresh()  # a second poll while the first is unanswered asks nothing more
    assert sorted(c for c, *_ in engine.pending) == ["ai.job.list", "export.queue.list", "external.approval.list", "jobs.list", "tasks.list", "tasks.resources"]
    engine.take("jobs.list")[0](JOBS, None)
    engine.take("export.queue.list")[0](EXPORTS, None)
    engine.take("tasks.list")[1]("unknown command `tasks.list`")
    jobs, exports, queue = (panel.groups[k] for k in ("jobs", "exports", "queue"))
    assert (jobs.childCount(), exports.childCount()) == (2, 2), "finished ones hidden"
    assert child(jobs, 1).text(1) == "Waiting for resources" and "memory" in child(jobs, 1).text(2)
    assert queue.childCount() == 1 and child(queue, 0).text(0) == "Not reported by this engine yet."
    assert "waiting" in panel.summary.text()
    ids = [p[0] for p in panel.tree.automation_parts()]
    assert "taskManager.job.2" in ids and "taskManager.export.8" in ids
    cancel = panel.findChild(QtWidgets.QToolButton, "taskManager.export.8.cancel")
    assert cancel is not None
    cancel.click()
    assert sent == [("export.queue.cancel", {"id": 8})]

    panel.finished.setChecked(True)
    assert (jobs.childCount(), exports.childCount()) == (3, 3)
    assert settings.value("panels/taskManager/showFinished") in (True, "true")
    assert panel.findChild(QtWidgets.QToolButton, "taskManager.job.3.cancel") is None, "a finished job has no cancel"

    panel.refresh()
    engine.take("tasks.list")[0](TASKS, None)
    assert queue.childCount() == 2 and child(queue, 1).text(1) == "Waiting for resources"
    panel.watch(False)
    assert not panel.poll.isActive()
    panel.close()


def test_task_manager_is_a_window_panel() -> None:
    from cfa4_qt.window_menu import PANELS

    assert "Task Manager" in [p.title for p in PANELS]


MISSED = {"id": "queue-start-3", "label": "Start the export queue", "state": "paused", "class": "finalRender", "startAt": 1_763_100_000_000,
          "needsDecision": True, "decisions": ["runNow", "nextSlot", "cancel"], "waitingFor": []}


def test_a_missed_start_offers_the_users_decisions(app: Any) -> None:
    row = tm.task_rows([MISSED, {**MISSED, "id": "s", "state": "scheduled", "needsDecision": False, "decisions": []}])
    assert row[0]["state"] == "decide" and row[0]["detail"].startswith("Missed its start at ")
    assert [a[0] for a in row[0]["actions"]] == ["runNow", "nextSlot", "cancel"]
    assert row[0]["actions"][1][3:] == ("tasks.decide", {"id": "queue-start-3", "action": "nextSlot"})
    assert row[1]["detail"].startswith("Starts at ") and row[1]["actions"] == []
    # hostile: a decision the engine did not offer, a non-string id, an absurd time
    odd = tm.task_rows([{**MISSED, "decisions": ["runNow", "explode"], "startAt": 1e30}, {**MISSED, "id": 5}])
    assert [a[0] for a in odd[0]["actions"]] == ["runNow"] and odd[0]["detail"] == "Missed its start"
    assert odd[1]["actions"] == [] and odd[1]["state"] == "paused"

    engine = FakeEngine()
    panel = tm.TaskManagerPanel(engine)
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    panel.show()
    panel.refresh()
    engine.take("jobs.list")[0]([], None)
    engine.take("export.queue.list")[0]({"items": []}, None)
    engine.take("tasks.list")[0]([MISSED], None)
    assert child(panel.groups["queue"], 0).text(1) == "Needs your decision"
    run = panel.findChild(QtWidgets.QToolButton, "taskManager.task.queue-start-3.runNow")
    assert run is not None and panel.findChild(QtWidgets.QToolButton, "taskManager.task.queue-start-3.cancel") is not None
    run.click()
    assert sent == [("tasks.decide", {"id": "queue-start-3", "action": "runNow"})]
    panel.close()


def test_a_job_the_engine_can_hold_gets_a_pause_and_a_resume_button(app: Any) -> None:
    """D-1b (CFA4-UNREAL-CAPABILITY-ADAPTATION-001): ``pausable`` jobs of ``jobs.list`` show
    Pause (``render.pause``) and, once ``paused``, Resume (``render.resume``) before Cancel; a job
    the engine cannot hold, or an engine without the fields, gets Cancel only."""
    rows = tm.job_rows([
        {"id": 1, "label": "Export", "progress": 0.4, "pausable": True},
        {"id": 2, "label": "Export", "progress": 0.4, "pausable": True, "paused": True},
        {"id": 3, "label": "Proxy", "progress": 0.1},
        {"id": 4, "label": "Export", "pausable": "yes", "paused": 1},
        {"id": 5, "label": "Export", "pausable": True, "paused": True, "finished": True},
    ])
    assert [r["state"] for r in rows] == ["running", "paused", "running", "running", "succeeded"]
    assert [[a[3:] for a in r["actions"]] for r in rows] == [
        [("render.pause", {"job": 1}), ("jobs.cancel", {"job": 1})],
        [("render.resume", {"job": 2}), ("jobs.cancel", {"job": 2})],
        [("jobs.cancel", {"job": 3})],
        [("jobs.cancel", {"job": 4})],
        [],
    ]
    assert rows[1]["detail"].startswith("40 %") and tm.state_label("paused") == "Paused"

    panel = tm.TaskManagerPanel(FakeEngine())
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    panel.set_source("jobs", rows)
    panel.redraw()
    for name in ("taskManager.job.1.pause", "taskManager.job.2.resume"):
        button = panel.findChild(QtWidgets.QToolButton, name)
        assert button is not None, name
        button.click()
    assert sent == [("render.pause", {"job": 1}), ("render.resume", {"job": 2})]


def test_the_header_shows_free_and_reserved_resources_and_says_unknown(app: Any) -> None:
    engine = FakeEngine()
    panel = tm.TaskManagerPanel(engine)
    panel.show()
    panel.refresh()
    full = {"ramFreeBytes": 20 * GIB, "ramReservedBytes": 2 * GIB, "cpuBudgetMilli": 7000, "cpuReservedMilli": 1000,
            "gpus": [{"node": "renderD128", "vramFreeBytes": None, "vramReservedBytes": 0}]}
    engine.take("tasks.resources")[0](full, None)
    text = panel.resources.text()
    assert panel.resources.isVisible()
    assert "20.0 GiB" in text and "1 of 7" in text and "renderD128: free VRAM unknown, reserved 0.0 GiB" in text
    assert "unknown" in tm.resources_line({}) and tm.resources_line("x") == ""

    panel.refresh()
    engine.take("tasks.resources")[1]("unknown command `tasks.resources`")
    assert not panel.resources.isVisible()
    panel.close()


ASKS = {"id": "queue-start-1", "label": "Start the export queue", "state": "paused", "needsDecision": True, "decisions": ["runNow", "cancel"], "waitingFor": []}
PENDING = {"pending": [{"request_id": "r-1", "provider_name": "Video site", "host": "example.org"}, {"request_id": None}]}


def test_the_decision_group_collects_each_source_and_approves_nothing(app: Any) -> None:
    engine = FakeEngine()
    panel = tm.TaskManagerPanel(engine)
    sent: list[tuple[str, dict[str, Any]]] = []
    opened: list[str] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    panel.open_approval.connect(opened.append)
    group = panel.groups["decisions"]
    assert group.isHidden(), "nothing waits"

    panel.set_source("queue", tm.task_rows([ASKS]))
    assert not group.isHidden() and group.childCount() == 1
    panel.set_source("approvals", tm.approval_rows(PENDING))
    assert [child(group, i).text(0) for i in range(group.childCount())] == ["Start the export queue", "External request: Video site"]
    assert all(e[0] != "external.approval.decide" for e in engine.pending)

    open_request = panel.findChild(QtWidgets.QToolButton, "taskManager.decision.external.r-1.open")
    assert open_request is not None
    open_request.click()
    show_task = panel.findChild(QtWidgets.QToolButton, "taskManager.decision.task.queue-start-1.open")
    assert show_task is not None
    show_task.click()
    assert opened == ["r-1"] and sent == [], "the group only opens"
    current = panel.tree.currentItem()
    assert current is not None and current.data(0, QtCore.Qt.ItemDataRole.UserRole) == "taskManager.task.queue-start-1"


def test_a_missing_decision_command_does_not_hide_the_other_source(app: Any) -> None:
    panel = tm.TaskManagerPanel(FakeEngine())
    panel.set_unavailable("approvals", "unknown command `external.approval.list`")
    panel.set_source("queue", tm.task_rows([ASKS]))
    assert panel.groups["decisions"].childCount() == 1
    panel.set_unavailable("queue", "unknown command `tasks.list`")
    panel.set_source("approvals", tm.approval_rows(PENDING))
    assert panel.groups["decisions"].childCount() == 1
    for bad in (None, 3, "x", {"pending": "no"}, {"pending": [None, {"request_id": 4}]}):
        assert tm.approval_rows(bad) == []


def test_the_task_manager_shows_a_disabled_pause_with_the_reason_for_a_job_that_cannot_hold(app: Any) -> None:
    """N-4: ``pausable: false`` gives a Pause action without a command; the button is disabled and its
    tooltip carries the reason, and clicking it sends nothing. A job without the field gets Cancel only."""
    rows = tm.job_rows([{"id": 1, "label": "Export", "progress": 0.2, "pausable": False}, {"id": 2, "label": "Proxy", "progress": 0.2}])
    assert [a[0] for a in rows[0]["actions"]] == ["pause", "cancel"]
    assert rows[0]["actions"][0][3] == "" and rows[0]["actions"][0][4]["disabled"]
    assert [a[0] for a in rows[1]["actions"]] == ["cancel"]

    panel = tm.TaskManagerPanel(FakeEngine())
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    panel.set_source("jobs", rows)
    panel.redraw()
    pause = panel.findChild(QtWidgets.QToolButton, "taskManager.job.1.pause")
    assert pause is not None and not pause.isEnabled()
    assert rows[0]["actions"][0][4]["disabled"] in pause.toolTip()
    pause.click()
    assert sent == []
    cancel = panel.findChild(QtWidgets.QToolButton, "taskManager.job.1.cancel")
    assert cancel is not None and cancel.isEnabled()


def test_history_is_read_only_when_opened_and_says_when_it_is_not_available(app: Any) -> None:
    engine = FakeEngine()
    panel = tm.TaskManagerPanel(engine)
    panel.resize(800, 400)
    panel.show()
    panel.watch(True)
    history = panel.groups["history"]
    assert not history.isExpanded()
    assert "tasks.history" not in [c for c, *_ in engine.pending], "collapsed: not read"
    assert ("taskManager.group.history", "collapsed") in [(p[0], p[2]) for p in panel.tree.automation_parts()]
    history.setExpanded(True)
    assert [p for c, p, *_ in engine.pending if c == "tasks.history"] == [{"limit": tm.HISTORY_ROWS}]
    reply = {
        "entries": [
            {"id": "job-1", "session": "7-1", "state": "interrupted", "name": "Proxy", "error": None, "updatedAt": 1_700_000_000_000},
            {"id": "job-2", "session": "7-1", "state": "failed", "name": None, "error": "disk full", "updatedAt": 0},
        ],
        "skipped": 1,
    }
    engine.take("tasks.history")[0](reply, None)
    assert [child(history, i).text(0) for i in range(history.childCount())] == ["Proxy", "job-2", "1 unreadable records left out"]
    assert child(history, 0).text(1) == "Stopped with the engine"
    assert child(history, 1).text(2).endswith("disk full")
    assert panel.tree.itemWidget(child(history, 0), tm.ACTION_COL) is None, "history offers nothing to run"

    panel._read_history()
    engine.take("tasks.history")[1]("the task history is not available")
    assert history.childCount() == 1 and child(history, 0).text(0).startswith("Not available:")
    panel.watch(False)
    panel.close()


def test_history_rows_from_hostile_replies() -> None:
    for bad in (None, 3, "x", {"entries": "no", "skipped": "nan"}, {"entries": [None, 1]}):
        assert [r["id"] for r in tm.history_rows(bad)] == ["none"]

def test_a_task_that_has_not_started_can_move_earlier_or_later(app: Any) -> None:
    engine = FakeEngine()
    panel = tm.TaskManagerPanel(engine)
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    task = {"id": "job-2", "state": "waiting", "class": "background", "priority": "normal", "version": 3, "waitingFor": ["not enough memory"]}
    panel.set_source("queue", tm.task_rows([task]))
    earlier = panel.findChild(QtWidgets.QToolButton, "taskManager.task.job-2.earlier")
    assert earlier is not None and panel.findChild(QtWidgets.QToolButton, "taskManager.task.job-2.later") is not None
    earlier.click()
    assert sent == [("tasks.setPriority", {"id": "job-2", "version": 3, "priority": "high"})]

    # a newer version replaces the buttons, so a click never sends the old one
    panel.set_source("queue", tm.task_rows([{**task, "priority": "high", "version": 4}]))
    app.processEvents()
    QtWidgets.QApplication.sendPostedEvents(None, QtCore.QEvent.Type.DeferredDelete)
    assert panel.findChild(QtWidgets.QToolButton, "taskManager.task.job-2.earlier") is None, "already the highest"
    later = panel.findChild(QtWidgets.QToolButton, "taskManager.task.job-2.later")
    assert later is not None
    later.click()
    assert sent[-1] == ("tasks.setPriority", {"id": "job-2", "version": 4, "priority": "normal"})
    assert "High priority" in child(panel.groups["queue"], 0).text(2)
    assert tm.task_rows([{**task, "state": "running"}])[0]["actions"] == []


def test_ai_jobs_waiting_for_approval_are_shown_without_an_action(app: Any) -> None:
    reply = {"jobs": [
        {"id": "ai-1", "label": "Matte", "state": "waiting", "pendingApprovals": [1, 2]},
        {"id": "ai-2", "label": "Nothing to ask", "state": "running", "pendingApprovals": []},
        {"id": "ai-3", "label": "Cancelled", "state": "cancelled", "pendingApprovals": [1]},
    ]}
    panel = tm.TaskManagerPanel(FakeEngine())
    panel.set_source("ai", tm.ai_job_rows(reply))
    group = panel.groups["decisions"]
    assert group.childCount() == 1 and not group.isHidden()
    assert child(group, 0).text(0) == "Matte" and "1, 2" in child(group, 0).text(2)
    assert tm.ai_job_rows(reply)[0]["actions"] == []
    panel.set_unavailable("ai", "unknown command `ai.job.list`")
    assert group.isHidden()
    for bad in (None, 3, {"jobs": "no"}, {"jobs": [None, {"id": 4}, {"id": "x", "pendingApprovals": ["1", True]}]}):
        assert tm.ai_job_rows(bad) == []


@pytest.mark.parametrize(
    ("outlook", "shown"),
    [
        ("normal", "Normal duration"),
        ("slower", "Slower than usual"),
        ("veryLong", "Very long (still possible)"),
        ("notExecutableNow", "Cannot run now: not enough Ram on this machine"),
        (None, ""),  # the estimate is unknown: no category
    ],
)
def test_a_waiting_task_shows_its_time_category(app: Any, outlook: str | None, shown: str) -> None:
    engine = FakeEngine()
    panel = tm.TaskManagerPanel(engine)
    panel.show()
    waiting = {"id": "t1", "label": "Analysis", "state": "waiting", "class": "background", "ramBytes": GIB, "cpuMilli": 1000, "waitingFor": ["memory"]}
    running = {**waiting, "id": "t2", "state": "running"}
    panel.set_source("queue", tm.task_rows([waiting, {**waiting, "id": "t3"}, running]))
    panel.refresh()
    asked = [e for e in engine.pending if e[0] == "tasks.check"]
    assert len(asked) == 1, "one question per different request, none for a running task"
    reasons = ["not enough Ram on this machine"] if outlook == "notExecutableNow" else []
    engine.take("tasks.check")[0]({"verdict": "wait", "reasons": reasons, "ahead": 0, "outlook": outlook}, None)
    queue = panel.groups["queue"]
    expected = f"{shown} · memory" if shown else "memory"
    assert (child(queue, 0).text(2), child(queue, 1).text(2), child(queue, 2).text(2)) == (expected, expected, "memory")
    panel.close()


BROKEN_CHECKS: list[Any] = [None, [], {}, {"outlook": 3}, {"outlook": "soon"}]


def test_a_broken_check_reply_shows_no_category(app: Any) -> None:
    assert [tm.outlook_note(r) for r in BROKEN_CHECKS] == [""] * len(BROKEN_CHECKS)
