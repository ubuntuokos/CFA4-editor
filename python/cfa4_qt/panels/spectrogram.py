"""Spectrogram: a read-only STFT view of the active sequence mix (ADR 0023).

The engine command ``audio.spectrogram`` runs the ``cfa4-audio-dsp`` FFT; this panel only draws
the returned magnitudes. It does not query audio devices (PipeWire guard stays in
``audio_backend``) and never changes the project.

Automation ids: ``spectrogram.refresh``, ``spectrogram.view``, ``spectrogram.status``.
"""

from __future__ import annotations

import math
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtGui import QColor, QPainter, QPaintEvent
from PySide6.QtWidgets import QHBoxLayout, QLabel, QPushButton, QSizePolicy, QVBoxLayout, QWidget

from ..design import content_panels as CP
from ..design import scale
from ..i18n import tr
from ..timecode import TICKS_PER_SECOND

MAX_FRAMES = 128
MAX_BINS = 1025


def _frames(value: Any) -> list[list[float]]:
    if not isinstance(value, list):
        return []
    out: list[list[float]] = []
    for row in value[:MAX_FRAMES]:
        if not isinstance(row, list):
            continue
        bins: list[float] = []
        for x in row[:MAX_BINS]:
            try:
                v = float(x)
            except (TypeError, ValueError):
                v = -120.0
            bins.append(v if math.isfinite(v) else -120.0)
        if bins:
            out.append(bins)
    return out


class SpectrogramView(QWidget):
    """Heat map: time left to right, frequency bottom to top."""

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("spectrogram.view")
        self.setMinimumSize(scale.px(160), scale.px(80))
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Expanding)
        self.frames: list[list[float]] = []

    def set_frames(self, frames: list[list[float]]) -> None:
        self.frames = frames
        self.update()

    def paintEvent(self, _event: QPaintEvent) -> None:  # noqa: N802 - Qt API
        painter = QPainter(self)
        painter.fillRect(self.rect(), QColor(*CP.SPECTROGRAM_BG))
        if not self.frames:
            painter.setPen(QColor(*CP.SPECTROGRAM_TEXT))
            painter.drawText(self.rect(), int(Qt.AlignmentFlag.AlignCenter), tr("No audio to show"))
            return
        cols = len(self.frames)
        rows = max(len(f) for f in self.frames)
        w = max(1, self.width())
        h = max(1, self.height())
        lo, hi = -90.0, 0.0
        for x, frame in enumerate(self.frames):
            x0 = int(x * w / cols)
            x1 = int((x + 1) * w / cols)
            for y, db in enumerate(frame):
                t = 0.0 if hi <= lo else max(0.0, min(1.0, (db - lo) / (hi - lo)))
                colour = QColor(int(20 + 200 * t), int(30 + 80 * t), int(80 + 40 * (1.0 - t)))
                y1 = h - int(y * h / rows)
                y0 = h - int((y + 1) * h / rows)
                painter.fillRect(x0, y0, max(1, x1 - x0), max(1, y1 - y0), colour)


class SpectrogramPanel(QWidget):
    """Window ▸ Spectrogram."""

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.Spectrogram")
        self.engine = engine
        root = QVBoxLayout(self)
        root.setContentsMargins(scale.px(6), scale.px(6), scale.px(6), scale.px(6))
        bar = QHBoxLayout()
        self.refresh_button = QPushButton(tr("Refresh"), self)
        self.refresh_button.setObjectName("spectrogram.refresh")
        self.refresh_button.clicked.connect(self.refresh)
        bar.addWidget(self.refresh_button)
        self.status = QLabel(tr("Sequence mix"), self)
        self.status.setObjectName("spectrogram.status")
        bar.addWidget(self.status, 1)
        root.addLayout(bar)
        self.view = SpectrogramView(self)
        root.addWidget(self.view, 1)

    def refresh(self) -> None:
        if self.engine is None or not getattr(self.engine, "running", False):
            self.status.setText(tr("No audio to show"))
            self.view.set_frames([])
            return

        def done(result: Any, _blob: bytes | None) -> None:
            data = result if isinstance(result, dict) else {}
            frames = _frames(data.get("frames"))
            self.view.set_frames(frames)
            rate = data.get("sampleRate")
            n = data.get("frameCount")
            self.status.setText(tr("Sequence mix") + (f" · {rate} Hz · {n}" if rate and n else ""))

        def failed(message: str) -> None:
            self.status.setText(message)
            self.view.set_frames([])

        self.engine.execute("audio.spectrogram", {"duration": TICKS_PER_SECOND}, on_reply=done, on_error=failed)
