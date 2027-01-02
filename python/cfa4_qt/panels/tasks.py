"""Task Manager (ACS-5, ``docs/ai`` adaptive capability plan in CFA4-AI_modules): everything the
engine runs or holds back, in one place, before and while it runs.

Three sources, each read on its own so that one an engine does not have yet never hides the others:

- ``jobs.list``: the background jobs (proxies, transcodes, analysis, renders) with progress, time
  left and status; a job that waits for resources says why in its status (``Waiting: …``).
- ``export.queue.list``: the export queue; an export held back for resources lists the reasons in
  ``waitingFor``.
- ``tasks.list``: the shared task queue (``cfa4-tasks``): its name (``label``, else the id), state,
  class, the RAM and CPU it asked for and what it waits for. An engine without the queue answers with an error; the panel then
  says the queue is not reported yet and shows the other two.

Each running or waiting job and export can be cancelled from its row (``jobs.cancel``,
``export.queue.cancel``). A task whose scheduled start was missed (the computer slept) asks the user
on its row: run now, next slot or cancel (``tasks.decide``). The summary line on top says how many run, how many wait and the first
reason one waits, so the user knows before a task starts why it does not start yet.

The first group, Waiting for your decision, collects what waits for the user: missed starts
(``tasks.list``), external requests (``external.approval.list``) and AI jobs with a step waiting for
approval (``ai.job.list``). It approves nothing: a row only opens the place where the decision is
made, and an AI job, which has no such place yet, is shown for information.
The last group, History, is collapsed until the user opens it: the ended tasks of this and earlier
sessions (``tasks.history``), read only. Without the CFA4 database it says that it is not available.
"""

from __future__ import annotations

from collections.abc import Callable
from datetime import datetime
from typing import Any

from PySide6.QtCore import QRect, QSettings, Qt, QTimer, Signal
from PySide6.QtWidgets import QCheckBox, QHBoxLayout, QLabel, QToolButton, QTreeWidget, QTreeWidgetItem, QVBoxLayout, QWidget

from ..i18n import N_, fmt, tr
from .export import format_eta
from ..design import scale

COLUMNS = (N_("Task"), N_("State"), N_("Details"), N_("Time left"), "")
ACTION_COL = 4
GROUPS = (("decisions", N_("Waiting for your decision")), ("jobs", N_("Background jobs")), ("exports", N_("Exports")), ("queue", N_("Shared task queue")), ("history", N_("History")))
TASK_STATES = {
    "scheduled": N_("Scheduled"),
    "queued": N_("Queued"),
    "waiting": N_("Waiting for resources"),
    "blocked": N_("Blocked"),
    "running": N_("Running"),
    "paused": N_("Paused"),
    "cancelling": N_("Cancelling"),
    "succeeded": N_("Done"),
    "failed": N_("Failed"),
    "cancelled": N_("Cancelled"),
    "decide": N_("Needs your decision"),
    "interrupted": N_("Stopped with the engine"),
}
TASK_CLASSES = {"interactive": N_("Interactive"), "background": N_("Background"), "speculative": N_("Speculative"), "finalRender": N_("Final render")}
EXPORT_STATES = {"ready": N_("Ready"), "encoding": N_("Encoding"), "done": N_("Done"), "failed": N_("Failed"), "cancelled": N_("Cancelled")}
WAITING = "waiting"
# the user's choices on a task that has not started (``tasks.decide``), e.g. after a missed start
DECISIONS = (("runNow", N_("Run now"), "▶"), ("nextSlot", N_("Next slot"), "⏭"), ("cancel", N_("Cancel"), "✕"))
# tasks that have not started can be moved within their class (``tasks.setPriority``)
NOT_STARTED = ("scheduled", "queued", "waiting", "paused", "blocked")
PRIORITIES = ("low", "normal", "high")
# ``tasks.check``'s time category; an engine sends none while the time is unknown
OUTLOOKS = {"normal": N_("Normal duration"), "slower": N_("Slower than usual"), "veryLong": N_("Very long (still possible)"), "notExecutableNow": N_("Cannot run now")}
CHECK_LIMIT = 16  # different requests asked per poll
PRIORITY_NOTES = {"low": N_("Low priority"), "high": N_("High priority")}
# the panel's own actions of the decision rows: they show, they never decide
SHOW_TASK = "panel.showTask"
OPEN_APPROVAL = "panel.openApproval"
POLL_MS = 1000
MAX_ROWS = 500  # per source: what an engine sends is untrusted
HISTORY_ROWS = 100
HISTORY_EVERY = 10  # polls: the history changes only when a task ends
HISTORY_GROUP = "taskManager.group.history"


