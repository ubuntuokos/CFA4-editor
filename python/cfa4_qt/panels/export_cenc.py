"""The Export window's CENC row (CFA4-NYILT-TITKOSITAS-001 E2b): an H.264 or H.265 MP4 can be
encrypted with ``cenc`` (AES-128-CTR) and the user's own key. No licence server, no DRM.

The row names a key file. The engine reads it, or creates it with a fresh random key when it does
not exist yet (``cencKeyFile``). Only the path is an export parameter; the key itself never passes
through the window.
"""

from __future__ import annotations

from pathlib import Path

from PySide6.QtWidgets import QCheckBox, QFileDialog, QFormLayout, QHBoxLayout, QLabel, QLineEdit, QPushButton, QWidget

from ..i18n import tr

FORMATS = ("h264", "hevc")


class CencRows:
    def __init__(self, parent: QWidget) -> None:
        self.parent = parent
        self.enable = QCheckBox(tr("Encrypt for players (CENC)"), parent)
        self.enable.setObjectName("export.cenc")
        self.key_file = QLineEdit(parent)
        self.key_file.setObjectName("export.cencKeyFile")
        self.key_file.setPlaceholderText(tr("Key file (created if missing)"))
        self.browse = QPushButton(tr("Browse…"), parent)
        self.browse.setObjectName("export.cencKeyFile.browse")
        self.browse.clicked.connect(self._browse)
        self.note = QLabel(
            tr("Anyone with the key file can play the video; keep it safe. No licence server, no DRM."), parent
        )
        self.note.setObjectName("export.cencNote")
        self.note.setWordWrap(True)
        self.enable.setEnabled(False)
        self.enable.toggled.connect(lambda _on: self.sync(self.enable.isEnabled()))
        self.sync(False)

    def add_to(self, form: QFormLayout) -> None:
        form.addRow("", self.enable)
        line = QHBoxLayout()
        line.addWidget(self.key_file, 1)
        line.addWidget(self.browse)
        form.addRow("", line)
        form.addRow("", self.note)

    def sync(self, allowed: bool) -> None:
        """``allowed``: the format is H.264 or H.265 in an MP4 (not a package or a disc folder)."""
        if not allowed and self.enable.isChecked():
            self.enable.setChecked(False)
        self.enable.setEnabled(allowed)
        on = allowed and self.enable.isChecked()
        for w in (self.key_file, self.browse, self.note):
            w.setEnabled(on)

    def active(self) -> bool:
        return self.enable.isEnabled() and self.enable.isChecked()

    def problem(self) -> str:
        """Why the export cannot be queued, or ``""``."""
        if self.active() and not self.key_file.text().strip():
            return tr("Choose a key file.")
        return ""

    def path(self) -> str:
        return self.key_file.text().strip() if self.active() else ""

    def _browse(self) -> None:
        name, _ = QFileDialog.getSaveFileName(
            self.parent,
            tr("Key file (created if missing)"),
            self.key_file.text() or str(Path.home()),
            "",
            "",
            QFileDialog.Option.DontConfirmOverwrite,
        )
        if name:
            self.key_file.setText(name)
