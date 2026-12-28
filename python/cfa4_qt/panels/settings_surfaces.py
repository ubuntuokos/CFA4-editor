"""Settings ▸ Hardware & Devices ▸ Controller Devices (CFA4-HW-CONTROL-SURFACES-001 FINAL 1.1, §6.1).

The page is one tab widget; this module draws the two read-only tabs of the first step:

* **All devices** (tab 1): the whole catalogue (``surface.catalog``), connected or not, with
  filters for vendor, device type, support status and a text search.
* **Compatibility** (tab 9): the status of every feature of one model, the reason a feature is not
  VERIFIED, the adapter, the date of the last test and the report that backs it, the model's known
  limits and its blocker.

The engine answers ``surface.catalog`` when ``hello.features`` lists ``surfaceAdapters``. Each
model carries ``id``, ``vendor``, ``name``, ``kind``, ``adapter``, ``family`` and, as the engine
computes them (plan §3.1, §3.2), ``goal``, ``phase``, ``status``, ``connection`` (the connection
kinds), ``connectionState``, ``blocked``, ``notes`` and ``features`` (``"<control>.<feature>"`` →
``{status, report, lastTested, reverify, firmware, reason}``). Every key but ``id`` is optional: a
missing one shows as a dash, so an older engine still fills the table. Nothing here is written to
the project or the settings, and the page opens no device.

Object names: ``settings.surfaces.page`` (the tab widget), ``settings.surfaces.refresh``,
``settings.surfaces.status`` (the line above the tabs), ``settings.surfaces.all.table``,
``.vendor``, ``.kind``, ``.state``, ``.search``, ``.count``; ``settings.surfaces.compat.model``
(the model chooser), ``.table``, ``.summary``, ``.notes``.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QObject, Qt
from PySide6.QtWidgets import (
    QAbstractItemView,
    QComboBox,
    QHBoxLayout,
    QHeaderView,
    QLabel,
    QLineEdit,
    QPushButton,
    QTableWidget,
    QTableWidgetItem,
    QTabWidget,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, fmt, tr
from .settings_surfaces_access import ConnectedDevices
from ..design import scale

SURFACES_PAGE = "surfaces"
SURFACES_TITLE = N_("Controller Devices")
FEATURE = "surfaceAdapters"

# The model status of plan §3.2, with a glyph: state is never colour alone (plan §6.4).
STATUS_TEXT = {
    "VERIFIED": "✔ " + N_("Verified"),
    "PARTIAL": "◐ " + N_("Partial"),
    "EXPERIMENTAL": "⚠ " + N_("Experimental"),
    "PLANNED": "○ " + N_("Planned"),
    "BLOCKED": "⛔ " + N_("Blocked"),
    "UNAVAILABLE": "✖ " + N_("Unavailable"),
}
# The feature status of plan §3.1.
FEATURE_TEXT = {
    "VERIFIED": "✔ " + N_("Verified"),
    "PARTIAL": "◐ " + N_("Partially verified"),
    "UNTESTED": "? " + N_("Untested"),
    "UNSUPPORTED": "✖ " + N_("Unsupported"),
    "NOT_APPLICABLE": "– " + N_("Not applicable"),
    "BLOCKED": "⛔ " + N_("Blocked"),
}
GOAL_TEXT = {
    "FULL": N_("Full"),
    "BEST_EFFORT": N_("Best effort"),
    "MODEL_DEPENDENT": N_("Model dependent"),
    "INDIRECT": N_("Indirect (system driver)"),
}
CONNECTION_TEXT = {"usb": N_("USB"), "bluetooth": N_("Bluetooth"), "network": N_("Network"), "midi": N_("MIDI")}
STATE_TEXT = {
    "CONNECTED": N_("Connected"),
    "DISCONNECTED": N_("Not connected"),
    "BUSY": N_("In use by another program"),
    "ERROR": N_("Error"),
    "BLOCKED": N_("Blocked"),
    "DISABLED": N_("Disabled"),
}
KIND_TEXT = {
    "lcd_keypad": N_("LCD key pad"),
    "jog_shuttle": N_("Jog / shuttle"),
    "midi_controller": N_("MIDI controller"),
    "control_surface": N_("Control surface"),
    "knob_pad": N_("Dial / key pad"),
    "pedal": N_("Pedal"),
    "mouse_3d": N_("3D mouse"),
    "network": N_("Network controller"),
    "virtual": N_("Virtual device"),
}
ALL = ""  # the filters' "everything" item
COLUMNS = (N_("Vendor"), N_("Model"), N_("Type"), N_("Goal"), N_("Status"), N_("Connection"), N_("Phase"))


def _s(v: Any) -> str:
    return v if isinstance(v, str) else ""


def _words(table: dict[str, str], key: str) -> str:
    """A catalogue word in the user's language; an unknown one is shown as the engine sent it."""
    return tr(table[key]) if key in table else key