def _strings(value: Any) -> list[str]:
    return [str(v) for v in value if isinstance(v, (str, int, float))] if isinstance(value, list) else []


def _number(value: Any) -> float | None:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    f = float(value)
    return f if f == f and f not in (float("inf"), float("-inf")) else None


def _bytes(value: Any) -> str:
    n = _number(value)
    if n is None or n <= 0:
        return ""
    return fmt("{n} GiB", n=f"{n / (1 << 30):.1f}") if n >= 1 << 30 else fmt("{n} MiB", n=f"{n / (1 << 20):.0f}")


def _when(ms: Any) -> str:
    """A UTC millisecond time in local time, or "" when it is not one."""
    n = _number(ms)
    if n is None or not 0 <= n < 253_402_300_800_000:  # up to the year 9999
        return ""
    try:
        return datetime.fromtimestamp(n / 1000).strftime("%Y-%m-%d %H:%M")
    except (OverflowError, OSError, ValueError):
        return ""


def _cancel(cmd: str, params: dict[str, Any]) -> list[tuple[str, str, str, str, dict[str, Any]]]:
    return [("cancel", tr("Cancel"), "✕", cmd, params)]


NOT_PAUSABLE = N_("This job cannot be paused.")


def _hold(job: dict[str, Any], paused: bool) -> list[tuple[str, str, str, str, dict[str, Any]]]:
    """The pause or resume action of a job the engine can hold (``pausable``; ``render.pause`` /
    ``render.resume``). A job the engine says it cannot hold (``pausable`` is ``False``) gets a
    disabled Pause that carries the reason (empty command, ``{"disabled": reason}``), so the user
    learns before the click, not from an error after it; an engine that does not tell gets none."""
    pausable = job.get("pausable")
    if pausable is False:
        return [("pause", tr("Pause"), "⏸", "", {"disabled": tr(NOT_PAUSABLE)})]
    if pausable is not True:
        return []
    if paused:
        return [("resume", tr("Resume"), "▶", "render.resume", {"job": job.get("id")})]
    return [("pause", tr("Pause"), "⏸", "render.pause", {"job": job.get("id")})]


def job_rows(jobs: Any) -> list[dict[str, Any]]:
    """``jobs.list`` as rows."""
    out = []
    for j in (jobs if isinstance(jobs, list) else [])[:MAX_ROWS]:
        if not isinstance(j, dict):
            continue
        jid = j.get("id")
        done = j.get("finished") is True
        raw_result = j.get("result")
        result: dict[str, Any] = raw_result if isinstance(raw_result, dict) else {}
        err = result.get("error") if isinstance(result.get("error"), str) else None
        status = str(j.get("status") or "")
        waiting = not done and status.startswith("Waiting:")
        if done:
            state = "cancelled" if err and "cancel" in err.lower() else "failed" if err else "succeeded"
            detail = "" if state == "cancelled" else err or ""
        else:
            paused = j.get("paused") is True
            state = "paused" if paused else WAITING if waiting else "running"
            frac = min(1.0, max(0.0, _number(j.get("progress")) or 0.0))
            reasons = status.removeprefix("Waiting:").strip()
            detail = reasons if waiting and not paused else f"{frac * 100:.0f} %" + (f" · {status}" if status else "")
        eta = _number(j.get("etaSeconds"))
        out.append({
            "kind": "job",
            "id": jid,
            "name": tr(str(j.get("label") or N_("Job"))),
            "state": state,
            "detail": detail,
            "eta": format_eta(eta) if eta is not None and eta >= 0 and state == "running" else "",
            "finished": done,
            "actions": [] if done else _hold(j, state == "paused") + _cancel("jobs.cancel", {"job": jid}),
        })
    return out


