"""The Inference Runtime page shows the report of the last model job (MR-25.5)."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("PySide6")

from PySide6.QtWidgets import QApplication, QLabel, QPushButton, QWidget  # noqa: E402

from cfa4_qt.ai_runtime_errors import NOT_RUNNING, OLD_SERVICE  # noqa: E402
from cfa4_qt.panels.settings_runtime import job_text, runtime_page  # noqa: E402

REPLY = {
    "phase": "succeeded",
    "report": {"backend": "tract", "model_id": "relu", "device_used": "cpu:0", "compatibility": "Experimental", "inference_ms": 3},
    "error": None,
}


class FakeEngine:
    def __init__(self, job: Any) -> None:
        self.job = job

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        if command != "aiRuntime.jobStatus":
            on_reply({})
        elif isinstance(self.job, str):
            on_error(self.job)
        else:
            on_reply(self.job)


def shown(job: Any) -> str:
    app = QApplication.instance() or QApplication([])
    parent = QWidget()

    def label(owner: QWidget, text: str, name: str = "", **_: Any) -> QLabel:
        widget = QLabel(text, owner)
        widget.setObjectName(name)
        return widget

    page = runtime_page(parent, label, FakeEngine(job))
    button = page.findChild(QPushButton, "settings.runtime.job.refresh")
    report = page.findChild(QLabel, "settings.runtime.job")
    assert button is not None and report is not None
    button.click()
    app.processEvents()
    return report.text()


def test_the_report_of_the_last_job_is_shown() -> None:
    text = shown(REPLY)
    for part in ("Done", "relu", "cpu:0 (tract)", "Experimental", "3 ms"):
        assert part in text, text


def test_no_job_a_stopped_service_and_an_old_service_are_said_plainly() -> None:
    assert shown({"phase": "none"}) == "No job has run yet."
    assert shown("AI_RUNTIME_NOT_RUNNING: no") == NOT_RUNNING
    assert shown("AI_RUNTIME_NOT_FOUND: no such route") == OLD_SERVICE


def test_a_hostile_reply_does_not_break_the_page() -> None:
    assert job_text(None) == "No job has run yet."
    assert "Failed" in job_text({"phase": "failed", "report": [1], "error": "x" * 10_000})
