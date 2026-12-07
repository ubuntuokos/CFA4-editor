"""Hardware & Devices ▸ Cameras & Card Readers (CFA4-SETTINGS-HW-005 R1,
docs/plans/CFA4-SETTINGS-HW-005.md): fake video inputs and card folders on disk; card recognition
from folder names only (DCIM, Sony XAVC, P2, BRAW, and a plain USB stick), the clip count, the
Media Browser button and the Overview row; R5: the ``cameras.onCardInserted`` combo box and the
editor's card watcher.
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
from cfa4_qt.panels.settings_cameras import (  # noqa: E402
    Camera,
    CameraFormat,
    CardWatcher,
    card_action,
    card_folders,
    cameras,
    count_clips,
    find_cards,
    format_lines,
)
from cfa4_qt.panels.settings_devices import GB, Volume  # noqa: E402

from test_qt_settings_devices import Engine  # noqa: E402

CAMS = [
    Camera("/dev/video0", "Logitech BRIO", True, "", (CameraFormat(3840, 2160, 30, 30, "MJPEG"), CameraFormat(1920, 1080, 5, 60, "MJPEG"),
                                                     CameraFormat(1920, 1080, 5, 30, "YUYV"), CameraFormat(640, 480, 30, 30, "YUYV"))),
    Camera("/dev/video2", "USB3 HDMI capture"),
]


def make_cards(tmp: Path) -> tuple[list[Volume], list[str]]:
    media = tmp / "media" / "anna"
    sony = media / "SONY"
    (sony / "PRIVATE" / "M4ROOT" / "CLIP").mkdir(parents=True)
    for i in range(3):
        (sony / "PRIVATE" / "M4ROOT" / "CLIP" / f"C000{i}.MP4").write_bytes(b"x" * 10)
    canon = media / "EOS_DIGITAL"
    (canon / "DCIM" / "100CANON").mkdir(parents=True)
    (canon / "DCIM" / "100CANON" / "IMG_0001.CR3").write_bytes(b"y" * 5)
    (canon / "DCIM" / "100CANON" / ".hidden").write_bytes(b"z")
    p2 = media / "P2"
    (p2 / "CONTENTS" / "VIDEO").mkdir(parents=True)
    braw = media / "BMPCC"
    (braw / "BRAW").mkdir(parents=True)
    stick = media / "STICK"
    (stick / "Documents").mkdir(parents=True)
    vols = [Volume("/", "System", "/dev/a", "ext4", 500 * GB, 100 * GB)] + [
        Volume(str(p), p.name, f"/dev/sd{n}1", "exfat", 128 * GB, 100 * GB) for n, p in zip("bcdef", (sony, canon, p2, braw, stick), strict=True)]
    return vols, [str(tmp / "media" / "anna"), str(tmp / "run" / "media" / "anna")]


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def find(d: Any, kind: Any, name: str) -> Any:
    w = d.findChild(kind, name)
    assert w is not None, name
    return w


def test_card_recognition(tmp_path: Path) -> None:
    vols, roots = make_cards(tmp_path)
    cards = find_cards(vols, roots)
    assert [(Path(c.volume.root).name, c.formats) for c in cards] == [
        ("SONY", ("Sony XAVC",)), ("EOS_DIGITAL", ("Photo and video camera (DCIM)",)), ("P2", ("Panasonic P2",)), ("BMPCC", ("Blackmagic RAW",))]
    assert (cards[0].clips, cards[0].clip_bytes) == (3, 30)
    assert (cards[1].clips, cards[1].clip_bytes) == (1, 5)  # hidden files are not clips
    assert card_folders(str(tmp_path / "media" / "anna" / "STICK")) == ()
    assert find_cards(vols, []) == []  # not under a removable place: not a card
    # depth limit: a file three levels below the camera folder is not counted
    deep = tmp_path / "deep" / "DCIM" / "a" / "b" / "c"
    deep.mkdir(parents=True)
    (deep / "f.jpg").write_bytes(b"1")
    assert count_clips(str(tmp_path / "deep"), ("DCIM",)) == (0, 0)


def test_format_lines() -> None:
    assert format_lines(CAMS[0].formats) == ["3840 × 2160, 30 fps (MJPEG)", "1920 × 1080, 5–60 fps (MJPEG, YUYV)", "640 × 480, 30 fps (YUYV)"]


def test_real_cameras_do_not_fail(app: Any) -> None:
    assert all(isinstance(c, Camera) for c in cameras())


def test_cameras_page(app: Any, tmp_path: Path) -> None:
    vols, roots = make_cards(tmp_path)
    opened: list[str] = []
    d = PreferencesDialog(None, Engine(), "cameras", displays=list, mounts=lambda: list(vols), video_inputs=lambda: list(CAMS),
                          card_roots=lambda: roots, browse=opened.append)
    lst = find(d, QtWidgets.QListWidget, "settings.cameras.page.list")
    texts = [lst.item(i).text() for i in range(lst.count())]
    assert texts[0] == "Logitech BRIO\nDefault" and texts[1] == "USB3 HDMI capture"
    assert texts[2].startswith("SONY (") and texts[2].endswith("Sony XAVC · 100.0 GB free")
    assert len(texts) == 6
    tabs = find(d, QtWidgets.QTabWidget, "settings.cameras.page.tabs")
    assert [tabs.tabText(i) for i in range(tabs.count())] == ["Details", "Capabilities", "Settings", "Diagnostics"]
    assert find(d, QtWidgets.QLabel, "settings.cameras.formats").text().startswith("3840 × 2160, 30 fps (MJPEG)")
    page = find(d, QtWidgets.QWidget, "settings.cameras.page")
    page.select("card:" + vols[1].root)
    assert "3 clip or photo file(s)" in find(d, QtWidgets.QLabel, "settings.cameras.clips").text()
    find(d, QtWidgets.QPushButton, "settings.cameras.openMediaBrowser").click()
    assert opened == [vols[1].root]
    assert "2 camera(s), 4 camera card(s) found" in find(d, QtWidgets.QLabel, "settings.cameras.log").text()
    # a new card appears: the watcher's handler reads the cards again
    (tmp_path / "media" / "anna" / "STICK" / "DCIM").mkdir()
    d.cameras._cards_changed()
    lst = find(d, QtWidgets.QListWidget, "settings.cameras.page.list")
    assert lst.count() == 7
    d.close()


def test_without_media_browser_and_overview(app: Any, tmp_path: Path) -> None:
    vols, roots = make_cards(tmp_path)
    d = PreferencesDialog(None, Engine(), "hardwareOverview", displays=list, mounts=lambda: list(vols), video_inputs=lambda: list(CAMS),
                          card_roots=lambda: roots)
    assert find(d, QtWidgets.QLabel, "settings.overview.cameras.summary").text() == "2 camera(s), 4 camera card(s)"
    find(d, QtWidgets.QPushButton, "settings.overview.cameras.open").click()
    find(d, QtWidgets.QWidget, "settings.cameras.page").select("card:" + vols[2].root)
    find(d, QtWidgets.QTabWidget, "settings.cameras.page.tabs").setCurrentIndex(2)
    assert not find(d, QtWidgets.QPushButton, "settings.cameras.openMediaBrowser").isEnabled()
    d.close()


def test_nothing_found(app: Any) -> None:
    d = PreferencesDialog(None, Engine(), "cameras", displays=list, mounts=list, video_inputs=list, card_roots=list)
    assert find(d, QtWidgets.QLabel, "settings.cameras.page.empty").text() == "No camera, capture card or camera card found."
    d.close()


def test_card_action_setting(app: Any, tmp_path: Path) -> None:
    vols, roots = make_cards(tmp_path)
    eng = Engine()
    eng.values = {"cameras": {"onCardInserted": "openMediaBrowser"}}
    d = PreferencesDialog(None, eng, "cameras", displays=list, mounts=lambda: list(vols), video_inputs=list, card_roots=lambda: roots)
    find(d, QtWidgets.QWidget, "settings.cameras.page").select("card:" + vols[1].root)
    find(d, QtWidgets.QTabWidget, "settings.cameras.page.tabs").setCurrentIndex(2)
    combo = find(d, QtWidgets.QComboBox, "settings.cameras.onCardInserted")
    assert [combo.itemData(i) for i in range(combo.count())] == ["nothing", "notify", "openMediaBrowser"]
    assert combo.currentData() == "openMediaBrowser"
    combo.setCurrentIndex(0)
    assert d.values["cameras"]["onCardInserted"] == "nothing"
    d.close()
    assert card_action("openMediaBrowser") == "openMediaBrowser"
    assert [card_action(x) for x in (None, "", "import", 3)] == ["notify"] * 4


def test_card_watcher(app: Any, tmp_path: Path) -> None:
    vols, roots = make_cards(tmp_path)
    shown = list(vols)
    w = CardWatcher(None, lambda: list(shown), lambda: roots, settle_ms=0)
    got: list[tuple[str, str]] = []
    w.inserted.connect(lambda root, title: got.append((root, title)))
    w.start()
    w.scan()
    assert got == []  # the cards present at start are not announced
    new = tmp_path / "media" / "anna" / "A7S"
    (new / "PRIVATE" / "M4ROOT").mkdir(parents=True)
    shown.append(Volume(str(new), "A7S", "/dev/sdg1", "exfat", 64 * GB, 60 * GB))
    shown.append(Volume(str(tmp_path / "elsewhere"), "X", "/dev/sdh1"))  # not a removable place
    w.scan()
    w.scan()
    assert got == [(str(new), f"A7S ({new})")]  # once only
    # removed and inserted again: announced again
    shown.pop()
    shown.pop()
    w.scan()
    shown.append(Volume(str(new), "A7S"))
    w.scan()
    assert len(got) == 2
    # the watched places: the existing one, and the parent of one that does not exist yet
    assert w._watcher.directories() == [roots[0]]
    (tmp_path / "run" / "media").mkdir(parents=True)
    w.scan()
    assert sorted(w._watcher.directories()) == sorted([roots[0], str(tmp_path / "run" / "media")])
    broken = CardWatcher(None, lambda: (_ for _ in ()).throw(OSError("mtab")), lambda: roots, settle_ms=0)
    broken.start()
    broken.scan()
    w.deleteLater()
    broken.deleteLater()