def export_rows(result: Any) -> list[dict[str, Any]]:
    """``export.queue.list`` as rows; ``waitingFor`` (when the engine sends it) says why one waits."""
    items = result.get("items") if isinstance(result, dict) else None
    out = []
    for it in (items if isinstance(items, list) else [])[:MAX_ROWS]:
        if not isinstance(it, dict):
            continue
        status = str(it.get("status") or "").lower()
        waiting_for = _strings(it.get("waitingFor"))
        done = status in ("done", "failed", "cancelled")
        state = WAITING if waiting_for and not done else status
        eta = _number(it.get("etaSeconds"))
        detail = "; ".join(waiting_for) if state == WAITING else str(it.get("error") or it.get("path") or "")
        out.append({
            "kind": "export",
            "id": it.get("id"),
            "name": str(it.get("sequenceName") or it.get("path") or tr("Export")),
            "state": state,
            "detail": detail,
            "eta": format_eta(eta) if eta is not None and eta >= 0 and status == "encoding" else "",
            "finished": done,
            "actions": [] if done else _cancel("export.queue.cancel", {"id": it.get("id")}),
        })
    return out


def _moves(task: dict[str, Any]) -> list[tuple[str, str, str, str, dict[str, Any]]]:
    """"Move earlier" and "Move later" for a task that has not started."""
    priority, version, tid = str(task.get("priority") or ""), task.get("version"), task.get("id")
    if task.get("state") not in NOT_STARTED or priority not in PRIORITIES or type(version) is not int or not isinstance(tid, str):
        return []
    at = PRIORITIES.index(priority)
    out = []
    for key, label, icon, to in (("earlier", N_("Move earlier in the queue"), "▲", at + 1), ("later", N_("Move later in the queue"), "▼", at - 1)):
        if 0 <= to < len(PRIORITIES):
            out.append((key, tr(label), icon, "tasks.setPriority", {"id": tid, "version": version, "priority": PRIORITIES[to]}))
    return out


def task_rows(tasks: Any) -> list[dict[str, Any]]:
    """``tasks.list`` as rows: the jobs and exports above own their tasks, so here the user only
    decides about a missed start and reorders what has not started."""
    out = []
    for t in (tasks if isinstance(tasks, list) else [])[:MAX_ROWS]:
        if not isinstance(t, dict):
            continue
        state = str(t.get("state") or "")
        waiting_for = _strings(t.get("waitingFor"))
        asked = " · ".join(
            p for p in (
                tr(TASK_CLASSES.get(str(t.get("class") or ""), str(t.get("class") or ""))),
                _bytes(t.get("ramBytes")),
                fmt("{n} CPU", n=f"{(_number(t.get('cpuMilli')) or 0) / 1000:g}") if (_number(t.get("cpuMilli")) or 0) > 0 else "",
            ) if p
        )
        decide = t.get("needsDecision") is True and isinstance(t.get("id"), str)
        offered = set(_strings(t.get("decisions")))
        at = _when(t.get("startAt"))
        if decide:
            detail = fmt("Missed its start at {time}", time=at) if at else tr("Missed its start")
        elif state == "scheduled" and at:
            detail = fmt("Starts at {time}", time=at)
        else:
            detail = "; ".join(waiting_for) if waiting_for else asked
        note = PRIORITY_NOTES.get(str(t.get("priority") or ""))
        if note:
            detail = " · ".join(p for p in (tr(note), detail) if p)
        entry = {
            "kind": "task",
            "id": t.get("id"),
            "name": str(t.get("label") or t.get("id") or "")[:200],
            "state": "decide" if decide else state,
            "detail": detail,
            "eta": "",
            "finished": state in ("succeeded", "failed", "cancelled"),
            "actions": [(key, tr(label), icon, "tasks.decide", {"id": t["id"], "action": key}) for key, label, icon in DECISIONS if key in offered] if decide else _moves(t),
        }
        if state in NOT_STARTED:
            entry["check"] = _request(t)
        out.append(entry)
    return out


def _request(t: dict[str, Any]) -> tuple[str, int, int] | None:
    """What ``tasks.check`` is asked about a task that has not started."""
    cls = str(t.get("class") or "")
    if cls not in TASK_CLASSES:
        return None
    ram, cpu = (min(max(_number(t.get(k)) or 0.0, 0.0), float(1 << 62)) for k in ("ramBytes", "cpuMilli"))
    return cls, int(ram), int(cpu)


def outlook_note(result: Any) -> str:
    """The time category of a ``tasks.check`` reply, with the reasons when it cannot run; "" when
    the engine sends none."""
    if not isinstance(result, dict):
        return ""
    key = result.get("outlook")
    if not isinstance(key, str) or key not in OUTLOOKS:
        return ""
    note = tr(OUTLOOKS[key])
    reasons = "; ".join(_strings(result.get("reasons")))[:500] if key == "notExecutableNow" else ""
    return f"{note}: {reasons}" if reasons else note


