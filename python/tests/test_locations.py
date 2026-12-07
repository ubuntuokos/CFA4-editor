"""Settings ▸ General ▸ Locations and ▸ System ▸ External Programs on the Qt side
(CFA4-SETTINGS-PAGES-001 P1, P5): the folder a file dialog starts in, the hint under a folder that is
gone, and the program search. Offscreen; skipped when PySide6 is not installed."""

from __future__ import annotations

import os
import stat
from pathlib import Path

import pytest

pytest.importorskip("PySide6")
os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from cfa4_qt import locations  # noqa: E402
from PySide6.QtCore import QSettings  # noqa: E402


@pytest.fixture
def store(tmp_path: Path) -> QSettings:
    locations.set_prefs({})
    return QSettings(str(tmp_path / "s.ini"), QSettings.Format.IniFormat)


def test_default_is_last_used_then_the_project_folder(store: QSettings, tmp_path: Path) -> None:
    proj = tmp_path / "films" / "a.fcproj"
    proj.parent.mkdir()
    locations.set_prefs({"projectsMode": "recent", "projects": ""})
    assert locations.start_dir("projects", str(proj), store) == str(proj.parent)
    assert locations.start_dir("projects", None, store) == ""
    other = tmp_path / "elsewhere"
    other.mkdir()
    locations.remember("projects", str(other / "b.fcproj"), store)
    assert locations.start_dir("projects", str(proj), store) == str(other)
    # a remembered folder that is gone is not used
    other.rmdir()
    assert locations.start_dir("projects", str(proj), store) == str(proj.parent)


def test_pinned_folder_wins_and_a_missing_one_falls_back(store: QSettings, tmp_path: Path) -> None:
    pinned = tmp_path / "pinned"
    pinned.mkdir()
    locations.set_prefs({"importMode": "pinned", "import": str(pinned)})
    assert locations.start_dir("import", str(tmp_path / "x.fcproj"), store) == str(pinned)
    assert locations.start_path("import", "clip.mov", None, store) == str(pinned / "clip.mov")
    locations.set_prefs({"importMode": "pinned", "import": str(tmp_path / "gone")})
    assert locations.pinned_folder("import") == ""
    assert locations.start_dir("import", None, store) == ""  # the dialog's own folder, no error


def test_export_beside_the_project(store: QSettings, tmp_path: Path) -> None:
    proj = tmp_path / "p" / "a.fcproj"
    proj.parent.mkdir()
    locations.set_prefs({"exportMode": "besideProject"})
    locations.remember("export", str(tmp_path), store)  # "last used" does not apply in this mode
    assert locations.start_dir("export", str(proj), store) == str(proj.parent)
    assert locations.start_path("export", "cut.edl", str(proj), store) == str(proj.parent / "cut.edl")


def test_hostile_preferences_are_ignored(store: QSettings) -> None:
    bad: object
    for bad in (None, [], "x", 7, {"projectsMode": 3, "projects": ["a"]}):
        locations.set_prefs(bad)
        assert locations.start_dir("projects", None, store) == ""
    assert locations.start_dir("nonsense", None, store) == ""
    locations.remember("nonsense", "/tmp", store)
    locations.remember("projects", "", store)
    assert store.value("locations/last_projects", "") == ""


def test_folder_note_names_a_missing_folder(tmp_path: Path) -> None:
    assert locations.folder_note("") == ""
    assert locations.folder_note(str(tmp_path)) == ""
    assert "does not exist" in locations.folder_note(str(tmp_path / "gone"))


def test_program_search_and_status(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    exe = tmp_path / "bin" / "gimp"
    exe.parent.mkdir()
    exe.write_text("#!/bin/sh\n")
    exe.chmod(exe.stat().st_mode | stat.S_IXUSR)
    monkeypatch.setenv("PATH", str(exe.parent))
    assert locations.find_program("externalPrograms.imageEditor") == str(exe)
    assert locations.find_program("gimp") == str(exe)
    assert locations.find_program("externalPrograms.audioEditor") == ""
    assert locations.find_program("") == ""
    assert locations.program_status("") == ""
    assert locations.program_status(str(exe)) == "Found"
    assert locations.program_status("gimp") == "Found"
    assert locations.program_status("nothing-here") == "Not found"
    assert locations.program_status(str(tmp_path / "bin")) == "Not found"
