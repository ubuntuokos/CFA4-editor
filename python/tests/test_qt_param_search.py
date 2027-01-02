"""CFA4-BUI-ADAPTATION-001 P: parameter search, favourites, the common section header."""

from __future__ import annotations

from pathlib import Path

from cfa4_qt.interaction import params
from PySide6 import QtCore


def test_matches_needs_every_word_in_any_text() -> None:
    assert params.matches("", "Motion", "Scale")
    assert params.matches("mot sca", "Motion", "Scale")
    assert params.matches("elmosas", "Gauss-elmosás")
    assert not params.matches("motion rotation", "Motion", "Scale")


def test_favourites_are_kept_as_ids_and_a_damaged_value_is_ignored(tmp_path: Path) -> None:
    ini = str(tmp_path / "p.ini")
    settings = QtCore.QSettings(ini, QtCore.QSettings.Format.IniFormat)
    assert params.load(settings) == [] and params.load(None) == []
    kept = params.toggle([], "motion:scale", settings)
    kept = params.toggle(kept, "crop:left", settings)
    settings.sync()
    assert params.load(QtCore.QSettings(ini, QtCore.QSettings.Format.IniFormat)) == ["motion:scale", "crop:left"]
    assert params.toggle(kept, "motion:scale", settings) == ["crop:left"]
    settings.setValue(params.KEY, ["motion:scale", "nonsense", "a:b:c", 5])
    assert params.load(settings) == ["motion:scale"]
