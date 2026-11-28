"""Settings ▸ Hardware & Devices ▸ Cameras & Card Readers (docs/plans/CFA4-SETTINGS-HW-005.md R1):
camera cards recognised by their folders, the camera list with its formats, the Media Browser
button and the Overview row. Fake camera and volume lists; real folders under ``tmp_path``."""

from __future__ import annotations

import os
from pathlib import Path
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.panels.settings import PreferencesDialog  # noqa: E402
from cfa4_qt.panels.settings_cameras import (  # noqa: E402
    Camera,
    CameraFormat,
    CamerasPage,
    card_kinds,
    cards,
    count_clips,
    format_lines,
)
from cfa4_qt.panels.settings_devices import Volume  # noqa: E402
from test_qt_settings_hardware import StubEngine, find  # noqa: E402

GB = 1 << 30


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def _media(tmp_path: Path) -> tuple[str, list[Volume]]:
    """/media/<user> with a Sony card, a DCIM card, a USB stick without camera folders; and a
    volume outside the removable places that has a DCIM folder (not a card)."""
    root = tmp_path / "media" / "anna"
    sony = root / "SONY"
    (sony / "PRIVATE" / "M4ROOT" / "CLIP").mkdir(parents=True)
    for i in range(3):
        (sony / "PRIVATE" / "M4ROOT" / "CLIP" / f"C000{i}.MP4").write_bytes(b"x" * 1000)
    (sony / "PRIVATE" / "M4ROOT" / "CLIP" / "C0000M01.XML").write_text("<x/>")
    dcim = root / "EOS_DIGITAL"
    (dcim / "DCIM" / "100CANON").mkdir(parents=True)
    (dcim / "DCIM" / "100CANON" / "IMG_0001.CR3").write_bytes(b"x" * 500)
    stick = root / "STICK"
    stick.mkdir()
    (stick / "notes.txt").write_text("x")
    home = tmp_path / "home"
    (home / "DCIM").mkdir(parents=True)
    vols = [Volume(str(sony), "/dev/sdb1", "exfat", 128 * GB, 100 * GB, False, "SONY"),
            Volume(str(dcim), "/dev/sdc1", "exfat", 64 * GB, 60 * GB, False, "EOS_DIGITAL"),
            Volume(str(stick), "/dev/sdd1", "vfat", 16 * GB, 15 * GB, False, "STICK"),
            Volume(str(home), "/dev/nvme0n1p2", "ext4", 500 * GB, 200 * GB, False, "")]
    return str(root), vols


def _cameras() -> list[Camera]:
    return [Camera("/dev/video0", "Logitech BRIO", "", True,
                   (CameraFormat(1920, 1080, 30, 30, "YUYV"), CameraFormat(1920, 1080, 5, 60, "MJPEG"),
                    CameraFormat(3840, 2160, 30, 30, "MJPEG"), CameraFormat(640, 480, 30, 30, "YUYV"))),
            Camera("/dev/video2", "USB3 HDMI capture", "", False, ())]


def test_cards_are_found_by_their_camera_folders(tmp_path: Path) -> None:
    root, vols = _media(tmp_path)
    assert card_kinds(vols[0].root) == ("PRIVATE/M4ROOT",)
    assert card_kinds(vols[2].root) == ()
    found = cards(vols, [root])
    assert [c.volume.name for c in found] == ["SONY", "EOS_DIGITAL"]  # not the stick, not the home disk
    assert found[0].kind == "Sony XAVC" and found[1].kind == "Photo and video camera (DCIM)"
    assert count_clips(vols[0].root, found[0].kinds) == (3, 3000, False)  # the XML sidecar is not a clip
    assert count_clips(vols[0].root, found[0].kinds, limit=2) == (2, 2000, True)
    assert count_clips(str(tmp_path / "gone"), ("DCIM",)) == (0, 0, False)


def test_formats_are_one_line_per_resolution_largest_first() -> None:
    assert format_lines(_cameras()[0].formats) == ["3840 × 2160, 30 fps (MJPEG)", "1920 × 1080, 5–60 fps (MJPEG, YUYV)",
                                                   "640 × 480, 30 fps (YUYV)"]
    assert format_lines(()) == []


def test_cameras_page_lists_cameras_and_cards_and_opens_the_media_browser(app: Any, tmp_path: Path) -> None:
    root, vols = _media(tmp_path)
    opened: list[str] = []
    d = PreferencesDialog(None, StubEngine(), "general", browse=opened.append)
    d.cameras = CamerasPage(lambda: d._hardware_changed("cameras"), opened.append, _cameras, lambda: vols, lambda: [root])
    d.select_page("cameras")
    items = find(d, QtWidgets.QListWidget, "settings.cameras.page.list")
    texts = [items.item(i).text() for i in range(items.count())]
    assert texts[0] == "Logitech BRIO\nDefault" and texts[1] == "USB3 HDMI capture"
    assert texts[2].startswith("SONY (") and "Sony XAVC · 100.0 GB free" in texts[2] and len(texts) == 4
    caps = find(d, QtWidgets.QWidget, "settings.cameras.page.tab.capabilities")
    assert "3840 × 2160, 30 fps (MJPEG)" in [w.text() for w in caps.findChildren(QtWidgets.QLabel)]
    items.setCurrentRow(1)
    caps = find(d, QtWidgets.QWidget, "settings.cameras.page.tab.capabilities")
    assert any("no video formats" in w.text() for w in caps.findChildren(QtWidgets.QLabel))
    items.setCurrentRow(2)
    assert find(d, QtWidgets.QLabel, "settings.cameras.clips").text() == "3 clip or photo file(s), 0.0 GB"
    find(d, QtWidgets.QTabWidget, "settings.cameras.page.tabs").setCurrentIndex(2)
    find(d, QtWidgets.QPushButton, "settings.cameras.openMediaBrowser").click()
    assert opened == [vols[0].root]
    assert any("Detected 2 camera(s) and 2 camera card(s)" in w.text()
               for w in find(d, QtWidgets.QWidget, "settings.cameras.page.tab.diagnostics").findChildren(QtWidgets.QLabel))
    d.close()


def test_cameras_page_and_overview_without_devices(app: Any) -> None:
    d = PreferencesDialog(None, StubEngine(), "general")
    d.cameras = CamerasPage(None, None, list, list, list)
    d.select_page("cameras")
    assert find(d, QtWidgets.QLabel, "settings.cameras.status").text() == "No camera or camera card found."
    d.overview.extra = [("cameras", "Cameras & Card Readers", d.cameras.summary)]
    d.select_page("hardwareOverview")
    assert find(d, QtWidgets.QLabel, "settings.overview.cameras.summary").text() == "No camera or camera card found."
    d.close()


def test_real_camera_list_does_not_crash(app: Any) -> None:
    from cfa4_qt.panels.settings_cameras import cameras, removable_roots

    assert isinstance(cameras(), list) and all(r.startswith(("/media/", "/run/media/")) for r in removable_roots())
