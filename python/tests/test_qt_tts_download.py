"""M1: natural-voice download needs licence acceptance and the GUI human_only path."""

from __future__ import annotations

import os
from collections.abc import Iterator
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.panels.tts import TextToSpeechPanel  # noqa: E402


class FakeEngine:
    running = True

    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any], str]] = []

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.calls.append((command, params or {}, "execute"))
        if on_error:
            on_error("HUMAN_ONLY_REFUSED")
        return 1

    def execute_human(
        self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None
    ) -> int:
        self.calls.append((command, params or {}, "human"))
        if on_reply:
            on_reply({"job": None, "installed": True}, None)
        return 1


@pytest.fixture(scope="module")
def app() -> Iterator[Any]:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def test_download_without_licence_does_not_call_the_engine(app: Any) -> None:
    engine = FakeEngine()
    panel = TextToSpeechPanel(engine)
    panel.confirm_download = True
    panel.accept_licence.setChecked(False)
    panel._download()
    assert engine.calls == []
    assert panel.download_error


def test_download_uses_human_path_with_licence(app: Any) -> None:
    engine = FakeEngine()
    panel = TextToSpeechPanel(engine)
    panel.confirm_download = True
    panel.accept_licence.setChecked(True)
    panel._download()
    downloads = [c for c in engine.calls if c[0] == "tts.downloadVoices"]
    assert downloads == [("tts.downloadVoices", {"licenseAccepted": True}, "human")]
    assert all(c[2] != "execute" or c[0] != "tts.downloadVoices" for c in engine.calls)
