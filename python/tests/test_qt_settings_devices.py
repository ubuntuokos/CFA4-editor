"""Hardware & Devices ▸ Displays and Storage Devices (CFA4-SETTINGS-HW-004 R1–R3,
docs/plans/CFA4-SETTINGS-HW-004.md): device pages fed from fake Qt screen and volume lists, the
pseudo file systems left out, the CFA4 locations and the low-space warning, the Overview rows.
"""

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
from cfa4_qt.panels.settings_devices import GB, Display, Volume, is_low, pseudo, screens, threshold, volume_of, volumes  # noqa: E402

from test_qt_settings_overview import SCHEMA, StubEngine  # noqa: E402

DISPLAYS = [
    Display("DP-1", "DP-1", "Eizo", "CS2740", "ABC123", 2560, 1440, 59.95, (597, 336), 109, 1.0, 0, 0, True),
    Display("HDMI-1", "HDMI-1", "Dell", "U2720Q", "", 3840, 2160, 60.0, (597, 336), 163, 2.0, 2560, 0, False),
]
VOLUMES = [
    Volume("/", "System", "/dev/nvme0n1p2", "ext4", 500 * GB, 120 * GB),
    Volume("/media/work", "Work", "/dev/sda1", "ext4", 2000 * GB, 50 * GB),
    Volume("/media/cd", "CD", "/dev/sr0", "iso9660", 1 * GB, 0, True),
]


class Engine(StubEngine):
    values: dict[str, Any] = {"memory": {"frameCacheMb": 512}, "displays": {"fullscreenPlayback": "auto"}, "storage": {"lowSpaceGb": 0}}

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        answers = {"mediaCache.info": {"location": "/media/work/cache"}, "file.autoSaveStatus": {"autoSaveDir": "/home/u/.local/share/cfa4/auto"},
                   "project.inspect": {"path": "/media/work/film/film.fcproj"}}
        if command == "prefs.get" and on_reply:
            self.sent.append((command, params or {}))
            on_reply({"values": self.values}, None)
            return len(self.sent)
        if command in answers:
            self.sent.append((command, params or {}))
            on_reply(answers[command], None)
            return len(self.sent)
        return super().execute(command, params, on_reply, on_error)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def find(d: Any, kind: Any, name: str) -> Any:
    w = d.findChild(kind, name)
    assert w is not None, name
    return w


def dialog(page: str) -> PreferencesDialog:
    return PreferencesDialog(None, Engine(), page, devices=lambda: {"outputs": ["Out"], "inputs": []},
                             displays=lambda: list(DISPLAYS), mounts=lambda: list(VOLUMES))


def test_helpers() -> None:
    assert pseudo("/proc", "proc") and pseudo("/run/user/1000/doc", "fuse.portal") and pseudo("/snap/core/1", "squashfs")
    assert not pseudo("/", "ext4") and not pseudo("/media/work", "ext4")
    assert threshold(VOLUMES[0]) == 25 * GB  # 5 % of 500 GB
    assert threshold(Volume("/x", total=100 * GB)) == 10 * GB
    assert threshold(VOLUMES[0], 100) == 100 * GB
    assert is_low(VOLUMES[1], 100) and not is_low(VOLUMES[0]) and not is_low(VOLUMES[2])
    assert volume_of("/media/work/cache", VOLUMES) == VOLUMES[1]
    assert volume_of("/home/u", VOLUMES) == VOLUMES[0] and volume_of("", VOLUMES) is None
    assert volume_of("/media/workshop", VOLUMES) == VOLUMES[0]


def test_real_lists_do_not_fail(app: Any) -> None:
    assert all(isinstance(x, Display) for x in screens())
    assert all(not pseudo(v.root, v.fs) for v in volumes())


def test_displays_page(app: Any) -> None:
    d = dialog("displays")
    lst = find(d, QtWidgets.QListWidget, "settings.displays.page.list")
    assert lst.count() == 2 and lst.item(0).text() == "Eizo CS2740 (DP-1)\nPrimary"
    tabs = find(d, QtWidgets.QTabWidget, "settings.displays.page.tabs")
    assert [tabs.tabText(i) for i in range(tabs.count())] == ["Details", "Capabilities", "Settings", "Diagnostics"]
    details = find(d, QtWidgets.QWidget, "settings.displays.details")
    texts = [w.text() for w in details.findChildren(QtWidgets.QLabel)]
    assert "2560 × 1440" in texts and "59.95 Hz" in texts and "109 dpi" in texts
    lst.setCurrentRow(1)
    caps = [w.text() for w in find(d, QtWidgets.QWidget, "settings.displays.capabilities").findChildren(QtWidgets.QLabel)]
    assert "1 monitor pixel = 2 display pixel(s)" in caps and "Suitable" in caps and "Not known" in caps
    assert "2 display(s) found" in find(d, QtWidgets.QLabel, "settings.displays.log").text()
    find(d, QtWidgets.QPushButton, "settings.displays.colorLink").click()
    assert d.page == "displays"  # the test schema has no Color page: the link does nothing
    d.close()


