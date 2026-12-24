"""Hardware & Devices ▸ **Memory** on the device page pattern (CFA4-SETTINGS-HW-008 N,
``docs/plans/CFA4-SETTINGS-HW-008.md`` §4).

* One "device", the system memory. The engine's ``hardware.memory`` (``cfa4_route::memory``: total and
  available memory, swap, zram devices, the process's cgroup limit) is asked when the page or the
  Overview opens and on Detect Again, never polled; an engine without it leaves the values "not known".
* Tabs: Details (those values, plus CFA4's own decoded frames against the frame cache budget),
  Settings (``memory.frameCacheMb``; ``memory.ramReservedGb`` acts nowhere and is left out, D7),
  Diagnostics (a time-stamped log with the engine's notes).
* A warning, on the page and in the Overview, when the frame cache budget is more than half of the
  available memory or larger than the cgroup limit. Nothing is changed automatically.

Object names: ``settings.memory.devices`` (``.list``, ``.tabs``, ``.tab.<key>``),
``settings.memory.refresh``, ``settings.memory.detected``, ``settings.memory.warning``,
``settings.memory.details``, ``settings.memory.log``.
"""

from __future__ import annotations

import datetime
import math
from collections.abc import Callable
from dataclasses import dataclass
from typing import Any

from PySide6.QtWidgets import QHBoxLayout, QLabel, QPushButton, QVBoxLayout, QWidget

from ..i18n import fmt, tr
from .device_page import DETAILS, DIAGNOSTICS, SETTINGS, DeviceEntry, DevicePage, rows_widget
from ..design import content_panels as CP
from ..design import scale

MEMORY_PAGE = "memory"
# acts nowhere in CFA4 (D7): left in the schema for egui, not shown in the Qt GUI
HIDDEN_KEYS = frozenset({"memory.ramReservedGb"})
LOG_LINES = 200
# a byte count from the engine larger than this (1 EiB) is not believed
MAX_BYTES = 1 << 60


def size(n: int) -> str:
    return f"{n / (1 << 30):.1f} GB" if n >= 1 << 30 else f"{n / (1 << 20):.1f} MB"


def _bytes(v: Any) -> int | None:
    """A byte count from the reply, or None when absent, not a whole number or not believable."""
    if isinstance(v, bool) or not isinstance(v, (int, float)):
        return None
    if isinstance(v, float) and not (math.isfinite(v) and v.is_integer()):
        return None
    n = int(v)
    return n if 0 <= n <= MAX_BYTES else None


@dataclass(frozen=True)
class Zram:
    name: str
    size: int | None
    stored: int | None
    compressed: int | None


@dataclass(frozen=True)
class MemoryReport:
    total: int | None = None
    available: int | None = None
    swap_total: int | None = None
    swap_free: int | None = None
    zram: tuple[Zram, ...] = ()
    cgroup_limit: int | None = None
    cgroup: str = ""
    notes: tuple[str, ...] = ()


def memory_report(reply: Any) -> MemoryReport:
    """``hardware.memory``'s answer, every value checked."""
    r: dict[str, Any] = reply if isinstance(reply, dict) else {}
    zs = r.get("zram")
    ns = r.get("notes")
    zram_list: list[Any] = zs if isinstance(zs, list) else []
    note_list: list[Any] = ns if isinstance(ns, list) else []
    zram = tuple(Zram(str(z.get("name") or "zram"), _bytes(z.get("sizeBytes")), _bytes(z.get("storedBytes")), _bytes(z.get("compressedBytes")))
                 for z in zram_list[:64] if isinstance(z, dict))
    notes = tuple(str(n) for n in note_list[:50])
    cgroup = r.get("cgroup")
    return MemoryReport(_bytes(r.get("totalBytes")), _bytes(r.get("availableBytes")), _bytes(r.get("swapTotalBytes")), _bytes(r.get("swapFreeBytes")),
                        zram, _bytes(r.get("cgroupLimitBytes")), cgroup if isinstance(cgroup, str) else "", notes)


def cache_warnings(report: MemoryReport | None, budget: int) -> list[str]:
    """Why the frame cache budget (bytes) is too large for this machine, if it is (D7)."""
    if report is None or budget <= 0:
        return []
    out = []
    if report.available is not None and budget > report.available // 2:
        out.append(fmt("The frame cache ({budget}) is more than half of the available memory ({available}).",
                       budget=size(budget), available=size(report.available)))
    if report.cgroup_limit is not None and budget > report.cgroup_limit:
        out.append(fmt("The frame cache ({budget}) is larger than the memory limit of CFA4's control group ({limit}).",
                       budget=size(budget), limit=size(report.cgroup_limit)))
    return out


def _known(n: int | None) -> str:
    return size(n) if n is not None else tr("Not known")


