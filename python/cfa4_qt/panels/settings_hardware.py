"""The Qt-only Settings pages of CFA4-SETTINGS-HW-002 (``docs/plans/CFA4-SETTINGS-HW-002.md``).

``arrange`` lays the engine's categories out under the groups of ``prefs.schema``
(``crates/engine/src/settings.rs`` ``groups()``) and adds two pages the engine schema does not
carry: Hardware & Devices ▸ **Accelerators (GPU / NPU)**, first in its group, and Media & Playback ▸
**Decoding & Encoding**, after Media. An engine that sends no ``groups`` keeps the flat list.

``HardwarePages`` asks the engine for ``hardware.inventory`` / ``codecs.capabilities`` once per
dialog (Detect Again asks with ``refresh``) and draws the read-only tables. CFA4 changes nothing
on the system here; the decoding page's two fields are the Playback category's own keys.

Object names: ``settings.group.<id>`` (the group headings), ``settings.accelerators.devices``,
``settings.accelerators.plans``, ``settings.accelerators.refresh``, ``settings.accelerators.capability``,
``settings.accelerators.report`` (the compatibility report, saved to a file the person picks), ``settings.codecs.table``,
``settings.codecs.hardwareDecoder``, ``settings.codecs.gstreamer``, ``settings.codecs.refresh``.
"""

from __future__ import annotations

import json
from collections.abc import Callable
from pathlib import Path
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtWidgets import (
    QAbstractItemView,
    QCheckBox,
    QComboBox,
    QFileDialog,
    QHBoxLayout,
    QHeaderView,
    QLabel,
    QPushButton,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
    QWidget,
)

from .. import theme
from ..design import scale
from ..hardware_report import CHOICE_TITLES, TASK_TITLES, WORKLOAD_TITLES, Capability, Codecs, Hardware, LiveRoute, ReportError, RouteChoices, ai_compute, pci_name
from ..human_only import HUMAN_ONLY_PROPERTY
from ..i18n import N_, fmt, tr
from .settings_gpu_unlock import accelerator_line
from .settings_peer_sharing import peer_sharing_section
from .device_page import CAPABILITIES, DETAILS, DIAGNOSTICS, DRIVERS, DeviceEntry, DevicePage, rows_widget
from .settings_cameras import CAMERAS_PAGE, CAMERAS_TITLE
from .settings_surfaces import SURFACES_PAGE, SURFACES_TITLE
from .settings_inputs import MIDI_PAGE, MIDI_TITLE, TABLETS_PAGE, TABLETS_TITLE
from .settings_devices import DISPLAYS_PAGE, DISPLAYS_TITLE, STORAGE_PAGE, STORAGE_TITLE
from .settings_overview import OVERVIEW_PAGE, OVERVIEW_TITLE
from .settings_ai_servers import AI_SERVERS_PAGE, AI_SERVERS_TITLE
from .settings_adapters import ADAPTERS_PAGE, ADAPTERS_TITLE
from .settings_runtime import RUNTIME_PAGE, RUNTIME_TITLE
from .settings_diagnostics import VERSIONS_PAGE, VERSIONS_TITLE
from .settings_system import SYSTEM_PAGE, SYSTEM_TITLE

ACCELERATORS_PAGE = "accelerators"
DECODING_PAGE = "decoding"
# the pages without a prefs.schema category of their own (Displays, Storage Devices and Cameras have one
# since CFA4-SETTINGS-HW-009; against an older engine their page carries "qtOnly" instead)
QT_ONLY_PAGES = frozenset({OVERVIEW_PAGE, ACCELERATORS_PAGE, TABLETS_PAGE, MIDI_PAGE, SURFACES_PAGE, DECODING_PAGE, SYSTEM_PAGE, RUNTIME_PAGE, AI_SERVERS_PAGE, VERSIONS_PAGE, ADAPTERS_PAGE})
# the schema's custom rows of the device pages: the device list, drawn by the Qt page of that name
DEVICE_ROWS = {"displayDevices": DISPLAYS_PAGE, "storageDevices": STORAGE_PAGE, "cameraDevices": CAMERAS_PAGE}
DECODING_FIELDS = ("playback.hardwareDecoding", "playback.draftDecode")
ACCELERATORS_TITLE = N_("Accelerators (GPU / NPU)")
DECODING_TITLE = N_("Decoding & Encoding")
TIER_TITLES = {"T0": N_("T0: detected only"), "T1": N_("T1: a driver starts on this device")}
REPORT_FILE = "cfa4-compatibility-report.json"
# the reasons the engine gives for a backend a GPU cannot use (`backends_of`); a driver's own message stays as it is
BACKEND_REASONS = (N_("needs an NVIDIA GPU on the proprietary driver"), N_("needs another vendor's GPU"),
                   N_("needs a GPU with a VA-API driver"))


def _yes_no(value: bool | None) -> str:
    return tr("Unknown") if value is None else tr("Yes") if value else tr("No")


def _gib(value: int) -> str:
    return f"{value / (1 << 30):.1f} GiB"