def _status_word(status: str) -> str:
    # the glyph is not translated, the word after it is
    if status in STATUS_TEXT:
        glyph, _, word = STATUS_TEXT[status].partition(" ")
        return f"{glyph} {tr(word)}"
    return status or "—"


def _feature_word(status: str) -> str:
    if status in FEATURE_TEXT:
        glyph, _, word = FEATURE_TEXT[status].partition(" ")
        return f"{glyph} {tr(word)}"
    return status or "—"


class Model:
    """One catalogue entry, read defensively: the engine's text is data, never trusted."""

    def __init__(self, raw: dict[str, Any]) -> None:
        self.id = _s(raw.get("id"))
        self.vendor = _s(raw.get("vendor"))
        self.name = _s(raw.get("name")) or self.id
        self.kind = _s(raw.get("kind"))
        self.adapter = _s(raw.get("adapter"))
        self.family = raw.get("family") if isinstance(raw.get("family"), str) else ""
        self.goal = _s(raw.get("goal"))
        self.phase = _s(raw.get("phase"))
        self.status = _s(raw.get("status"))
        self.state = _s(raw.get("connectionState"))
        self.blocked = _s(raw.get("blocked"))
        self.connection = [c for c in raw.get("connection") or [] if isinstance(c, str)]
        self.notes = [n for n in raw.get("notes") or [] if isinstance(n, str)]
        feats = raw.get("features")
        self.features: dict[str, dict[str, Any]] = {k: v for k, v in feats.items() if isinstance(k, str) and isinstance(v, dict)} if isinstance(feats, dict) else {}

    def connection_text(self) -> str:
        if self.state:
            return _words(STATE_TEXT, self.state)
        return ", ".join(_words(CONNECTION_TEXT, c) for c in self.connection) or "—"

    def row(self) -> list[str]:
        return [self.vendor or "—", self.name, _words(KIND_TEXT, self.kind) if self.kind else "—", _words(GOAL_TEXT, self.goal) if self.goal else "—",
                _status_word(self.status), self.connection_text(), self.phase or "—"]


def parse(reply: Any) -> list[Model]:
    rows = reply.get("models") if isinstance(reply, dict) else None
    rows = rows if isinstance(rows, list) else []
    out = [Model(r) for r in rows if isinstance(r, dict) and isinstance(r.get("id"), str) and r.get("id")]
    return sorted(out, key=lambda m: (m.vendor.lower(), m.name.lower()))


def _item(text: str, tip: str = "") -> QTableWidgetItem:
    it = QTableWidgetItem(text)
    it.setFlags(Qt.ItemFlag.ItemIsEnabled | Qt.ItemFlag.ItemIsSelectable)
    if tip:
        it.setToolTip(tip)
    return it


def _table(parent: QWidget, name: str, headers: list[str]) -> QTableWidget:
    t = QTableWidget(0, len(headers), parent)
    t.setObjectName(name)
    t.setHorizontalHeaderLabels(headers)
    t.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
    t.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
    t.setAlternatingRowColors(True)
    t.verticalHeader().setVisible(False)
    t.horizontalHeader().setSectionResizeMode(QHeaderView.ResizeMode.ResizeToContents)
    t.horizontalHeader().setStretchLastSection(True)
    return t


