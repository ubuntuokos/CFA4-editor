"""Settings ▸ Hardware & Devices ▸ Controller Devices ▸ **Connected devices**
(CFA4-HW-CONTROL-SURFACES-001 FINAL 1.1, §6.1 tab 2; AC-12, AC-13).

* The devices the engine reads now (``surface.devices``): name, state, and, when a device or an
  adapter family reports a problem, what happened and what to do, in the user's language. The
  engine sends the problem as ``<code>: <text>``; the code picks the sentence pair of
  :data:`HINTS` (the English source of ``ErrorCode::hint`` in ``crates/surface-adapters``, kept equal to it
  by ``python/tests/test_qt_surface_i18n.py``), translated through ``i18n/<lang>.tsv``.
* **Device access**: the udev rule of the adapter-driven decks as the ``deck-udev-rule`` component of
  ``cfa4-system-helper`` (``system.components`` / ``system.plan`` / ``system.apply`` / ``system.disable``
  with ``component``). *Plan…* shows the exact file, *Apply…* sends only the digest of the plan on screen
  and ``pkexec`` asks for the password; refusing it writes nothing (AC-09). Nothing here runs as root.

Object names: ``settings.surfaces.connected`` (the tab), ``settings.surfaces.connected.table``,
``.status``, ``.problems``, ``settings.system.deck-udev-rule*`` (the component box, as on the system page).
"""

from __future__ import annotations

import re
from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QObject
from PySide6.QtWidgets import QLabel, QVBoxLayout, QWidget

from ..i18n import N_, fmt, tr
from .settings_system import SystemPage, SystemReport

DECK_RULE = "deck-udev-rule"

# The English source of ``ErrorCode::hint`` (crates/surface-adapters/src/wire.rs), by wire code. Plain
# strings on purpose: they are looked up with ``tr()`` at run time, and the test keeps them equal to the
# Rust source and translated in ``i18n/hu.tsv``.
HINTS: dict[str, tuple[str, str]] = {
    "permission_denied": (
        "CFA4 may not open the device.",
        "Plug the device in again. If CFA4 was not installed from the .deb package, open the Controllers page to see the udev rule to install.",
    ),
    "device_busy": (
        "Another program is using the device.",
        "Close the other program (for example Bitfocus Companion) and plug the device in again; CFA4 does not take it over.",
    ),
    "firmware_unknown": (
        "The device's firmware does not answer as expected.",
        "Update or reset the device with its maker's tool, then reconnect it; send the Diagnostics data if it persists.",
    ),
    "protocol_mismatch": (
        "The device or the adapter speaks a protocol this CFA4 does not know.",
        "Update CFA4 and its adapters to the same version, then restart the adapter.",
    ),
    "io_timeout": ("The device stopped answering.", "Check the cable and the USB port, then plug the device in again."),
    "io_error": ("Reading or writing the device failed.", "Plug the device in again; if it repeats, save the Diagnostics data."),
    "bad_request": (
        "The adapter received a command it could not read.",
        "Restart the adapter; if it repeats, report it with the Diagnostics data.",
    ),
    "device_not_found": ("The device is no longer connected.", "Connect the device again."),
    "unsupported": ("The device has no such key or output.", "Choose a control the device has (see the Compatibility tab)."),
    "internal": (
        "The adapter failed unexpectedly.",
        "Restart the adapter; the other devices keep working. Report it with the Diagnostics data.",
    ),
}
_CODE = re.compile(r"^([a-z][a-z_]{1,31}):\s*(.*)$", re.S)
MAX_SHOWN = 200  # rows and problem lines drawn; the rest is cut (the engine's text is data)

DEVICE_STATES = {
    "connected": N_("Connected"),
    "ready": N_("Connected"),
    "disabled": N_("Disabled"),
    "error": N_("Error"),
    "blocked": N_("Blocked"),
    "busy": N_("In use by another program"),
    "disconnected": N_("Not connected"),
}


def explain(text: str) -> str:
    """A problem the engine reported, for the user: a known code gives the translated sentence and
    action (the engine's own wording is left out); anything else is shown as sent."""
    m = _CODE.match(text.strip())
    if m and m.group(1) in HINTS:
        what, action = HINTS[m.group(1)]
        return f"{tr(what)} {tr(action)}"
    return text.strip()


def _text(v: Any) -> str:
    return v if isinstance(v, str) else ""


