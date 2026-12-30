"""Tools ▸ HFR Timecode… (SZ-E, plan CFA4-SMPTE-GAP-002 2.4, E2).

A read-only calculator for the high-frame-rate time code of SMPTE ST 12-3: a frame count or a
typed ``HH:MM:SS:FFF`` address in one of the modes (72, 96, 100, 120, 120 drop-frame, 120 × 24)
becomes the other, together with the 64-bit codeword. The dialog only collects the input: the
work is the engine command ``timecode.hfr``. Nothing in the sequence or the project changes.

Every widget has an automation id (``hfrTimecode.*``) and the dialog's state is readable and
settable as JSON (``ui_state`` / ``set_ui_state``).
"""

from __future__ import annotations

from typing import Any

from PySide6.QtWidgets import (
    QComboBox,
    QDialog,
    QFormLayout,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from .i18n import tr
from .interaction.spin import CalcSpinBox

# the engine's mode names (ST 12-3 §6.1, Table 1); technical codes, not translated
MODES = ("72", "96", "100", "120", "120drop", "120x24")
MAX_FRAMES = 120 * 86_400 * 10


class HfrTimecodeDialog(QDialog):
    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.setObjectName("dialog.hfrTimecode")
        self.setWindowTitle(tr("HFR Timecode"))
        self.resize(420, 220)
        self._source = "frames"  # which input was edited last: "frames" or "timecode"
        root = QVBoxLayout(self)
        form = QFormLayout()
        self.mode = QComboBox()
        self.mode.setObjectName("hfrTimecode.mode")
        for name in MODES:
            self.mode.addItem(name, name)
        self.mode.setCurrentIndex(MODES.index("120"))
        form.addRow(tr("Mode:"), self.mode)
        self.frames = CalcSpinBox()
        self.frames.setObjectName("hfrTimecode.frames")
        self.frames.setRange(0, MAX_FRAMES)
        self.frames.valueChanged.connect(lambda _v: self._edited("frames"))
        form.addRow(tr("Frame count:"), self.frames)
        self.timecode = QLineEdit("00:00:00:000")
        self.timecode.setObjectName("hfrTimecode.timecode")
        self.timecode.textEdited.connect(lambda _t: self._edited("timecode"))
        self.timecode.returnPressed.connect(self.convert)
        form.addRow(tr("Timecode:"), self.timecode)
        self.codeword = QLineEdit()
        self.codeword.setObjectName("hfrTimecode.codeword")
        self.codeword.setReadOnly(True)
        form.addRow(tr("Codeword:"), self.codeword)
        root.addLayout(form)
        self.status = QLabel("")
        self.status.setObjectName("hfrTimecode.status")
        self.status.setWordWrap(True)
        root.addWidget(self.status)
        buttons = QHBoxLayout()
        playhead = QPushButton(tr("Playhead"))
        playhead.setObjectName("hfrTimecode.playhead")
        playhead.clicked.connect(self.from_playhead)
        go = QPushButton(tr("Convert"))
        go.setObjectName("hfrTimecode.convert")
        go.setDefault(True)
        go.clicked.connect(self.convert)
        close = QPushButton(tr("Close"))
        close.setObjectName("hfrTimecode.close")
        close.clicked.connect(self.close)
        buttons.addWidget(playhead)
        buttons.addStretch(1)
        buttons.addWidget(go)
        buttons.addWidget(close)
        root.addLayout(buttons)

    def _edited(self, which: str) -> None:
        self._source = which

    def ui_state(self) -> dict[str, Any]:
        return {
            "mode": str(self.mode.currentData()),
            "frames": self.frames.value(),
            "timecode": self.timecode.text(),
            "codeword": self.codeword.text(),
            "source": self._source,
            "status": self.status.text(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        if "mode" in patch:
            i = self.mode.findData(str(patch["mode"]))
            if i >= 0:
                self.mode.setCurrentIndex(i)
        if "frames" in patch:
            self.frames.setValue(int(patch["frames"]))
            self._source = "frames"
        if "timecode" in patch:
            self.timecode.setText(str(patch["timecode"]))
            self._source = "timecode"

    def params(self) -> dict[str, Any]:
        """The ``timecode.hfr`` request for the input that was edited last."""
        p: dict[str, Any] = {"mode": str(self.mode.currentData())}
        if self._source == "timecode":
            p["timecode"] = self.timecode.text().strip()
        else:
            p["frames"] = self.frames.value()
        return p

    def convert(self) -> None:
        self._run(self.params())

    def from_playhead(self) -> None:
        self._run({"mode": str(self.mode.currentData()), "fromPlayhead": True})

    def _run(self, params: dict[str, Any]) -> None:
        def got(r: Any, _b: bytes | None) -> None:
            if not isinstance(r, dict):
                return
            self.status.setText("")
            self.frames.blockSignals(True)
            self.frames.setValue(int(r.get("frames", 0)))
            self.frames.blockSignals(False)
            self.timecode.setText(str(r.get("timecode", "")))
            self.codeword.setText(str(r.get("codeword", "")))

        def failed(msg: str) -> None:
            self.status.setText(msg)

        self.engine.execute("timecode.hfr", params, got, failed)


def open_hfr_timecode(win: Any) -> HfrTimecodeDialog:
    dlg = getattr(win, "hfr_timecode", None)
    if dlg is None:
        dlg = HfrTimecodeDialog(win.engine, win)
        win.hfr_timecode = dlg
    dlg.show()
    dlg.raise_()
    return dlg
