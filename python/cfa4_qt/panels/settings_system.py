"""Hardware & Devices ▸ **System Settings (root)** (CFA4-SETTINGS-HW-003 R3, ADR-0018).

The page lists the components of ``cfa4-system-helper`` (``system.components``): GPU access,
VA-API drivers and the NPU driver check. Per component: its state, what the check found,
**Check**, **Plan…** (``system.plan``: the exact commands and how each is undone), **Apply…**
(only the plan on screen, by its SHA-256: ``system.apply``, then ``pkexec`` asks for the password)
and **Undo…** (the undo plan of what the helper itself did; ``system.disable`` / ``system.uninstall``).
The helper's answer arrives as the engine event ``systemHelperDone``. Nothing here runs as root and
nothing runs without the password; an agent can ask for checks and plans only.

Object names: ``settings.system.components``, ``settings.system.install``, ``settings.system.refresh``,
``settings.system.tabs``, ``settings.system.<id>`` (the component's box), ``settings.system.<id>.state``,
``settings.system.<id>.details``, ``settings.system.<id>.check|plan|apply|undo``,
``settings.system.<id>.planText``, ``settings.system.<id>.message``, ``settings.system.log``.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass, field
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtWidgets import (
    QGroupBox,
    QHBoxLayout,
    QLabel,
    QPlainTextEdit,
    QPushButton,
    QTabWidget,
    QVBoxLayout,
    QWidget,
)

from .. import theme
from ..i18n import N_, fmt, tr
from ..design import scale

SYSTEM_PAGE = "systemComponents"
SYSTEM_TITLE = N_("System Settings (root)")

COMPONENT_TITLES = {
    "gpu-access": N_("GPU access"),
    "vaapi-drivers": N_("VA-API drivers"),
    "npu-check": N_("NPU driver"),
    "deck-udev-rule": N_("Deck access (udev rule)"),
}
COMPONENT_TEXTS = {
    "gpu-access": N_("Whether you can open every GPU and NPU device node. The fix adds you to the missing group (render, video); log out and in afterwards."),
    "vaapi-drivers": N_("The hardware video decoding driver of Intel and AMD GPUs (Ubuntu packages). Not needed on NVIDIA, which decodes with NVDEC."),
    "npu-check": N_("Whether the NPU's kernel module and firmware are present. Check only: CFA4 shows what to install."),
    "deck-udev-rule": N_("The udev rule that lets you open the AJAZZ / MiraBox decks without root. The .deb package installs it already; for an AppImage or a tarball install it here. Plan… shows the exact file."),
}
STATE_TITLES = {
    "not_needed": N_("Not needed"),
    "ok": N_("OK"),
    "missing": N_("Missing"),
    "pending_logout": N_("Waiting for logout"),
    "not_checked": N_("Not checked"),
}
# the undo verb of each component (ADR-0018 §5)
UNDO_VERBS = {"gpu-access": "disable", "vaapi-drivers": "uninstall", "deck-udev-rule": "disable"}


def _strs(v: Any) -> tuple[str, ...]:
    return tuple(x for x in v if isinstance(x, str)) if isinstance(v, list) else ()


@dataclass(frozen=True)
class Component:
    id: str
    state: str
    details: tuple[str, ...]
    guidance: tuple[str, ...]
    can_apply: bool
    applied: int = 0
    log: tuple[str, ...] = ()


@dataclass(frozen=True)
class SystemReport:
    components: tuple[Component, ...]
    can_apply: bool
    missing: tuple[str, ...]
    error: str = ""

    @staticmethod
    def parse(raw: Any) -> SystemReport:
        """Odd or partial answers give what they hold; never raises."""
        r = raw if isinstance(raw, dict) else {}
        comps = []
        for c in r.get("components") or []:
            if not isinstance(c, dict) or not isinstance(c.get("check"), dict):
                continue
            ch = c["check"]
            cid = ch.get("component")
            if not isinstance(cid, str):
                continue
            log = tuple(
                f"{e.get('at', '')}  {cid}  {e.get('event', '')}: {e.get('text', '')}"
                for e in c.get("log") or [] if isinstance(e, dict)
            )
            applied = c.get("applied")
            comps.append(Component(cid, ch.get("state") if isinstance(ch.get("state"), str) else "not_checked",
                                   _strs(ch.get("details")), _strs(ch.get("guidance")), ch.get("can_apply") is True,
                                   len(applied) if isinstance(applied, list) else 0, log))
        raw_install = r.get("install")
        install: dict[str, Any] = raw_install if isinstance(raw_install, dict) else {}
        raw_error = r.get("error")
        error = raw_error if isinstance(raw_error, str) else ""
        return SystemReport(tuple(comps), install.get("canApply") is True, _strs(install.get("missing")), error)

    def get(self, cid: str) -> Component | None:
        return next((c for c in self.components if c.id == cid), None)

    def needs_attention(self) -> bool:
        return any(c.state in ("missing", "pending_logout") for c in self.components)


@dataclass
class Shown:
    """The plan on screen for one component: what Apply… runs."""

    undo: bool
    digest: str
    lines: list[str] = field(default_factory=list)
    actions: int = 0


def plan_lines(plan: Any) -> tuple[list[str], int]:
    """The plan as the user reads it: each command, how it is undone, the notes."""
    p = plan if isinstance(plan, dict) else {}
    lines: list[str] = []
    actions = [a for a in p.get("actions") or [] if isinstance(a, dict)]
    for i, a in enumerate(actions, 1):
        lines.append(f"{i}. {a.get('describe', '')}")
        lines.append("   $ " + " ".join(_strs(a.get("argv"))))
        undo = _strs(a.get("undo"))
        if undo:
            lines.append("   " + fmt("Undo: {command}", command=" ".join(undo)))
    lines += [str(n) for n in _strs(p.get("notes"))]
    return lines, len(actions)


class SystemPage:
    """The state behind the page. ``engine.call(method, params, on_reply, on_error)``;
    ``changed()`` redraws the page when it is shown."""

    def __init__(self, engine: Any, changed: Callable[[], None]) -> None:
        self.engine = engine
        self.changed = changed
        self.report: SystemReport | None = None
        self.error = ""
        self.shown: dict[str, Shown] = {}
        self.messages: dict[str, str] = {}
        self.session_log: list[str] = []
        self.running: dict[int, str] = {}  # job → component
        self._asked = False

    def _call(self, method: str, params: dict[str, Any], ok: Callable[[Any], None], fail: Callable[[str], None]) -> None:
        call = getattr(self.engine, "call", None)
        if call is None:
            fail(tr("no answer"))
            return
        call(method, params, lambda r, _b=None: ok(r), lambda m: fail(str(m)))

    def load(self, refresh: bool = False) -> None:
        if self._asked and not refresh:
            return
        self._asked = True
        if refresh:
            self.report, self.error = None, ""
            self.changed()

        def ok(r: Any) -> None:
            self.report, self.error = SystemReport.parse(r), ""
            self.changed()

        def fail(m: str) -> None:
            self.report, self.error = None, m or tr("no answer")
            self.changed()

        self._call("system.components", {}, ok, fail)

    def plan(self, cid: str, undo: bool = False) -> None:
        def ok(r: Any) -> None:
            res = r if isinstance(r, dict) else {}
            digest = res.get("digest")
            if not isinstance(digest, str):
                self.messages[cid] = tr("The engine sent no plan.")
            else:
                lines, n = plan_lines(res.get("plan"))
                self.shown[cid] = Shown(undo, digest, lines, n)
                self.messages[cid] = ""
            self.changed()

        def fail(m: str) -> None:
            self.shown.pop(cid, None)
            self.messages[cid] = fmt("Plan failed: {error}", error=m)
            self.changed()

        self._call("system.plan", {"component": cid, "undo": undo}, ok, fail)

    def apply(self, cid: str) -> None:
        shown = self.shown.get(cid)
        if shown is None or shown.actions == 0:
            return
        verb = UNDO_VERBS.get(cid, "") if shown.undo else "apply"
        if not verb:
            return

        def ok(r: Any) -> None:
            job = r.get("job") if isinstance(r, dict) else None
            if isinstance(job, int):
                self.running[job] = cid
            self.messages[cid] = tr("Waiting for the administrator password…")
            self.changed()

        def fail(m: str) -> None:
            self.messages[cid] = m
            self.changed()

        self._call(f"system.{verb}", {"component": cid, "digest": shown.digest}, ok, fail)

    def event(self, message: dict[str, Any]) -> bool:
        """``systemHelperDone``: the helper finished. True when it was one of ours."""
        if message.get("event") != "systemHelperDone":
            return False
        job = message.get("job")
        cid = self.running.pop(job, None) if isinstance(job, int) else None
        cid = cid or (message.get("component") if isinstance(message.get("component"), str) else None)
        if cid is None:
            return False
        raw = message.get("result")
        result: dict[str, Any] = raw if isinstance(raw, dict) else {}
        if result.get("ok") is True:
            text = tr("Done.")
            if result.get("logoutNeeded") is True:
                text += " " + tr("Log out and in again for the change to take effect.")
        elif result.get("cancelled") is True:
            text = tr("Cancelled: nothing was changed.")
        else:
            text = fmt("Failed: {error}", error=str(result.get("error") or tr("unknown error")))
            rolled = _strs(result.get("rolledBack"))
            if rolled:
                text += " " + fmt("Rolled back: {steps}", steps="; ".join(rolled))
        self.messages[cid] = text
        self.session_log.append(f"{cid}: {text}")
        self.shown.pop(cid, None)
        self.load(refresh=True)
        return True

    # ----- the page -----
    def page(self, parent: QWidget, label: Callable[..., QLabel]) -> QWidget:
        box = QWidget(parent)
        box.setObjectName("settings.system.components")
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(scale.px(8))
        col.addWidget(label(box, tr("The actions here ask for an administrator password and change the system outside CFA4."), bold=True))
        refresh = QPushButton(tr("Check All"), box)
        refresh.setObjectName("settings.system.refresh")
        refresh.setAutoDefault(False)
        refresh.clicked.connect(lambda _c=False: self.load(refresh=True))
        col.addWidget(refresh, 0, Qt.AlignmentFlag.AlignLeft)
        rep = self.report
        if rep is None:
            text = fmt("Check failed: {error}", error=self.error) if self.error else tr("Checking…")
            col.addWidget(label(box, text, "settings.system.status"))
            return box
        if not rep.can_apply:
            missing = ", ".join(rep.missing) or "cfa4-system-helper"
            col.addWidget(label(box, fmt("Changes cannot be made from this build (missing: {missing}). The checks still run.", missing=missing),
                                "settings.system.install", dim=True))
        tabs = QTabWidget(box)
        tabs.setObjectName("settings.system.tabs")
        comp_tab = QWidget(tabs)
        comp_col = QVBoxLayout(comp_tab)
        comp_col.setContentsMargins(0, scale.px(6), 0, 0)
        for c in rep.components:
            comp_col.addWidget(self._component(comp_tab, c, rep.can_apply, label))
        comp_col.addStretch(1)
        tabs.addTab(comp_tab, tr("Components"))
        log = QPlainTextEdit(tabs)
        log.setObjectName("settings.system.log")
        log.setReadOnly(True)
        lines = [line for c in rep.components for line in c.log] + self.session_log
        log.setPlainText("\n".join(lines) if lines else tr("No system change was made by CFA4 yet."))
        tabs.addTab(log, tr("Log"))
        col.addWidget(tabs)
        return box

    def _component(self, parent: QWidget, c: Component, can_apply: bool, label: Callable[..., QLabel]) -> QGroupBox:
        g = QGroupBox(tr(COMPONENT_TITLES.get(c.id, c.id)), parent)
        g.setObjectName(f"settings.system.{c.id}")
        v = QVBoxLayout(g)
        if c.id in COMPONENT_TEXTS:
            v.addWidget(label(g, tr(COMPONENT_TEXTS[c.id]), dim=True))
        state = label(g, fmt("State: {state}", state=tr(STATE_TITLES.get(c.state, c.state))), f"settings.system.{c.id}.state", bold=True)
        if c.state in ("missing", "pending_logout"):
            state.setStyleSheet(f"font-weight: bold; color: {theme.current().accent};")
        v.addWidget(state)
        if c.details or c.guidance:
            v.addWidget(label(g, "\n".join(c.details + c.guidance), f"settings.system.{c.id}.details"))
        row = QHBoxLayout()
        shown = self.shown.get(c.id)
        busy = c.id in self.running.values()

        def button(name: str, text: str, enabled: bool, run: Callable[[], None]) -> None:
            b = QPushButton(text, g)
            b.setObjectName(f"settings.system.{c.id}.{name}")
            b.setAutoDefault(False)
            b.setEnabled(enabled and not busy)
            b.clicked.connect(lambda _c=False: run())
            row.addWidget(b)

        button("check", tr("Check"), True, lambda: self.load(refresh=True))
        if c.can_apply:
            button("plan", tr("Plan…"), True, lambda: self.plan(c.id))
            apply_text = tr("Run Undo…") if shown is not None and shown.undo else tr("Apply…")
            button("apply", apply_text, can_apply and shown is not None and shown.actions > 0, lambda: self.apply(c.id))
            button("undo", tr("Undo…"), c.applied > 0, lambda: self.plan(c.id, undo=True))
        row.addStretch(1)
        v.addLayout(row)
        if shown is not None:
            title = tr("Undo plan") if shown.undo else tr("Plan")
            text = QPlainTextEdit(g)
            text.setObjectName(f"settings.system.{c.id}.planText")
            text.setReadOnly(True)
            text.setPlainText(f"{title}:\n" + ("\n".join(shown.lines) or tr("Nothing to do.")))
            text.setFixedHeight(scale.px(110))
            v.addWidget(text)
        msg = self.messages.get(c.id)
        if msg:
            v.addWidget(label(g, msg, f"settings.system.{c.id}.message"))
        return g
