"""Tools ▸ Audio Tools ▸ Swap ADM Tracks… (SZ-E E2, plan CFA4-SMPTE-GAP-002 2.2).

Two tracks of a BWF/ADM WAV file (ITU-R BS.2088) exchange the objects assigned to them in the
``chna`` chunk; the audio and the ``axml`` stay as they are, and the result is a new file. The
dialog only collects the file and the two tracks: the work is the engine commands
``audio.admInfo`` (the objects of the file) and ``audio.admSwap``.

Every widget has an automation id (``admSwap.*``) and the dialog's state is readable and settable
as JSON (``ui_state`` / ``set_ui_state``).
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

from PySide6.QtWidgets import (
    QDialog,
    QFileDialog,
    QFormLayout,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from .dialogs import confirm_replace
from .i18n import tr
from .interaction.spin import CalcSpinBox

INPUT_FILTER = "ADM WAV (*.wav *.w64 *.bwf);;All files (*)"


def output_path(source: str) -> str:
    """Next to the source, named ``<name>_swapped.<ext>``."""
    src = Path(source)
    return str(src.with_name(f"{src.stem}_swapped{src.suffix or '.wav'}"))


def object_line(obj: dict[str, Any]) -> str:
    """One list row: track, track UID and the format and pack it refers to."""
    pack = obj.get("packRef") or "-"
    return f"{obj.get('track', 0)}: {obj.get('uid', '')}  {obj.get('trackRef', '')}  {pack}"


class AdmSwapDialog(QDialog):
    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.setObjectName("dialog.admSwap")
        self.setWindowTitle(tr("Swap ADM Tracks"))
        self.resize(560, 420)
        self._tracks = 0
        root = QVBoxLayout(self)
        form = QFormLayout()
        row = QHBoxLayout()
        self.source = QLineEdit()
        self.source.setObjectName("admSwap.source")
        self.source.editingFinished.connect(self.load)
        browse = QPushButton(tr("Browse…"))
        browse.setObjectName("admSwap.browse")
        browse.clicked.connect(self._browse)
        row.addWidget(self.source, 1)
        row.addWidget(browse)
        form.addRow(tr("ADM file:"), row)
        self.track_a = CalcSpinBox()
        self.track_a.setObjectName("admSwap.trackA")
        self.track_b = CalcSpinBox()
        self.track_b.setObjectName("admSwap.trackB")
        for sb in (self.track_a, self.track_b):
            sb.setRange(1, 1)
        self.track_b.setValue(1)
        form.addRow(tr("First track:"), self.track_a)
        form.addRow(tr("Second track:"), self.track_b)
        self.output = QLineEdit()
        self.output.setObjectName("admSwap.output")
        form.addRow(tr("Output file:"), self.output)
        root.addLayout(form)
        root.addWidget(QLabel(tr("Objects (track: UID, format, pack):")))
        self.objects = QListWidget()
        self.objects.setObjectName("admSwap.objects")
        root.addWidget(self.objects, 1)
        self.status = QLabel("")
        self.status.setObjectName("admSwap.status")
        self.status.setWordWrap(True)
        root.addWidget(self.status)
        buttons = QHBoxLayout()
        self.swap = QPushButton(tr("Swap"))
        self.swap.setObjectName("admSwap.swap")
        self.swap.setEnabled(False)
        self.swap.clicked.connect(self.start)
        close = QPushButton(tr("Close"))
        close.setObjectName("admSwap.close")
        close.clicked.connect(self.close)
        buttons.addStretch(1)
        buttons.addWidget(self.swap)
        buttons.addWidget(close)
        root.addLayout(buttons)

    def ui_state(self) -> dict[str, Any]:
        return {
            "source": self.source.text(),
            "output": self.output.text(),
            "trackA": self.track_a.value(),
            "trackB": self.track_b.value(),
            "tracks": self._tracks,
            "objects": self.objects.count(),
            "status": self.status.text(),
            "canSwap": self.swap.isEnabled(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        if "source" in patch:
            self.source.setText(str(patch["source"]))
            self.load()
        if "output" in patch:
            self.output.setText(str(patch["output"]))
        if "trackA" in patch:
            self.track_a.setValue(int(patch["trackA"]))
        if "trackB" in patch:
            self.track_b.setValue(int(patch["trackB"]))

    def params(self) -> dict[str, Any]:
        return {
            "input": self.source.text().strip(),
            "output": self.output.text().strip(),
            "trackA": self.track_a.value(),
            "trackB": self.track_b.value(),
        }

    def _browse(self) -> None:
        path, _ = QFileDialog.getOpenFileName(self, tr("ADM file:"), "", INPUT_FILTER)
        if path:
            self.source.setText(path)
            self.load()

    def load(self) -> None:
        """Reads the objects of the chosen file (``audio.admInfo``)."""
        src = self.source.text().strip()
        self.objects.clear()
        self.swap.setEnabled(False)
        if not src:
            return

        def got(r: Any, _b: bytes | None) -> None:
            objs = r.get("objects", []) if isinstance(r, dict) else []
            self._tracks = int(r.get("tracks", 0)) if isinstance(r, dict) else 0
            for o in objs:
                self.objects.addItem(object_line(o))
            top = max(self._tracks, 1)
            self.track_a.setRange(1, top)
            self.track_b.setRange(1, top)
            if self._tracks >= 2 and self.track_a.value() == self.track_b.value():
                self.track_b.setValue(2 if self.track_a.value() == 1 else 1)
            if not self.output.text().strip():
                self.output.setText(output_path(src))
            self.status.setText(
                tr("{n} tracks, {m} objects").replace("{n}", str(self._tracks)).replace("{m}", str(len(objs)))
            )
            self.swap.setEnabled(self._tracks >= 2)

        def failed(msg: str) -> None:
            self.status.setText(msg)

        self.engine.execute("audio.admInfo", {"input": src}, got, failed)

    def start(self) -> None:
        p = self.params()
        if p["trackA"] == p["trackB"]:
            self.status.setText(tr("Choose two different tracks."))
            return
        if not p["output"] or p["output"] == p["input"]:
            self.status.setText(tr("Choose an output file other than the source."))
            return
        if Path(p["output"]).exists() and not confirm_replace(self, tr("Swap ADM Tracks"), p["output"]):
            return
        self.swap.setEnabled(False)

        def done(r: Any, _b: bytes | None) -> None:
            moved = int(r.get("moved", 0)) if isinstance(r, dict) else 0
            self.status.setText(
                tr("Swapped ({n} objects moved): {file}").replace("{n}", str(moved)).replace("{file}", p["output"])
            )
            self.swap.setEnabled(True)

        def failed(msg: str) -> None:
            self.status.setText(msg)
            self.swap.setEnabled(True)

        self.engine.execute("audio.admSwap", p, done, failed)


def open_adm_swap(win: Any) -> AdmSwapDialog:
    dlg = getattr(win, "adm_swap", None)
    if dlg is None:
        dlg = AdmSwapDialog(win.engine, win)
        win.adm_swap = dlg
    dlg.show()
    dlg.raise_()
    return dlg
