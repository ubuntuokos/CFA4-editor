"""Desktop notifications for long work (CFA4-TASK-CONTROL-CENTER-001 T4), with a fake engine and
a fake notifier."""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

import pytest

pytest.importorskip("PySide6")

from PySide6.QtWidgets import QApplication, QWidget  # noqa: E402

from cfa4_qt.notify import PREF, PortalNotifier, WorkNotifier, safe_text  # noqa: E402


@pytest.fixture(scope="module")
def app() -> Any:
    return QApplication.instance() or QApplication([])


class FakeEngine:
    running = True

    def __init__(self) -> None:
        self.replies: dict[str, Any] = {"jobs.list": [], "export.queue.list": {"items": []}, "tasks.list": [], "external.approval.list": {"pending": []}, "ai.job.list": {"jobs": []}, "prefs.get": True}
        self.missing: set[str] = set()

    def execute(self, command: str, params: dict[str, Any], on_reply: Callable[..., None] | None = None, on_error: Callable[[str], None] | None = None) -> int:
        if command == "prefs.get":
            assert params == {"key": PREF}
        if command in self.missing:
            assert on_error is not None
            on_error("unknown command")
        elif on_reply is not None:
            on_reply(self.replies[command], None)
        return 1


class Rig:
    def __init__(self) -> None:
        self.engine = FakeEngine()
        self.now = 0.0
        self.active = False
        self.sent: list[tuple[str, str, str]] = []
        self.notifier = WorkNotifier(self.engine, send=lambda i, t, b: self.sent.append((i, t, b)), active=lambda: self.active, clock=lambda: self.now)

    def at(self, seconds: float) -> None:
        self.now = seconds
        self.notifier.poll()


def job(jid: int = 1, finished: bool = False, error: str | None = None, label: str = "Proxy") -> dict[str, Any]:
    result = {"error": error} if error else {} if finished else None
    return {"id": jid, "label": label, "finished": finished, "result": result, "status": "", "progress": 0.5}


def test_long_job_is_announced_once(app: Any) -> None:
    rig = Rig()
    rig.engine.replies["jobs.list"] = [job()]
    rig.at(0)
    rig.engine.replies["jobs.list"] = [job(finished=True)]
    rig.at(31)
    rig.at(36)
    assert rig.sent == [("cfa4-job-1", "Proxy", "Done")]


def test_failure_is_announced_without_the_error_or_a_path(app: Any) -> None:
    rig = Rig()
    rig.engine.replies["jobs.list"] = [job(label="Export /home/someone/My Films/cut.mp4")]
    rig.at(0)
    rig.engine.replies["jobs.list"] = [job(finished=True, error="cannot write /home/someone/x", label="Export /home/someone/My Films/cut.mp4")]
    rig.at(40)
    assert rig.sent == [("cfa4-job-1", "Export cut.mp4", "Failed")]


@pytest.mark.parametrize(("seconds", "active", "error", "wanted"), [(10, False, None, True), (60, True, None, True), (60, False, "cancelled", True), (60, False, None, False)])
def test_short_watched_cancelled_or_turned_off_stays_quiet(app: Any, seconds: float, active: bool, error: str | None, wanted: bool) -> None:
    rig = Rig()
    rig.engine.replies["prefs.get"] = wanted
    rig.engine.replies["jobs.list"] = [job()]
    rig.at(0)
    rig.active = active
    rig.engine.replies["jobs.list"] = [job(finished=True, error=error)]
    rig.at(seconds)
    assert rig.sent == []


def test_job_seen_when_it_is_named(app: Any) -> None:
    rig = Rig()
    rig.notifier.job_started(1)
    rig.engine.replies["jobs.list"] = [job(finished=True)]
    rig.at(45)
    assert [s[2] for s in rig.sent] == ["Done"]


def test_queued_export_counts_from_its_start_and_its_job_stays_quiet(app: Any) -> None:
    rig = Rig()
    item = {"id": 7, "status": "ready", "sequenceName": "Cut 1", "job": None, "waitingFor": []}
    rig.engine.replies["export.queue.list"] = {"items": [item]}
    rig.at(0)  # not started yet
    item.update(status="encoding", job=3)
    rig.engine.replies["jobs.list"] = [job(3)]
    rig.at(1000)
    item.update(status="done")
    rig.engine.replies["jobs.list"] = [job(3, finished=True)]
    rig.at(1031)
    assert rig.sent == [("cfa4-export-7", "Cut 1", "Done")]


def test_new_decisions_once_and_a_missing_command_leaves_the_others(app: Any) -> None:
    rig = Rig()
    rig.engine.missing = {"tasks.list"}
    rig.engine.replies["external.approval.list"] = {"pending": [{"request_id": "r1", "provider_name": "Example", "host": "example.org"}]}
    rig.at(0)
    rig.at(5)
    assert rig.sent == [("cfa4-external.r1", "External request: Example", "Needs your decision")]
    rig.engine.missing = set()
    rig.engine.replies["tasks.list"] = [{"id": "t1", "label": "Night render", "state": "scheduled", "needsDecision": True}]
    rig.at(10)
    rig.at(15)
    assert rig.sent[1:] == [("cfa4-task.t1", "Night render", "Needs your decision")]


def test_an_ai_step_to_approve_is_announced_once(app: Any) -> None:
    rig = Rig()
    rig.engine.replies["ai.job.list"] = {"jobs": [{"id": "ai-1", "label": "Matte", "state": "waiting", "pendingApprovals": [1]}]}
    rig.at(0)
    rig.at(5)
    assert rig.sent == [("cfa4-ai.ai-1", "Matte", "Needs your decision")]


def test_a_decision_seen_while_active_is_not_repeated(app: Any) -> None:
    rig = Rig()
    rig.active = True
    rig.engine.replies["external.approval.list"] = {"pending": [{"request_id": "r1", "provider_name": "Example", "host": "example.org"}]}
    rig.at(0)
    rig.active = False
    rig.at(5)
    assert rig.sent == []


def test_safe_text_drops_directories_only() -> None:
    assert safe_text("file:///a/b/c.mov") == "c.mov"
    assert safe_text("Proxy ~/v/a.mov") == "Proxy a.mov"
    assert safe_text("Scale 4/3 to 16/9") == "Scale 4/3 to 16/9"
    assert len(safe_text("x" * 999)) == 200


def test_without_a_session_bus_the_window_asks_for_attention(app: Any, monkeypatch: pytest.MonkeyPatch) -> None:
    from PySide6.QtDBus import QDBusConnection

    class NoBus:
        def isConnected(self) -> bool:
            return False

    monkeypatch.setattr(QDBusConnection, "sessionBus", staticmethod(NoBus))
    asked: list[bool] = []
    window = QWidget()
    PortalNotifier(lambda: asked.append(True), window)("cfa4-job-1", "Proxy", "Done")
    assert asked == [True]
