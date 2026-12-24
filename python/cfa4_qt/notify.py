"""Desktop notifications for long work (CFA4-TASK-CONTROL-CENTER-001 T4).

While no CFA4 window is active, a job or export that took more than 30 seconds and ended or failed,
and a decision that starts to wait for the user (a missed scheduled start, an external request),
is announced once through the XDG ``org.freedesktop.portal.Notification`` portal. Without the
portal the window only asks for attention (``QApplication.alert``). The text holds the work's name
and the outcome, never a whole path. Settings ▸ General turns it off.

The engine reports no start time, so a duration is counted from when the work was first seen.
"""

from __future__ import annotations

import re
import time
from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QObject, QTimer
from PySide6.QtWidgets import QApplication, QWidget

from .i18n import tr
from .panels.tasks import WAITING, export_rows, job_rows, task_rows

PREF = "general.desktopNotifications"
LONG_S = 30.0
POLL_MS = 5000
MAX_TEXT = 200
_DIRECTORIES = re.compile(r"(?<![\w.])(?:file://)?~?/(?:[^/\n]*/)+")
_OUTCOMES = {"succeeded": "Done", "done": "Done", "failed": "Failed"}

# (notification id, title, body)
Send = Callable[[str, str, str], None]


def safe_text(text: str) -> str:
    """``text`` without the directories of any path in it, bounded."""
    return _DIRECTORIES.sub("", text).strip()[:MAX_TEXT]


class PortalNotifier(QObject):
    """Sends through the notification portal; ``fallback`` when there is none."""

    SERVICE = "org.freedesktop.portal.Desktop"
    PATH = "/org/freedesktop/portal/desktop"
    INTERFACE = "org.freedesktop.portal.Notification"

    def __init__(self, fallback: Callable[[], None], parent: QObject | None = None) -> None:
        super().__init__(parent)
        self.fallback = fallback

    def __call__(self, notification_id: str, title: str, body: str) -> None:
        try:
            from PySide6.QtDBus import QDBusConnection, QDBusMessage, QDBusPendingCallWatcher
        except ImportError:
            self.fallback()
            return
        bus = QDBusConnection.sessionBus()
        if not bus.isConnected():
            self.fallback()
            return
        message = QDBusMessage.createMethodCall(self.SERVICE, self.PATH, self.INTERFACE, "AddNotification")
        message.setArguments([notification_id, {"title": title, "body": body}])
        watcher = QDBusPendingCallWatcher(bus.asyncCall(message), self)

        def done(finished: QDBusPendingCallWatcher) -> None:
            if finished.isError():
                self.fallback()
            finished.deleteLater()

        watcher.finished.connect(done)


def _window_active() -> bool:
    return QApplication.activeWindow() is not None


class WorkNotifier(QObject):
    """Follows the engine's work and decisions and announces what the user is not watching."""

    def __init__(
        self,
        engine: Any,
        window: QWidget | None = None,
        send: Send | None = None,
        active: Callable[[], bool] = _window_active,
        clock: Callable[[], float] = time.monotonic,
    ) -> None:
        super().__init__(window)
        self.engine = engine
        self.active = active
        self.clock = clock
        self.send: Send = send or PortalNotifier((lambda: QApplication.alert(window)) if window is not None else (lambda: None), self)
        self.timer = QTimer(self)
        self.timer.setInterval(POLL_MS)
        self.timer.timeout.connect(self.poll)
        self.reset()

    def reset(self) -> None:
        """Forget everything (a new engine counts its job ids again)."""
        self.started_at: dict[str, float] = {}  # work seen running or waiting
        self.decisions: set[str] = set()  # decisions already seen waiting
        self.export_jobs: set[int] = set()  # jobs the Export Queue announces
        self.pending: set[str] = set()

    def start(self) -> None:
        self.reset()
        self.timer.start()

    def stop(self) -> None:
        self.timer.stop()
        self.reset()

    def job_started(self, job: int) -> None:
        """A reply named a new job: count from now, not from the next poll."""
        self.started_at.setdefault(f"job-{job}", self.clock())

    def poll(self) -> None:
        if not getattr(self.engine, "running", False):
            return
        # exports before jobs: the engine answers in order, so an export's job is known by then
        self._ask("export.queue.list", self.on_exports)
        self._ask("jobs.list", lambda r: self.on_work(job_rows(r)))
        self._ask("tasks.list", lambda r: self.on_tasks(task_rows(r)))
        self._ask("external.approval.list", self.on_requests)

    def _ask(self, command: str, handle: Callable[[Any], None]) -> None:
        if command in self.pending:
            return
        self.pending.add(command)

        def reply(result: Any, _blob: bytes | None) -> None:
            self.pending.discard(command)
            handle(result)

        # a command an older engine does not have only leaves its own source out
        self.engine.execute(command, {}, on_reply=reply, on_error=lambda _m: self.pending.discard(command))

    def on_exports(self, result: Any) -> None:
        items = result.get("items") if isinstance(result, dict) else None
        for item in items if isinstance(items, list) else []:
            if isinstance(item, dict) and isinstance(item.get("job"), int):
                self.export_jobs.add(item["job"])
                self.started_at.pop(f"job-{item['job']}", None)
        self.on_work(export_rows(result))

    def on_work(self, rows: list[dict[str, Any]]) -> None:
        now = self.clock()
        for row in rows:
            if row["kind"] == "job" and row["id"] in self.export_jobs:
                continue
            key = f"{row['kind']}-{row['id']}"
            if not row["finished"]:
                # a queued export nobody started yet is not work
                if row["state"] in ("running", "paused", "encoding", WAITING):
                    self.started_at.setdefault(key, now)
                continue
            # popped: each run is announced once; one first seen finished was short
            since = self.started_at.pop(key, None)
            outcome = _OUTCOMES.get(row["state"])
            if since is not None and outcome is not None and now - since > LONG_S:
                self.announce(key, row["name"], tr(outcome))

    def on_tasks(self, rows: list[dict[str, Any]]) -> None:
        waiting = {f"task-{r['id']}": r["name"] for r in rows if r["state"] == "decide"}
        self._decisions("task-", waiting)

    def on_requests(self, result: Any) -> None:
        pending = result.get("pending") if isinstance(result, dict) else None
        waiting = {
            f"request-{p['requestId']}": "CFA4"
            for p in (pending if isinstance(pending, list) else [])
            if isinstance(p, dict) and isinstance(p.get("requestId"), str)
        }
        self._decisions("request-", waiting)

    def _decisions(self, prefix: str, waiting: dict[str, str]) -> None:
        """Announce the decisions of one source that are new; drop the ones no longer waiting."""
        new = [k for k in waiting if k not in self.decisions]
        self.decisions = {k for k in self.decisions if not k.startswith(prefix)} | set(waiting)
        for key in new:
            self.announce(key, waiting[key], tr("Needs your decision"))

    def announce(self, key: str, title: str, body: str) -> None:
        """Send unless the user is in CFA4 or turned notifications off."""
        if self.active():
            return

        def send(on: Any, _blob: bytes | None = None) -> None:
            if on is not False and not self.active():
                self.send(f"cfa4-{key}", safe_text(title) or "CFA4", body)

        # an engine without the setting keeps the default: on
        self.engine.execute("prefs.get", {"key": PREF}, on_reply=send, on_error=lambda _m: send(True))
