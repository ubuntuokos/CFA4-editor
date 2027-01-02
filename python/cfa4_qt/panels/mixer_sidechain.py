"""Audio Track Mixer ▸ Sidechain Ducking: which audio track ducks a track or submix, and how.

The settings are the engine's (``mixer.setSidechain``); the dialog shows what ``mixer.inspect``
reports. Automation ids: ``sidechain.strip``, ``sidechain.source``, ``sidechain.threshold``,
``sidechain.depth``, ``sidechain.attack``, ``sidechain.release``, ``sidechain.ok``,
``sidechain.cancel``.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtWidgets import QComboBox, QDialog, QDialogButtonBox, QDoubleSpinBox, QFormLayout, QWidget

from ..i18n import N_, tr

# (engine parameter, label, minimum, maximum, decimals, suffix, default)
FIELDS = (
    ("thresholdDb", N_("Threshold"), -80.0, 0.0, 1, " dB", -30.0),
    ("depthDb", N_("Reduction"), 0.0, 60.0, 1, " dB", 12.0),
    ("attackMs", N_("Attack"), 0.1, 1000.0, 1, " ms", 20.0),
    ("releaseMs", N_("Release"), 1.0, 3000.0, 0, " ms", 300.0),
)


class SidechainDialog(QDialog):
    def __init__(self, strips: list[dict[str, Any]], parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("sidechain.dialog")
        self.setWindowTitle(tr("Sidechain Ducking"))
        self.strips = strips
        self.targets = [s for s in strips if s.get("kind") in ("audio", "submix")]
        form = QFormLayout(self)
        self.strip = QComboBox()
        self.strip.setObjectName("sidechain.strip")
        for s in self.targets:
            self.strip.addItem(f"{s.get('ref')}  {s.get('name')}", s.get("id"))
        form.addRow(tr("Ducked track"), self.strip)
        self.source = QComboBox()
        self.source.setObjectName("sidechain.source")
        form.addRow(tr("Key track"), self.source)
        self.fields: dict[str, QDoubleSpinBox] = {}
        for key, label, lo, hi, decimals, suffix, _default in FIELDS:
            box = QDoubleSpinBox()
            box.setObjectName(f"sidechain.{key.removesuffix('Db').removesuffix('Ms')}")
            box.setDecimals(decimals)
            box.setRange(lo, hi)
            box.setSuffix(suffix)
            self.fields[key] = box
            form.addRow(tr(label), box)
        buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel)
        buttons.button(QDialogButtonBox.StandardButton.Ok).setObjectName("sidechain.ok")
        buttons.button(QDialogButtonBox.StandardButton.Cancel).setObjectName("sidechain.cancel")
        buttons.accepted.connect(self.accept)
        buttons.rejected.connect(self.reject)
        form.addRow(buttons)
        self.strip.currentIndexChanged.connect(lambda _i: self._load())
        self._load()

    def _current(self) -> dict[str, Any]:
        i = self.strip.currentIndex()
        return self.targets[i] if 0 <= i < len(self.targets) else {}

    def _load(self) -> None:
        strip = self._current()
        raw = strip.get("sidechain")
        sidechain = raw if isinstance(raw, dict) else {}
        self.source.clear()
        self.source.addItem(tr("None"), None)
        for s in self.strips:
            if s.get("kind") == "audio" and s.get("id") != strip.get("id") and not s.get("sidechain"):
                self.source.addItem(f"{s.get('ref')}  {s.get('name')}", s.get("id"))
        self.source.setCurrentIndex(max(0, self.source.findData(sidechain.get("source"))))
        for key, *_rest, default in FIELDS:
            value = sidechain.get(key, default)
            self.fields[key].setValue(float(value) if isinstance(value, (int, float)) else default)

    def params(self) -> dict[str, Any]:
        """The ``mixer.setSidechain`` parameters of what the dialog shows."""
        source = self.source.currentData()
        out: dict[str, Any] = {"strip": self._current().get("id"), "source": source}
        if source is not None:
            out.update({key: box.value() for key, box in self.fields.items()})
        return out
