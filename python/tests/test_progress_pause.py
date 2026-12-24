"""Progress panel: the pause/resume button of a job row sends ``render.pause`` / ``render.resume``."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("PySide6")

from PySide6.QtWidgets import QApplication  # noqa: E402

from cfa4_qt.panels.readouts import JobRow, ProgressPanel  # noqa: E402


@pytest.fixture(scope="module")
def qapp() -> QApplication:
    app = QApplication.instance()
    return app if isinstance(app, QApplication) else QApplication([])


def _job(**changes: Any) -> dict[str, Any]:
    job: dict[str, Any] = {"id": 7, "label": "Export a.mov", "progress": 0.5, "done": 5, "total": 10, "finished": False}
    job.update(changes)
    return job


def test_a_job_that_cannot_hold_has_no_pause_button(qapp: QApplication) -> None:
    row = JobRow()
    row.set_job(_job())
    assert row.hold.isHidden()


def test_a_running_pausable_job_offers_pause_and_a_paused_one_resume(qapp: QApplication) -> None:
    row = JobRow()
    row.set_job(_job(pausable=True, paused=False))
    assert not row.hold.isHidden() and row.hold.objectName() == "progress.pause.7"
    row.set_job(_job(pausable=True, paused=True))
    assert row.hold.objectName() == "progress.resume.7"
    assert "Paused" in row.status() or "Szünet" in row.status()
    row.set_job(_job(pausable=True, paused=False, finished=True))
    assert row.hold.isHidden()


def test_the_buttons_send_the_render_commands(qapp: QApplication) -> None:
    panel = ProgressPanel()
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda cmd, params: sent.append((cmd, params)))
    panel.set_jobs([_job(pausable=True, paused=False)])
    panel.rows[0].hold.click()
    panel.set_jobs([_job(pausable=True, paused=True)])
    panel.rows[0].hold.click()
    assert sent == [("render.pause", {"job": 7}), ("render.resume", {"job": 7})]
