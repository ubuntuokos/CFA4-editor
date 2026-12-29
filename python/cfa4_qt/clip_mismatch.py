"""Settings ▸ Timeline ▸ Show Clip Mismatch Warning dialog: the first clip put in an empty sequence
whose frame size, frame rate or pixel aspect ratio differ asks whether the sequence takes the clip's
settings. The answer is the edit's ``matchSequence``; Escape puts nothing in."""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtWidgets import QDialog, QDialogButtonBox, QLabel, QPushButton, QVBoxLayout, QWidget

from .i18n import fmt, tr

#: the edits that can put the first clip in a sequence
CLIP_EDITS = frozenset({"timeline.place", "source.insert", "source.overwrite"})


def sequence_is_empty(sequence: dict[str, Any] | None) -> bool:
    """Whether the active sequence holds no clip (the engine decides whether it then mismatches)."""
    if sequence is None:
        return False
    tracks = [*(sequence.get("video") or []), *(sequence.get("audio") or [])]
    return not any(t.get("items") or t.get("clips") for t in tracks if isinstance(t, dict))


def edit_item(params: dict[str, Any]) -> int | None:
    """The clip ``timeline.place`` puts first; Insert / Overwrite take the Source monitor's."""
    item = params.get("item")
    if item is None and (items := params.get("items")):
        item = items[0]
    return item if isinstance(item, int) else None


class ClipMismatchDialog(QDialog):
    """``answer(True)`` changes the sequence settings, ``answer(False)`` keeps them; closing the
    dialog answers nothing."""

    def __init__(self, parent: QWidget, clip: str, sequence: str, answer: Callable[[bool], None]) -> None:
        super().__init__(parent)
        self.setObjectName("dialog.clipMismatch")
        self.setWindowTitle(tr("Clip Mismatch Warning"))
        self.setAttribute(Qt.WidgetAttribute.WA_DeleteOnClose)
        layout = QVBoxLayout(self)
        for text in (
            tr("This clip does not match the sequence settings."),
            fmt("Clip settings: {settings}", settings=clip),
            fmt("Sequence settings: {settings}", settings=sequence),
            tr("Change the sequence to match the clip's settings?"),
        ):
            label = QLabel(text, self)
            label.setTextFormat(Qt.TextFormat.PlainText)
            layout.addWidget(label)
        buttons = QDialogButtonBox(self)
        for name, text, role, change in (
            ("clipMismatch.change", tr("Change Sequence Settings"), QDialogButtonBox.ButtonRole.AcceptRole, True),
            ("clipMismatch.keep", tr("Keep Existing Settings"), QDialogButtonBox.ButtonRole.ActionRole, False),
        ):
            button = QPushButton(text, self)
            button.setObjectName(name)
            button.clicked.connect(lambda _checked=False, c=change: self._answer(c, answer))
            buttons.addButton(button, role)
        layout.addWidget(buttons)

    def _answer(self, change: bool, answer: Callable[[bool], None]) -> None:
        self.accept()
        answer(change)
