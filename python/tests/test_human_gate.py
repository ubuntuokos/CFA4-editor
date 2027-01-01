"""The decision input lock (ADR 0017): held during a decision, released in ``finally``, expires on its own."""

from __future__ import annotations

import os

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from cfa4_qt import human_gate
from cfa4_qt.human_gate import INPUT_METHODS, decision_lock, input_locked


def test_lock_is_held_inside_and_released_after() -> None:
    assert not input_locked()
    with decision_lock():
        assert input_locked()
    assert not input_locked()


def test_lock_is_released_after_an_exception() -> None:
    with pytest.raises(RuntimeError), decision_lock():
        raise RuntimeError("dialog failed")
    assert not input_locked()


def test_lock_expires_by_itself() -> None:
    now = [100.0]
    with decision_lock(seconds=60.0, clock=lambda: now[0]):
        assert input_locked(lambda: now[0])
        now[0] = 161.0
        assert not input_locked(lambda: now[0])
    assert not input_locked()


def test_nested_locks_count() -> None:
    with decision_lock():
        with decision_lock():
            assert input_locked()
        assert input_locked()
    assert not input_locked()


def test_input_methods_are_exactly_the_eight_simulating_calls() -> None:
    assert INPUT_METHODS == {"ui.click", "ui.move", "ui.drag", "ui.scroll", "ui.key", "ui.type", "ui.focus", "ui.set"}
    assert not {"ui.inspect", "ui.elements", "ui.screenshot"} & INPUT_METHODS
    assert human_gate.LOCK_SECONDS == 60.0


def test_control_channel_refuses_input_while_locked_but_not_reading() -> None:
    from types import SimpleNamespace

    pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)
    from cfa4_qt.control import ControlError, ControlServer

    server = SimpleNamespace(window=SimpleNamespace(), inspect=lambda: {"ok": True})
    replies: list[object] = []
    with decision_lock():
        for method in sorted(INPUT_METHODS):
            with pytest.raises(ControlError, match="HUMAN_ONLY_REFUSED"):
                ControlServer.dispatch(server, method, {}, lambda ok, value: replies.append((ok, value)))  # type: ignore[arg-type]
        ControlServer.dispatch(server, "ui.inspect", {}, lambda ok, value: replies.append((ok, value)))  # type: ignore[arg-type]
    assert replies == [(True, {"ok": True})]
