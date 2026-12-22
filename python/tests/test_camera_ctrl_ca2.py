"""CA2 acceptance: CAM-CTRL panel, script sandbox, i18n keys."""

from __future__ import annotations

import os
from pathlib import Path
from typing import Any

import pytest

from cfa4_qt.camera_ctrl_script import SCRIPT_ALLOWLIST, ScriptError, run_script
from cfa4_qt.i18n import LANGUAGES, Translator

ROOT = Path(__file__).resolve().parents[2]
PANEL_STRINGS = (
    "Follow objects in the picture, run a script, and fire control commands.",
    "Clip or camera",
    "Add box",
    "Start tracking",
    "Stop tracking",
    "Clear tracks",
    "Load script…",
    "Run script",
    "Stop script",
    "Set binding",
    "Event",
    "Command",
    "Load a Python script",
    "Tracking started",
    "Tracking stopped",
    "Script failed",
    "Script stopped",
    "The box is empty or not a number.",
    "Lost",
    "Drift",
    "Confidence",
)


def _engine_ok(command: str, params: dict[str, Any]) -> dict[str, Any]:
    return {"command": command, "params": params}


def test_sandbox_runs_an_allowed_command() -> None:
    log = run_script("print(command('camera.ctrl.track.list', {}))", _engine_ok)
    assert log and "camera.ctrl.track.list" in log[0]


def test_sandbox_syntax_error_is_a_message() -> None:
    with pytest.raises(ScriptError, match="syntax error"):
        run_script("def (", _engine_ok)


def test_sandbox_forbidden_command_is_rejected() -> None:
    with pytest.raises(ScriptError, match="not allowed"):
        run_script("command('file.save', {})", _engine_ok)


def test_sandbox_file_write_attempt_is_rejected() -> None:
    with pytest.raises(ScriptError):
        run_script("open('x.txt', 'w')", _engine_ok)
    with pytest.raises(ScriptError):
        run_script("import os\nos.remove('x')", _engine_ok)


def test_sandbox_infinite_loop_hits_the_step_budget() -> None:
    with pytest.raises(ScriptError, match="step budget"):
        run_script("while True:\n    pass\n", _engine_ok, step_budget=200)


def test_allowlist_does_not_include_file_or_prefs() -> None:
    assert "file.save" not in SCRIPT_ALLOWLIST
    assert "prefs.set" not in SCRIPT_ALLOWLIST


def test_hungarian_catalog_has_the_ca2_strings() -> None:
    hu = Translator("hu")
    missing = [s for s in PANEL_STRINGS if not hu.has(s)]
    assert not missing, missing


@pytest.mark.parametrize("code", sorted(set(LANGUAGES) - {"en", "en-gb", "en-au"}))
def test_finished_catalogs_have_the_ca2_strings(code: str) -> None:
    tr = Translator(code)
    missing = [s for s in PANEL_STRINGS if not tr.has(s)]
    assert not missing, (code, missing)


def test_panel_source_has_ca2_controls() -> None:
    src = (ROOT / "python" / "cfa4_qt" / "panels" / "camera_ctrl_panel.py").read_text(encoding="utf-8")
    for needle in (
        "camera.ctrl.track.start",
        "camera.ctrl.script.run",
        "camera.ctrl.script.load",
        "camera.ctrl.binding.set",
        "run_script",
    ):
        assert needle in src


def test_qt_panel_runs_offscreen() -> None:
    pytest.importorskip("PySide6")
    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    from PySide6 import QtWidgets

    from cfa4_qt.panels.camera_ctrl_panel import CameraCtrlPanel

    app = QtWidgets.QApplication.instance() or QtWidgets.QApplication([])
    _ = app

    class FakeEngine:
        def execute(
            self,
            command: str,
            params: dict[str, Any] | None = None,
            on_reply: Any = None,
            on_error: Any = None,
        ) -> int:
            reply: dict[str, Any] = {"tracks": [], "boxes": [], "source": "", "log": []}
            if on_reply is not None:
                on_reply(reply, None)
            return 1

    class FakeWin:
        engine = FakeEngine()

    panel = CameraCtrlPanel(FakeWin())
    assert panel.objectName() == "dialog.camera.ctrl"
    assert panel.start_button.objectName() == "camera.ctrl.track.start"
    assert panel.script.isReadOnly() is False
    panel.close()
