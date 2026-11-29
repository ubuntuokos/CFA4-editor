"""Settings ▸ Locations, External Programs and the transcode offer in the Qt GUI (CFA4-SETTINGS-PAGES-001 P1, P4, P5)."""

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


def test_new_sequence_draft_follows_the_project_defaults() -> None:
    """Settings ▸ Project Defaults fill File ▸ New ▸ Sequence (CFA4-SETTINGS-PAGES-001 P2)."""
    from cfa4_qt.panels.sequence_settings import Draft, draft_from_defaults

    d = draft_from_defaults(
        {"resolution": "3840x2160", "frameRate": "29.97df", "sampleRate": 96000, "mix": "5.1", "videoTracks": 1, "audioTracks": 6},
        "Sequence 02",
    )
    assert (d.width, d.height, d.fps, d.drop_frame) == (3840, 2160, (30_000, 1001), True)
    assert (d.sample_rate, d.mix, d.video_tracks, d.audio_tracks, d.name, d.new_sequence) == (96000, "5.1", 1, 6, "Sequence 02", True)
    # damaged values keep the built-in defaults
    bad = draft_from_defaults({"resolution": "wide", "frameRate": "12", "sampleRate": True, "mix": "Quad", "videoTracks": 0}, "")
    base = Draft()
    assert (bad.width, bad.fps, bad.sample_rate, bad.mix, bad.video_tracks) == (base.width, base.fps, base.sample_rate, base.mix, base.video_tracks)
    assert draft_from_defaults(None).width == base.width


def test_transcode_offer_collects_backend_items_and_starts_on_click() -> None:
    """Settings ▸ Transcoding (P4): the status-bar offer after an import."""
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.status_bar import TranscodeOffer, suggested_items

    _app = QApplication.instance() or QApplication([])
    assert suggested_items({"items": [1], "transcodeSuggested": [3, True, -1, "x", 4]}) == [3, 4]
    assert suggested_items(None) == [] and suggested_items({"transcodeSuggested": "3"}) == []
    offer = TranscodeOffer()
    offer.offer([])
    assert offer.isHidden()
    offer.offer([3])
    offer.offer([3, 4])
    assert offer.items == [3, 4] and not offer.isHidden()
    assert "2" in offer.button.text()
    started: list[object] = []
    offer.transcode.connect(started.append)
    offer.button.click()
    assert started == [[3, 4]] and offer.isHidden() and offer.items == []
    offer.offer([5])
    offer.close_button.click()
    assert offer.isHidden() and started == [[3, 4]]
