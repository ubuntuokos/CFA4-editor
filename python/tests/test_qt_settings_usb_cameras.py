"""Hardware & Devices ▸ Cameras & Card Readers: USB cameras and phones (CFA4-SETTINGS-HW-006 R2–R5,
docs/plans/CFA4-SETTINGS-HW-006.md): the engine's ``devices.usbCameras`` answer, the gvfs match with
fake folders (by bus and device number, by name, not when it is ambiguous), the list, the tabs, the
Media Browser button, the note without gvfs, the missing-access text and the Overview warning.
"""

from __future__ import annotations

import os
from pathlib import Path
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.panels.settings import PreferencesDialog  # noqa: E402
from cfa4_qt.panels.settings_cameras import UsbDevice, gvfs_dirs, match_gvfs, usb_devices  # noqa: E402

from test_qt_settings_devices import Engine  # noqa: E402

REPLY: dict[str, Any] = {
    "devices": [
        {"sysfs": "1-2", "protocol": "ptp", "vendorId": 0x04A9, "productId": 0x32F4, "manufacturer": "Canon Inc.", "product": "Canon EOS R6",
         "serial": "ABC123", "bus": 1, "device": 5, "accessible": True},
        {"sysfs": "1-3", "protocol": "mtp", "vendorId": 0x18D1, "productId": 0x4EE2, "manufacturer": "Google", "product": "Pixel 8",
         "serial": "38051FDH", "bus": 1, "device": 7, "accessible": True},
        {"sysfs": "2-1", "protocol": "ptp", "vendorId": 0x04B0, "productId": 0x0442, "manufacturer": "Nikon", "product": "NIKON DSC Z 6",
         "bus": 2, "device": 3, "accessible": False},
        {"sysfs": "x", "protocol": "hid"},  # not PTP/MTP: left out
        "junk",
    ],
    "notes": ["2-4: idVendor unreadable", 7],
}


class UsbEngine(Engine):
    def __init__(self, reply: Any = REPLY, fail: bool = False) -> None:
        super().__init__()
        self.reply = reply
        self.fail = fail

    def call(self, method: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        if method == "devices.usbCameras":
            self.sent.append((method, params or {}))
            if self.fail:
                on_error("engine gone")
            else:
                on_reply(self.reply, None)
            return len(self.sent)
        return super().call(method, params, on_reply, on_error)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def find(d: Any, kind: Any, name: str) -> Any:
    QtWidgets.QApplication.sendPostedEvents(None, 52)  # DeferredDelete: old tab pages are gone
    w = d.findChild(kind, name)
    assert w is not None, name
    return w


def gvfs_tree(tmp: Path) -> list[str]:
    root = tmp / "gvfs"
    for n in ("gphoto2:host=%5Busb%3A001%2C005%5D", "mtp:host=Google_Pixel_8_38051FDH", "smb-share:server=nas,share=film"):
        (root / n).mkdir(parents=True)
    return gvfs_dirs(str(root))


def test_reply_and_gvfs_match(tmp_path: Path) -> None:
    devices, notes = usb_devices(REPLY)
    assert [(d.sysfs, d.protocol, d.title) for d in devices] == [("1-2", "ptp", "Canon EOS R6"), ("1-3", "mtp", "Google Pixel 8"), ("2-1", "ptp", "NIKON DSC Z 6")]
    assert notes == ["2-4: idVendor unreadable"]
    assert usb_devices(None) == ([], [])
    folders = gvfs_tree(tmp_path)
    assert [Path(f).name.split(":")[0] for f in folders] == ["gphoto2", "mtp"]  # other gvfs mounts are not devices
    matched = match_gvfs(devices, folders)
    assert [Path(d.files).name if d.files else "" for d in matched] == ["gphoto2:host=%5Busb%3A001%2C005%5D", "mtp:host=Google_Pixel_8_38051FDH", ""]
    # two identical phones without a serial and one folder: not unique, no match
    twins = [UsbDevice("3-1", "mtp", product="Phone", manufacturer="Acme"), UsbDevice("3-2", "mtp", product="Phone", manufacturer="Acme")]
    (tmp_path / "gvfs" / "mtp:host=Acme_Phone").mkdir()
    assert [d.files for d in match_gvfs(twins, gvfs_dirs(str(tmp_path / "gvfs")))] == ["", ""]
    assert gvfs_dirs(str(tmp_path / "missing")) == []


def test_usb_devices_on_the_page(app: Any, tmp_path: Path) -> None:
    folders = gvfs_tree(tmp_path)
    opened: list[str] = []
    eng = UsbEngine()
    d = PreferencesDialog(None, eng, "cameras", displays=list, mounts=list, video_inputs=list, card_roots=list,
                          gvfs=lambda: folders, browse=opened.append)
    assert ("devices.usbCameras", {}) in eng.sent
    lst = find(d, QtWidgets.QListWidget, "settings.cameras.page.list")
    texts = [lst.item(i).text() for i in range(lst.count())]
    assert texts == ["Canon EOS R6\nPTP · Available as files", "Google Pixel 8\nMTP · Available as files", "NIKON DSC Z 6\nPTP · No access"]
    details = find(d, QtWidgets.QWidget, "settings.cameras.usb.details")
    assert "04a9:32f4" in [w.text() for w in details.findChildren(QtWidgets.QLabel)]
    tabs = find(d, QtWidgets.QTabWidget, "settings.cameras.page.tabs")
    tabs.setCurrentIndex(2)
    find(d, QtWidgets.QPushButton, "settings.cameras.openMediaBrowser").click()
    assert opened == [folders[0]]
    page = find(d, QtWidgets.QWidget, "settings.cameras.page")
    page.select("usb:2-1")
    find(d, QtWidgets.QTabWidget, "settings.cameras.page.tabs").setCurrentIndex(2)
    assert "file manager" in find(d, QtWidgets.QLabel, "settings.cameras.usb.gvfsNote").text()
    find(d, QtWidgets.QTabWidget, "settings.cameras.page.tabs").setCurrentIndex(1)
    access = find(d, QtWidgets.QLabel, "settings.cameras.usb.access").text()
    assert "/dev/bus/usb/002/003" in access and "libgphoto2" in access
    find(d, QtWidgets.QTabWidget, "settings.cameras.page.tabs").setCurrentIndex(3)
    log = find(d, QtWidgets.QLabel, "settings.cameras.log").text()
    assert "2-4: idVendor unreadable" in log and "3 USB camera(s) or phone(s) found" in log
    d.close()


def test_overview_counts_and_warns(app: Any) -> None:
    d = PreferencesDialog(None, UsbEngine(), "hardwareOverview", displays=list, mounts=list, video_inputs=list, card_roots=list, gvfs=list)
    d.cameras.load("cameras")
    d.select_page("hardwareOverview")
    assert find(d, QtWidgets.QLabel, "settings.overview.cameras.summary").text() == "3 camera(s), 0 camera card(s)"
    assert "No access to NIKON DSC Z 6" in find(d, QtWidgets.QLabel, "settings.overview.cameras.warning").text()
    d.close()


def test_engine_failure_and_no_engine(app: Any) -> None:
    d = PreferencesDialog(None, UsbEngine(fail=True), "cameras", displays=list, mounts=list, video_inputs=list, card_roots=list, gvfs=list)
    assert d.cameras.usb == []
    assert "Reading the USB devices failed: engine gone" in "\n".join(d.cameras.log)
    d.close()
