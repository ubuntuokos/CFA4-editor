"""GPU Unlock information on the Settings pages (CFA4-SETTINGS-HW-007, docs/plans/CFA4-SETTINGS-HW-007.md):
one line per NVIDIA GPU on Accelerators ▸ Details, and the read-only section with the sources and
the watch list on System Settings (root). Offscreen with a stub engine.
"""

from __future__ import annotations

import copy
import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.hardware_report import GpuUnlock, Hardware  # noqa: E402
from cfa4_qt.panels.settings import PreferencesDialog  # noqa: E402
from cfa4_qt.panels.settings_gpu_unlock import notes  # noqa: E402

from test_qt_settings_hardware import HARDWARE, StubEngine, find  # noqa: E402

ZAGITTA = {"key": "zagitta", "project": "Zagitta/gpu-unlock", "url": "https://github.com/Zagitta/gpu-unlock",
           "commit": "7eb51bccae0a0b7e599e084d971170e9a1e82d0c", "date": "2026-10-28", "version": "2.0.0", "licence": "GPL-2.0-only"}
ADA = {"key": "ada-fork", "project": "JustAResearcher/gpu-unlock-ada", "url": "https://github.com/JustAResearcher/gpu-unlock-ada",
       "commit": "d28c485418c3d9d034cd4bac19200bc33dd3453b", "date": "2026-10-25", "version": "1.1.1", "licence": "GPL-2.0-only"}
WATCH = [
    {"project": "bird/vgpu-unlock-blackwell", "url": "https://github.com/bird/vgpu-unlock-blackwell", "commit": "22d2b112", "date": "2026-03-31",
     "device": 0x2B85, "status": "hardware_blocked", "licence": "MIT", "note": "GSP firmware stops."},
    {"project": "olealgoritme/blackwell-vgpu-unlock", "url": "https://github.com/olealgoritme/blackwell-vgpu-unlock", "commit": "984ade9f",
     "date": "2026-07-18", "device": 0x2B85, "status": "partly_working", "licence": "MIT", "note": "CUDA in one Linux guest."},
]


def _nvidia(node: str, dev: int, unlock: dict[str, Any]) -> dict[str, Any]:
    return {"kind": "gpu", "vendor": "nvidia", "pci_vendor": 0x10DE, "pci_device": dev, "name": "NVIDIA GPU", "driver": "nvidia",
            "node": node, "gpuUnlock": unlock}


def _hardware() -> dict[str, Any]:
    hw: dict[str, Any] = copy.deepcopy(HARDWARE)
    hw["inventory"]["devices"] = [
        # the reference machine's RTX A1000, then an experimental laptop card
        _nvidia("drm:renderD130", 0x25B0, {"status": "unsupported", "card": None, "source": None, "watchlist": []}),
        _nvidia("drm:renderD131", 0x28E1, {"status": "experimental", "source": ADA, "watchlist": [],
                                           "card": {"chip": "AD107", "opt_in": "ad107_experimental", "exact_address": True, "laptop": True}}),
        *hw["inventory"]["devices"],
    ]
    hw["gpuUnlock"] = {"snapshot_date": "2026-11-29", "sources": [ZAGITTA, ADA], "watchlist": WATCH}
    return hw