def _note(rid: str, text: str) -> dict[str, Any]:
    return {"kind": "history", "id": rid, "name": text, "state": "", "detail": "", "eta": "", "finished": True, "actions": []}


def history_rows(result: Any) -> list[dict[str, Any]]:
    """``tasks.history`` as rows, newest first (read only)."""
    reply = result if isinstance(result, dict) else {}
    items = reply.get("entries")
    out = []
    for t in (items if isinstance(items, list) else [])[:MAX_ROWS]:
        if not isinstance(t, dict):
            continue
        error = t.get("error") if isinstance(t.get("error"), str) else ""
        out.append({
            "kind": "history",
            "id": f"{t.get('session')}.{t.get('id')}",
            "name": str(t.get("name") or t.get("id") or "")[:200],
            "state": str(t.get("state") or ""),
            "detail": " · ".join(p for p in (_when(t.get("updatedAt")), str(error)[:500]) if p),
            "eta": "",
            "finished": True,
            "actions": [],
        })
    skipped = _number(reply.get("skipped"))
    if skipped is not None and skipped >= 1:
        out.append(_note("skipped", fmt("{n} unreadable records left out", n=int(skipped))))
    return out or [_note("none", tr("No finished tasks yet."))]


def resources_line(result: Any) -> str:
    """``tasks.resources`` as one line; what cannot be read says "unknown", never 0."""
    r = result if isinstance(result, dict) else None
    if r is None:
        return ""

    def size(value: Any) -> str:
        n = _number(value)
        if n is None or n < 0:
            return tr("unknown")
        return fmt("{n} GiB", n=f"{n / (1 << 30):.1f}")

    def cpus(value: Any) -> str:
        n = _number(value)
        return tr("unknown") if n is None or n < 0 else f"{n / 1000:g}"

    parts = [
        fmt("Free memory {free}, reserved {reserved}", free=size(r.get("ramFreeBytes")), reserved=size(r.get("ramReservedBytes"))),
        fmt("Processors reserved {reserved} of {budget}", reserved=cpus(r.get("cpuReservedMilli")), budget=cpus(r.get("cpuBudgetMilli"))),
    ]
    gpus = r.get("gpus")
    for g in (gpus if isinstance(gpus, list) else [])[:8]:
        if isinstance(g, dict):
            parts.append(fmt("{gpu}: free VRAM {free}, reserved {reserved}", gpu=str(g.get("node") or "GPU")[:40], free=size(g.get("vramFreeBytes")), reserved=size(g.get("vramReservedBytes"))))
    return " · ".join(parts)


def _open(rid: str, name: str, detail: str, cmd: str, params: dict[str, Any]) -> dict[str, Any]:
    return {"kind": "decision", "id": rid, "name": name, "state": "decide", "detail": detail, "eta": "", "finished": False,
            "actions": [("open", tr("Open"), "↗", cmd, params)]}


