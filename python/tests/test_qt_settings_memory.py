"""Hardware & Devices ▸ Memory on the device page pattern (CFA4-SETTINGS-HW-008 N)."""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.panels.settings import PreferencesDialog  # noqa: E402
from cfa4_qt.panels.settings_memory import MemoryReport, cache_warnings, memory_report  # noqa: E402

from test_qt_settings_hardware import SCHEMA, StubEngine  # noqa: E402

GB = 1 << 30
MEMORY_CATEGORY = {"id": "memory", "group": "hardware", "title": "Memory", "rows": [
    {"type": "custom", "id": "memoryInfo"},
    {"type": "field", "field": {"key": "memory.ramReservedGb", "label": "RAM reserved for other applications", "kind": {"type": "int", "min": 1, "max": 1024}}},
    {"type": "field", "field": {"key": "memory.frameCacheMb", "label": "Frame cache for monitors and thumbnails", "kind": {"type": "int", "min": 64, "max": 65536}}},
]}
REPLY = {"totalBytes": 64 * GB, "availableBytes": 8 * GB, "swapTotalBytes": 8 * GB, "swapFreeBytes": 6 * GB,
         "zram": [{"name": "zram0", "sizeBytes": 8 * GB, "storedBytes": GB, "compressedBytes": GB // 4}],
         "cgroupLimitBytes": 16 * GB, "cgroup": "/user.slice/user-1000.slice", "notes": ["zram1: no mm_stat"]}


class Engine(StubEngine):
    def __init__(self, frame_cache_mb: int, reply: Any = REPLY) -> None:
        super().__init__(fail=frozenset() if reply is not None else frozenset({"hardware.memory"}))
        self.values = {"memory": {"frameCacheMb": frame_cache_mb, "ramReservedGb": 4}}
        self.reply = reply

    def call(self, method: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        if method == "hardware.memory" and self.reply is not None:
            self.sent.append((method, params or {}))
            on_reply(self.reply, None)
            return len(self.sent)
        return super().call(method, params, on_reply, on_error)

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        if command == "prefs.schema" and on_reply:
            self.sent.append((command, params or {}))
            categories = [c for c in SCHEMA["categories"] if c.get("id") != "memory"]
            on_reply({**SCHEMA, "categories": [*categories, MEMORY_CATEGORY]}, None)
            return len(self.sent)
        return super().execute(command, params, on_reply, on_error)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def find(d: Any, kind: Any, name: str) -> Any:
    QtWidgets.QApplication.sendPostedEvents(None, 52)  # DeferredDelete
    w = d.findChild(kind, name)
    assert w is not None, name
    return w


def texts(widget: Any) -> list[str]:
    return [w.text() for w in widget.findChildren(QtWidgets.QLabel)]


def test_the_reply_is_checked() -> None:
    rep = memory_report(REPLY)
    assert (rep.total, rep.available, rep.cgroup_limit, rep.cgroup) == (64 * GB, 8 * GB, 16 * GB, "/user.slice/user-1000.slice")
    assert rep.zram[0].name == "zram0" and rep.zram[0].compressed == GB // 4
    hostile = memory_report({"totalBytes": -1, "availableBytes": 1.5, "swapTotalBytes": True, "swapFreeBytes": float("inf"),
                             "cgroupLimitBytes": 1 << 70, "zram": [{"sizeBytes": "x"}, 7], "notes": "x", "cgroup": 3})
    assert hostile == MemoryReport(None, None, None, None, hostile.zram, None, "", ())
    assert hostile.zram[0].size is None and len(hostile.zram) == 1
    assert memory_report(None) == MemoryReport()


def test_cache_warnings() -> None:
    rep = memory_report(REPLY)
    assert cache_warnings(rep, 2 * GB) == []
    assert cache_warnings(None, 64 * GB) == []
    half = cache_warnings(rep, 5 * GB)
    assert half == ["The frame cache (5.0 GB) is more than half of the available memory (8.0 GB)."]
    both = cache_warnings(rep, 20 * GB)
    assert len(both) == 2 and "control group (16.0 GB)" in both[1]


def test_memory_page(app: Any) -> None:
    eng = Engine(1024)
    d = PreferencesDialog(None, eng, "memory", memory=lambda: 300 << 20)
    assert ("hardware.memory", {}) in eng.sent
    lst = find(d, QtWidgets.QListWidget, "settings.memory.devices.list")
    assert lst.item(0).text() == "System memory\n64.0 GB RAM"
    details = texts(find(d, QtWidgets.QWidget, "settings.memory.details"))
    for expected in ("64.0 GB", "8.0 GB", "6.0 GB free of 8.0 GB", "8.0 GB · 1.0 GB stored · 4.0:1", "16.0 GB (/user.slice/user-1000.slice)", "300.0 MB of 1.0 GB"):
        assert expected in details, (expected, details)
    assert d.findChild(QtWidgets.QLabel, "settings.memory.warning") is None
    tabs = find(d, QtWidgets.QTabWidget, "settings.memory.devices.tabs")
    tabs.setCurrentIndex(1)
    assert d.findChild(QtWidgets.QSpinBox, "settings.memory.frameCacheMb") is not None
    assert d.findChild(QtWidgets.QSpinBox, "settings.memory.ramReservedGb") is None  # D7: acts nowhere
    tabs.setCurrentIndex(2)
    assert "zram1: no mm_stat" in find(d, QtWidgets.QLabel, "settings.memory.log").text()
    d.close()


def test_a_too_large_frame_cache_is_warned_about(app: Any) -> None:
    d = PreferencesDialog(None, Engine(20 * 1024), "memory")
    warning = find(d, QtWidgets.QLabel, "settings.memory.warning").text()
    assert "more than half of the available memory" in warning and "control group" in warning
    d.select_page("hardwareOverview")
    assert find(d, QtWidgets.QLabel, "settings.overview.memory.summary").text() == "64.0 GB RAM, 8.0 GB available; frame cache 20.0 GB"
    assert "more than half" in find(d, QtWidgets.QLabel, "settings.overview.memory.warning").text()
    d.close()


def test_an_engine_without_hardware_memory(app: Any) -> None:
    d = PreferencesDialog(None, Engine(512, reply=None), "memory")
    assert find(d, QtWidgets.QListWidget, "settings.memory.devices.list").item(0).text() == "System memory\nCould not be read"
    assert "Not known" in texts(find(d, QtWidgets.QWidget, "settings.memory.details"))
    d.select_page("hardwareOverview")
    assert find(d, QtWidgets.QLabel, "settings.overview.memory.summary").text() == "Decoded frames: 512.0 MB"
    d.close()
