"""The colour picker (CFA4-BUI-ADAPTATION-001 C1)."""

from __future__ import annotations

from typing import Any

from PySide6.QtGui import QColor
from PySide6.QtWidgets import QApplication, QDialog, QToolButton

from cfa4_qt.interaction import color as color_module
from cfa4_qt.interaction.color import ColorPickerDialog, from_hex, get_color, to_hex


def app() -> QApplication:
    existing = QApplication.instance()
    return existing if isinstance(existing, QApplication) else QApplication([])


def test_hex_round_trip_and_bad_text() -> None:
    assert to_hex(QColor(1, 2, 3, 4), True) == "#01020304"
    parsed = from_hex("01020304")
    assert parsed is not None and to_hex(parsed, True) == "#01020304"
    for bad in ("", "#12", "#12345", "zzzzzz", "#1234567", "#123456789"):
        assert from_hex(bad) is None


def test_fields_disc_and_clipboard() -> None:
    qt = app()
    dialog = ColorPickerDialog(QColor(18, 52, 86, 120), None, "t", alpha=True)
    seen: list[str] = []
    dialog.previewed.connect(lambda c: seen.append(to_hex(c, True)))
    assert to_hex(dialog.color(), True) == "#12345678" and not seen
    dialog.fields["R"].setValue(200)
    assert to_hex(dialog.color(), True) == "#c8345678"
    dialog.hex.setText("#808080")  # six digits keep the alpha
    dialog.hex.editingFinished.emit()
    assert to_hex(dialog.color(), True) == "#80808078"
    dialog.disc.picked.emit(0.0, 1.0)
    assert to_hex(dialog.color(), False) == "#800000"
    dialog.copy()
    assert qt.clipboard().text() == "#80000078"
    qt.clipboard().setText("00ff00ff")
    dialog.paste()
    assert to_hex(dialog.color(), True) == "#00ff00ff"
    assert seen[-1] == "#00ff00ff"


def test_no_alpha_where_it_is_not_allowed() -> None:
    app()
    dialog = ColorPickerDialog(QColor(1, 2, 3, 4), None, "t", alpha=False)
    assert dialog.color().alpha() == 255 and "A" not in dialog.fields


def test_recent_chips() -> None:
    app()
    dialog = ColorPickerDialog(QColor(), None, "t", alpha=False, recent=["#ff0000ff", "bad"])
    chips = dialog.findChildren(QToolButton)
    assert len(chips) == 1
    chips[0].click()
    assert to_hex(dialog.color(), False) == "#ff0000"


def test_cancel_after_a_preview_calls_back(monkeypatch: Any) -> None:
    app()
    cancelled: list[bool] = []

    def cancel_after_change(dialog: ColorPickerDialog) -> int:
        dialog.fields["G"].setValue(9)
        return QDialog.DialogCode.Rejected

    monkeypatch.setattr(color_module.ColorPickerDialog, "exec", cancel_after_change)
    result = get_color(QColor(0, 0, 0), None, "t", on_preview=lambda _c: None, on_cancel=lambda: cancelled.append(True))
    assert not result.isValid() and cancelled == [True]
