"""The Export window's hardware quality rows (NVENC API 13.1, plan CFA4-NVENC-131-002 step a):
Quality tuning (ultra high quality), Lookahead level and Uni-directional B.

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
    (N_("Encoder default"), "default", 0),
    (N_("Off"), "off", 1),
    ("1", "1", 1),
    ("2", "2", 2),
    ("3", "3", 3),
    (N_("Automatic"), "auto", 1),
)


class HardwareTuningRows(QObject):
    """Three rows; ``changed(key)`` when the user changes one."""

    changed = Signal(str)

    def __init__(self, parent: QWidget, form: QFormLayout) -> None:
        super().__init__(parent)
        self.form = form
        self.caps: dict[str, Any] = {}
        self.quality = QComboBox(parent)
        self.quality.setObjectName("export.video.hwTuning")
        self.quality.addItem(tr("High quality"), "highQuality")
        self.quality.addItem(tr("Ultra high quality"), "ultraHighQuality")
        self.lookahead = QComboBox(parent)
        self.lookahead.setObjectName("export.video.hwLookahead")
        self.uni_b = QCheckBox(tr("Uni-directional B pictures"), parent)
        self.uni_b.setObjectName("export.video.hwUniDirectionalB")
        form.addRow(tr("Quality tuning"), self.quality)
        form.addRow(tr("Lookahead level"), self.lookahead)
        form.addRow(self.uni_b)
        self.quality.currentIndexChanged.connect(lambda _i: self.changed.emit("hwTuning"))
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
        }

    def sync(self, shown: bool) -> None:
        """Show the rows this machine offers when ``shown`` (H.265 with hardware encoding on)."""
        for key, w in (("hwTuning", self.quality), ("hwLookahead", self.lookahead), ("hwUniDirectionalB", self.uni_b)):
            self.form.setRowVisible(w, shown and self.offered()[key])

    def visible(self, key: str) -> bool:
        w = {"hwTuning": self.quality, "hwLookahead": self.lookahead, "hwUniDirectionalB": self.uni_b}[key]
        return self.form.isRowVisible(w)

    def params(self, touched: set[str]) -> dict[str, Any]:
        """Engine parameters of the rows the user changed (only the rows that are showing)."""
        out: dict[str, Any] = {}
        if "hwTuning" in touched and self.visible("hwTuning"):
            out["hwTuning"] = self.quality.currentData()
        if "hwLookahead" in touched and self.visible("hwLookahead") and self.lookahead.currentData() is not None:
            out["hwLookahead"] = self.lookahead.currentData()
        if "hwUniDirectionalB" in touched and self.visible("hwUniDirectionalB"):
            out["hwUniDirectionalB"] = self.uni_b.isChecked()
        return out

    def show(self, tuning: Any, touched: set[str]) -> None:
        """Show the resolved ``hardwareTuning`` in the rows the user has not changed."""
        t = tuning if isinstance(tuning, dict) else {}
        for key, w, value in (
            ("hwTuning", self.quality, t.get("quality", "highQuality")),
            ("hwLookahead", self.lookahead, t.get("lookahead", "default")),
        ):
            i = w.findData(value)
            if key not in touched and i >= 0 and i != w.currentIndex():
                w.blockSignals(True)
                w.setCurrentIndex(i)
                w.blockSignals(False)
        if "hwUniDirectionalB" not in touched and isinstance(t.get("uniDirectionalB"), bool):
            self.uni_b.blockSignals(True)
            self.uni_b.setChecked(t["uniDirectionalB"])
            self.uni_b.blockSignals(False)
