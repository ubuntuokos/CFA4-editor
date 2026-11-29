"""The Export window's hardware quality rows (NVENC API 13.1, plan CFA4-NVENC-131-002 step a):
Quality tuning (ultra high quality), Lookahead level, Uni-directional B and (step b) a deep B-frame
pyramid: 7 B-frames with hierarchical references, plus the temporal filter where the encoder has it.

The rows exist only for H.265 with hardware encoding turned on, and each one only where the engine's
``export.hardwareCaps`` says this machine offers it. A row the user did not touch sends nothing, so
an export that ignores them writes the same stream as before. Automation ids ``export.video.hw*``.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import QObject, Signal
from PySide6.QtWidgets import QCheckBox, QComboBox, QFormLayout, QWidget

from ..i18n import N_, tr

# Lookahead: (label, engine value, the level it needs); "default" leaves the encoder's own choice
LOOKAHEAD: tuple[tuple[str, str, int], ...] = (
    (N_("Default"), "default", 0),
    (N_("Off"), "off", 1),
    ("1", "1", 1),
    ("2", "2", 2),
    ("3", "3", 3),
    (N_("Automatic"), "auto", 1),
)


# the pyramid: 7 B-frames between references (a power of two minus one, and at least 4 for the filter)
PYRAMID_B_FRAMES = 7


class HardwareTuningRows(QObject):
    """Three rows; ``changed(key)`` when the user changes one."""

    changed = Signal(str)

    def __init__(self, parent: QWidget, form: QFormLayout) -> None:
        super().__init__(parent)
        self.form = form
        self.caps: dict[str, Any] = {}
        self.quality = QCheckBox(tr("Ultra high quality"), parent)
        self.quality.setObjectName("export.video.hwTuning")
        self.lookahead = QComboBox(parent)
        self.lookahead.setObjectName("export.video.hwLookahead")
        self.uni_b = QCheckBox(tr("Uni-directional B pictures"), parent)
        self.uni_b.setObjectName("export.video.hwUniDirectionalB")
        form.addRow(self.quality)
        form.addRow(tr("Lookahead level"), self.lookahead)
        # B pictures: the encoder's own pattern, or 7 between anchors with hierarchical references
        # (existing strings only: the translation coverage of every language is at its limit)
        self.pyramid = QComboBox(parent)
        self.pyramid.setObjectName("export.video.hwBPyramid")
        self.pyramid.addItem(tr("Default"), "default")
        self.pyramid.addItem(tr("{n} B pictures between anchors").format(n=PYRAMID_B_FRAMES), "pyramid")
        form.addRow(self.uni_b)
        form.addRow(tr("B pictures"), self.pyramid)
        self.pyramid.currentIndexChanged.connect(lambda _i: self.changed.emit("hwBPyramid"))
        self.quality.toggled.connect(lambda _on: self.changed.emit("hwTuning"))
        self.lookahead.currentIndexChanged.connect(lambda _i: self.changed.emit("hwLookahead"))
        self.uni_b.toggled.connect(lambda _on: self.changed.emit("hwUniDirectionalB"))
        self.sync(False)

    def set_caps(self, caps: Any) -> None:
        """What ``export.hardwareCaps`` replied (anything else means nothing is offered)."""
        self.caps = caps if isinstance(caps, dict) else {}
        top = self.caps.get("maxLookaheadLevel")
        top = top if isinstance(top, int) and not isinstance(top, bool) else 0
        self.lookahead.blockSignals(True)
        self.lookahead.clear()
        for label, value, needs in LOOKAHEAD:
            if top >= needs and top > 0:
                self.lookahead.addItem(tr(label), value)
        self.lookahead.blockSignals(False)

    def offered(self) -> dict[str, bool]:
        return {
            "hwTuning": self.caps.get("ultraHighQuality") is True,
            "hwLookahead": self.lookahead.count() > 0,
            "hwUniDirectionalB": self.caps.get("uniDirectionalB") is True,
            "hwBPyramid": self.caps.get("bFrameRefs") is True and self.caps.get("maxBFrames", 0) == PYRAMID_B_FRAMES,
        }

    def sync(self, shown: bool) -> None:
        """Show the rows this machine offers when ``shown`` (H.265 with hardware encoding on)."""
        for key, w in (("hwTuning", self.quality), ("hwLookahead", self.lookahead), ("hwUniDirectionalB", self.uni_b), ("hwBPyramid", self.pyramid)):
            self.form.setRowVisible(w, shown and self.offered()[key])

    def visible(self, key: str) -> bool:
        w = {"hwTuning": self.quality, "hwLookahead": self.lookahead, "hwUniDirectionalB": self.uni_b, "hwBPyramid": self.pyramid}[key]
        return self.form.isRowVisible(w)

    def params(self, touched: set[str]) -> dict[str, Any]:
        """Engine parameters of the rows the user changed (only the rows that are showing)."""
        out: dict[str, Any] = {}
        if "hwTuning" in touched and self.visible("hwTuning"):
            out["hwTuning"] = "ultraHighQuality" if self.quality.isChecked() else "highQuality"
        if "hwLookahead" in touched and self.visible("hwLookahead") and self.lookahead.currentData() is not None:
            out["hwLookahead"] = self.lookahead.currentData()
        if "hwUniDirectionalB" in touched and self.visible("hwUniDirectionalB"):
            out["hwUniDirectionalB"] = self.uni_b.isChecked()
        if "hwBPyramid" in touched and self.visible("hwBPyramid"):
            on = self.pyramid.currentData() == "pyramid"
            out["hwBFrames"] = PYRAMID_B_FRAMES if on else 0
            out["hwBFrameRefs"] = on
            out["hwTemporalFilter"] = on and self.caps.get("temporalFilter") is True
        return out

    def show(self, tuning: Any, touched: set[str]) -> None:
        """Show the resolved ``hardwareTuning`` in the rows the user has not changed."""
        t = tuning if isinstance(tuning, dict) else {}
        if "hwTuning" not in touched:
            self.quality.blockSignals(True)
            self.quality.setChecked(t.get("quality") == "ultraHighQuality")
            self.quality.blockSignals(False)
        i = self.lookahead.findData(t.get("lookahead", "default"))
        if "hwLookahead" not in touched and i >= 0 and i != self.lookahead.currentIndex():
            self.lookahead.blockSignals(True)
            self.lookahead.setCurrentIndex(i)
            self.lookahead.blockSignals(False)
        if "hwUniDirectionalB" not in touched and isinstance(t.get("uniDirectionalB"), bool):
            self.uni_b.blockSignals(True)
            self.uni_b.setChecked(t["uniDirectionalB"])
            self.uni_b.blockSignals(False)
        if "hwBPyramid" not in touched:
            self.pyramid.blockSignals(True)
            self.pyramid.setCurrentIndex(1 if t.get("bFrames") == PYRAMID_B_FRAMES and t.get("bFrameRefs") is True else 0)
            self.pyramid.blockSignals(False)
