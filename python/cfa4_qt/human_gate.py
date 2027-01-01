"""The input lock of a person's decision (ADR 0017, CFA4-DEV-PLANNOTATOR-001 chapter 15.6).

While a decision dialog is open the control channel refuses every input-simulating call, so an agent
cannot click, type or move the pointer under the person. The read-only ``ui.inspect``, ``ui.elements`` and
``ui.screenshot`` stay open: the agent sees that the decision waits for a human. The lock lives on the GUI
process's Qt thread, is released in ``finally`` (also on an exception) and expires by itself after the
challenge's 60 seconds."""

from __future__ import annotations

import time
from collections.abc import Callable, Iterator
from contextlib import contextmanager

LOCK_SECONDS = 60.0

# The control methods that simulate input; everything else (inspect, elements, screenshot, …) stays allowed.
INPUT_METHODS = frozenset({"ui.click", "ui.move", "ui.drag", "ui.scroll", "ui.key", "ui.type", "ui.focus", "ui.set"})

_Clock = Callable[[], float]
_locks: dict[int, float] = {}
_next_id = 0


def _now() -> float:
    return time.monotonic()


def input_locked(clock: _Clock = _now) -> bool:
    """True while at least one decision lock is held and not expired."""
    now = clock()
    for token in [t for t, expires in _locks.items() if expires <= now]:
        _locks.pop(token, None)  # an expired lock releases itself
    return bool(_locks)


@contextmanager
def decision_lock(seconds: float = LOCK_SECONDS, clock: _Clock = _now) -> Iterator[None]:
    """Hold the input lock for the person's decision gesture, until the dialog closes."""
    global _next_id
    _next_id += 1
    token = _next_id
    _locks[token] = clock() + max(0.0, seconds)
    try:
        yield
    finally:
        _locks.pop(token, None)