class Catalog(QObject):
    """The catalogue as the engine answered it. One per dialog, so a rebuilt page does not ask again;
    ``changed`` is called when an answer (or an error) arrives. ``engine`` is the dialog's."""

    def __init__(self, parent: QObject | None, engine: Any, changed: Callable[[], None]) -> None:
        super().__init__(parent)
        self.engine = engine
        self.changed = changed
        self.models: list[Model] = []
        self.error = ""
        self.loading = False
        self.loaded = False

    def supported(self) -> bool:
        """An engine that lists its features must list ``surfaceAdapters``; a stand-in without a hello is asked."""
        hello = getattr(self.engine, "hello", None)
        if isinstance(hello, dict) and hello:
            return FEATURE in (hello.get("features") or [])
        return True

    def load(self, refresh: bool = False) -> None:
        if self.loading or (self.loaded and not refresh):
            return
        call: Callable[..., Any] | None = getattr(self.engine, "call", None)
        if call is None or not self.supported():
            self.loaded, self.error = True, "unsupported"
            self.changed()
            return
        self.loading, self.error = True, ""
        self.changed()

        def done(r: Any, _b: Any = None) -> None:
            self.loading, self.loaded = False, True
            self.models = parse(r)
            if not self.models and isinstance(r, dict) and isinstance(r.get("error"), str):
                self.error = r["error"]
            self.changed()

        def failed(m: Any, *_a: Any) -> None:
            self.loading, self.loaded, self.models, self.error = False, True, [], str(m)
            self.changed()

        call("surface.catalog", {}, on_reply=done, on_error=failed)



