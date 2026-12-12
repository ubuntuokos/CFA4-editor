"""G19: what Transcribe does with the engine's speech-model record (no Qt needed)."""

from __future__ import annotations

import pytest
from cfa4_qt.speech_models import describe, plan_transcribe

BASE = {"id": "whisper-base", "name": "Whisper base", "size": 147_000_000, "license": "MIT", "installed": False}
TINY = {"id": "whisper-tiny", "name": "Whisper tiny", "size": 75_000_000, "license": "MIT", "installed": False}


def record(*models: dict[str, object], available: bool = True) -> dict[str, object]:
    return {"available": available, "default": "whisper-base", "models": list(models)}


def test_without_speech_to_text_the_engine_explains() -> None:
    assert plan_transcribe(record(BASE, available=False)) == ("run", None)


@pytest.mark.parametrize("bad", [None, [], "x", {"available": True}, {"available": True, "models": [1, {"no": "id"}]}])
def test_a_hostile_record_never_raises(bad: object) -> None:
    assert plan_transcribe(bad)[0] == "run"


def test_no_installed_model_asks_for_the_default() -> None:
    assert plan_transcribe(record(TINY, BASE)) == ("download", BASE)


def test_an_installed_model_runs_at_once_preferring_the_default() -> None:
    assert plan_transcribe(record({**TINY, "installed": True}, BASE)) == ("run", {**TINY, "installed": True})
    both = record({**TINY, "installed": True}, {**BASE, "installed": True})
    assert plan_transcribe(both) == ("run", {**BASE, "installed": True})


def test_the_licence_line_shows_size_and_licence() -> None:
    text = describe(BASE)
    assert "147.0" in text and "MIT" in text
    assert "?" in describe({"size": True, "license": ""})