class UnlockEngine(StubEngine):
    def __init__(self, hardware: dict[str, Any]) -> None:
        super().__init__()
        self.hardware = hardware

    def call(self, method: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        if method == "hardware.inventory":
            self.sent.append((method, params or {}))
            on_reply(self.hardware, None)
            return len(self.sent)
        return super().call(method, params, on_reply, on_error)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def test_reports_parse_the_gpu_unlock_fields() -> None:
    hw = Hardware.parse(_hardware())
    assert hw.gpu_unlock is not None and hw.gpu_unlock.date == "2026-11-29"
    assert [s.project for s in hw.gpu_unlock.sources] == ["Zagitta/gpu-unlock", "JustAResearcher/gpu-unlock-ada"]
    assert [w.status for w in hw.gpu_unlock.watchlist] == ["hardware_blocked", "partly_working"]
    a1000, laptop, amd, _npu = hw.devices
    assert a1000.gpu_unlock == GpuUnlock("unsupported")
    assert laptop.gpu_unlock is not None and laptop.gpu_unlock.opt_in == "ad107_experimental" and laptop.gpu_unlock.laptop
    assert amd.gpu_unlock is None
    # an older engine, or odd values: no GPU Unlock at all
    assert Hardware.parse(HARDWARE).gpu_unlock is None
    assert GpuUnlock.parse({"status": 3}) is None and GpuUnlock.parse("x") is None


def test_notes_explain_each_status() -> None:
    assert "full rate" in notes(GpuUnlock("unsupported"))[0]
    exp = notes(GpuUnlock("experimental", opt_in="ad103_experimental", exact_address=True, laptop=True))
    assert "ad103_experimental" in exp[0] and "exact PCI address" in exp[0] and "Laptop GPU" in exp[1]
    assert notes(GpuUnlock("measured"))[0].startswith("Upstream measured")
    assert notes(GpuUnlock("something-new")) == []


def _details(d: Any) -> Any:
    """The Details tab as it is now (a rebuilt tab replaces the old one, which is deleted later)."""
    tabs = find(d, QtWidgets.QTabWidget, "settings.accelerators.page.tabs")
    tabs.setCurrentIndex(0)
    return tabs.currentWidget()


def test_accelerators_details_show_the_gpu_unlock_line_and_link(app: Any) -> None:
    d = PreferencesDialog(None, UnlockEngine(_hardware()), "accelerators")
    details = find(d, QtWidgets.QWidget, "settings.accelerators.page.tab.details")
    assert find(details, QtWidgets.QLabel, "settings.accelerators.gpuUnlock.drm:renderD130").text() == "GPU Unlock: Not supported"
    find(details, QtWidgets.QPushButton, "settings.accelerators.gpuUnlock.drm:renderD130.open").click()
    assert d.page == "systemComponents"
    d.select_page("accelerators")
    find(d, QtWidgets.QListWidget, "settings.accelerators.page.list").setCurrentRow(1)
    details = _details(d)
    texts = [w.text() for w in details.findChildren(QtWidgets.QLabel)]
    assert "GPU Unlock: Experimental" in texts and any("Laptop GPU" in t for t in texts)
    # the AMD GPU has no GPU Unlock line
    find(d, QtWidgets.QListWidget, "settings.accelerators.page.list").setCurrentRow(2)
    details = _details(d)
    assert not [w for w in details.findChildren(QtWidgets.QLabel) if w.objectName().startswith("settings.accelerators.gpuUnlock")]
    d.close()


def test_system_page_shows_the_read_only_section(app: Any) -> None:
    engine = UnlockEngine(_hardware())
    d = PreferencesDialog(None, engine, "systemComponents")
    assert ("hardware.inventory", {}) in engine.sent
    sec = find(d, QtWidgets.QFrame, "settings.system.gpuUnlock")
    assert not sec.findChildren(QtWidgets.QPushButton), "information only: no buttons"
    texts = [w.text() for w in sec.findChildren(QtWidgets.QLabel)]
    assert any(t.endswith("(10de:25b0): Not supported") for t in texts), texts
    assert any("does not install" in t for t in texts)
    assert any("gpu-unlock-ada" in t and "d28c485418c3" in t and "https://github.com/JustAResearcher/gpu-unlock-ada" in t for t in texts)
    watch = find(sec, QtWidgets.QWidget, "settings.system.gpuUnlock.watchlist")
    blocked = find(watch, QtWidgets.QLabel, "settings.system.gpuUnlock.watch.hardware_blocked").text()
    partly = find(watch, QtWidgets.QLabel, "settings.system.gpuUnlock.watch.partly_working").text()
    assert "bird/vgpu-unlock-blackwell</a>: Hardware-blocked" in blocked
    assert "https://github.com/olealgoritme/blackwell-vgpu-unlock" in partly and partly.endswith("Partly working, not installable")
    assert any("vGPU driver and licence" in w.text() for w in watch.findChildren(QtWidgets.QLabel))
    d.close()


def test_without_nvidia_or_an_older_engine(app: Any) -> None:
    hw = _hardware()
    hw["inventory"]["devices"] = hw["inventory"]["devices"][2:]
    d = PreferencesDialog(None, UnlockEngine(hw), "systemComponents")
    sec = find(d, QtWidgets.QFrame, "settings.system.gpuUnlock")
    assert find(sec, QtWidgets.QLabel, "settings.system.gpuUnlock.none").text() == "No NVIDIA GPU found."
    d.close()
    d = PreferencesDialog(None, UnlockEngine(copy.deepcopy(HARDWARE)), "systemComponents")
    assert d.findChild(QtWidgets.QFrame, "settings.system.gpuUnlock") is None
    d.close()
