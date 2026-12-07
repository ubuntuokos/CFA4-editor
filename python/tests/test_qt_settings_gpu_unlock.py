"""GPU Unlock datasheet in the Qt6 Settings (CFA4-SETTINGS-HW-007 L2, docs/plans/CFA4-SETTINGS-HW-007.md
§5): a fake ``hardware.inventory`` with ``gpuUnlock`` for every status; the Accelerators Details line and
its link, the System Settings (root) section with the watch list, and an older engine without the field."""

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

from cfa4_qt.hardware_report import Hardware  # noqa: E402
from cfa4_qt.panels.settings import PreferencesDialog  # noqa: E402

from test_qt_settings_hardware import HARDWARE, StubEngine  # noqa: E402

ZAGITTA = {"id": "zagitta", "project": "Zagitta/gpu-unlock", "url": "https://github.com/Zagitta/gpu-unlock",
           "commit": "7eb51bccae0a0b7e599e084d971170e9a1e82d0c", "date": "2026-10-28", "version": "2.0.0", "license": "GPL-2.0-only"}
ADA = {"id": "ada_fork", "project": "JustAResearcher/gpu-unlock-ada", "url": "https://github.com/JustAResearcher/gpu-unlock-ada",
       "commit": "d28c485418c3d9d034cd4bac19200bc33dd3453b", "date": "2026-10-25", "version": "1.1.1", "license": "GPL-2.0-only"}
WATCH = [{"project": "bird/vgpu-unlock-blackwell", "url": "https://github.com/bird/vgpu-unlock-blackwell", "device": 0x2B85, "state": "hardware_blocked"},
         {"project": "olealgoritme/blackwell-vgpu-unlock", "url": "https://github.com/olealgoritme/blackwell-vgpu-unlock", "device": 0x2B85,
          "state": "partly_works"}]


AMD: dict[str, Any] = {"kind": "gpu", "vendor": "amd", "pci_vendor": 0x1002, "pci_device": 0x73BF, "name": "AMD GPU", "driver": "amdgpu", "node": "drm:renderD200"}


def gpu(node: str, device: int, unlock: dict[str, Any]) -> dict[str, Any]:
    return {"kind": "gpu", "vendor": "nvidia", "pci_vendor": 0x10DE, "pci_device": device, "name": "NVIDIA GPU", "driver": "nvidia", "node": node,
            "gpuUnlock": unlock}


def report() -> dict[str, Any]:
    r: dict[str, Any] = copy.deepcopy(HARDWARE)
    r["inventory"]["devices"] = [
        gpu("drm:renderD128", 0x25B0, {"status": "unsupported", "laptop": False, "watchlist": []}),
        gpu("drm:renderD129", 0x2705, {"status": "experimental", "source": ADA, "switch": "ad103_experimental", "laptop": False, "watchlist": []}),
        gpu("drm:renderD130", 0x2684, {"status": "measured", "source": ADA, "laptop": False, "watchlist": []}),
        gpu("drm:renderD131", 0x2204, {"status": "reported", "source": ZAGITTA, "laptop": False, "watchlist": []}),
        gpu("drm:renderD132", 0x28E1, {"status": "experimental", "source": ADA, "switch": "ad107_experimental", "laptop": True, "watchlist": []}),
        gpu("drm:renderD133", 0x1E04, {"status": "untested", "source": ZAGITTA, "laptop": False, "watchlist": []}),
        gpu("drm:renderD134", 0x2B85, {"status": "unsupported", "laptop": False, "watchlist": WATCH}),
        dict(AMD),  # AMD: no line
    ]
    r["gpuUnlock"] = {"date": "2026-11-29", "sources": [ZAGITTA, ADA], "watchlist": WATCH, "cards": 88}
    return r


