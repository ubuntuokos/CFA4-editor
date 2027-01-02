"""The six views of the Inference Runtime page (CFA4-MODEL-RUNTIME-MANAGER-001 18. fejezet, MR-13).

Devices, Runtimes, Models, Cache, Statistics and Diagnostics, filtered by vendor. Everything is
read through engine commands (``aiRuntime.devices|models|overview``); the only actions delete a
cache entry or bring the cache under a size (``aiRuntime.cacheDelete|cacheLimit``). Green is used
for one thing only: a device or matrix cell that is approved for automatic selection with its
evidence (CFA4-NVIDIA-ADAPTIVE-INFERENCE-001 13.5 N8: ``UNVERIFIED`` is never green).

Object names: ``settings.runtime.views`` and ``settings.runtime.views.<name>``
(``devices``, ``runtimes``, ``models``, ``cache``, ``statistics``, ``diagnostics``), plus
``settings.runtime.views.vendor``, ``.refresh``, ``.error``, ``.cacheSize``, ``.cacheDelete``,
``.cacheLimit``, ``.cacheApply`` and ``.guide``.
"""

from __future__ import annotations

from collections.abc import Callable
from datetime import datetime
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtGui import QBrush, QColor
from PySide6.QtWidgets import (
    QComboBox,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QTabWidget,
    QTreeWidget,
    QTreeWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..ai_runtime_errors import error_text
from ..design import content_panels as CP
from ..design import scale
from ..i18n import N_, tr
from ..interaction.spin import CalcSpinBox

# longest text and most rows taken from a reply: the service is trusted, its data is not
TEXT = 200
ROWS = 500
MIB = 1 << 20

VALIDATED = N_("Validated")
EXPERIMENTAL = N_("Experimental")
UNVERIFIED = N_("Unverified")
BLOCKED = N_("Blocked")
COLORS = {VALIDATED: CP.MONITOR_GREEN, EXPERIMENTAL: CP.WARN_AMBER_MEMORY, UNVERIFIED: CP.WARN_AMBER_MEMORY, BLOCKED: CP.ERROR_RED_TIMECODE}
# TechnologyStatus wire names that mean the technology ran on the device
TESTED = ("device_validated", "function_validated", "quality_validated", "performance_validated", "stability_validated")

# the runtimes the plan lists: shown as not registered when the registry has none of them
RUNTIMES = (("ROCm", "rocm"), ("MIGraphX", "migraphx"), ("CUDA", "cuda"), ("TensorRT", "tensorrt"), ("OpenVINO", "openvino"), ("ONNX Runtime", "onnx"))
VENDOR_BACKENDS = {"Nvidia": ("cuda", "tensorrt"), "Amd": ("rocm", "migraphx"), "Intel": ("openvino",)}
VENDORS = (("Nvidia", "NVIDIA"), ("Amd", "AMD"), ("Intel", "Intel"))
VIEWS = (
    ("devices", N_("Devices"), (N_("Device"), N_("Memory"), N_("Utilization"), "°C", N_("Status"), N_("Reason"), N_("Fallback"))),
    ("runtimes", N_("Runtimes"), (N_("Runtimes"), N_("Version"), N_("Status"), N_("Reason"))),
    ("models", N_("Models"), (N_("Model"), N_("State"), N_("Device"), N_("Profile"), N_("Precision"))),
    ("cache", N_("Cache"), (N_("Model"), N_("Device"), N_("Precision"), N_("Size"), N_("Compile time"), N_("State"))),
    ("statistics", N_("Statistics"), (N_("Time"), N_("Device"), N_("Load time"), N_("Run time"), N_("Estimate"), N_("Memory"))),
    ("diagnostics", N_("Diagnostics"), (N_("Time"), N_("Status"), N_("Error"), N_("Fallback"), N_("Reason"))),
)


def text(value: Any) -> str:
    return "" if value is None else str(value)[:TEXT]


def rows(value: Any) -> list[dict[str, Any]]:
    return [v for v in value[:ROWS] if isinstance(v, dict)] if isinstance(value, list) else []


def size(value: Any) -> str:
    return f"{value / MIB:,.0f} MiB" if isinstance(value, (int, float)) and value >= 0 else ""


def millis(value: Any) -> str:
    return f"{value} ms" if isinstance(value, int) else ""


def when(value: Any) -> str:
    if not isinstance(value, int):
        return ""
    try:
        return datetime.fromtimestamp(value / 1000).strftime("%Y-%m-%d %H:%M:%S")
    except (OverflowError, OSError, ValueError):
        return ""


def state_of(cell: dict[str, Any]) -> str:
    """The label of a compatibility matrix cell; only approval with evidence is ``Validated``."""
    status = cell.get("status")
    if status == "blocked":
        return BLOCKED
    if status == "approved_for_auto_selection" and cell.get("approvedForAutoSelection") is True:
        return VALIDATED
    return EXPERIMENTAL if status in TESTED or status == "approved_for_auto_selection" else UNVERIFIED


def device_status(device_id: str, overview: dict[str, Any]) -> tuple[str, str]:
    """Status and reason of one device: its best matrix cell, else unverified."""
    found: dict[str, str] = {}
    for tech in rows(overview.get("technologies")):
        for cell in rows(tech.get("matrix")):
            if cell.get("deviceId") == device_id:
                found.setdefault(state_of(cell), text(cell.get("reason")))
    for state in (VALIDATED, EXPERIMENTAL, UNVERIFIED, BLOCKED):
        if state in found:
            return state, found[state]
    return UNVERIFIED, tr("No validation evidence for this device.")


def last_fallback(device_id: str, overview: dict[str, Any]) -> str:
    for decision in rows(overview.get("decisions")):  # newest first
        for outcome in rows(decision.get("outcomes")):
            if outcome.get("device") == device_id and outcome.get("fallback"):
                return text(outcome["fallback"])
    return ""


class RuntimeViews:
    """The tab widget and what it last read; ``refresh`` asks the engine again."""

    def __init__(self, engine: Any, parent: QWidget) -> None:
        self.engine = engine
        self.data: dict[str, Any] = {"devices": [], "models": [], "overview": {}}
        self.box = QWidget(parent)
        self.box.setObjectName("settings.runtime.views")
        col = QVBoxLayout(self.box)
        col.setContentsMargins(0, 0, 0, 0)

        bar = QHBoxLayout()
        self.vendor = QComboBox(self.box)
        self.vendor.setObjectName("settings.runtime.views.vendor")
        self.vendor.addItem(tr("All vendors"), "")
        for key, name in VENDORS:
            self.vendor.addItem(name, key)
        self.vendor.currentIndexChanged.connect(lambda _i: self.paint())
        bar.addWidget(self.vendor)
        refresh = QPushButton(tr("Refresh"), self.box)
        refresh.setObjectName("settings.runtime.views.refresh")
        refresh.clicked.connect(lambda _checked=False: self.refresh())
        bar.addWidget(refresh)
        bar.addStretch(1)
        col.addLayout(bar)

        self.error = QLabel("", self.box)
        self.error.setObjectName("settings.runtime.views.error")
        self.error.setWordWrap(True)
        self.error.setVisible(False)
        col.addWidget(self.error)

        self.tabs = QTabWidget(self.box)
        self.trees: dict[str, QTreeWidget] = {}
        for name, title, headers in VIEWS:
            page = QWidget(self.tabs)
            layout = QVBoxLayout(page)
            tree = QTreeWidget(page)
            tree.setObjectName(f"settings.runtime.views.{name}")
            tree.setHeaderLabels([h if h == "°C" else tr(h) for h in headers])
            tree.setRootIsDecorated(False)
            tree.setMinimumHeight(scale.px(170))
            self.trees[name] = tree
            layout.addWidget(tree)
            if name == "runtimes":
                guide = QLabel(tr("This application installs no driver or library. Install them with your system's own tools."), page)
                guide.setObjectName("settings.runtime.views.guide")
                guide.setWordWrap(True)
                layout.addWidget(guide)
            if name == "cache":
                self._cache_actions(page, layout)
            self.tabs.addTab(page, tr(title))
        col.addWidget(self.tabs)

    def _cache_actions(self, page: QWidget, layout: QVBoxLayout) -> None:
        self.cache_size = QLabel("", page)
        self.cache_size.setObjectName("settings.runtime.views.cacheSize")
        layout.addWidget(self.cache_size)
        bar = QHBoxLayout()
        delete = QPushButton(tr("Delete"), page)
        delete.setObjectName("settings.runtime.views.cacheDelete")
        delete.clicked.connect(lambda _checked=False: self.delete_selected())
        bar.addWidget(delete)
        bar.addStretch(1)
        bar.addWidget(QLabel(f"{tr('Limit')} (MiB)", page))
        self.limit = CalcSpinBox(page)
        self.limit.setObjectName("settings.runtime.views.cacheLimit")
        self.limit.setRange(0, 1 << 24)
        self.limit.setValue(4096)
        bar.addWidget(self.limit)
        apply = QPushButton(tr("Apply"), page)
        apply.setObjectName("settings.runtime.views.cacheApply")
        apply.clicked.connect(lambda _checked=False: self.apply_limit())
        bar.addWidget(apply)
        layout.addLayout(bar)

    # ----- engine -----
    def _ask(self, command: str, params: dict[str, Any], done: Callable[[Any], None]) -> None:
        def failed(message: Any) -> None:
            self.error.setText(error_text(message))
            self.error.setVisible(True)

        self.engine.execute(command, params, on_reply=lambda r, _b=None: done(r), on_error=failed)

    def _take(self, key: str, value: Any) -> None:
        self.data[key] = value
        self.paint()

    def refresh(self) -> None:
        self.error.setVisible(False)
        self._ask("aiRuntime.devices", {}, lambda r: self._take("devices", rows(r.get("devices")) if isinstance(r, dict) else []))
        self._ask("aiRuntime.models", {}, lambda r: self._take("models", rows(r)))
        self._ask("aiRuntime.overview", {}, lambda r: self._take("overview", r if isinstance(r, dict) else {}))

    def delete_selected(self) -> None:
        item = self.trees["cache"].currentItem()
        key = item.data(0, Qt.ItemDataRole.UserRole) if item is not None else None
        if key:
            self._ask("aiRuntime.cacheDelete", {"key": key}, lambda _r: self.refresh())

    def apply_limit(self) -> None:
        self._ask("aiRuntime.cacheLimit", {"limitBytes": self.limit.value() * MIB}, lambda _r: self.refresh())

    # ----- painting -----
    def _add(self, view: str, values: list[str], state: str | None = None, column: int = 0) -> QTreeWidgetItem:
        item = QTreeWidgetItem(self.trees[view], values)
        for i, value in enumerate(values):
            item.setToolTip(i, value)
        if state is not None:
            item.setForeground(column, QBrush(QColor(COLORS[state])))
        return item

    def paint(self) -> None:
        self._fill()
        for tree in self.trees.values():
            for column in range(tree.columnCount()):
                tree.resizeColumnToContents(column)

    def _fill(self) -> None:
        for tree in self.trees.values():
            tree.clear()
        vendor = self.vendor.currentData() or ""
        overview = self.data["overview"]
        devices = self.data["devices"]
        mine = {text(d.get("id")) for d in devices if not vendor or d.get("vendor") == vendor}

        def shown(device_id: Any) -> bool:
            return not vendor or text(device_id) in mine

        for d in devices:
            if not shown(d.get("id")):
                continue
            memory = d.get("memory") if isinstance(d.get("memory"), dict) else {}
            total = memory.get("dedicated_vram_total_bytes") or memory.get("total_ram_bytes")
            name = " ".join(text(d.get(k)) for k in ("id", "vendor", "model") if d.get(k))
            topology = d.get("topology") if isinstance(d.get("topology"), dict) else {}
            if topology.get("display_attached") is True:
                name += f" · {tr('Display GPU')}"
            load = d.get("utilization_percent")
            heat = d.get("temperature_celsius")
            state, reason = device_status(text(d.get("id")), overview)
            self._add(
                "devices",
                [name, size(total), f"{load} %" if isinstance(load, int) else "", f"{heat} °C" if isinstance(heat, int) else "", tr(state), reason, last_fallback(text(d.get("id")), overview)],
                state,
                4,
            )

        known: list[str] = []
        for provider in rows(overview.get("providers")):
            known.append(f"{text(provider.get('providerId'))} {text(provider.get('kind'))}".lower())
            self._add("runtimes", [text(provider.get("displayName") or provider.get("providerId")), text(provider.get("version")), text(provider.get("status")), ""])
        for tech in rows(overview.get("technologies")):
            backend = text(tech.get("backend")).lower()
            known.append(f"{text(tech.get('id'))} {backend}".lower())
            cells = [c for c in rows(tech.get("matrix")) if shown(c.get("deviceId"))]
            if vendor and not cells and not any(b in backend for b in VENDOR_BACKENDS.get(vendor, ())):
                continue
            title = text(tech.get("name") or tech.get("id"))
            if not cells:
                self._add("runtimes", [title, text(tech.get("version")), tr(UNVERIFIED), text(tech.get("blocker"))], UNVERIFIED, 2)
            for cell in cells:
                state = state_of(cell)
                self._add("runtimes", [f"{title} · {text(cell.get('deviceId'))}", text(tech.get("version")), tr(state), text(cell.get("reason"))], state, 2)
        for title, token in RUNTIMES:
            if not any(token in k for k in known) and (not vendor or token == "onnx" or token in VENDOR_BACKENDS.get(vendor, ())):
                self._add("runtimes", [title, "", tr("Not registered"), ""])

        cache = overview.get("cache") if isinstance(overview.get("cache"), dict) else {}
        entries = rows(cache.get("entries"))
        used = {text(e.get("modelId")): e for e in entries}
        for m in self.data["models"]:
            manifest = m.get("manifest") if isinstance(m.get("manifest"), dict) else {}
            model_id = text(manifest.get("id"))
            resident = m.get("resident_devices") if isinstance(m.get("resident_devices"), list) else []
            entry = used.get(model_id, {})
            state = m.get("state")
            state_text = next(iter(state), "") if isinstance(state, dict) else text(state)
            self._add("models", [text(manifest.get("display_name") or model_id), text(state_text), ", ".join(text(r) for r in resident[:16]), text(entry.get("profile")), text(entry.get("precision"))])

        self.cache_size.setText(f"{tr('Size')}: {size(cache.get('totalBytes'))}" if cache else "")
        for e in entries:
            item = self._add("cache", [text(e.get("modelId")), text(e.get("deviceArch")), text(e.get("precision")), size(e.get("sizeBytes")), millis(e.get("compileMs")), text(e.get("state"))])
            item.setData(0, Qt.ItemDataRole.UserRole, text(e.get("key")))

        for decision in rows(overview.get("decisions")):
            at = when(decision.get("timestampMs"))
            outcomes = [o for o in rows(decision.get("outcomes")) if shown(o.get("device")) or not o.get("device")]
            for o in outcomes:
                self._add("statistics", [at, text(o.get("device")), millis(o.get("loadMs")), millis(o.get("runMs")), size(o.get("estimatedVramBytes")), size(o.get("peakVramBytes") or o.get("peakRamBytes"))])
                if o.get("fallback") or o.get("errorCode"):
                    status = {"succeeded": tr("Done"), "failed": tr("Failed"), "cancelled": tr("Cancelled")}.get(text(o.get("status")), text(o.get("status")))
                    self._add("diagnostics", [at, status, text(o.get("errorCode")), text(o.get("fallback")), text(decision.get("rationale"))])