def parse_devices(reply: Any) -> tuple[list[dict[str, str]], list[str]]:
    """(rows, problems) from ``surface.devices``; odd input gives what it holds and never raises."""
    r = reply if isinstance(reply, dict) else {}
    rows: list[dict[str, str]] = []
    devices, listed = r.get("devices"), r.get("problems")
    for d in devices if isinstance(devices, list) else []:
        if isinstance(d, dict) and _text(d.get("device")):
            rows.append({"id": _text(d.get("device")), "name": _text(d.get("name")) or _text(d.get("device")),
                         "state": _text(d.get("state")), "error": _text(d.get("error"))})
    problems = [p for p in (listed if isinstance(listed, list) else []) if isinstance(p, str) and p.strip()]
    return rows[:MAX_SHOWN], problems[:MAX_SHOWN]


class DeckRule(SystemPage):
    """The ``deck-udev-rule`` component: the system page's state machine, asked for this one id."""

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

        self._call("system.components", {"component": DECK_RULE}, ok, fail)

    def event(self, message: dict[str, Any]) -> bool:
        return message.get("component") == DECK_RULE and super().event(message)


def _note(parent: QWidget, text: str, name: str = "") -> QLabel:
    label = QLabel(text, parent)
    label.setWordWrap(True)
    if name:
        label.setObjectName(name)
    return label


class ConnectedDevices(QObject):
    """The state behind the tab: the device list and the udev-rule component."""

    def __init__(self, parent: QObject | None, engine: Any, changed: Callable[[], None]) -> None:
        super().__init__(parent)
        self.engine = engine
        self.changed = changed
        self.rows: list[dict[str, str]] = []
        self.problems: list[str] = []
        self.error = ""
        self.loading = False
        self.loaded = False
        self.rule = DeckRule(engine, changed)

    def load(self, refresh: bool = False) -> None:
        if not self.loading and (refresh or not self.loaded):
            call: Callable[..., Any] | None = getattr(self.engine, "call", None)
            if call is None:
                self.loaded, self.error = True, tr("no answer")
            else:
                self.loading, self.error = True, ""

                def done(r: Any, _b: Any = None) -> None:
                    self.loading, self.loaded = False, True
                    self.rows, self.problems = parse_devices(r)
                    self.changed()

                def failed(m: Any, *_a: Any) -> None:
                    self.loading, self.loaded, self.rows, self.problems, self.error = False, True, [], [], str(m)
                    self.changed()

                call("surface.devices", {}, on_reply=done, on_error=failed)
        self.rule.load(refresh)

    def state_text(self, state: str) -> str:
        return tr(DEVICE_STATES[state]) if state in DEVICE_STATES else (state or "—")

    def fill(self, table: Any, problems: QLabel, status: QLabel, item: Callable[[str], Any]) -> None:
        """Draw the list into the widgets of the tab."""
        if self.loading:
            status.setText(tr("Checking…"))
        elif self.error:
            status.setText(fmt("The device list could not be read: {error}", error=self.error))
        elif self.rows:
            status.setText(tr("The devices CFA4 reads now. A device that does not work shows what happened and what to do."))
        else:
            status.setText(tr("No control surface connected."))
        table.setRowCount(len(self.rows))
        for r, d in enumerate(self.rows):
            todo = explain(d["error"]) if d["error"] else "—"
            for c, text in enumerate((d["name"], self.state_text(d["state"]), todo)):
                table.setItem(r, c, item(text))
        problems.setText("\n".join("• " + explain(p) for p in self.problems))
        problems.setVisible(bool(self.problems))

    def access_box(self, parent: QWidget) -> QWidget:
        """The Device access box: the rule component with Check, Plan…, Apply…, Undo…."""
        box = QWidget(parent)
        box.setObjectName("settings.surfaces.connected.access")
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        rep = self.rule.report
        if rep is None or rep.get(DECK_RULE) is None:
            text = fmt("Check failed: {error}", error=self.rule.error) if self.rule.error else tr("Checking…")
            col.addWidget(_note(box, text, "settings.surfaces.connected.access.status"))
            return box
        if not rep.can_apply:
            col.addWidget(_note(box, tr("The rule cannot be installed from this build. Copy 71-cfa4-deck-adapters.rules from the CFA4 archive (packaging/linux) to /etc/udev/rules.d/ on the host, reload udev and plug the device in again."),
                                "settings.surfaces.connected.access.manual"))
        comp = rep.get(DECK_RULE)
        if comp is not None:
            col.addWidget(self.rule._component(box, comp, rep.can_apply, lambda p, text, name="", dim=False, bold=False: _note(p, text, name)))
        return box