class SurfacePages(QWidget):
    """The tab widget of the page, drawn from a :class:`Catalog`."""

    def __init__(self, parent: QWidget | None, catalog: Catalog, connected: ConnectedDevices | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("settings.surfaces.root")
        self.catalog = catalog
        self.connected = connected
        col = QVBoxLayout(self)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(scale.px(8))
        top = QHBoxLayout()
        self.status = QLabel(self)
        self.status.setObjectName("settings.surfaces.status")
        self.status.setWordWrap(True)
        top.addWidget(self.status, 1)
        self.refresh_button = QPushButton(tr("Refresh"), self)
        self.refresh_button.setObjectName("settings.surfaces.refresh")
        self.refresh_button.setAutoDefault(False)
        self.refresh_button.clicked.connect(lambda _c=False: self._refresh())
        top.addWidget(self.refresh_button, 0, Qt.AlignmentFlag.AlignTop)
        col.addLayout(top)
        self.tabs = QTabWidget(self)
        self.tabs.setObjectName("settings.surfaces.page")
        col.addWidget(self.tabs, 1)
        self._all_tab()
        if connected is not None:
            self._connected_tab(connected)
        self._compat_tab()
        self.paint()

    def _refresh(self) -> None:
        self.catalog.load(refresh=True)
        if self.connected is not None:
            self.connected.load(refresh=True)

    # ----- All devices -----
    def _all_tab(self) -> None:
        box = QWidget(self.tabs)
        box.setObjectName("settings.surfaces.all")
        col = QVBoxLayout(box)
        col.setContentsMargins(scale.px(4), scale.px(6), scale.px(4), scale.px(4))
        bar = QHBoxLayout()
        self.vendor = QComboBox(box)
        self.vendor.setObjectName("settings.surfaces.all.vendor")
        self.kind = QComboBox(box)
        self.kind.setObjectName("settings.surfaces.all.kind")
        self.state = QComboBox(box)
        self.state.setObjectName("settings.surfaces.all.state")
        self.search = QLineEdit(box)
        self.search.setObjectName("settings.surfaces.all.search")
        self.search.setPlaceholderText(tr("Search by name…"))
        self.search.setClearButtonEnabled(True)
        for label, w in ((tr("Vendor"), self.vendor), (tr("Type"), self.kind), (tr("Status"), self.state)):
            bar.addWidget(QLabel(label, box))
            bar.addWidget(w)
        bar.addWidget(self.search, 1)
        col.addLayout(bar)
        self.table = _table(box, "settings.surfaces.all.table", [tr(c) for c in COLUMNS])
        col.addWidget(self.table, 1)
        self.count = QLabel(box)
        self.count.setObjectName("settings.surfaces.all.count")
        col.addWidget(self.count)
        self.tabs.addTab(box, tr("All devices"))
        for combo in (self.vendor, self.kind, self.state):
            combo.currentIndexChanged.connect(lambda _i: self._fill_all())
        self.search.textChanged.connect(lambda _t: self._fill_all())

    def _choices(self, combo: QComboBox, everything: str, values: list[tuple[str, str]]) -> None:
        """Re-fill a filter, keeping the choice when it is still offered."""
        keep = combo.currentData()
        combo.blockSignals(True)
        combo.clear()
        combo.addItem(everything, ALL)
        for key, text in values:
            combo.addItem(text, key)
        i = combo.findData(keep)
        combo.setCurrentIndex(i if i >= 0 else 0)
        combo.blockSignals(False)

    def _fill_all(self) -> None:
        vendor, kind, state = self.vendor.currentData() or ALL, self.kind.currentData() or ALL, self.state.currentData() or ALL
        needle = self.search.text().strip().lower()
        rows = [m for m in self.catalog.models if (not vendor or m.vendor == vendor) and (not kind or m.kind == kind) and (not state or m.status == state)
                and (not needle or needle in m.name.lower() or needle in m.vendor.lower() or needle in m.id.lower())]
        self.table.setRowCount(len(rows))
        for r, m in enumerate(rows):
            for c, text in enumerate(m.row()):
                self.table.setItem(r, c, _item(text, m.id if c == 1 else ""))
        self.count.setText(fmt("{shown} of {total} device(s)", shown=len(rows), total=len(self.catalog.models)))

    # ----- Connected devices (plan §6.1 tab 2) -----
    def _connected_tab(self, connected: ConnectedDevices) -> None:
        box = QWidget(self.tabs)
        box.setObjectName("settings.surfaces.connected")
        col = QVBoxLayout(box)
        col.setContentsMargins(scale.px(4), scale.px(6), scale.px(4), scale.px(4))
        self.conn_status = QLabel(box)
        self.conn_status.setObjectName("settings.surfaces.connected.status")
        self.conn_status.setWordWrap(True)
        col.addWidget(self.conn_status)
        self.conn_table = _table(box, "settings.surfaces.connected.table", [tr("Device"), tr("Status"), tr("What to do")])
        col.addWidget(self.conn_table, 1)
        self.conn_problems = QLabel(box)
        self.conn_problems.setObjectName("settings.surfaces.connected.problems")
        self.conn_problems.setWordWrap(True)
        self.conn_problems.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        col.addWidget(self.conn_problems)
        self.conn_access = QWidget(box)
        self.conn_access_col = QVBoxLayout(self.conn_access)
        self.conn_access_col.setContentsMargins(0, 0, 0, 0)
        col.addWidget(QLabel(tr("Device access"), box))
        col.addWidget(self.conn_access)
        self.tabs.addTab(box, tr("Connected devices"))
        self._fill_connected()

    def _fill_connected(self) -> None:
        if self.connected is None:
            return
        self.connected.fill(self.conn_table, self.conn_problems, self.conn_status, _item)
        while self.conn_access_col.count():
            w = self.conn_access_col.takeAt(0)
            old = w.widget() if w is not None else None
            if old is not None:
                old.setParent(None)  # gone for findChild at once, not at the next event loop
                old.deleteLater()
        self.conn_access_col.addWidget(self.connected.access_box(self.conn_access))

    # ----- Compatibility -----
    def _compat_tab(self) -> None:
        box = QWidget(self.tabs)
        box.setObjectName("settings.surfaces.compat")
        self.compat_box = box
        col = QVBoxLayout(box)
        col.setContentsMargins(scale.px(4), scale.px(6), scale.px(4), scale.px(4))
        bar = QHBoxLayout()
        bar.addWidget(QLabel(tr("Device"), box))
        self.chooser = QComboBox(box)
        self.chooser.setObjectName("settings.surfaces.compat.model")
        self.chooser.setSizeAdjustPolicy(QComboBox.SizeAdjustPolicy.AdjustToContents)
        bar.addWidget(self.chooser, 1)
        col.addLayout(bar)
        self.summary = QLabel(box)
        self.summary.setObjectName("settings.surfaces.compat.summary")
        self.summary.setWordWrap(True)
        self.summary.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        col.addWidget(self.summary)
        self.features = _table(box, "settings.surfaces.compat.table",
                               [tr("Control"), tr("Feature"), tr("Status"), tr("Last test"), tr("Report"), tr("Reason")])
        col.addWidget(self.features, 1)
        self.notes = QLabel(box)
        self.notes.setObjectName("settings.surfaces.compat.notes")
        self.notes.setWordWrap(True)
        self.notes.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        col.addWidget(self.notes)
        self.tabs.addTab(box, tr("Compatibility"))
        self.chooser.currentIndexChanged.connect(lambda _i: self._fill_compat())

    def select(self, model_id: str) -> bool:
        """Show a model on the Compatibility tab (links from the All devices tab, agents)."""
        i = self.chooser.findData(model_id)
        if i < 0:
            return False
        self.chooser.setCurrentIndex(i)
        self.tabs.setCurrentWidget(self.compat_box)
        return True

    def _fill_compat(self) -> None:
        m = next((x for x in self.catalog.models if x.id == self.chooser.currentData()), None)
        self.features.setRowCount(0)
        if m is None:
            self.summary.setText("")
            self.notes.setText("")
            return
        goal = _words(GOAL_TEXT, m.goal) if m.goal else "—"
        lines = [fmt("Status: {status} · Goal: {goal}", status=_status_word(m.status), goal=goal),
                 fmt("Adapter: {adapter}", adapter=m.adapter or tr("none yet"))]
        if m.blocked:
            lines.append(fmt("Blocked: {reason}", reason=m.blocked))
        self.summary.setText("\n".join(lines))
        keys = sorted(m.features)
        self.features.setRowCount(len(keys))
        for r, key in enumerate(keys):
            f = m.features[key]
            control, _, feature = key.partition(".")
            status = _s(f.get("status"))
            reason = _s(f.get("reason"))
            if f.get("reverify"):
                reason = (reason + " " if reason else "") + tr("Re-verification needed: the report is for another adapter version.")
            if not reason and status not in ("VERIFIED", "NOT_APPLICABLE"):
                reason = {"UNTESTED": tr("No hardware test report yet."), "PARTIAL": tr("Only part of it is verified by a hardware test report."),
                          "UNSUPPORTED": tr("The adapter does not offer this feature."),
                          "BLOCKED": tr("Blocked: see the reason above.")}.get(status, "")
            firmware = _s(f.get("firmware"))
            if firmware and status == "VERIFIED":
                reason = (reason + " " if reason else "") + fmt("Verified with firmware {firmware}.", firmware=firmware)
            for c, text in enumerate((control, feature, _feature_word(status), _s(f.get("lastTested")) or "—", _s(f.get("report")) or "—", reason or "—")):
                self.features.setItem(r, c, _item(text, key if c == 1 else ""))
        if not keys:
            self.features.setRowCount(1)
            self.features.setItem(0, 0, _item(tr("No feature is listed for this model yet.")))
        self.notes.setText("\n".join("• " + n for n in m.notes))

    # ----- the whole page -----
    def paint(self) -> None:
        if self.catalog.loading:
            self.status.setText(tr("Loading the device catalogue…"))
        elif self.catalog.error == "unsupported":
            self.status.setText(tr("This engine does not offer the device catalogue."))
        elif self.catalog.error:
            self.status.setText(fmt("The device catalogue could not be read: {error}", error=self.catalog.error))
        elif self.catalog.loaded:
            self.status.setText(tr("Read-only: every device CFA4 plans or supports, connected or not. The status is computed from hardware test reports."))
        else:
            self.status.setText("")
        self.refresh_button.setEnabled(not self.catalog.loading)
        vendors = sorted({m.vendor for m in self.catalog.models if m.vendor}, key=str.lower)
        kinds = sorted({m.kind for m in self.catalog.models if m.kind})
        states = [s for s in STATUS_TEXT if any(m.status == s for m in self.catalog.models)]
        self._choices(self.vendor, tr("All vendors"), [(v, v) for v in vendors])
        self._choices(self.kind, tr("All types"), [(k, _words(KIND_TEXT, k)) for k in kinds])
        self._choices(self.state, tr("All statuses"), [(s, _status_word(s)) for s in states])
        self._fill_all()
        keep = self.chooser.currentData()
        self.chooser.blockSignals(True)
        self.chooser.clear()
        for m in self.catalog.models:
            self.chooser.addItem(f"{m.vendor} {m.name}".strip(), m.id)
        i = self.chooser.findData(keep)
        self.chooser.setCurrentIndex(i if i >= 0 else (0 if self.catalog.models else -1))
        self.chooser.blockSignals(False)
        self._fill_compat()
        self._fill_connected()


class SurfacePagesHost(QObject):
    """What the Preferences dialog holds: the catalogue and the page that shows it."""

    def __init__(self, parent: QObject | None, engine: Any, changed: Callable[[str], None]) -> None:
        super().__init__(parent)
        self.view: SurfacePages | None = None
        self.catalog = Catalog(self, engine, self._changed)
        self.connected = ConnectedDevices(self, engine, self._changed)
        self._changed_page = changed

    def _changed(self) -> None:
        try:
            if self.view is not None:
                self.view.paint()
        except RuntimeError:
            self.view = None  # the page was rebuilt meanwhile

    def load(self, page: str, refresh: bool = False) -> None:
        if page == SURFACES_PAGE:
            self.catalog.load(refresh)
            self.connected.load(refresh)

    def page(self, parent: QWidget) -> QWidget:
        self.view = SurfacePages(parent, self.catalog, self.connected)
        return self.view
