"""The per-card "Use for AI tasks" switch of Settings ▸ Accelerators (CFA4-ADAPTIVE-CAPABILITY-001 §8),
against a stub engine: a display card, a headless card, one with unknown VRAM and no GPU; only the
person's click writes it, and the control channel cannot."""

from __future__ import annotations

import json
import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.control import ControlError, refuse_human_only  # noqa: E402
from cfa4_qt.hardware_report import Hardware  # noqa: E402
from cfa4_qt.panels.settings_hardware import ACCELERATORS_PAGE, HardwarePages, capability_rows  # noqa: E402

KEY = "0000:07:00.0/10de:24b0"


def gpu(node: str, *, display: bool | None, setting: bool | None = None, reason: str = "", key: str = KEY) -> dict[str, Any]:
    default = display is False and not reason
    return {
        "kind": "gpu", "vendor": "nvidia", "pci_vendor": 0x10DE, "pci_device": 0x24B0, "driver": "nvidia", "node": f"gpu:{node}",
        "drivesDisplay": display,
        "aiUse": {"key": key, "enabled": default if setting is None else setting, "default": default, "setting": setting, "reason": reason or None},
    }


class Engine:
    def __init__(self, devices: list[dict[str, Any]]) -> None:
        self.devices = devices
        self.human: list[tuple[str, Any]] = []
        self.reports = 0
        self.compute: tuple[int, int] | None = None

    def call(self, method: str, _params: Any, on_reply: Any, _on_error: Any) -> None:
        if method == "hardware.inventory":
            self.reports += 1
            on_reply({"inventory": {"devices": self.devices}, "plans": []})

    def execute(self, command: str, _params: Any, on_reply: Any, on_error: Any) -> None:
        if command == "aiRuntime.devices":
            if self.compute is None:
                on_error("NOT_RUNNING")
                return
            major, minor = self.compute
            on_reply({"devices": [{"topology": {"pci_bus_id": "0000:07:00.0"},
                                   "compute": {"architecture": {"NvidiaSm": {"major": major, "minor": minor}}}}]}, None)

    def execute_human(self, command: str, params: Any, on_reply: Any, _on_error: Any) -> None:
        self.human.append((command, params))
        on_reply(None, None)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def switch(engine: Engine, node: str) -> tuple[HardwarePages, QtWidgets.QWidget, QtWidgets.QCheckBox | None]:
    pages = HardwarePages(engine, lambda _page: None)
    pages.load(ACCELERATORS_PAGE)
    pages.selected[ACCELERATORS_PAGE] = f"gpu:{node}"
    parent = QtWidgets.QWidget()
    page = pages.accelerators(parent)
    return pages, parent, page.findChild(QtWidgets.QCheckBox, f"settings.accelerators.aiUse.{node}")


def test_a_display_card_is_off_and_warns_and_a_click_is_the_persons(app: Any) -> None:
    engine = Engine([gpu("renderd128", display=True, reason="drivesDisplay")])
    _pages, parent, check = switch(engine, "renderd128")
    assert check is not None and check.isEnabled() and not check.isChecked()
    assert parent.findChild(QtWidgets.QLabel, "settings.accelerators.aiUse.display") is not None
    with pytest.raises(ControlError, match="HUMAN_ONLY_REFUSED"):
        refuse_human_only(check)
    reports = engine.reports
    check.click()
    assert engine.human == [("prefs.set", {"key": f"hardware.aiGpus.{KEY}", "value": True})]
    assert engine.reports == reports + 1, "the report is asked again"


def test_a_headless_card_is_on_and_a_switched_off_one_is_not(app: Any) -> None:
    for setting, checked in ((None, True), (False, False)):
        _pages, parent, check = switch(Engine([gpu("renderd129", display=False, setting=setting)]), "renderd129")
        assert check is not None and check.isChecked() is checked
        assert parent.findChild(QtWidgets.QLabel, "settings.accelerators.aiUse.display") is None


def test_unknown_memory_disables_the_switch_and_says_why(app: Any) -> None:
    _pages, parent, check = switch(Engine([gpu("renderd128", display=None, reason="vramUnknown")]), "renderd128")
    assert check is not None and not check.isEnabled()
    assert parent.findChild(QtWidgets.QLabel, "settings.accelerators.aiUse.unknown") is not None


def test_no_switch_without_a_gpu_or_from_an_older_engine(app: Any) -> None:
    old = gpu("renderd128", display=False)
    del old["aiUse"]
    for devices in ([], [old]):
        _pages, _parent, check = switch(Engine(devices), "renderd128")
        assert check is None
    assert Hardware.parse({"inventory": {"devices": [old]}}).devices[0].ai_use is None


def test_the_card_shows_what_a_running_ai_service_reads(app: Any) -> None:
    for compute, shown in (((8, 6), True), (None, False)):
        engine = Engine([gpu("renderd128", display=False)])
        engine.compute = compute
        _pages, parent, check = switch(engine, "renderd128")
        assert check is not None, "the switch works with and without the service"
        label = parent.findChild(QtWidgets.QLabel, "settings.accelerators.aiUse.compute")
        assert (label is not None) is shown
        if label is not None:
            assert "8.6" in label.text()


def test_the_capability_report_is_shown_and_saved(app: Any, tmp_path: Any, monkeypatch: Any) -> None:
    device = gpu("renderd128", display=False)
    device.update({
        "vramBytes": 16 << 30, "computeCapability": "8.6",
        "backends": [{"backend": "nvdec", "usable": True}, {"backend": "vaapi", "usable": False, "reason": "needs a GPU with a VA-API driver"}],
        "capability": {"supportTier": "T1", "driverVersion": "580.65.06", "integrated": False, "vramFreeBytes": 15 << 30,
                       "vulkan": {"name": "NVIDIA RTX A4000"}, "precision": {"fp16": True, "fp64": None},
                       "codecs": {"decode": {"nvdec": {"h264": True, "hevc": False}}, "encode": {}}},
    })
    hw = Hardware.parse({"inventory": {"devices": [device]}, "plans": []})
    c = hw.devices[0].capability
    assert c is not None
    rows = dict(capability_rows(c))
    assert rows["Video memory"] == "15.0 GiB free of 16.0 GiB"
    assert rows["Hardware decoding"] == "NVDEC: h264"
    assert rows["Hardware encoding"] == "Unknown"
    assert rows["Shader precision"] == "FP16: Yes, FP64: Unknown"
    assert "needs a GPU with a VA-API driver" in rows["Backends"]
    assert Hardware.parse({"inventory": {"devices": [gpu("renderd129", display=None)]}, "plans": []}).devices[0].capability is None

    class Reporting(Engine):
        def call(self, method: str, params: Any, on_reply: Any, on_error: Any) -> None:
            if method == "hardware.compatibilityReport":
                on_reply({"report": {"schema": 1}})
            else:
                super().call(method, params, on_reply, on_error)

    target = tmp_path / "report.json"
    monkeypatch.setattr(QtWidgets.QFileDialog, "getSaveFileName", lambda *_a, **_k: (str(target), ""))
    pages = HardwarePages(Reporting([device]), lambda _page: None)
    parent = QtWidgets.QWidget()
    pages.save_report(parent)
    assert json.loads(target.read_text(encoding="utf-8")) == {"schema": 1}
    assert str(target) in pages.report_status
    monkeypatch.setattr(QtWidgets.QFileDialog, "getSaveFileName", lambda *_a, **_k: (str(tmp_path), ""))
    pages.save_report(parent)
    assert "could not be saved" in pages.report_status
