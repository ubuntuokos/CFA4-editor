"""The asset registry fields of the 3D Assets window (CFA4-THREEJS-PLAN-001 G3)."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("PySide6")

from PySide6 import QtWidgets  # noqa: E402

from cfa4_qt.panels.scene3d_registry import Scene3dAssetRecord  # noqa: E402


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def test_the_record_is_shown_and_an_edit_is_sent_once(app: Any) -> None:
    sent: list[dict[str, Any]] = []
    record = Scene3dAssetRecord(sent.append)
    assert not record.isEnabled()
    record.show_asset({"id": 5, "version": 2, "sha256": "ab", "origin": "scan", "licence": ""})
    assert record.ui_state() == {"version": "2", "sha256": "ab", "origin": "scan", "licence": ""}
    record.origin.editingFinished.emit()  # nothing changed
    record.licence.setText(" CC0-1.0 ")
    record.licence.editingFinished.emit()
    record.licence.editingFinished.emit()
    assert sent == [{"id": 5, "licence": "CC0-1.0"}]
    for name in ("version", "sha256", "origin", "licence"):
        assert record.findChild(QtWidgets.QWidget, f"scene3d.registry.{name}") is not None
    record.show_asset(None)
    assert not record.isEnabled() and record.origin.text() == ""
