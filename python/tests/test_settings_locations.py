"""Settings ▸ Locations and External Programs in the Qt GUI (CFA4-SETTINGS-PAGES-001 P1, P5)."""

from __future__ import annotations

import os
import stat
from collections.abc import Iterator
from pathlib import Path

import pytest

pytest.importorskip("PySide6.QtCore")
from PySide6.QtCore import QSettings  # noqa: E402

from cfa4_qt import external_programs, locations  # noqa: E402


@pytest.fixture
def store(tmp_path: Path) -> Iterator[Path]:
    locations.use_settings(QSettings(str(tmp_path / "qt.ini"), QSettings.Format.IniFormat))
    locations.update({})
    yield tmp_path
    locations.update({})


def test_recent_folders_are_remembered_per_dialog(store: Path) -> None:
    media = store / "media"
    media.mkdir()
    (media / "a.mov").write_bytes(b"")
    assert locations.start_dir("import", "fallback") == "fallback"
    locations.remember("import", str(media / "a.mov"))
    assert locations.start_dir("import", "fallback") == str(media)
    # another dialog keeps its own folder
    assert locations.start_dir("projects", "x") == "x"
    # an unknown kind is ignored
    locations.remember("nonsense", str(media))
    assert locations.last("nonsense") == ""


def test_a_fixed_folder_wins_and_a_missing_one_is_ignored(store: Path) -> None:
    fixed = store / "fixed"
    fixed.mkdir()
    locations.update({"importMode": "fixed", "import": str(fixed)})
    assert locations.start_dir("import", "fallback") == str(fixed)
    locations.update({"importMode": "fixed", "import": str(store / "gone")})
    assert locations.start_dir("import", "fallback") == "fallback"


def test_export_folder_follows_the_setting(store: Path) -> None:
    project = store / "show" / "edit.fcproj"
    project.parent.mkdir()
    out = store / "out"
    out.mkdir()
    assert locations.export_dir(str(project)) == project.parent
    locations.update({"exportMode": "fixed", "export": str(out)})
    assert locations.export_dir(str(project)) == out
    locations.update({"exportMode": "recent"})
    locations.remember("export", str(out))
    assert locations.export_dir(str(project)) == out
    locations.update({"temp": str(out)})
    assert locations.temp_dir() == out


def test_programs_resolve_by_path_or_name_without_a_shell(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    tool = tmp_path / "editor"
    tool.write_text("#!/bin/sh\n")
    tool.chmod(tool.stat().st_mode | stat.S_IXUSR)
    assert external_programs.resolve(str(tool)) == str(tool)
    monkeypatch.setenv("PATH", str(tmp_path) + os.pathsep + os.environ.get("PATH", ""))
    assert external_programs.resolve("editor") == str(tool)
    assert external_programs.resolve("") == ""
    assert external_programs.resolve(str(tmp_path / "missing")) == ""
    # a name with shell syntax is just a name that is not found
    assert external_programs.resolve("editor; rm -rf ~") == ""
    assert external_programs.launch("", "/tmp/x.png") is False