def capability_rows(c: Capability) -> list[tuple[str, str]]:
    """The capability report of one GPU as key / value rows."""
    memory = tr("Unknown")
    if c.vram_total is not None:
        memory = _gib(c.vram_total) if c.vram_free is None else fmt("{free} free of {total}", free=_gib(c.vram_free), total=_gib(c.vram_total))
    precision = ", ".join(f"{name}: {_yes_no(on)}" for name, on in (("FP16", c.fp16), ("FP64", c.fp64)))
    backends = "\n".join(f"{name}: {tr('Available')}" if usable else f"{name}: {tr('Not available')} ({tr(why)})"
                         for name, usable, why in c.backends)
    kind = tr("Unknown") if c.integrated is None else tr("Integrated") if c.integrated else tr("Dedicated")
    return [
        (tr("Support level"), tr(TIER_TITLES[c.tier]) if c.tier in TIER_TITLES else tr("Unknown")),
        (tr("GPU type"), kind),
        (tr("Driver version"), c.driver_version or tr("Unknown")),
        (tr("Video memory"), memory),
        (tr("Display connected"), _yes_no(c.display)),
        (tr("Compute capability"), c.compute or tr("Unknown")),
        ("Vulkan", c.vulkan or tr("Unknown")),
        (tr("Shader precision"), precision),
        (tr("Hardware decoding"), "\n".join(c.decode) or tr("Unknown")),
        (tr("Hardware encoding"), "\n".join(c.encode) or tr("Unknown")),
        (tr("Backends"), backends or tr("Unknown")),
    ]


def field_rows(rows: Any, keys: tuple[str, ...]) -> list[dict[str, Any]]:
    """The field rows of ``keys`` anywhere in ``rows`` (groups included), in the order of ``keys``."""
    found: dict[str, dict[str, Any]] = {}

    def walk(rs: Any) -> None:
        for r in rs if isinstance(rs, list) else []:
            if not isinstance(r, dict):
                continue
            f = r.get("field")
            if r.get("type") == "field" and isinstance(f, dict) and f.get("key") in keys:
                found.setdefault(str(f["key"]), r)
            elif r.get("type") == "group":
                walk(r.get("rows"))

    walk(rows)
    return [found[k] for k in keys if k in found]


def _decoding_page(playback: dict[str, Any] | None) -> dict[str, Any]:
    rows: list[dict[str, Any]] = []
    if playback is not None:
        rows += field_rows(playback.get("rows"), DECODING_FIELDS)
        rows += [r for r in playback.get("rows") or [] if isinstance(r, dict) and r.get("type") == "note"
                 and str(r.get("text") or "").startswith("Hardware decoding")]
    rows.append({"type": "custom", "id": "codecs"})
    return {"id": DECODING_PAGE, "title": DECODING_TITLE, "group": "media", "qtOnly": True, "rows": rows}


def _accelerators_page() -> dict[str, Any]:
    return {"id": ACCELERATORS_PAGE, "title": ACCELERATORS_TITLE, "group": "hardware", "qtOnly": True,
            "rows": [{"type": "custom", "id": "accelerators"}]}


def _overview_page() -> dict[str, Any]:
    return {"id": OVERVIEW_PAGE, "title": OVERVIEW_TITLE, "group": "hardware", "qtOnly": True,
            "rows": [{"type": "custom", "id": "overview"}]}


def _device_page(page: str, title: str) -> dict[str, Any]:
    return {"id": page, "title": title, "group": "hardware", "qtOnly": True, "rows": [{"type": "custom", "id": page}]}


def _system_page() -> dict[str, Any]:
    return {"id": SYSTEM_PAGE, "title": SYSTEM_TITLE, "group": "hardware", "qtOnly": True,
            "rows": [{"type": "custom", "id": "system"}]}


def _ai_servers_page() -> dict[str, Any]:
    return {"id": AI_SERVERS_PAGE, "title": AI_SERVERS_TITLE, "group": "ai", "qtOnly": True,
            "rows": [{"type": "custom", "id": AI_SERVERS_PAGE}]}


def _runtime_page() -> dict[str, Any]:
    return {"id": RUNTIME_PAGE, "title": RUNTIME_TITLE, "group": "ai", "qtOnly": True,
            "rows": [{"type": "custom", "id": RUNTIME_PAGE}]}


def _adapters_page() -> dict[str, Any]:
    return {"id": ADAPTERS_PAGE, "title": ADAPTERS_TITLE, "group": "system", "qtOnly": True,
            "rows": [{"type": "custom", "id": ADAPTERS_PAGE}]}


def _versions_page() -> dict[str, Any]:
    return {"id": VERSIONS_PAGE, "title": VERSIONS_TITLE, "group": "system", "qtOnly": True,
            "rows": [{"type": "custom", "id": VERSIONS_PAGE}]}