class MemoryPages:
    """The Memory page's data and drawing; ``changed(page)`` redraws."""

    def __init__(self, changed: Callable[[str], None], engine: Any, budget: Callable[[], int], used: Callable[[], int]) -> None:
        self.changed = changed
        self.engine = engine
        self.budget = budget
        self.used = used
        self.report: MemoryReport | None = None
        self.error = ""
        self.detected = ""
        self.log: list[str] = []
        self.selected = ""
        self._asked = False

    def load(self, page: str, refresh: bool = False) -> None:
        if page != MEMORY_PAGE or (self._asked and not refresh):
            return
        self._asked = True
        call = getattr(self.engine, "call", None)
        if call is None:
            return

        def got(r: Any, _b: Any = None) -> None:
            self.report = memory_report(r)
            self.error = ""
            self._done()
            for n in self.report.notes:
                self._note(n)
            self.changed(MEMORY_PAGE)

        def failed(m: Any) -> None:
            self.error = str(m)
            self._done()
            self._note(fmt("Reading the memory failed: {error}", error=self.error))
            self.changed(MEMORY_PAGE)

        call("hardware.memory", {}, on_reply=got, on_error=failed)

    def _done(self) -> None:
        self.detected = datetime.datetime.now().strftime("%H:%M:%S")

    def _note(self, text: str) -> None:
        self.log.append(f"{datetime.datetime.now().strftime('%H:%M:%S')}  {text}")
        del self.log[:-LOG_LINES]

    def warnings(self) -> list[str]:
        return cache_warnings(self.report, self.budget())

    def summary(self) -> str:
        rep = self.report
        if rep is None or rep.total is None:
            return fmt("Decoded frames: {budget}", budget=size(self.budget()))
        return fmt("{total} RAM, {available} available; frame cache {budget}", total=size(rep.total),
                   available=_known(rep.available), budget=size(self.budget()))

    # ----- the page -----
    def page(self, parent: QWidget, label: Callable[..., QLabel], settings_tab: Callable[[QWidget], QWidget]) -> QWidget:
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(scale.px(8))
        head = QHBoxLayout()
        refresh = QPushButton(tr("Detect Again"), box)
        refresh.setObjectName("settings.memory.refresh")
        refresh.setAutoDefault(False)
        refresh.clicked.connect(lambda _c=False: self.load(MEMORY_PAGE, refresh=True))
        head.addWidget(refresh)
        head.addWidget(label(box, fmt("Last detected: {time}", time=self.detected) if self.detected else tr("Detecting…"), "settings.memory.detected", dim=True))
        head.addStretch(1)
        col.addLayout(head)
        warnings = self.warnings()
        if warnings:
            w = label(box, "\n".join(warnings), "settings.memory.warning")
            w.setStyleSheet(f"color: {CP.WARN_AMBER_MEMORY};")
            col.addWidget(w)
        status = tr("Could not be read") if self.error else (fmt("{total} RAM", total=size(self.report.total))
                                                              if self.report is not None and self.report.total is not None else "")
        entries = [DeviceEntry("system", tr("System memory"), status, bool(warnings))]
        page = DevicePage(box, "settings.memory.devices", entries, lambda k, e, p: self._tab(k, p, label, settings_tab),
                          (DETAILS, SETTINGS, DIAGNOSTICS), self.selected, lambda i: setattr(self, "selected", i))
        col.addWidget(page)
        return box

    def _tab(self, key: str, parent: QWidget, label: Callable[..., QLabel], settings_tab: Callable[[QWidget], QWidget]) -> QWidget:
        if key == "settings":
            return settings_tab(parent)
        if key == "diagnostics":
            return label(parent, "\n".join(self.log) or tr("Nothing to report."), "settings.memory.log")
        rep = self.report or MemoryReport()
        swap = (fmt("{free} free of {total}", free=size(rep.swap_free), total=size(rep.swap_total))
                if rep.swap_total is not None and rep.swap_free is not None else _known(rep.swap_total))
        rows = [(tr("Total"), _known(rep.total)), (tr("Available"), _known(rep.available)), (tr("Swap"), swap)]
        for z in rep.zram:
            ratio = (f" · {z.stored / z.compressed:.1f}:1" if z.stored is not None and z.compressed else "")
            used = fmt("{stored} stored", stored=size(z.stored)) if z.stored is not None else tr("Not known")
            rows.append((z.name, f"{_known(z.size)} · {used}{ratio}"))
        if not rep.zram:
            rows.append((tr("Compressed RAM (zram)"), tr("None")))
        limit = (f"{size(rep.cgroup_limit)} ({rep.cgroup})" if rep.cgroup else size(rep.cgroup_limit)) if rep.cgroup_limit is not None else tr("None")
        rows.append((tr("Memory limit (control group)"), limit))
        rows.append((tr("Decoded frames held by CFA4"), fmt("{used} of {budget}", used=size(self.used()), budget=size(self.budget()))))
        return rows_widget(parent, rows, "settings.memory.details")
