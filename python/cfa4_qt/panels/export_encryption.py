"""The Export window's password row (CFA4-NYILT-TITKOSITAS-001 E1b): a single-file export is
protected with a password (``.cfa4enc``, ``docs/formats/cfa4enc.md``).

The password is typed into two hidden fields and lives only there. It never enters
``ExportDialog.params()``, so it is not in a preset, the export summary, the control channel's
state or a log. When the export is queued it is handed to the engine through a temporary file of
mode 0600 (``encryptionPasswordFile``), which is overwritten and removed as soon as the engine
has answered. A forgotten password cannot be recovered; the row says so.
"""

from __future__ import annotations

import os
import tempfile
from pathlib import Path

from PySide6.QtWidgets import QCheckBox, QFormLayout, QLabel, QLineEdit, QWidget

from ..i18n import tr
from ..design import content_panels as CP

MIN_LENGTH = 12


class EncryptionRows:
    def __init__(self, parent: QWidget) -> None:
        self.enable = QCheckBox(tr("Protect with a password"), parent)
        self.enable.setObjectName("export.encrypt")
        self.password = QLineEdit(parent)
        self.password.setObjectName("export.encryptPassword")
        self.password.setEchoMode(QLineEdit.EchoMode.Password)
        self.password.setPlaceholderText(tr("Password"))
        self.confirm = QLineEdit(parent)
        self.confirm.setObjectName("export.encryptConfirm")
        self.confirm.setEchoMode(QLineEdit.EchoMode.Password)
        self.confirm.setPlaceholderText(tr("Repeat the password"))
        self.note = QLabel(tr("A forgotten password cannot be recovered. Only CFA4 opens the protected file."), parent)
        self.note.setObjectName("export.encryptNote")
        self.note.setWordWrap(True)
        self.warning = QLabel(tr("Short password: use at least 12 characters."), parent)
        self.warning.setObjectName("export.encryptWarning")
        self.warning.setStyleSheet(f"color: {CP.WARN_AMBER_ENCRYPTION}")
        self.warning.setVisible(False)
        self.password.textChanged.connect(lambda _t: self.warning.setVisible(self.weak()))
        self.enable.setEnabled(False)
        self.enable.toggled.connect(lambda _on: self.sync(self.enable.isEnabled()))
        self.sync(False)

    def add_to(self, form: QFormLayout) -> None:
        form.addRow("", self.enable)
        form.addRow("", self.password)
        form.addRow("", self.confirm)
        form.addRow("", self.warning)
        form.addRow("", self.note)

    def sync(self, allowed: bool) -> None:
        """``allowed``: the format writes one file (not HLS, a DCP or IMF package, a disc folder)."""
        if not allowed and self.enable.isChecked():
            self.enable.setChecked(False)
        self.enable.setEnabled(allowed)
        on = allowed and self.enable.isChecked()
        for w in (self.password, self.confirm, self.note):
            w.setEnabled(on)
        self.warning.setVisible(self.weak())

    def active(self) -> bool:
        return self.enable.isEnabled() and self.enable.isChecked()

    def problem(self) -> str:
        """Why the export cannot be queued with this password, or ``""``."""
        if not self.active():
            return ""
        text = self.password.text()
        if not text:
            return tr("Enter a password.")
        if text != self.confirm.text():
            return tr("The passwords do not match.")
        return ""

    def weak(self) -> bool:
        return self.active() and 0 < len(self.password.text()) < MIN_LENGTH

    def write_file(self) -> Path:
        """The password in a new private file (the engine reads its first line)."""
        fd, name = tempfile.mkstemp(prefix="cfa4-pw-")
        try:
            os.write(fd, self.password.text().encode("utf-8") + b"\n")
        finally:
            os.close(fd)
        return Path(name)

    def clear(self) -> None:
        self.password.clear()
        self.confirm.clear()


def wipe(path: Path) -> None:
    """Overwrite a password file with zeros, then remove it."""
    try:
        size = path.stat().st_size
        with open(path, "r+b") as f:
            f.write(b"\0" * size)
            f.flush()
            os.fsync(f.fileno())
    except OSError:
        pass
    try:
        path.unlink()
    except OSError:
        pass