def arrange(schema: Any) -> list[tuple[dict[str, Any] | None, list[dict[str, Any]]]]:
    """``[(group, pages)]`` in display order; ``group`` is None for the flat list of an engine
    without groups. A page of a group the schema does not list goes under General."""
    raw = schema if isinstance(schema, dict) else {}
    cats = [c for c in raw.get("categories") or [] if isinstance(c, dict) and isinstance(c.get("id"), str)]
    groups = [g for g in raw.get("groups") or [] if isinstance(g, dict) and isinstance(g.get("id"), str)]
    if not groups:
        return [(None, cats)] if cats else []
    known = {str(g["id"]) for g in groups}
    fallback = "general" if "general" in known else str(groups[0]["id"])

    def group_of(c: dict[str, Any]) -> str:
        g = c.get("group")
        return g if isinstance(g, str) and g in known else fallback

    playback = next((c for c in cats if c.get("id") == "playback"), None)
    out: list[tuple[dict[str, Any] | None, list[dict[str, Any]]]] = []
    for g in groups:
        members = [c for c in cats if group_of(c) == g["id"]]
        if g["id"] == "hardware":
            # Overview, then Accelerators first; System Settings (root) last (CFA4-SETTINGS-HW-003 R3, R4);
            # Displays and Storage Devices after Accelerators (CFA4-SETTINGS-HW-004), then Cameras, Drawing Tablets, MIDI (HW-005)
            # Displays, Storage Devices and Cameras are schema categories since HW-009 (their keys, defaults
            # and Reset come from prefs.schema); an older engine without them gets the Qt-only page
            def schema_or_qt(page: str, title: str, members: list[dict[str, Any]] = members) -> dict[str, Any]:
                own = next((c for c in members if c.get("id") == page), None)
                if own is None:
                    return _device_page(page, title)
                members.remove(own)
                return own

            members[0:0] = [_overview_page(), _accelerators_page(), schema_or_qt(DISPLAYS_PAGE, DISPLAYS_TITLE),
                            schema_or_qt(STORAGE_PAGE, STORAGE_TITLE), schema_or_qt(CAMERAS_PAGE, CAMERAS_TITLE),
                            _device_page(TABLETS_PAGE, TABLETS_TITLE), _device_page(MIDI_PAGE, MIDI_TITLE),
                            _device_page(SURFACES_PAGE, SURFACES_TITLE)]
            members.append(_system_page())
        if g["id"] == "ai":
            members.append(_ai_servers_page())
            members.append(_runtime_page())
        if g["id"] == "system":
            members.append(_adapters_page())
            members.append(_versions_page())
        if g["id"] == "media" and playback is not None:
            after = next((i + 1 for i, c in enumerate(members) if c.get("id") == "media"), len(members))
            members.insert(after, _decoding_page(playback))
        if members:
            out.append((g, members))
    return out


def _read_only(table: QTableWidget) -> None:
    table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
    table.setSelectionMode(QAbstractItemView.SelectionMode.NoSelection)
    table.verticalHeader().setVisible(False)
    table.horizontalHeader().setSectionResizeMode(QHeaderView.ResizeMode.ResizeToContents)
    table.horizontalHeader().setStretchLastSection(True)


def _label(parent: QWidget, text: str, name: str = "", dim: bool = False, bold: bool = False) -> QLabel:
    label = QLabel(text, parent)
    label.setWordWrap(True)
    if name:
        label.setObjectName(name)
    style = []
    if dim:
        style.append(f"color: {theme.current().text_dim}; font-size: {scale.font_px(11.5)}px;")
    if bold:
        style.append("font-weight: bold;")
    if style:
        label.setStyleSheet(" ".join(style))
    return label


def tr_reason(text: str) -> str:
    """``backend@device: why`` with the reason translated."""
    head, sep, why = text.partition(": ")
    return f"{head}: {tr(why)}" if sep else text


def _fit(table: QTableWidget) -> None:
    """Tall enough for every row: the page scrolls, not the table."""
    height = table.horizontalHeader().height() + 4 + sum(table.rowHeight(r) for r in range(table.rowCount()))
    table.setFixedHeight(max(height, 40))
    table.setVerticalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)


