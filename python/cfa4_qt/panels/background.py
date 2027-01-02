"""Clip ▸ Background ▸ Blur Background… / Replace Background…: the dialog of the two
``ai.matting.background.*`` commands (matting plan 1.1, BG-1). The foreground matte is the alpha or
luminance of another video track; the background outside it is blurred or shows a replacement
track. OK runs the command on the selected clips (one undo step per clip). The commands need no
model, so there is nothing to download here.

Automation ids: the dialog ``background``, ``background.matteLayer`` (video track 1 … 8),
``background.source`` (Alpha / Luminance), ``background.max`` (blur, pixels), ``background.feather``
(pixels), ``background.stretch``, ``background.invert``, ``background.replacement`` (video track
1 … 8, Replace only), ``background.error``, ``background.ok``, ``background.cancel``.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtWidgets import (
    QCheckBox,
    QComboBox,
    QDialog,
    QDoubleSpinBox,
    QFormLayout,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QSpinBox,
    QVBoxLayout,
    QWidget,
)

from ..design import content_panels as CP
from ..design import scale
from ..engine import EngineClient
from ..i18n import tr

BLUR = "ai.matting.background.blur"
REPLACE = "ai.matting.background.replace"
COMMANDS = (BLUR, REPLACE)
SOURCES = ("alpha", "luminance")
TRACKS = 8


class BackgroundDialog(QDialog):
    def __init__(self, parent: QWidget, engine: EngineClient, command: str, done: Callable[[str], None]) -> None:
        super().__init__(parent)
        if command not in COMMANDS:
            raise ValueError(f"not a background command: {command}")
        self.command = command
        self.engine = engine
        self.done_message = done
        self.replace = command == REPLACE
        self.setObjectName("background")
        self.setWindowTitle(tr("Replace Background…" if self.replace else "Blur Background…").rstrip("…"))
        lay = QVBoxLayout(self)
        form = QFormLayout()
        self.matte_layer = self._track("background.matteLayer", 1)
        form.addRow(tr("Matte Layer") + ":", self.matte_layer)
        self.source = QComboBox(self)
        self.source.setObjectName("background.source")
        self.source.addItems([tr("Alpha"), tr("Luminance")])
        form.addRow(tr("Matte From") + ":", self.source)
        self.replacement = self._track("background.replacement", 2)
        if self.replace:
            form.addRow(tr("Replacement Layer") + ":", self.replacement)
        else:
            self.replacement.hide()
        self.max_blur = self._pixels("background.max", 30.0)
        if not self.replace:
            form.addRow(tr("Maximum Blur") + ":", self.max_blur)
        else:
            self.max_blur.hide()
        self.feather = self._pixels("background.feather", 4.0)
        form.addRow(tr("Matte Feather") + ":", self.feather)
        self.stretch = QCheckBox(tr("Stretch Matte to Fit"), self)
        self.stretch.setObjectName("background.stretch")
        self.stretch.setChecked(True)
        form.addRow("", self.stretch)
        self.invert = QCheckBox(tr("Invert Matte"), self)
        self.invert.setObjectName("background.invert")
        form.addRow("", self.invert)
        lay.addLayout(form)
        self.error = QLabel("", self)
        self.error.setObjectName("background.error")
        self.error.setStyleSheet(f"color: {CP.ERROR_SALMON};")
        self.error.setWordWrap(True)
        self.error.hide()
        lay.addWidget(self.error)
        row = QHBoxLayout()
        row.addStretch(1)
        cancel = QPushButton(tr("Cancel"), self)
        cancel.setObjectName("background.cancel")
        cancel.clicked.connect(self.reject)
        row.addWidget(cancel)
        ok = QPushButton(tr("OK"), self)
        ok.setObjectName("background.ok")
        ok.setDefault(True)
        ok.clicked.connect(self.apply)
        row.addWidget(ok)
        lay.addLayout(row)
        self.setMinimumWidth(scale.px(340))

    def _track(self, name: str, value: int) -> QSpinBox:
        s = QSpinBox(self)
        s.setObjectName(name)
        s.setRange(1, TRACKS)
        s.setPrefix(tr("Video") + " ")
        s.setValue(value)
        return s

    def _pixels(self, name: str, value: float) -> QDoubleSpinBox:
        s = QDoubleSpinBox(self)
        s.setObjectName(name)
        s.setRange(0.0, 500.0)
        s.setDecimals(1)
        s.setSuffix(" px")
        s.setValue(value)
        return s

    def values(self) -> dict[str, Any]:
        p: dict[str, Any] = {
            "matteLayer": self.matte_layer.value(),
            "source": SOURCES[max(0, min(len(SOURCES) - 1, self.source.currentIndex()))],
            "feather": self.feather.value(),
            "stretch": self.stretch.isChecked(),
            "invert": self.invert.isChecked(),
        }
        if self.replace:
            p["replacement"] = self.replacement.value()
        else:
            p["max"] = self.max_blur.value()
        return p

    def apply(self) -> None:
        def done(result: Any, _b: bytes | None) -> None:
            applied = result.get("applied") if isinstance(result, dict) else None
            n = len(applied) if isinstance(applied, list) else 0
            self.done_message(tr("Replace Background…" if self.replace else "Blur Background…").rstrip("…") + f" ({n})")
            self.accept()

        def failed(message: str) -> None:
            self.error.setText(message)
            self.error.show()

        self.engine.execute(self.command, self.values(), on_reply=done, on_error=failed)
