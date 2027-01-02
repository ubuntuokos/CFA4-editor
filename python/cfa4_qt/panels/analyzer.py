"""Audio Analyzer: the stereo correlation meter and the real-time spectrum of what is playing.

Both are the engine's: every ``audio.render`` a monitor plays carries the phase correlation of the
first two channels every 1/100 s and a log-band spectrum 20 times a second (see ``Monitor``).
This panel only picks what is being heard by the playback clock and draws it; it never touches an
audio device. Automation ids: ``analyzer.correlation``, ``analyzer.spectrum``.
"""

from __future__ import annotations

import math
from typing import Any

from PySide6.QtCore import QElapsedTimer, QRectF, Qt, QTimer
from PySide6.QtGui import QColor, QPainter, QPaintEvent, QPen
from PySide6.QtWidgets import QSizePolicy, QVBoxLayout, QWidget

from .. import theme
from ..design import content, scale
from ..i18n import tr

FLOOR_DB = -90.0
RELEASE_DB_PER_S = 30.0
GRID_DB = (0, -20, -40, -60, -80)
GRID_HZ = ((100.0, "100"), (1000.0, "1k"), (10000.0, "10k"))


def _number(value: Any) -> float | None:
    if isinstance(value, (int, float)) and math.isfinite(value):
        return float(value)
    return None


def heard(blocks: Any, now: int) -> tuple[float | None, list[float], float, float] | None:
    """(correlation, band levels in dB, lowest Hz, highest Hz) at sample ``now``, or ``None``
    when no block covers it. ``blocks`` are ``Monitor.analyzer_blocks``."""
    found = None
    for start, block, correlation, spectrum in blocks:
        if start > now:
            continue
        if not correlation or now >= start + block * len(correlation):
            continue
        k = (now - start) // block
        frames = spectrum.get("frames") if isinstance(spectrum, dict) else None
        bands: list[float] = []
        for frame in frames if isinstance(frames, list) else []:
            if isinstance(frame, list) and len(frame) == 2 and isinstance(frame[1], list):
                bands = [FLOOR_DB if (v := _number(x)) is None else v for x in frame[1][:512]]
                if isinstance(frame[0], int) and frame[0] >= k:
                    break
        lo = _number(spectrum.get("minHz")) if isinstance(spectrum, dict) else None
        hi = _number(spectrum.get("maxHz")) if isinstance(spectrum, dict) else None
        found = (_number(correlation[k]), bands, lo or 20.0, hi or 20000.0)
    return found


class CorrelationBar(QWidget):
    """−1 (out of phase) … 0 … +1 (mono), with a marker at the current reading."""

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("analyzer.correlation")
        self.setToolTip(tr("Correlation"))
        self.setAccessibleName(tr("Correlation"))
        self.setFixedHeight(scale.px(34))
        self.value: float | None = None

    def set_value(self, value: float | None) -> None:
        if value != self.value:
            self.value = value
            self.setAccessibleDescription("—" if value is None else f"{value:+.2f}")
            self.update()

    def paintEvent(self, _e: QPaintEvent) -> None:  # noqa: N802 - Qt API
        p = QPainter(self)
        T = theme.current()
        w = float(self.width())
        bar = QRectF(0, 0, w, scale.px(14))
        p.fillRect(bar, T.c("meter_bg"))
        p.setPen(QPen(T.c("text_dim"), 1))
        p.drawLine(int(w / 2), 0, int(w / 2), int(bar.height()))
        if self.value is not None:
            x = (max(-1.0, min(1.0, self.value)) + 1.0) / 2.0 * (w - 4.0)
            p.fillRect(QRectF(x, 0, 4.0, bar.height()), QColor(content.METER_RED if self.value < 0 else content.METER_YELLOW))
        f = p.font()
        f.setPixelSize(scale.font_px(11))
        p.setFont(f)
        labels = QRectF(0, bar.height() + 2, w, self.height() - bar.height() - 2)
        p.drawText(labels, Qt.AlignmentFlag.AlignLeft, "-1")
        p.drawText(labels, Qt.AlignmentFlag.AlignHCenter, "0" if self.value is None else f"{self.value:+.2f}")
        p.drawText(labels, Qt.AlignmentFlag.AlignRight, "+1")
        p.end()


class SpectrumView(QWidget):
    """One bar per log-frequency band, 0 dBFS at the top."""

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("analyzer.spectrum")
        self.setToolTip(tr("Spectrum"))
        self.setAccessibleName(tr("Spectrum"))
        self.setMinimumSize(scale.px(160), scale.px(80))
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Expanding)
        self.levels: list[float] = []
        self.range_hz = (20.0, 20000.0)

    def advance(self, bands: list[float], dt: float) -> None:
        """Rise at once to ``bands``, fall slowly (``bands`` empty: fall only)."""
        if len(bands) > 0 and len(bands) != len(self.levels):
            self.levels = [FLOOR_DB] * len(bands)
        before = self.levels
        self.levels = [max(bands[i] if i < len(bands) else FLOOR_DB, v - RELEASE_DB_PER_S * dt, FLOOR_DB) for i, v in enumerate(before)]
        if self.levels != before:
            self.update()

    def paintEvent(self, _e: QPaintEvent) -> None:  # noqa: N802 - Qt API
        p = QPainter(self)
        T = theme.current()
        w, h = float(self.width()), float(self.height())
        p.fillRect(self.rect(), T.c("meter_bg"))
        n = len(self.levels)
        for i, db in enumerate(self.levels):
            height = h * min(1.0, max(0.0, (db - FLOOR_DB) / -FLOOR_DB))
            if height > 0:
                p.fillRect(QRectF(i * w / n, h - height, max(1.0, w / n - 1.0), height), QColor(content.METER_YELLOW))
        f = p.font()
        f.setPixelSize(scale.font_px(10))
        p.setFont(f)
        p.setPen(QPen(T.c("text_dim"), 1))
        for db in GRID_DB:
            y = h * db / FLOOR_DB
            p.drawText(QRectF(2, y, w, scale.px(12)), Qt.AlignmentFlag.AlignLeft, str(db))
        lo, hi = self.range_hz
        for hz, text in GRID_HZ:
            if lo < hz < hi:
                x = w * math.log(hz / lo) / math.log(hi / lo)
                p.drawText(QRectF(x - 30, h - scale.px(13), 60, scale.px(12)), Qt.AlignmentFlag.AlignHCenter, text)
        p.end()


class AudioAnalyzerPanel(QWidget):
    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.AudioAnalyzer")
        self.monitors: list[Any] = []
        self.correlation = CorrelationBar(self)
        self.spectrum = SpectrumView(self)
        layout = QVBoxLayout(self)
        layout.addWidget(self.correlation)
        layout.addWidget(self.spectrum, 1)
        self._clock = QElapsedTimer()
        self._clock.start()
        self._timer = QTimer(self)
        self._timer.setInterval(33)
        self._timer.timeout.connect(self.tick)
        self._timer.start()

    def watch(self, *monitors: Any) -> None:
        self.monitors = list(monitors)

    def tick(self) -> None:
        dt = min(0.1, self._clock.restart() / 1000.0)
        mon = next((m for m in self.monitors if getattr(m, "playing", False)), None)
        now = heard(mon.analyzer_blocks, mon.play_sample()) if mon is not None else None
        if now is None:
            self.correlation.set_value(None)
            self.spectrum.advance([], dt)
            return
        value, bands, lo, hi = now
        self.correlation.set_value(value)
        self.spectrum.range_hz = (lo, hi)
        self.spectrum.advance(bands, dt)
