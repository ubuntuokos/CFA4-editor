# SPDX-License-Identifier: GPL-3.0-or-later
"""The Lens Calibration row of Lens Distortion in Effect Controls (CFA4-UNREAL-CAPABILITY-ADAPTATION-001
N-1): its button picks a calibration file and sends ``lens.importCalibration`` for its own effect."""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.panels import effect_controls  # noqa: E402
from cfa4_qt.panels.effect_controls import EffectControlsPanel  # noqa: E402


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def _panel(*effects: str) -> tuple[EffectControlsPanel, list[tuple[str, dict[str, Any]]]]:
    panel = EffectControlsPanel()
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    panel._show(
        {
            "clip": 3,
            "name": "C3",
            "start": 0,
            "end": 9000,
            "playhead": 100,
            "effects": [
                {"index": i, "effect": e, "name": e, "enabled": True, "params": [], "intrinsic": e == "motion"}
                for i, e in enumerate(effects)
            ],
        }
    )
    return panel, sent


def _rows(panel: EffectControlsPanel) -> list[Any]:
    return panel.findChildren(effect_controls.LensCalibrationRow)


def test_only_lens_distortion_gets_the_row(app: Any) -> None:
    panel, _sent = _panel("motion", "lens_distortion", "gaussian_blur")
    (row,) = _rows(panel)
    assert row.objectName() == "effectControls.1.lensCalibration"
    assert row.button.objectName() == "effectControls.1.lensCalibration.import"
    panel.close()


def test_a_chosen_file_is_sent_for_this_effect(app: Any, monkeypatch: pytest.MonkeyPatch) -> None:
    panel, sent = _panel("lens_distortion", "lens_distortion")
    rows = sorted(_rows(panel), key=lambda r: r.index)
    monkeypatch.setattr(QtWidgets.QFileDialog, "getOpenFileName", lambda *a, **k: ("/tmp/cal.json", ""))
    rows[1].choose()
    assert sent == [("lens.importCalibration", {"clip": 3, "effect": 1, "path": "/tmp/cal.json"})]
    panel.close()


def test_cancelling_the_dialog_sends_nothing(app: Any, monkeypatch: pytest.MonkeyPatch) -> None:
    panel, sent = _panel("lens_distortion")
    monkeypatch.setattr(QtWidgets.QFileDialog, "getOpenFileName", lambda *a, **k: ("", ""))
    (row,) = _rows(panel)
    row.choose()
    assert sent == []
    panel.close()
