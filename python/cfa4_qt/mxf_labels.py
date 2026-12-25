"""Tools ▸ Audio Tools ▸ MCA / MGA Labels… (SZ-E, plan CFA4-SMPTE-GAP-002 2.4, E4).

Shows the multichannel audio labels (ST 377-42) of an MXF sound track file, what the vocabulary
says about each, and the MGA tracks (ST 2127-1) the file holds. The dialog only collects the file:
the work is the read-only engine command ``mxf.audioLabels``. Nothing is written.

Every widget has an automation id (``mxfLabels.*``) and the dialog's state is readable and
settable as JSON (``ui_state`` / ``set_ui_state``).
"""

from __future__ import annotations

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

from .i18n import tr

INPUT_FILTER = "MXF (*.mxf);;All files (*)"
MARKS = {"known": "\u2713", "wrongKind": "\u2717", "notInVocabulary": "?", "noLabel": "-"}


def label_line(label: dict[str, Any]) -> str:
    """One list row: the mark of the vocabulary check, the kind, the tag symbol, channel and language."""
    mark = MARKS.get(str(label.get("status")), "?")
    parts = [mark, str(label.get("kind", ""))]
    for key in ("tagSymbol", "registered"):
        if label.get(key):
            parts.append(str(label[key]))
    if label.get("channelId") is not None:
        parts.append(f"#{label['channelId']}")
    if label.get("language"):
        parts.append(str(label["language"]))
    return "  ".join(parts)


def mga_line(mga: dict[str, Any]) -> str:
    """The MGA tracks of the file in one technical line (no words to translate)."""
    return (
        f"MGA: {mga.get('descriptors', 0)} / metadata {len(mga.get('metadata', []))}"
        f" / soundfield groups {mga.get('soundfieldGroups', 0)}"
    )


class MxfLabelsDialog(QDialog):
    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.setObjectName("dialog.mxfLabels")
        self.setWindowTitle(tr("MCA / MGA Labels"))
        self.resize(600, 440)
        root = QVBoxLayout(self)
        form = QFormLayout()
        row = QHBoxLayout()
        self.source = QLineEdit()
        self.source.setObjectName("mxfLabels.source")
        self.source.editingFinished.connect(self.load)
        browse = QPushButton(tr("Browse…"))
        browse.setObjectName("mxfLabels.browse")
        browse.clicked.connect(self._browse)
        row.addWidget(self.source, 1)
        row.addWidget(browse)
        form.addRow(tr("File:"), row)
        root.addLayout(form)
        root.addWidget(QLabel(tr("Labels:")))
        self.labels = QListWidget()
        self.labels.setObjectName("mxfLabels.labels")
        root.addWidget(self.labels, 1)
        self.mga = QLabel("")
        self.mga.setObjectName("mxfLabels.mga")
        root.addWidget(self.mga)
        self.status = QLabel("")
        self.status.setObjectName("mxfLabels.status")
        self.status.setWordWrap(True)
        root.addWidget(self.status)
        buttons = QHBoxLayout()
        close = QPushButton(tr("Close"))
        close.setObjectName("mxfLabels.close")
        close.clicked.connect(self.close)
        buttons.addStretch(1)
        buttons.addWidget(close)
        root.addLayout(buttons)

    def ui_state(self) -> dict[str, Any]:
        return {
            "source": self.source.text(),
            "labels": [self.labels.item(i).text() for i in range(self.labels.count())],
            "mga": self.mga.text(),
            "status": self.status.text(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        if "source" in patch:
            self.source.setText(str(patch["source"]))
            self.load()

    def _browse(self) -> None:
        path, _ = QFileDialog.getOpenFileName(self, tr("File:"), "", INPUT_FILTER)
        if path:
            self.source.setText(path)
            self.load()

    def load(self) -> None:
        """Reads the labels of the chosen file (``mxf.audioLabels``)."""
        src = self.source.text().strip()
        self.labels.clear()
        self.mga.setText("")
        self.status.setText("")
        if not src:
            return

        def got(r: Any, _b: bytes | None) -> None:
            if not isinstance(r, dict):
                return
            for label in r.get("labels", []):
                self.labels.addItem(label_line(label) if isinstance(label, dict) else str(label))
            mga = r.get("mga")
            self.mga.setText(mga_line(mga) if isinstance(mga, dict) else "")

        def failed(msg: str) -> None:
            self.status.setText(msg)

        self.engine.execute("mxf.audioLabels", {"path": src}, got, failed)


def open_mxf_labels(win: Any) -> MxfLabelsDialog:
    dlg = getattr(win, "mxf_labels", None)
    if dlg is None:
        dlg = MxfLabelsDialog(win.engine, win)
        win.mxf_labels = dlg
    dlg.show()
    dlg.raise_()
    return dlg
