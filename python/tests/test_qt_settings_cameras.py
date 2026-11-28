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


# ----- HW-005 R5: cameras.onCardInserted -----
def test_a_new_card_does_what_the_setting_says(app: Any, tmp_path: Path) -> None:
    from cfa4_qt.panels.settings_cameras import CardInserted

    root, vols = _media(tmp_path)
    present = [vols[2]]  # the USB stick only: no card at start
    shown: list[tuple[str, str | None]] = []
    opened: list[str] = []
    owner = QtWidgets.QWidget()
    w = CardInserted(owner, opened.append, lambda text, path: shown.append((text, path)), lambda: list(present), lambda: [root])
    assert w.action == "notify" and w.known == set() and w.check() == []
    # notify: a message with an Open button for the card
    present.append(vols[0])
    assert [c.volume.root for c in w.check()] == [vols[0].root]
    assert shown == [("Camera card inserted: SONY (Sony XAVC)", vols[0].root)] and opened == []
    assert w.check() == [] and len(shown) == 1  # each card once
    # open it in the Media Browser
    w.set_action("openMediaBrowser")
    present.append(vols[1])
    w.check()
    assert opened == [vols[1].root] and shown[-1] == ("Camera card inserted: EOS_DIGITAL (Photo and video camera (DCIM))", None)
    # nothing; a card taken out and put back counts as new again
    w.set_action("nothing")
    present[:] = [vols[2]]
    w.check()
    present.append(vols[0])
    assert len(w.check()) == 1 and len(shown) == 2
    # an unknown setting is notify
    w.set_action("import")
    assert w.action == "notify"
    owner.deleteLater()


def test_the_card_setting_is_on_the_settings_tab(app: Any, tmp_path: Path) -> None:
    from test_qt_settings_hardware import SCHEMA, field

    schema = {**SCHEMA, "categories": [*SCHEMA["categories"], {
        "id": "cameras", "title": "Cameras & Card Readers", "group": "hardware", "defaults": {"onCardInserted": "notify"},
        "rows": [{"type": "custom", "id": "cameras"},
                 field("cameras.onCardInserted", "When a camera card is inserted",
                       {"type": "choice", "choices": [{"value": "nothing", "label": "Do nothing"}, {"value": "notify", "label": "Show a message"},
                                                      {"value": "openMediaBrowser", "label": "Open it in the Media Browser"}]}, "notify"),
                 {"type": "note", "text": "CFA4 never imports on its own: Show a message offers to open the card in the Media Browser."}]}]}

    class CameraEngine(StubEngine):
        def __init__(self) -> None:
            super().__init__()
            self.values = {**self.values, "cameras": {"onCardInserted": "notify"}}

        def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
            if command == "prefs.schema":
                self.sent.append((command, params or {}))
                on_reply(schema, None)
                return len(self.sent)
            return super().execute(command, params, on_reply, on_error)

    d = PreferencesDialog(None, CameraEngine(), "general")
    d.cameras = CamerasPage(None, None, list, list, list)  # nothing found: the setting is still there
    d.select_page("cameras")
    assert d.reset_button.isEnabled()
    combo = find(d, QtWidgets.QComboBox, "settings.cameras.onCardInserted")
    assert combo.parent() is not None and combo.currentData() == "notify"
    combo.setCurrentIndex(combo.findData("openMediaBrowser"))
    combo.activated.emit(combo.currentIndex())
    assert d.values["cameras"]["onCardInserted"] == "openMediaBrowser"
    d.close()