def missed_rows(tasks: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """The tasks of ``task_rows`` that ask the user, as rows that lead to them."""
    return [
        _open(f"task.{t['id']}", t["name"], t["detail"], SHOW_TASK, {"id": t["id"]})
        for t in tasks if t["state"] == "decide" and isinstance(t["id"], str)
    ]


def approval_rows(result: Any) -> list[dict[str, Any]]:
    """``external.approval.list`` as rows; the approval window shows the details and decides."""
    pending = result.get("pending") if isinstance(result, dict) else None
    out = []
    for p in (pending if isinstance(pending, list) else [])[:MAX_ROWS]:
        if not isinstance(p, dict) or not isinstance(p.get("request_id"), str):
            continue
        who = str(p.get("provider_name") or p.get("provider") or "")[:100]
        out.append(_open(f"external.{p['request_id']}", fmt("External request: {who}", who=who), str(p.get("host") or "")[:200], OPEN_APPROVAL, {"requestId": p["request_id"]}))
    return out


def ai_job_rows(result: Any) -> list[dict[str, Any]]:
    """``ai.job.list`` as rows: the jobs with a step that waits for a person. There is no approval
    window for them yet, so a row has no action."""
    jobs = result.get("jobs") if isinstance(result, dict) else None
    out = []
    for j in (jobs if isinstance(jobs, list) else [])[:MAX_ROWS]:
        if not isinstance(j, dict) or not isinstance(j.get("id"), str) or j.get("state") in ("succeeded", "failed", "cancelled"):
            continue
        pending = j.get("pendingApprovals")
        steps = [n for n in (pending if isinstance(pending, list) else [])[:MAX_ROWS] if type(n) is int]
        if not steps:
            continue
        row = _open(f"ai.{j['id']}", str(j.get("label") or j["id"])[:200], fmt("Steps waiting for approval: {steps}", steps=", ".join(map(str, steps[:20]))), "", {})
        out.append({**row, "actions": []})
    return out


def state_label(state: str) -> str:
    return tr(TASK_STATES.get(state) or EXPORT_STATES.get(state) or state)


def summary(rows: list[dict[str, Any]]) -> str:
    """How many run and wait, and why the first one waits (the notice before a task starts)."""
    live = [r for r in rows if not r["finished"] and r["kind"] != "task"]
    running = sum(1 for r in live if r["state"] in ("running", "encoding"))
    waiting = [r for r in live if r["state"] == WAITING]
    if not live:
        return tr("Nothing is running.")
    text = fmt("{running} running · {waiting} waiting", running=running, waiting=len(waiting))
    if waiting and waiting[0]["detail"]:
        text += " — " + fmt("{name} waits: {why}", name=waiting[0]["name"], why=waiting[0]["detail"])
    return text


class TaskTree(QTreeWidget):
    """The rows; each is the automation part ``taskManager.<kind>.<id>`` (its state as the label)."""

    def automation_parts(self) -> list[tuple[str, QRect, str]]:
        out = []
        offset = self.viewport().pos()
        for g in range(self.topLevelItemCount()):
            group = self.topLevelItem(g)
            if group is None:
                continue
            if group.data(0, Qt.ItemDataRole.UserRole) == HISTORY_GROUP:  # collapsed: a click opens it
                rect = self.visualItemRect(group).intersected(self.viewport().rect())
                if rect.isValid():
                    out.append((HISTORY_GROUP, rect.translated(offset), "expanded" if group.isExpanded() else "collapsed"))
            if not group.isExpanded():
                continue
            for i in range(group.childCount()):
                item = group.child(i)
                key = item.data(0, Qt.ItemDataRole.UserRole) if item is not None else None
                if item is None or item.isHidden() or not isinstance(key, str):
                    continue
                rect = self.visualItemRect(item).intersected(self.viewport().rect())
                if rect.isValid():
                    out.append((key, rect.translated(offset), item.text(1)))
        return out


class TaskManagerPanel(QWidget):
    """Window ▸ Task Manager."""

    command = Signal(str, dict)
    open_approval = Signal(str)

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.TaskManager")
        self.engine = engine
        self.settings: QSettings | None = None
        self.sources: dict[str, list[dict[str, Any]]] = {**{key: [] for key, _label in GROUPS}, "approvals": [], "ai": []}
        self.polls = 0
        self.unavailable: dict[str, str] = {}
        self.pending: set[str] = set()
        self.outlooks: dict[tuple[str, int, int], str] = {}
        self.summary = QLabel(tr("Nothing is running."), self)
        self.summary.setObjectName("taskManager.summary")
        self.summary.setWordWrap(True)
        self.resources = QLabel(self)
        self.resources.setObjectName("taskManager.resources")
        self.resources.setWordWrap(True)
        self.resources.setVisible(False)
        self.finished = QCheckBox(tr("Show finished"), self)
        self.finished.setObjectName("taskManager.showFinished")
        self.finished.toggled.connect(self._toggled)
        self.tree = TaskTree(self)
        self.tree.setObjectName("taskManager.tree")
        self.tree.setColumnCount(len(COLUMNS))
        self.tree.setHeaderLabels([tr(c) if c else "" for c in COLUMNS])
        self.tree.setRootIsDecorated(True)
        self.tree.setUniformRowHeights(True)
        self.groups: dict[str, QTreeWidgetItem] = {}
        for key, label in GROUPS:
            item = QTreeWidgetItem([tr(label)])
            item.setData(0, Qt.ItemDataRole.UserRole, f"taskManager.group.{key}")
            self.tree.addTopLevelItem(item)
            item.setExpanded(key != "history")
            self.groups[key] = item
        history = self.groups["history"]
        history.setChildIndicatorPolicy(QTreeWidgetItem.ChildIndicatorPolicy.ShowIndicator)
        self.tree.itemExpanded.connect(self._expanded)
        self.tree.itemClicked.connect(self._clicked)
        self.groups["decisions"].setHidden(True)  # only there when something waits
        top = QHBoxLayout()
        top.addWidget(self.summary, 1)
        top.addWidget(self.finished)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(scale.px(8), scale.px(6), scale.px(8), scale.px(6))
        layout.addLayout(top)
        layout.addWidget(self.resources)
        layout.addWidget(self.tree, 1)
        self.poll = QTimer(self)
        self.poll.setInterval(POLL_MS)
        self.poll.timeout.connect(self.refresh)

    def attach_settings(self, settings: QSettings | None) -> None:
        self.settings = settings
        on = settings.value("panels/taskManager/showFinished", False) if settings is not None else False
        self.finished.setChecked(on in (True, "true", "1", 1))

    def _toggled(self, on: bool) -> None:
        if self.settings is not None:
            self.settings.setValue("panels/taskManager/showFinished", bool(on))
        self.redraw()

    def _clicked(self, item: QTreeWidgetItem, _column: int) -> None:
        if item is self.groups["history"]:
            item.setExpanded(not item.isExpanded())

    def _expanded(self, item: QTreeWidgetItem) -> None:
        if item is self.groups["history"]:
            self._read_history()

    # ----- reading the engine -----
    def watch(self, shown: bool) -> None:
        """Poll while the panel is open."""
        if shown:
            self.polls = 0
            self.refresh()
            self.poll.start()
        else:
            self.poll.stop()

    def refresh(self) -> None:
        if not getattr(self.engine, "running", False):
            return
        for key, cmd, parse in (("jobs", "jobs.list", job_rows), ("exports", "export.queue.list", export_rows), ("queue", "tasks.list", task_rows), ("approvals", "external.approval.list", approval_rows), ("ai", "ai.job.list", ai_job_rows)):
            self._read(key, cmd, {}, parse)
        self._check_waiting()
        if "resources" not in self.pending:
            self.pending.add("resources")
            self.engine.execute("tasks.resources", {}, on_reply=lambda r, _b: self.set_resources(r), on_error=lambda _m: self.set_resources(None))
        if self.polls % HISTORY_EVERY == 0 and self.groups["history"].isExpanded():
            self._read_history()
        self.polls += 1

    def _check_waiting(self) -> None:
        """Ask ``tasks.check`` once for each different request of the tasks not yet started."""
        wanted = list(dict.fromkeys(r["check"] for r in self.sources["queue"] if r.get("check")))[:CHECK_LIMIT]
        self.outlooks = {k: v for k, v in self.outlooks.items() if k in wanted}
        for request in wanted:
            key = f"check:{request}"
            if key in self.pending:
                continue
            self.pending.add(key)
            cls, ram, cpu = request
            self.engine.execute(
                "tasks.check",
                {"class": cls, "ramBytes": ram, "cpuMilli": cpu},
                on_reply=lambda r, _b, request=request: self.set_outlook(request, r),
                on_error=lambda _m, request=request: self.set_outlook(request, None),
            )

    def set_outlook(self, request: tuple[str, int, int], result: Any) -> None:
        self.pending.discard(f"check:{request}")
        note = outlook_note(result)
        if self.outlooks.get(request, "") != note:
            self.outlooks[request] = note
            self.redraw()

    def _read_history(self) -> None:
        if getattr(self.engine, "running", False):
            self._read("history", "tasks.history", {"limit": HISTORY_ROWS}, history_rows)

    def _read(self, key: str, cmd: str, params: dict[str, Any], parse: Callable[[Any], list[dict[str, Any]]]) -> None:
        if key in self.pending:
            return  # one request per source at a time
        self.pending.add(key)
        self.engine.execute(
            cmd,
            params,
            on_reply=lambda r, _b: self.set_source(key, parse(r)),
            on_error=lambda m: self.set_unavailable(key, str(m)),
        )

    def set_source(self, key: str, rows: list[dict[str, Any]]) -> None:
        self.pending.discard(key)
        self.unavailable.pop(key, None)
        self.sources[key] = rows
        self.redraw()

    def set_resources(self, result: Any) -> None:
        """The header line; hidden when the engine does not report resources."""
        self.pending.discard("resources")
        text = resources_line(result)
        self.resources.setText(text)
        self.resources.setAccessibleDescription(text)
        self.resources.setVisible(bool(text))

    def set_unavailable(self, key: str, message: str) -> None:
        self.pending.discard(key)
        self.sources[key] = []
        self.unavailable[key] = message
        self.redraw()

    # ----- drawing -----
    def redraw(self) -> None:
        show_finished = self.finished.isChecked()
        decisions = missed_rows(self.sources["queue"]) + self.sources["approvals"] + self.sources["ai"]
        for key, _label in GROUPS:
            group = self.groups[key]
            source = decisions if key == "decisions" else self.sources[key]
            rows = [r for r in source if show_finished or key == "history" or not r["finished"]]
            if key == "queue":
                rows = [self._with_outlook(r) for r in rows]
            if key in self.unavailable:
                note = tr("Not reported by this engine yet.") if key == "queue" else fmt("Not available: {why}", why=self.unavailable[key])
                rows = [{"kind": key, "id": "unavailable", "name": note, "state": "", "detail": "", "eta": "", "finished": False, "actions": []}]
            while group.childCount() > len(rows):
                last = group.child(group.childCount() - 1)
                if last is None:
                    break
                group.removeChild(last)
            while group.childCount() < len(rows):
                group.addChild(QTreeWidgetItem())
            for i, r in enumerate(rows):
                item = group.child(i)
                if item is not None:
                    self._fill(item, r)
            live = sum(1 for r in source if not r["finished"])
            group.setText(1, fmt("{n} active", n=live) if live else "")
        self.groups["decisions"].setHidden(not decisions)
        self.summary.setText(summary(self.sources["jobs"] + self.sources["exports"]))
        self.summary.setAccessibleDescription(self.summary.text())

    def _with_outlook(self, row: dict[str, Any]) -> dict[str, Any]:
        note = self.outlooks.get(row.get("check"), "")  # type: ignore[arg-type]
        return {**row, "detail": " · ".join(p for p in (note, row["detail"]) if p)} if note else row

    def _fill(self, item: QTreeWidgetItem, r: dict[str, Any]) -> None:
        key = f"taskManager.{r['kind']}.{r['id']}"
        item.setData(0, Qt.ItemDataRole.UserRole, key)
        for col, text in enumerate((r["name"], state_label(r["state"]) if r["state"] else "", r["detail"], r["eta"])):
            item.setText(col, text)
        item.setToolTip(2, r["detail"])
        actions = r["actions"]
        current = self.tree.itemWidget(item, ACTION_COL)
        if not actions:
            if current is not None:
                self.tree.removeItemWidget(item, ACTION_COL)
            return
        # the parameters too: a button must send the task's current version
        signature = f"{key}:" + ",".join(f"{a[0]}={a[4]}" for a in actions)
        if current is not None and current.property("signature") == signature:
            return
        cell = QWidget()
        cell.setProperty("signature", signature)
        lay = QHBoxLayout(cell)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.setSpacing(scale.px(2))
        for akey, label, icon, cmd, params in actions:
            b = QToolButton(cell)
            b.setObjectName(f"{key}.{akey}")
            b.setText(icon)
            b.setAutoRaise(True)
            b.setToolTip(label)
            b.setAccessibleName(f"{label}: {r['name']}")
            if not cmd:
                # an action the engine says is not possible: shown disabled, with the reason
                reason = str(params.get("disabled") or "")
                b.setEnabled(False)
                b.setToolTip(f"{label}: {reason}" if reason else label)
                b.setAccessibleDescription(reason)
            else:
                b.clicked.connect(lambda _c=False, cmd=cmd, params=params: self._act(cmd, params))
            lay.addWidget(b)
        lay.addStretch(1)
        self.tree.setItemWidget(item, ACTION_COL, cell)

    def _show_task(self, task_id: Any) -> None:
        """Scroll to the task's row, where its decision buttons are."""
        queue = self.groups["queue"]
        queue.setExpanded(True)
        for i in range(queue.childCount()):
            item = queue.child(i)
            if item is not None and item.data(0, Qt.ItemDataRole.UserRole) == f"taskManager.task.{task_id}":
                self.tree.setCurrentItem(item)
                self.tree.scrollToItem(item)

    def _act(self, cmd: str, params: dict[str, Any]) -> None:
        if cmd == SHOW_TASK:
            self._show_task(params.get("id"))
            return
        if cmd == OPEN_APPROVAL:
            self.open_approval.emit(str(params.get("requestId") or ""))
            return
        self.command.emit(cmd, dict(params))
        QTimer.singleShot(150, self.refresh)
