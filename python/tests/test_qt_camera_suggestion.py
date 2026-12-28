"""Interpret Footage offers the camera's recording metadata (CFA4-PROFESSIONAL-COLOR-SUITE-001 C3):
shown only when every selected item says the same, picked by its button, applied by OK."""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.dialogs import InterpretFootageDialog  # noqa: E402

SLOG = {"suggestion": {"colorSpace": "slog3-sgamut3cine", "label": "Sony S-Log3 / S-Gamut3.Cine",
                       "source": "Sony NonRealTimeMeta"}}


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def dialog(items: list[int], sent: list[Any]) -> InterpretFootageDialog:
    d = InterpretFootageDialog(None, None, items, lambda cid, params: sent.append((cid, params)))  # type: ignore[arg-type]
    d._spaces({"colorSpaces": [{"id": "slog3-sgamut3cine", "label": "Sony S-Log3 / S-Gamut3.Cine"}]})
    return d


def test_the_suggestion_is_not_applied_until_picked(app: Any) -> None:
    sent: list[Any] = []
    d = dialog([7], sent)
    assert d.suggestion.isHidden() and d.use_suggestion.isHidden()
    d._suggestion(SLOG)
    assert not d.suggestion.isHidden() and "S-Log3" in d.suggestion.text()
    assert d.chosen() == "auto"
    d.accept()
    assert sent[-1] == ("clip.interpretFootage", {"colorSpace": "auto", "items": [7]})
    d = dialog([7], sent)
    d._suggestion(SLOG)
    d.use_suggestion.click()
    d.accept()
    assert sent[-1] == ("clip.interpretFootage", {"colorSpace": "slog3-sgamut3cine", "items": [7]})


@pytest.mark.parametrize("second", [{"suggestion": None}, None, "x", {"suggestion": {"colorSpace": 3}},
                                    {"suggestion": {"colorSpace": "rec2100-hlg", "source": "x"}}])
def test_no_suggestion_unless_every_item_agrees(app: Any, second: Any) -> None:
    for replies in ([SLOG, second], [second, SLOG]):
        d = dialog([7, 8], [])
        for reply in replies:
            d._suggestion(reply)
        assert d.suggestion.isHidden() and d.use_suggestion.isHidden()
