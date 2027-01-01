"""The Reconstruction panel: what it asks the engine and how it shows the answers."""

from __future__ import annotations

from typing import Any

import pytest
from PySide6.QtWidgets import QApplication

from cfa4_qt.panels.reconstruction import ReconstructionPanel


class Engine:
    running = True

    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.answers: dict[str, Any] = {}

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.calls.append((command, params or {}))
        answer = self.answers.get(command)
        if isinstance(answer, str):
            on_error(answer)
        elif answer is not None and on_reply is not None:
            on_reply(answer, None)
        return 0


@pytest.fixture
def panel() -> Any:
    app = QApplication.instance() or QApplication([])
    engine = Engine()
    widget = ReconstructionPanel(engine)  # type: ignore[arg-type]
    widget.pick_folder = lambda _title: "/data/set"
    yield widget, engine
    widget.close()
    app.processEvents()


def test_a_run_is_not_offered(panel: tuple[ReconstructionPanel, Engine]) -> None:
    widget, _ = panel
    assert not widget.start_button.isEnabled()
    assert widget.reason.text()


def test_a_dataset_check_is_shown(panel: tuple[ReconstructionPanel, Engine]) -> None:
    widget, engine = panel
    engine.answers["recon.estimate"] = {"dataset": "/data/set", "images": 12, "cameras": 1, "points": 300, "imageBytes": 2048}
    widget.check()
    assert engine.calls[-1] == ("recon.estimate", {"dataset": "/data/set"})
    assert "12 images, 1 cameras, 300 points" in widget.dataset.text()
    assert "not measured" in widget.dataset.text()
    engine.answers["recon.estimate"] = "no COLMAP dataset here"
    widget.check()
    assert widget.dataset.text() == "no COLMAP dataset here"


def test_results_are_listed_and_imports_reload_them(panel: tuple[ReconstructionPanel, Engine]) -> None:
    widget, engine = panel
    row = {"engine": "Brush", "engineVersion": "0.3.0", "splats": 3, "dir": "/r", "unit": "unscaled", "filesPresent": False, "limitations": ["note"]}
    engine.answers["recon.list"] = {"reconstructions": [row]}
    engine.answers["recon.import"] = {"id": "x"}
    widget.show()
    widget.pick_folder = lambda _title: "/r"
    widget.import_result()
    assert ("recon.import", {"dir": "/r"}) in engine.calls
    assert widget.results.topLevelItemCount() == 1
    top = widget.results.topLevelItem(0)
    assert top is not None
    assert "Brush 0.3.0" in top.text(0) and "Files are missing" in top.text(0)
    assert top.childCount() == 3
    assert not widget.no_results.isVisible()


def test_a_cancelled_folder_choice_asks_nothing(panel: tuple[ReconstructionPanel, Engine]) -> None:
    widget, engine = panel
    widget.pick_folder = lambda _title: ""
    widget.check()
    widget.import_result()
    assert engine.calls == []