class HardwarePages:
    """The reports behind the two pages. ``engine.call(method, params, on_reply, on_error)`` is the
    engine client's; ``changed(page)`` runs when a report for ``page`` arrived or failed."""

    def __init__(self, engine: Any, changed: Callable[[str], None]) -> None:
        self.engine = engine
        self.changed = changed
        self.hardware: Hardware | None = None
        self.hardware_error = ""
        self.ai_use_error = ""
        # where the compatibility report went, or why it did not
        self.report_status = ""
        # compute capability by PCI address, from a running AI service; empty without one
        self.ai_compute: dict[str, str] = {}
        self.codecs: Codecs | None = None
        self.codecs_error = ""
        # the routes the running engine chose (perf.stats), None until they arrive
        self.live: tuple[LiveRoute, ...] | None = None
        # the device choices saved for the next start (route.preferences), None for an engine without them
        self.choices: RouteChoices | None = None
        self.choice_error = ""
        self._asked: set[str] = set()
        # the device chosen on each device page, kept across rebuilds
        self.selected: dict[str, str] = {}
        # set by the dialog: open another page (the System Settings (root) links)
        self.open_page: Callable[[str], None] | None = None
        # set by the dialog: whether the system check found something to fix
        self.system_attention: Callable[[], bool] = lambda: False

    # ----- the engine -----
    def load(self, page: str, refresh: bool = False) -> None:
        """Ask for the report ``page`` shows, once (again with ``refresh``)."""
        if page not in (ACCELERATORS_PAGE, DECODING_PAGE) or (page in self._asked and not refresh):
            return
        self._asked.add(page)
        if page == ACCELERATORS_PAGE:
            self._load_live()
            self._load_choices()
            self._load_ai_devices()
        method = "hardware.inventory" if page == ACCELERATORS_PAGE else "codecs.capabilities"
        if refresh:
            if page == ACCELERATORS_PAGE:
                self.hardware, self.hardware_error = None, ""
            else:
                self.codecs, self.codecs_error = None, ""
            self.changed(page)
        call = getattr(self.engine, "call", None)
        if call is None:
            self._failed(page, tr("no answer"))
            return
        call(method, {"refresh": True} if refresh else {},
             lambda r, _b=None, p=page: self._loaded(p, r), lambda m, p=page: self._failed(p, str(m)))

    def _load_live(self) -> None:
        """Ask for the routes in use (``perf.stats`` ``route``); an engine without them leaves the table empty."""
        call = getattr(self.engine, "call", None)
        if call is None:
            return

        def got(result: Any, _b: Any = None) -> None:
            self.live = LiveRoute.parse_all(result)
            self.changed(ACCELERATORS_PAGE)

        def failed(_m: Any) -> None:
            self.live = ()
            self.changed(ACCELERATORS_PAGE)

        call("perf.stats", {}, got, failed)

    def _load_ai_devices(self) -> None:
        """Ask the AI service for its devices; without a running service the page shows nothing of it."""
        execute = getattr(self.engine, "execute", None)
        if execute is None:
            return

        def got(result: Any, _b: Any = None) -> None:
            self.ai_compute = ai_compute(result)
            self.changed(ACCELERATORS_PAGE)

        def failed(_m: Any) -> None:
            self.ai_compute = {}

        execute("aiRuntime.devices", {}, got, failed)

    def _load_choices(self) -> None:
        """Ask for the saved device choices (``route.preferences``); an engine without them hides the box."""
        self._send_choices([("route.preferences", {})])

    def set_choice(self, family: str, preference: str) -> None:
        """Save one family's device choice (``auto``, ``cpu`` or a device id); it applies at the next start."""
        self._send_choices([("route.setPreference", {"family": family, "preference": preference})])

    def set_vendor_locked(self, allowed: bool) -> None:
        self._send_choices([("route.setPreference", {"allowVendorLocked": allowed})])

    def reset_choices(self) -> None:
        """Back to Automatic everywhere, vendor-specific backends allowed."""
        steps = [("route.setPreference", {"family": f, "preference": "auto"}) for f in CHOICE_TITLES]
        self._send_choices([*steps, ("route.setPreference", {"allowVendorLocked": True})])

    def _send_choices(self, steps: list[tuple[str, dict[str, Any]]]) -> None:
        """Run the engine calls one after the other; the last answer is the page's choices."""
        call = getattr(self.engine, "call", None)
        if call is None or not steps:
            return
        (method, params), rest = steps[0], steps[1:]

        def got(result: Any, _b: Any = None) -> None:
            if rest:
                self._send_choices(rest)
                return
            self.choices, self.choice_error = RouteChoices.parse(result), ""
            self.changed(ACCELERATORS_PAGE)

        def failed(message: Any) -> None:
            if method == "route.preferences":  # an engine without the command: no box
                self.choices = None
            else:
                self.choice_error = str(message) or tr("no answer")
            self.changed(ACCELERATORS_PAGE)

        call(method, params, got, failed)

    def _loaded(self, page: str, result: Any) -> None:
        try:
            if page == ACCELERATORS_PAGE:
                self.hardware, self.hardware_error = Hardware.parse(result), ""
            else:
                self.codecs, self.codecs_error = Codecs.parse(result), ""
        except ReportError as e:
            self._failed(page, str(e))
            return
        self.changed(page)

    def _failed(self, page: str, message: str) -> None:
        if page == ACCELERATORS_PAGE:
            self.hardware, self.hardware_error = None, message or tr("no answer")
        else:
            self.codecs, self.codecs_error = None, message or tr("no answer")
        self.changed(page)

    def _refresh_button(self, parent: QWidget, name: str, page: str) -> QPushButton:
        b = QPushButton(tr("Detect Again"), parent)
        b.setObjectName(name)
        b.setAutoDefault(False)
        b.clicked.connect(lambda _c=False: self.load(page, refresh=True))
        return b

    def system_link(self, parent: QWidget, name: str, text: str) -> QPushButton:
        """A link to System Settings (root), where a missing group or driver is fixed."""
        b = QPushButton(text, parent)
        b.setObjectName(name)
        b.setAutoDefault(False)
        b.setFlat(True)
        b.setStyleSheet(f"QPushButton {{ color: {theme.current().accent}; text-align: left; border: none; }}")
        b.clicked.connect(lambda _c=False: self.open_page(SYSTEM_PAGE) if self.open_page else None)
        return b

    def save_report(self, parent: QWidget) -> None:
        """Ask the engine for the compatibility report and save it where the person says. Nothing is
        sent anywhere."""
        call = getattr(self.engine, "call", None)
        if call is None:
            self._report_done(tr("no answer"), False)
            return

        def got(result: Any, _b: Any = None) -> None:
            report = result.get("report") if isinstance(result, dict) else None
            if not isinstance(report, dict):
                self._report_done(tr("no answer"), False)
                return
            path, _f = QFileDialog.getSaveFileName(parent.window(), tr("Save Compatibility Report"), str(Path.home() / REPORT_FILE),
                                                   tr("JSON files (*.json)"))
            if not path:
                return
            try:
                Path(path).write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
            except OSError as e:
                self._report_done(str(e), False)
                return
            self._report_done(path, True)

        call("hardware.compatibilityReport", {}, got, lambda m: self._report_done(str(m), False))

    def _report_done(self, detail: str, saved: bool) -> None:
        self.report_status = (fmt("Report saved: {path}", path=detail) if saved
                              else fmt("The report could not be saved: {error}", error=detail))
        self.changed(ACCELERATORS_PAGE)

    # ----- Hardware & Devices ▸ Accelerators -----
    def accelerators(self, parent: QWidget) -> QWidget:
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(scale.px(8))
        col.addWidget(_label(box, tr("CFA4 lists the GPUs and NPUs the system reports and changes nothing on the system; “Use for AI tasks” is a setting of CFA4 only. Every job also runs on the CPU when no accelerator can take it."), dim=True))
        col.addWidget(self._refresh_button(box, "settings.accelerators.refresh", ACCELERATORS_PAGE), 0, Qt.AlignmentFlag.AlignLeft)
        if self.system_attention():
            col.addWidget(self.system_link(box, "settings.accelerators.systemLink",
                                           tr("A GPU or NPU needs a group or a driver: open System Settings (root)…")), 0, Qt.AlignmentFlag.AlignLeft)
        report = QPushButton(tr("Compatibility Report…"), box)
        report.setObjectName("settings.accelerators.report")
        report.setAutoDefault(False)
        report.clicked.connect(lambda _c=False, owner=box: self.save_report(owner))
        col.addWidget(report, 0, Qt.AlignmentFlag.AlignLeft)
        if self.report_status:
            col.addWidget(_label(box, self.report_status, "settings.accelerators.report.status", dim=True))
        hw = self.hardware
        if hw is None:
            text = fmt("Detection failed: {error}", error=self.hardware_error) if self.hardware_error else tr("Detecting…")
            col.addWidget(_label(box, text, "settings.accelerators.status"))
            return box
        col.addWidget(_label(box, tr("Devices") if hw.devices else tr("No GPU or NPU found: everything runs on the CPU."),
                             "settings.accelerators.status", bold=bool(hw.devices)))
        entries = [DeviceEntry(d.node or f"{d.kind}{i}", pci_name(d.pci_vendor, d.pci_device) or d.name or tr("Unknown device"),
                               f"{d.kind.upper()} · {d.driver or tr('no driver')}", not d.driver)
                   for i, d in enumerate(hw.devices)]
        if not entries:
            entries = [DeviceEntry("cpu", tr("CPU"), tr("Every job runs here"))]
        col.addWidget(DevicePage(box, "settings.accelerators.page", entries, lambda key, dev, parent: self._accelerator_tab(key, dev, parent, hw),
                                 (DETAILS, CAPABILITIES, DRIVERS, DIAGNOSTICS), self.selected.get(ACCELERATORS_PAGE, ""),
                                 lambda i: self.selected.__setitem__(ACCELERATORS_PAGE, i)))
        sharing = peer_sharing_section(box, hw.peer_sharing)  # CFA4-VRAMSHARE-001 WP-07a
        if sharing is not None:
            col.addWidget(sharing)
        return box

    def _accelerator_tab(self, key: str, dev: DeviceEntry, parent: QWidget, hw: Hardware) -> QWidget:
        d = next((x for i, x in enumerate(hw.devices) if (x.node or f"{x.kind}{i}") == dev.id), None)
        if key == "details":
            if d is None:
                return rows_widget(parent, [(tr("Type"), "CPU"), (tr("Device"), tr("The processor"))], "settings.accelerators.details")
            rows = rows_widget(parent, [(tr("Type"), d.kind.upper()), (tr("Device"), dev.title), (tr("PCI ID"), d.pci_id),
                                        (tr("Vendor"), d.vendor), (tr("Driver"), d.driver), (tr("Node"), d.node)],
                               "settings.accelerators.details")
            # GPU Unlock datasheet line on NVIDIA GPUs (CFA4-SETTINGS-HW-007 L2)
            line = accelerator_line(parent, d, self.system_link)
            amd = self._amd_line(parent, d, hw)
            ai = self._ai_use(parent, d)
            if ai is None and line is None and amd is None:
                return rows
            box = QWidget(parent)
            col = QVBoxLayout(box)
            col.setContentsMargins(0, 0, 0, 0)
            rows.setParent(box)
            col.addWidget(rows)
            for extra in (ai, line, amd):
                if extra is not None:
                    extra.setParent(box)
                    col.addWidget(extra)
            col.addStretch(1)
            return box
        if key == "capabilities":
            box = QWidget(parent)
            col = QVBoxLayout(box)
            col.setContentsMargins(0, 0, 0, 0)
            if hw.devices:
                col.addWidget(self._devices(box, hw))
            if d is not None and d.capability is not None:
                col.addWidget(rows_widget(box, capability_rows(d.capability), "settings.accelerators.capability"))
            col.addWidget(_label(box, tr("Acceleration per job"), bold=True))
            plans = QTableWidget(len(hw.plans), 3, box)
            plans.setObjectName("settings.accelerators.plans")
            plans.setHorizontalHeaderLabels([tr("Job"), tr("Tried in this order"), tr("Not used")])
            for row, p in enumerate(hw.plans):
                plans.setItem(row, 0, QTableWidgetItem(tr(WORKLOAD_TITLES.get(p.workload, p.workload))))
                plans.setItem(row, 1, QTableWidgetItem(" → ".join(p.chain)))
                skipped = QTableWidgetItem(", ".join(b for b, _ in p.skipped) or "—")
                skipped.setToolTip("\n".join(f"{b}: {tr(why)}" for b, why in p.skipped))
                plans.setItem(row, 2, skipped)
            _read_only(plans)
            _fit(plans)
            col.addWidget(plans)
            col.addWidget(self._live_routes(box))
            if self.choices is not None:
                col.addWidget(self._choices_box(box, hw))
            return box
        if key == "drivers":
            box = QWidget(parent)
            col = QVBoxLayout(box)
            col.setContentsMargins(0, 0, 0, 0)
            text = fmt("Kernel driver: {driver}", driver=d.driver) if d is not None and d.driver else tr("No kernel driver is bound to this device.")
            col.addWidget(_label(box, text, "settings.accelerators.driver"))
            col.addWidget(_label(box, tr("CFA4 does not install GPU vendor drivers. Group membership and the VA-API driver are fixed on System Settings (root)."), dim=True))
            col.addWidget(self.system_link(box, "settings.accelerators.driversLink", tr("System Settings (root)…")), 0, Qt.AlignmentFlag.AlignLeft)
            return box
        notes = "\n".join(hw.notes) or tr("Nothing to report.")
        return _label(parent, notes, "settings.accelerators.notes")

    # ----- the per-card AI switch (CFA4-ADAPTIVE-CAPABILITY-001 §8) -----
    def _ai_use(self, parent: QWidget, d: Any) -> QWidget | None:
        """"Use for AI tasks" of a GPU. ``human_only`` (R5.12): only the person's own click writes it."""
        use = d.ai_use
        if d.kind != "gpu" or use is None:
            return None
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(6, 0, 6, 0)
        check = QCheckBox(tr("Use for AI tasks"), box)
        check.setObjectName(f"settings.accelerators.aiUse.{d.node.removeprefix('gpu:')}")
        # the control channel refuses input on it
        check.setProperty(HUMAN_ONLY_PROPERTY, True)
        check.setChecked(use.checked)
        unknown = not use.key or use.reason == "vramUnknown"
        check.setEnabled(not unknown and callable(getattr(self.engine, "execute_human", None)))
        check.clicked.connect(lambda on, key=use.key: self._set_ai_use(key, on))
        col.addWidget(check)
        capability = self.ai_compute.get(use.key.split("/", 1)[0])
        if capability:
            col.addWidget(_label(box, fmt("AI service: compute capability {version}", version=capability),
                                 "settings.accelerators.aiUse.compute", dim=True))
        if unknown:
            col.addWidget(_label(box, tr("CFA4 cannot read this card’s memory size or address, so it cannot be set for AI tasks."),
                                 "settings.accelerators.aiUse.unknown", dim=True))
        elif use.drives_display is True:
            col.addWidget(_label(box, tr("This card drives the display, so a large AI task can make it stutter."),
                                 "settings.accelerators.aiUse.display", dim=True))
        elif use.drives_display is None:
            col.addWidget(_label(box, tr("CFA4 cannot tell whether this card drives a display, so it is treated as if it did."),
                                 "settings.accelerators.aiUse.display", dim=True))
        if self.ai_use_error:
            col.addWidget(_label(box, self.ai_use_error, "settings.accelerators.aiUse.error"))
        return box

    def _set_ai_use(self, key: str, on: bool) -> None:
        run = getattr(self.engine, "execute_human", None)
        if not key or not callable(run):
            return

        def done(_r: Any = None, _b: Any = None) -> None:
            self.ai_use_error = ""
            self._reload_accelerators()

        def failed(message: Any) -> None:
            self.ai_use_error = str(message)
            self.changed(ACCELERATORS_PAGE)

        run("prefs.set", {"key": f"hardware.aiGpus.{key}", "value": bool(on)}, done, failed)

    def _reload_accelerators(self) -> None:
        """Ask for the report again without probing the machine again."""
        self._asked.discard(ACCELERATORS_PAGE)
        self.load(ACCELERATORS_PAGE)

    def _live_routes(self, box: QWidget) -> QWidget:
        """The routes the engine runs now: job, the route that runs first, its fallbacks, what was passed over."""
        wrap = QWidget(box)
        col = QVBoxLayout(wrap)
        col.setContentsMargins(0, scale.px(8), 0, 0)
        col.addWidget(_label(wrap, tr("Routes in use"), bold=True))
        live = self.live or ()
        if not live:
            col.addWidget(_label(wrap, tr("No job has chosen a route yet.") if self.live is not None else tr("Detecting…"),
                                 "settings.accelerators.routes.status", dim=True))
            return wrap
        table = QTableWidget(len(live), 4, wrap)
        table.setObjectName("settings.accelerators.routes")
        table.setHorizontalHeaderLabels([tr("Job"), tr("Runs on"), tr("Then"), tr("Not used")])
        for row, r in enumerate(live):
            table.setItem(row, 0, QTableWidgetItem(tr(TASK_TITLES[r.task]) if r.task in TASK_TITLES else r.task))
            table.setItem(row, 1, QTableWidgetItem(f"{r.backend}@{r.device}" if r.device else r.backend))
            table.setItem(row, 2, QTableWidgetItem(" → ".join(r.fallbacks) or "—"))
            skipped = QTableWidgetItem(str(len(r.declined)) if r.declined else "—")
            skipped.setToolTip("\n".join(tr_reason(d) for d in r.declined))
            table.setItem(row, 3, skipped)
        _read_only(table)
        _fit(table)
        col.addWidget(table)
        return wrap

    def _choices_box(self, box: QWidget, hw: Hardware) -> QWidget:
        """The device choice per family: Automatic, CPU only, or (for the compositor) one GPU. Saved for the next start."""
        choices = self.choices
        wrap = QWidget(box)
        col = QVBoxLayout(wrap)
        col.setContentsMargins(0, 8, 0, 0)
        col.addWidget(_label(wrap, tr("Device choice"), bold=True))
        if choices is None:
            return wrap
        for f in choices.families:
            row = QWidget(wrap)
            line = QHBoxLayout(row)
            line.setContentsMargins(0, 0, 0, 0)
            line.addWidget(_label(row, tr(CHOICE_TITLES[f.family])))
            combo = QComboBox(row)
            combo.setObjectName(f"settings.accelerators.choice.{f.family}")
            options = [("auto", tr("Automatic")), ("cpu", tr("CPU only"))]
            # the decoder opens the first device of its vendor: only the compositor can be pointed at one GPU
            if f.family == "display":
                options += [(dev_id, f"{name} ({dev_id})") for dev_id, name in choices.devices]
            for value, text in options:
                combo.addItem(text, value)
            index = combo.findData(f.preference)
            combo.setCurrentIndex(max(index, 0))
            combo.activated.connect(lambda i, c=combo, fam=f.family: self.set_choice(fam, str(c.itemData(i))))
            line.addWidget(combo)
            line.addStretch(1)
            col.addWidget(row)
        vendor = QCheckBox(tr("Allow vendor-specific backends (such as NVIDIA's decoder)"), wrap)
        vendor.setObjectName("settings.accelerators.choice.vendorLocked")
        vendor.setChecked(choices.allow_vendor_locked)
        vendor.clicked.connect(lambda on: self.set_vendor_locked(bool(on)))
        col.addWidget(vendor)
        reset = QPushButton(tr("Reset to Automatic"), wrap)
        reset.setObjectName("settings.accelerators.choice.reset")
        reset.setAutoDefault(False)
        reset.clicked.connect(lambda _c=False: self.reset_choices())
        col.addWidget(reset, 0, Qt.AlignmentFlag.AlignLeft)
        if choices.restart_required:
            col.addWidget(_label(wrap, tr("A change applies after CFA4 restarts."), "settings.accelerators.choice.restart", dim=True))
        if choices.warning:
            col.addWidget(_label(wrap, fmt("The saved choices cannot be used: {warning}", warning=choices.warning), "settings.accelerators.choice.warning"))
        if self.choice_error:
            col.addWidget(_label(wrap, fmt("The choice was not saved: {error}", error=self.choice_error), "settings.accelerators.choice.error"))
        return wrap

    @staticmethod
    def _amd_line(parent: QWidget, d: Any, hw: Hardware) -> QLabel | None:
        """The ROCm line of an AMD GPU (CFA4-ROCM-TECHNOLOGY-ADAPTATION-001 F2): read-only, experimental, nothing installed."""
        a = hw.amd
        if a is None or d.vendor != "amd" or d.kind != "gpu" or a.availability == "unavailable":
            return None
        text = (tr("AMD acceleration: available with this GPU (experimental)") if a.availability == "gpu_experimental"
                else tr("AMD acceleration: CPU only (ROCm runtime not usable)"))
        if a.version:
            text += "\n" + fmt("ROCm runtime: {version}", version=a.version)
        label = _label(parent, text, "settings.accelerators.amd", dim=True)
        label.setToolTip(a.reason)
        return label

    @staticmethod
    def _devices(box: QWidget, hw: Hardware) -> QTableWidget:
        devices = QTableWidget(len(hw.devices), 6, box)
        devices.setObjectName("settings.accelerators.devices")
        devices.setHorizontalHeaderLabels([tr("Type"), tr("Device"), tr("PCI ID"), tr("Vendor"), tr("Driver"), tr("Node")])
        for row, d in enumerate(hw.devices):
            name = pci_name(d.pci_vendor, d.pci_device) or d.name or tr("Unknown device")
            for c, text in enumerate([d.kind.upper(), name, d.pci_id, d.vendor, d.driver or "—", d.node]):
                devices.setItem(row, c, QTableWidgetItem(text))
        _read_only(devices)
        _fit(devices)
        return devices

    # ----- Media & Playback ▸ Decoding & Encoding -----
    def codecs_section(self, parent: QWidget) -> QWidget:
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, scale.px(8), 0, 0)
        col.setSpacing(scale.px(8))
        col.addWidget(_label(box, tr("On this machine"), bold=True))
        col.addWidget(_label(box, tr("Read-only: what CFA4 decodes and encodes here. Its own software codecs always work; a hardware decoder takes the streams it supports while Hardware decoding is on, and hands back to software on any error."), dim=True))
        col.addWidget(self._refresh_button(box, "settings.codecs.refresh", DECODING_PAGE), 0, Qt.AlignmentFlag.AlignLeft)
        c = self.codecs
        if c is None:
            text = fmt("Detection failed: {error}", error=self.codecs_error) if self.codecs_error else tr("Detecting…")
            col.addWidget(_label(box, text, "settings.codecs.status"))
            return box
        if c.hardware_decoder.name:
            hw_text = fmt("Hardware decoder: {name}", name=c.hardware_decoder.name)
        else:
            hw_text = fmt("Hardware decoder: none ({reason}). Install your GPU vendor's driver (NVIDIA: the proprietary driver; AMD / Intel: the VA-API driver) to decode H.264 and HEVC in hardware.",
                          reason=c.hardware_decoder.reason or tr("not found"))
        col.addWidget(_label(box, hw_text, "settings.codecs.hardwareDecoder"))
        if not c.hardware_decoder.name:
            col.addWidget(self.system_link(box, "settings.codecs.systemLink", tr("Install the VA-API driver or fix GPU access: System Settings (root)…")),
                          0, Qt.AlignmentFlag.AlignLeft)
        if c.gstreamer.name:
            gst_text = fmt("GStreamer backend: {version} (fallback for files CFA4 does not open itself)", version=c.gstreamer.name)
        elif c.gstreamer_compiled_in:
            gst_text = fmt("GStreamer backend: not available ({reason})", reason=c.gstreamer.reason or tr("not installed"))
        else:
            gst_text = tr("GStreamer backend: not part of this build")
        col.addWidget(_label(box, gst_text, "settings.codecs.gstreamer"))
        table = QTableWidget(len(c.rows), 5, box)
        table.setObjectName("settings.codecs.table")
        table.setHorizontalHeaderLabels([tr("Codec"), tr("Decode"), tr("Hardware decode"), tr("Encode"), tr("Notes")])
        words = {"software": tr("Software"), "hardware": tr("Hardware only"), "ffmpeg": tr("FFmpeg backend"), "none": "—"}
        for row, r in enumerate(c.rows):
            cells = [r.codec, words.get(r.decode, r.decode), r.hardware_decode or "—", words.get(r.encode, r.encode), r.decode_note]
            for col_i, text in enumerate(cells):
                item = QTableWidgetItem(text)
                if col_i == 3 and r.export_format and r.encode != "none":
                    item.setToolTip(fmt("Export ▸ {format}", format=r.export_format))
                if col_i in (0, 4) and text:
                    item.setToolTip(text)
                table.setItem(row, col_i, item)
        _read_only(table)
        header = table.horizontalHeader()
        # the page has a fixed width: the notes column takes what is left and elides (full text in the tooltip)
        table.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        table.setWordWrap(False)
        table.setTextElideMode(Qt.TextElideMode.ElideRight)
        header.setStretchLastSection(False)
        header.setSectionResizeMode(0, QHeaderView.ResizeMode.Interactive)
        header.resizeSection(0, 170)
        for i in range(1, 4):
            header.setSectionResizeMode(i, QHeaderView.ResizeMode.ResizeToContents)
        header.setSectionResizeMode(4, QHeaderView.ResizeMode.Stretch)
        _fit(table)
        col.addWidget(table)
        return box
