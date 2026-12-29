"""The human gate lock (ADR 0017 §4, R5.12).

A window where a person makes a ``human_only`` decision sets the ``HUMAN_GATE_PROPERTY`` property.
While such a window is visible, the control channel refuses every method that simulates input: a
click at a coordinate or a key would otherwise reach the window even without an automation id, and
Qt cannot tell it from the user's own. Reading (``ui.inspect``, ``ui.screenshot``) stays allowed.
"""

from __future__ import annotations

from PySide6.QtWidgets import QApplication

HUMAN_GATE_PROPERTY = "cfa4HumanGate"
INPUT_METHODS = frozenset(
    {"ui.click", "ui.move", "ui.drag", "ui.scroll", "ui.key", "ui.type", "ui.focus", "ui.set"}
)


def human_gate_open() -> bool:
    """Whether a window waiting for a person's decision is visible."""
    return any(w.isVisible() and w.property(HUMAN_GATE_PROPERTY) is True for w in QApplication.topLevelWidgets())
