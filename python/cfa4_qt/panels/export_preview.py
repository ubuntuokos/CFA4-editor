"""The Export window's preview column (egui's ``export_mode::preview_column``): the sequence's
frame at the playhead in the output frame's aspect, fitted as the Scaling setting fits it (black
bars, cropped or stretched), "Audio only" for sound-only formats, the Scaling choice and the
Summary (output file, format, video, audio, source, range) with the estimated file size.

Automation ids as egui's: ``export.preview``, ``export.scaling``, ``export.summaryBox``
(egui's ``export.summary`` is the Qt window's one-line summary) and ``export.estimate``.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import QElapsedTimer, QRectF, QSize, Qt, QTimer, Signal
from PySide6.QtGui import QColor, QImage, QPainter, QPaintEvent
from PySide6.QtWidgets import (
    QComboBox,
    QFormLayout,
    QGroupBox,
    QHBoxLayout,
    QLabel,
    QSizePolicy,
    QSlider,
    QToolButton,
    QWidget,
)

from .. import export_summary
from ..design import content
from ..i18n import N_, decimal, fmt, tr
from ..design import scale
from ..timecode import TICKS_PER_SECOND, format_timecode

SCALINGS = (("scaleToFit", N_("Scale To Fit")), ("scaleToFill", N_("Scale To Fill")), ("stretchToFill", N_("Stretch To Fill")))


def fit(area: QRectF, w: float, h: float) -> QRectF:
    """The largest ``w``×``h`` rectangle centred in ``area``."""
    if w <= 0 or h <= 0 or area.width() <= 0 or area.height() <= 0:
        return QRectF(area)
    s = min(area.width() / w, area.height() / h)
    return QRectF(area.center().x() - w * s / 2, area.center().y() - h * s / 2, w * s, h * s)


def picture_rect(pic: QRectF, src_w: float, src_h: float, scaling: str) -> QRectF:
    """Where the sequence picture lands in the output frame ``pic`` (egui's preview: Scale To Fit
    letterboxes, Scale To Fill crops, Stretch To Fill distorts)."""
    if scaling == "stretchToFill" or src_w <= 0 or src_h <= 0:
        return QRectF(pic)
    if scaling == "scaleToFill":
        s = max(pic.width() / src_w, pic.height() / src_h)
        return QRectF(pic.center().x() - src_w * s / 2, pic.center().y() - src_h * s / 2, src_w * s, src_h * s)
    return fit(pic, src_w, src_h)


class PreviewView(QWidget):
    """The output frame with the sequence picture in it."""

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("export.preview")
        self.setMinimumHeight(scale.px(160))
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Preferred)
        self.image: QImage | None = None
        self.source = (0, 0)  # the sequence frame's size
        self.output = (0, 0)  # the export's frame size
        self.scaling = "scaleToFit"
        self.audio_only = False

    def sizeHint(self) -> QSize:
        return QSize(360, 220)

    def pic(self) -> QRectF:
        area = QRectF(self.rect()).adjusted(2, 2, -2, -2)
        w, h = self.output if self.output[0] > 0 and self.output[1] > 0 else self.source
        return fit(area, float(w), float(h)) if w > 0 and h > 0 else area

    def picture(self) -> QRectF:
        return picture_rect(self.pic(), float(self.source[0]), float(self.source[1]), self.scaling)

    def paintEvent(self, _e: QPaintEvent) -> None:
        p = QPainter(self)
        pic = self.pic()
        p.fillRect(pic, QColor(content.EXPORT_PICTURE_BG))
        if self.audio_only:
            p.setPen(self.palette().placeholderText().color())
            p.drawText(pic, Qt.AlignmentFlag.AlignCenter, tr("Audio only"))
        elif self.image is not None and not self.image.isNull():
            p.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform)
            p.setClipRect(pic)
            p.drawImage(self.picture(), self.image)
        p.end()


class PreviewTransport(QWidget):
    """Play and scrub the selected export range before exporting (upstream #3077); picture only."""

    moved = Signal(object)  # sequence ticks to show

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        lay = QHBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        self.play = QToolButton(self)
        self.play.setObjectName("export.preview.play")
        self.play.setToolTip(tr("Play"))
        self.play.setText("▶")
        self.play.setCheckable(True)
        self.play.toggled.connect(self._toggled)
        self.slider = QSlider(Qt.Orientation.Horizontal, self)
        self.slider.setObjectName("export.preview.scrub")
        self.slider.valueChanged.connect(self._moved)
        self.time = QLabel(self)
        self.time.setObjectName("export.preview.time")
        lay.addWidget(self.play)
        lay.addWidget(self.slider, 1)
        lay.addWidget(self.time)
        self.start = 0
        self.frame = 0  # ticks a frame; 0 until the range is known
        self.drop = False
        self._clock = QElapsedTimer()
        self._from = 0
        self._timer = QTimer(self)
        self._timer.setInterval(30)
        self._timer.timeout.connect(self._tick)
        self.setEnabled(False)

    def position(self) -> int | None:
        """The sequence time shown, or None before a range is set."""
        return self.start + self.slider.value() * self.frame if self.frame else None

    def set_range(self, start: int, duration: int, frame: int, drop: bool, playhead: int) -> None:
        """The export range; the position stays where it was if the range still holds it,
        else it is the playhead, else the range's start."""
        if frame <= 0 or duration <= 0:
            self.stop()
            self.frame = 0
            self.setEnabled(False)
            return
        current = self.position()
        end = start + duration
        t = next((x for x in (current, playhead) if x is not None and start <= x < end), start)
        self.start, self.frame, self.drop = start, frame, drop
        self.slider.blockSignals(True)
        self.slider.setRange(0, max(0, (duration - 1) // frame))
        self.slider.setValue((t - start) // frame)
        self.slider.blockSignals(False)
        self.setEnabled(True)
        self._show_time()
        if t != current:
            self.moved.emit(self.position())

    def stop(self) -> None:
        self.play.setChecked(False)

    def _toggled(self, on: bool) -> None:
        self.play.setText("⏸" if on else "▶")
        self.play.setToolTip(tr("Pause" if on else "Play"))
        if not on:
            self._timer.stop()
            return
        if self.slider.value() >= self.slider.maximum():
            self.slider.setValue(0)
        self._from = self.slider.value()
        self._clock.start()
        self._timer.start()

    def _tick(self) -> None:
        if not self.frame:
            self.stop()
            return
        at = self._from + int(self._clock.elapsed() / 1000 * TICKS_PER_SECOND / self.frame)
        self.slider.setValue(min(at, self.slider.maximum()))
        if at >= self.slider.maximum():
            self.stop()

    def _moved(self, value: int) -> None:
        # a drag while playing carries on from where it was dropped
        if self._timer.isActive() and self.slider.isSliderDown():
            self._from = value
            self._clock.restart()
        self._show_time()
        self.moved.emit(self.position())

    def _show_time(self) -> None:
        t = self.position()
        self.time.setText(format_timecode(t, self.frame, self.drop) if t is not None else "")


class PreviewColumn(QWidget):
    """The preview, Scaling and Summary under it; the Export window fills them in."""

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        lay = QFormLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        self.view = PreviewView(self)
        lay.addRow(self.view)
        self.transport = PreviewTransport(self)
        lay.addRow(self.transport)
        self.scaling = QComboBox(self)
        self.scaling.setObjectName("export.scaling")
        for value, text in SCALINGS:
            self.scaling.addItem(tr(text), value)
        self.scaling.currentIndexChanged.connect(self._scaling_changed)
        lay.addRow(tr("Scaling"), self.scaling)
        self.form = lay
        box = QGroupBox(tr("Summary"), self)
        box.setObjectName("export.summaryBox")
        f = QFormLayout(box)
        self.lines: dict[str, QLabel] = {}
        for key, label in (("output", N_("Output")), ("format", ""), ("video", ""), ("audio", ""), ("source", N_("Source")), ("range", N_("Range"))):
            v = QLabel(box)
            v.setObjectName(f"export.summary.{key}")
            v.setWordWrap(key in ("output", "video"))
            v.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
            f.addRow(tr(label) if label else "", v)
            self.lines[key] = v
        lay.addRow(box)
        self.estimate = QLabel(self)
        self.estimate.setObjectName("export.estimate")
        self.estimate.setEnabled(False)  # the theme's dim text
        lay.addRow(self.estimate)

    def _scaling_changed(self) -> None:
        self.view.scaling = str(self.scaling.currentData() or "scaleToFit")
        self.view.update()

    def set_video(self, video: bool) -> None:
        self.view.audio_only = not video
        self.form.setRowVisible(self.scaling, video)
        self.view.update()

    def set_frame(self, image: QImage | None, full: tuple[int, int]) -> None:
        self.view.image = image
        if full[0] > 0 and full[1] > 0:
            self.view.source = full
        self.view.update()

    def show_resolved(self, r: dict[str, Any], path: str, range_label: str, keep_scaling: bool) -> None:
        """Fill the Summary from an ``export.resolve`` answer; the Scaling shown follows it unless
        ``keep_scaling`` (the user chose one here)."""
        out = _v if isinstance(_v := r.get("output"), dict) else {}
        w, h = out.get("width"), out.get("height")
        if isinstance(w, int) and isinstance(h, int):
            self.view.output = (w, h)
            self.view.update()
        s = _v if isinstance(_v := r.get("summary"), dict) else {}
        self.lines["output"].setText(path)
        self.lines["format"].setText(export_summary.format_line(str(s.get("format") or "")))
        for key in ("video", "audio"):
            self.lines[key].setText(export_summary.line(str(s.get(key) or "")))
        self.lines["source"].setText(str(r.get("source") or ""))
        rng = _v if isinstance(_v := r.get("range"), dict) else {}
        secs = rng.get("seconds")
        seconds = fmt("{seconds} s", seconds=decimal(f"{float(secs):.2f}")) if isinstance(secs, (int, float)) else ""
        self.lines["range"].setText(f"{range_label} ({seconds})" if seconds else range_label)
        size = s.get("estimated_size")
        self.estimate.setText(fmt("Estimated file size: {size}", size=export_summary.size(size) if isinstance(size, str) and size else "–"))
        sc = (r.get("settings") or {}).get("scaling") if isinstance(r.get("settings"), dict) else None
        i = self.scaling.findData(sc)
        if i >= 0 and i != self.scaling.currentIndex() and not keep_scaling:
            self.scaling.blockSignals(True)
            self.scaling.setCurrentIndex(i)
            self.scaling.blockSignals(False)
            self._scaling_changed()