def test_storage_page_places_and_warning(app: Any) -> None:
    d = dialog("storage")
    lst = find(d, QtWidgets.QListWidget, "settings.storage.page.list")
    assert [lst.item(i).text().split("\n")[0] for i in range(lst.count())] == ["System (/)", "Work (/media/work)", "CD (/media/cd)"]
    assert lst.item(0).text().endswith("120.0 GB free · CFA4")  # auto-save lives under /home
    assert lst.item(2).text().endswith("read-only")
    page = find(d, QtWidgets.QWidget, "settings.storage.page")
    page.select("/media/work")
    places = find(d, QtWidgets.QLabel, "settings.storage.places").text()
    assert "Media cache: /media/work/cache" in places and "Open project: /media/work/film" in places
    # 50 GB is under 5 % of 2000 GB
    assert find(d, QtWidgets.QLabel, "settings.storage.warning").text() == "⚠ Low on space: 50.0 GB free on /media/work."
    assert lst.item(1).text().endswith("⚠ 50.0 GB free · CFA4")
    assert find(d, QtWidgets.QLabel, "settings.storage.threshold").text() == "CFA4 warns below 100.0 GB free."
    # the choice survives a rebuild
    d.select_page("general")
    d.select_page("storage")
    assert find(d, QtWidgets.QListWidget, "settings.storage.page.list").currentRow() == 1
    d.close()


def test_low_space_warning_and_overview(app: Any) -> None:
    vols = [Volume("/", "System", "/dev/a", "ext4", 500 * GB, 5 * GB)]
    d = PreferencesDialog(None, Engine(), "hardwareOverview", devices=lambda: {"outputs": ["Out"], "inputs": []},
                          displays=lambda: list(DISPLAYS), mounts=lambda: vols)
    assert find(d, QtWidgets.QLabel, "settings.overview.displays.summary").text() == "2 display(s), primary: Eizo CS2740 (DP-1)"
    assert find(d, QtWidgets.QLabel, "settings.overview.storage.summary").text() == "5.0 GB free on the media cache disk"
    assert "Low on space" in find(d, QtWidgets.QLabel, "settings.overview.storage.warning").text()
    find(d, QtWidgets.QPushButton, "settings.overview.storage.open").click()
    assert d.page == "storage"
    find(d, QtWidgets.QWidget, "settings.storage.page").select("/")
    d.close()


def test_empty_lists(app: Any) -> None:
    d = PreferencesDialog(None, Engine(), "displays", displays=list, mounts=list)
    assert find(d, QtWidgets.QLabel, "settings.displays.page.empty").text() == "The system reports no display."
    d.select_page("storage")
    assert find(d, QtWidgets.QLabel, "settings.storage.page.empty").text() == "No file system found."
    d.close()


def test_a_failing_reader_is_logged(app: Any) -> None:
    def broken() -> list[Volume]:
        raise OSError("mount table unreadable")

    d = PreferencesDialog(None, Engine(), "storage", displays=list, mounts=broken)
    assert d.findChild(QtWidgets.QTabWidget, "settings.storage.page.tabs") is None
    assert "mount table unreadable" in d.local.log["storage"][-1]
    d.close()


def test_schema_has_the_pages() -> None:
    from cfa4_qt.panels.settings_hardware import arrange

    groups = dict((g["id"], [c["id"] for c in pages]) for g, pages in arrange(SCHEMA) if g is not None)
    assert groups["hardware"][:8] == ["hardwareOverview", "accelerators", "routes", "displays", "storage", "cameras", "tablets", "midi"]


def test_fullscreen_display_and_threshold_settings(app: Any) -> None:
    """CFA4-SETTINGS-HW-004 R4: the two Qt-only preferences are drafts on the Settings tabs."""
    eng = Engine()
    eng.values = {"displays": {"fullscreenPlayback": "DP-9"}, "storage": {"lowSpaceGb": 0}}
    d = PreferencesDialog(None, eng, "displays", displays=lambda: list(DISPLAYS), mounts=lambda: list(VOLUMES))
    combo = find(d, QtWidgets.QComboBox, "settings.displays.fullscreenPlayback")
    assert [combo.itemText(i) for i in range(combo.count())] == ["Auto", "Eizo CS2740 (DP-1)", "Dell U2720Q (HDMI-1)", "DP-9 (not connected)"]
    assert combo.currentIndex() == 3
    combo.setCurrentIndex(2)
    assert d.values["displays"]["fullscreenPlayback"] == "HDMI-1"
    d.select_page("storage")
    find(d, QtWidgets.QWidget, "settings.storage.page").select("/")
    spin = find(d, QtWidgets.QSpinBox, "settings.storage.lowSpaceGb")
    assert spin.value() == 0 and spin.specialValueText() == "Auto" and spin.maximum() == 100_000
    spin.setValue(200)
    assert d.values["storage"]["lowSpaceGb"] == 200
    d.select_page("general")
    d.select_page("storage")
    lst = find(d, QtWidgets.QListWidget, "settings.storage.page.list")
    assert lst.item(0).text().startswith("System (/)\n⚠ 120.0 GB free")  # under the 200 GB threshold now
    assert find(d, QtWidgets.QLabel, "settings.storage.threshold").text() == "CFA4 warns below 200.0 GB free."
    d.close()
