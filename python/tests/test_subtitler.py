"""F3.5: the separately launched Subtitler (SUBTITLE-STUDIO-PLAN-001, VISION 2.7, D1).

``cfa4-qt --subtitles`` shows the Text panel's Captions tab in a window of its own. The launch,
the desktop entry, the icon and the file association are plain files and need no Qt; the window
test uses a fake host (the real window against the real Text panel is in ``test_qt_gui.py``).
"""

from __future__ import annotations

import configparser
import os
import xml.etree.ElementTree as ET
from pathlib import Path
from typing import Any

import pytest
from cfa4_qt.__main__ import main
from cfa4_qt.subtitle_files import subtitle_file, subtitle_files

ROOT = Path(__file__).resolve().parents[2]
PACKAGE = ROOT / "packaging" / "linux"
APP = "io.github.ubuntuokos.cfa4"
SYSTEM_MIME = Path("/usr/share/mime/packages/freedesktop.org.xml")


def entry(name: str) -> dict[str, str]:
    config = configparser.ConfigParser(interpolation=None, strict=True)
    config.optionxform = str  # type: ignore[assignment,method-assign]
    with (PACKAGE / name).open(encoding="utf-8") as file:
        config.read_file(file)
    return dict(config["Desktop Entry"])


def test_the_subtitle_files_among_the_launch_files(tmp_path: Path) -> None:
    assert subtitle_file(None) is None and subtitle_file("") is None
    assert subtitle_file("/m/clip.mp4") is None
    assert subtitle_file("/p/a.ASS") == "/p/a.ASS"
    assert subtitle_file(str(tmp_path / "x" / ".." / "b.vtt")) == str(tmp_path / "b.vtt")
    assert subtitle_files(["/m/a.mp4", "/s/a.srt", "/p/cut.fcproj", "/s/b.SSA", "/s/c.vtt"]) == ["/s/a.srt", "/s/b.SSA", "/s/c.vtt"]


def test_the_subtitles_flag_is_a_launch_option(capsys: pytest.CaptureFixture[str]) -> None:
    with pytest.raises(SystemExit) as exit_:
        main(["--subtitles", "--help"])
    assert exit_.value.code == 0
    assert "--subtitles" in capsys.readouterr().out


def test_the_desktop_entry_starts_the_subtitler_and_only_it_takes_subtitle_files() -> None:
    sub = entry(f"{APP}.subtitles.desktop")
    assert sub["Exec"] == "cfa4-qt --subtitles %F"  # ADR 0014's launcher (AL-1) will change only this line
    assert sub["TryExec"] == "cfa4-qt"
    assert sub["Icon"] == f"{APP}.subtitles" and sub["StartupWMClass"] == f"{APP}.subtitles"
    assert sub["Name[hu]"] and sub["Name[es]"]
    types = set(filter(None, sub["MimeType"].split(";")))
    assert types == {"text/x-ssa", "application/x-subrip", "text/vtt"}
    # §19.3: the main program's entry does not take the subtitle file types
    assert not types & set(filter(None, entry(f"{APP}.desktop")["MimeType"].split(";")))


def test_the_file_types_are_the_systems_not_redefined() -> None:
    sub_types = set(filter(None, entry(f"{APP}.subtitles.desktop")["MimeType"].split(";")))
    ours = {t.get("type") for t in ET.parse(PACKAGE / f"{APP}.mime.xml").getroot()}
    assert not sub_types & ours, "the system's MIME database already knows them (§19.3 item 2)"
    if SYSTEM_MIME.is_file():
        known = {t.get("type") for t in ET.parse(SYSTEM_MIME).getroot()}
        assert sub_types <= known


def test_the_icon_is_our_own_work_with_attribution() -> None:
    icon = ROOT / "assets/subtitles/hicolor/scalable/apps" / f"{APP}.subtitles.svg"
    text = icon.read_text(encoding="utf-8")
    ET.fromstring(text)
    assert "SPDX-License-Identifier: GPL-3.0-or-later" in text
    side = icon.with_name(icon.name + ".attribution").read_text(encoding="utf-8")
    assert "source:       original work" in side and "GPL-3.0-or-later" in side
    assert str(icon.relative_to(ROOT)) in (ROOT / "ATTRIBUTION.md").read_text(encoding="utf-8")


class FakeHost:
    def __init__(self, panel: Any) -> None:
        self.settings = None
        self.panel: Any = panel
        self.ran: list[tuple[str, dict[str, Any]]] = []
        self.calls: list[str] = []

    def borrow_text_panel(self) -> Any:
        panel, self.panel = self.panel, None
        return panel

    def return_text_panel(self, panel: Any) -> None:
        self.panel = panel

    def run_preset(self, cid: str, params: dict[str, Any]) -> None:
        self.ran.append((cid, params))

    def leave_subtitler(self) -> None:
        self.calls.append("leave")

    def quit_from_subtitler(self) -> None:
        self.calls.append("quit")


@pytest.fixture
def qt() -> Any:
    pytest.importorskip("PySide6")
    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    from PySide6.QtWidgets import QApplication

    return QApplication.instance() or QApplication([])


def test_the_window_borrows_the_panel_opens_the_files_and_gives_it_back(qt: Any) -> None:
    from PySide6.QtWidgets import QTabBar, QWidget

    from cfa4_qt.subtitler import SubtitlerWindow

    class Panel(QWidget):
        def __init__(self) -> None:
            super().__init__()
            self.tabs = QTabBar(self)
            self.shown_tab = ""

        def set_tab(self, key: str) -> None:
            self.shown_tab = key

    panel = Panel()
    host = FakeHost(panel)
    w = SubtitlerWindow(host)
    w.enter(["/s/a.ass", "/m/clip.mp4", "/s/b.srt"])
    assert host.panel is None and panel.shown_tab == "Captions" and panel.parent() is not None
    assert host.ran == [("captions.import", {"path": "/s/a.ass"}), ("captions.import", {"path": "/s/b.srt"})]
    w.export_action.trigger()
    assert host.ran[-1] == ("captions.export", {})
    w.full_editor_action.trigger()
    w.quit_action.trigger()
    assert host.calls == ["leave", "quit"]
    w.close()  # closing the window quits through the editor, it does not close by itself
    assert host.calls[-1] == "quit" and w.isVisible()
    w.give_back_panel()
    assert host.panel is panel
    w.close_for_quit()
    assert not w.isVisible()
