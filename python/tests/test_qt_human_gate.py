"""The human gate lock (ADR 0017 §4): no simulated input while a licence waits for a person."""

from __future__ import annotations

import os
from collections.abc import Iterator
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.control import ControlError, ControlServer  # noqa: E402
from cfa4_qt.human_gate import INPUT_METHODS, human_gate_open  # noqa: E402
from cfa4_qt.quick_clip.face_model_dialog import FaceModelDialog  # noqa: E402

MODEL = {"id": "yunet", "license": "BSD-3-Clause", "size": 323_000, "source": "libfacedetection.train"}


@pytest.fixture(scope="module")
def app() -> Iterator[Any]:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def test_an_open_licence_dialog_refuses_simulated_input(app: Any) -> None:
    win: Any = QtWidgets.QMainWindow()
    win.resize(800, 600)
    win.show()
    server = ControlServer(win)
    replies: list[tuple[bool, Any]] = []

    def call(method: str, params: dict[str, Any]) -> None:
        server.dispatch(method, params, lambda ok, value: replies.append((ok, value)))

    dialog = FaceModelDialog(object(), MODEL, lambda _id: None, win)
    assert not human_gate_open(), "a dialog that is not shown locks nothing"
    call("ui.move", {"x": 5, "y": 5})
    assert replies == [(True, {})]
    dialog.open()
    assert human_gate_open()
    for method in sorted(INPUT_METHODS):
        with pytest.raises(ControlError, match="HUMAN_GATE_OPEN"):
            call(method, {"x": 5, "y": 5, "key": "Space", "text": " "})
    assert not dialog.accept_licence.isChecked()
    call("ui.elements", {"prefix": ""})
    ids = [e["id"] for e in replies[-1][1]]
    assert not [i for i in ids if "Model" in i or "icence" in i], ids
    dialog.reject()
    assert not human_gate_open()
    call("ui.move", {"x": 5, "y": 5})
    assert replies[-1] == (True, {})
    win.close()


def test_without_the_gesture_path_nothing_is_downloaded(app: Any) -> None:
    dialog = FaceModelDialog(object(), MODEL, lambda _id: pytest.fail("not downloaded"))
    dialog.accept_licence.setChecked(True)
    dialog.run_download()
    assert dialog.status.text().startswith("HUMAN_ONLY_REFUSED")