class Engine(StubEngine):
    def __init__(self, answer: dict[str, Any]) -> None:
        super().__init__()
        self.answer = answer

    def call(self, method: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        if method == "hardware.inventory":
            self.sent.append((method, params or {}))
            on_reply(self.answer, None)
            return len(self.sent)
        return super().call(method, params, on_reply, on_error)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def find(d: Any, kind: Any, name: str) -> Any:
    QtWidgets.QApplication.sendPostedEvents(None, 52)  # DeferredDelete
    w = d.findChild(kind, name)
    assert w is not None, name
    return w


def test_report_parsing() -> None:
    hw = Hardware.parse(report())
    assert [d.gpu_unlock.status if d.gpu_unlock else None for d in hw.devices] == [
        "unsupported", "experimental", "measured", "reported", "experimental", "untested", "unsupported", None]
    assert hw.gpu_unlock is not None and hw.gpu_unlock.date == "2026-11-29" and len(hw.gpu_unlock.watchlist) == 2
    old = Hardware.parse(HARDWARE)  # an engine without the datasheet
    assert old.gpu_unlock is None and all(d.gpu_unlock is None for d in old.devices)
    odd = report()
    odd["inventory"]["devices"][0]["gpuUnlock"] = {"status": "magic"}
    odd["gpuUnlock"] = "x"
    hw = Hardware.parse(odd)
    assert hw.devices[0].gpu_unlock is None and hw.gpu_unlock is None


def test_accelerators_line(app: Any) -> None:
    opened: list[str] = []
    d = PreferencesDialog(None, Engine(report()), "accelerators")
    d.hardware.open_page = opened.append
    page = find(d, QtWidgets.QWidget, "settings.accelerators.page")
    line = find(d, QtWidgets.QLabel, "settings.accelerators.gpuUnlock.drm:renderD128").text()
    assert "GPU Unlock: Not supported" in line and "RTX A-series" in line
    page.select("drm:renderD129")
    line = find(d, QtWidgets.QLabel, "settings.accelerators.gpuUnlock.drm:renderD129").text()
    assert "Experimental" in line and "ad103_experimental" in line
    page.select("drm:renderD132")
    assert "Laptop GPU" in find(d, QtWidgets.QLabel, "settings.accelerators.gpuUnlock.drm:renderD132").text()
    find(d, QtWidgets.QPushButton, "settings.accelerators.gpuUnlockLink").click()
    assert opened == ["systemComponents"]
    for node, word in (("drm:renderD130", "Upstream measurement"), ("drm:renderD131", "Reported"), ("drm:renderD133", "Untested")):
        page.select(node)
        assert word in find(d, QtWidgets.QLabel, f"settings.accelerators.gpuUnlock.{node}").text()
    page.select("drm:renderD128")
    d.close()


def test_no_line_on_other_vendors_and_old_engines(app: Any) -> None:
    d = PreferencesDialog(None, Engine(copy.deepcopy(HARDWARE)), "accelerators")
    assert not [w for w in d.findChildren(QtWidgets.QLabel) if w.objectName().startswith("settings.accelerators.gpuUnlock.")]
    d.select_page("systemComponents")
    assert d.findChild(QtWidgets.QGroupBox, "settings.system.gpuUnlock") is None
    d.close()


def test_system_section(app: Any) -> None:
    d = PreferencesDialog(None, Engine(report()), "systemComponents")
    box = find(d, QtWidgets.QGroupBox, "settings.system.gpuUnlock")
    texts = "\n".join(w.text() for w in box.findChildren(QtWidgets.QLabel))
    assert "CFA4 does not install this" in texts
    assert "Source: JustAResearcher/gpu-unlock-ada 1.1.1, commit d28c485418c3, licence GPL-2.0-only" in texts
    assert "Snapshot of 2026-11-29" in texts
    assert not box.findChildren(QtWidgets.QPushButton)  # no install button
    watch = find(d, QtWidgets.QLabel, "settings.system.gpuUnlock.watchlist").text()
    assert "bird/vgpu-unlock-blackwell (10de:2b85): Hardware-blocked" in watch
    assert "olealgoritme/blackwell-vgpu-unlock (10de:2b85): Partly works, not installable" in watch
    assert 'href="https://github.com/Zagitta/gpu-unlock"' in find(d, QtWidgets.QLabel, "settings.system.gpuUnlock.links").text()
    d.close()


def test_system_section_without_nvidia(app: Any) -> None:
    r: dict[str, Any] = copy.deepcopy(HARDWARE)
    r["gpuUnlock"] = {"date": "2026-11-29", "sources": [ZAGITTA, ADA], "watchlist": WATCH, "cards": 88}
    d = PreferencesDialog(None, Engine(r), "systemComponents")
    assert find(d, QtWidgets.QLabel, "settings.system.gpuUnlock.none").text() == "No NVIDIA GPU found."
    d.close()
