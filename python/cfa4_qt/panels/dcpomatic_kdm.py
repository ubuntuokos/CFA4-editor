"""Create KDM… (Tools ▸ Video Tools ▸ Publish and File ▸ Export): KDMs for an encrypted DCP that
DCP-o-matic made (plan CFA4-DCPOMATIC-001 phases 3 and 4, D4).

The window follows File ▸ Load KDM… (``kdm_dialog.py``): the same form of path rows with Browse…,
a result box and a button row. The user picks the DCP-o-matic film folder of the encrypted DCP (the
content keys are only there), the projector's certificate and the folder for the KDM files, and
sets the cinema, screen, validity (UTC), formulation, trusted devices and the forensic-marking
switches. The engine's ``dcpomatic.makeKdm`` makes them; the window lists the files it wrote. It
never reads or shows a key.

Automation ids: ``createKdm`` (the window), ``createKdm.film``, ``createKdm.filmBrowse``,
``createKdm.certificate``, ``createKdm.certificateBrowse``, ``createKdm.output``,
``createKdm.outputBrowse``, ``createKdm.cinema``, ``createKdm.screen``, ``createKdm.fromNow``,
``createKdm.validFrom``, ``createKdm.validForCount``, ``createKdm.validForUnit``,
``createKdm.formulation``, ``createKdm.trustedDevices``, ``createKdm.trustedDevicesBrowse``,
``createKdm.noForensicPicture``, ``createKdm.noForensicAudio``, ``createKdm.result``,
``createKdm.create``, ``createKdm.close``.
"""

from __future__ import annotations

import os
from typing import Any

from PySide6.QtCore import QDateTime, QTimeZone
from PySide6.QtWidgets import (
    QCheckBox,
    QComboBox,
    QDateTimeEdit,
    QDialog,
    QDialogButtonBox,
    QFileDialog,
    QFormLayout,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QPlainTextEdit,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, fmt, tr
from .dcpomatic_rows import unavailable_reason
from ..interaction.spin import CalcSpinBox

UNITS = (("hours", N_("hours")), ("days", N_("days")), ("weeks", N_("weeks")), ("years", N_("years")))
FORMULATIONS = (
    ("modifiedTransitional1", N_("Modified Transitional 1")),
    ("multipleModifiedTransitional1", N_("Multiple Modified Transitional 1")),
    ("dciAny", N_("DCI Any")),
    ("dciSpecific", N_("DCI Specific")),
)
CERTIFICATES = "*.pem *.crt *.cer"


def describe(r: Any) -> str:
    """``dcpomatic.makeKdm``'s reply as text: how many KDMs, then one path per line."""
    got = r.get("kdms") if isinstance(r, dict) else None
    kdms: list[Any] = got if isinstance(got, list) else []
    return "\n".join([fmt("{count} KDMs made", count=len(kdms)), *(str(k) for k in kdms)])


class CreateKdmDialog(QDialog):
    """KDMs for an encrypted DCP-o-matic DCP."""

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.setObjectName("createKdm")
        self.setWindowTitle(tr("Create KDM"))
        form = QFormLayout()
        self.film = self._path_row(form, "createKdm.film", tr("DCP-o-matic film folder"), folder=True)
        self.certificate = self._path_row(form, "createKdm.certificate", tr("Projector certificate"), filt=f"{tr('Certificates')} ({CERTIFICATES})")
        self.output = self._path_row(form, "createKdm.output", tr("KDM folder"), folder=True)
        self.cinema = QLineEdit(self)
        self.cinema.setObjectName("createKdm.cinema")
        form.addRow(tr("Cinema"), self.cinema)
        self.screen_name = QLineEdit(self)
        self.screen_name.setObjectName("createKdm.screen")
        form.addRow(tr("Cinema screen"), self.screen_name)
        self.from_now = QCheckBox(tr("Valid from now"), self)
        self.from_now.setObjectName("createKdm.fromNow")
        self.from_now.setChecked(True)
        self.valid_from = QDateTimeEdit(self)
        self.valid_from.setObjectName("createKdm.validFrom")
        self.valid_from.setTimeZone(QTimeZone.utc())
        self.valid_from.setDisplayFormat("yyyy-MM-dd HH:mm:ss 'UTC'")
        self.valid_from.setDateTime(QDateTime.currentDateTimeUtc())
        self.valid_from.setEnabled(False)
        self.from_now.toggled.connect(lambda on: self.valid_from.setEnabled(not on))
        from_row = QHBoxLayout()
        from_row.addWidget(self.from_now)
        from_row.addWidget(self.valid_from, 1)
        form.addRow(tr("Valid from"), from_row)
        self.valid_count = CalcSpinBox(self)
        self.valid_count.setObjectName("createKdm.validForCount")
        self.valid_count.setRange(1, 10_000)
        self.valid_count.setValue(7)
        self.valid_unit = QComboBox(self)
        self.valid_unit.setObjectName("createKdm.validForUnit")
        for key, label in UNITS:
            self.valid_unit.addItem(tr(label), key)
        self.valid_unit.setCurrentIndex(self.valid_unit.findData("days"))
        for_row = QHBoxLayout()
        for_row.addWidget(self.valid_count)
        for_row.addWidget(self.valid_unit, 1)
        form.addRow(tr("Valid for"), for_row)
        self.formulation = QComboBox(self)
        self.formulation.setObjectName("createKdm.formulation")
        for key, label in FORMULATIONS:
            self.formulation.addItem(tr(label), key)
        form.addRow(tr("Formulation"), self.formulation)
        self.trusted = self._path_row(form, "createKdm.trustedDevices", tr("Trusted devices"), filt=f"{tr('Certificates')} ({CERTIFICATES})", many=True)
        self.trusted.setPlaceholderText(tr("Optional: certificate files, separated by ;"))
        self.no_forensic_picture = QCheckBox(tr("Turn off forensic marking of the picture"), self)
        self.no_forensic_picture.setObjectName("createKdm.noForensicPicture")
        self.no_forensic_audio = QCheckBox(tr("Turn off forensic marking of the sound"), self)
        self.no_forensic_audio.setObjectName("createKdm.noForensicAudio")
        form.addRow("", self.no_forensic_picture)
        form.addRow("", self.no_forensic_audio)
        note = QLabel(tr("The content keys stay in the film folder; CFA4 never copies or shows them."), self)
        note.setWordWrap(True)
        self.report = QPlainTextEdit(self)
        self.report.setObjectName("createKdm.result")
        self.report.setReadOnly(True)
        buttons = QDialogButtonBox(self)
        self.create_button = buttons.addButton(tr("Create KDM"), QDialogButtonBox.ButtonRole.AcceptRole)
        self.create_button.setObjectName("createKdm.create")
        close = buttons.addButton(QDialogButtonBox.StandardButton.Close)
        close.setObjectName("createKdm.close")
        close.setText(tr("Close"))
        self.create_button.clicked.connect(self.create_kdms)
        close.clicked.connect(self.reject)
        lay = QVBoxLayout(self)
        lay.addLayout(form)
        lay.addWidget(note)
        lay.addWidget(self.report, 1)
        lay.addWidget(buttons)
        self.resize(640, 520)

    def _path_row(self, form: QFormLayout, name: str, label: str, folder: bool = False, filt: str = "", many: bool = False) -> QLineEdit:
        edit = QLineEdit(self)
        edit.setObjectName(name)
        browse = QPushButton(tr("Browse…"), self)
        browse.setObjectName(f"{name}Browse")
        browse.clicked.connect(lambda _c=False: self._browse(edit, label, folder, filt, many))
        row = QHBoxLayout()
        row.addWidget(edit, 1)
        row.addWidget(browse)
        form.addRow(label, row)
        return edit

    def _browse(self, edit: QLineEdit, title: str, folder: bool, filt: str, many: bool) -> None:
        start = edit.text().split(";")[0].strip() or os.path.expanduser("~")
        if folder:
            path = QFileDialog.getExistingDirectory(self, title, start)
            if path:
                edit.setText(path)
        elif many:
            paths, _f = QFileDialog.getOpenFileNames(self, title, os.path.dirname(start), f"{filt};;{tr('All files')} (*)")
            if paths:
                edit.setText(";".join(paths))
        else:
            path, _f = QFileDialog.getOpenFileName(self, title, os.path.dirname(start), f"{filt};;{tr('All files')} (*)")
            if path:
                edit.setText(path)

    def open_window(self) -> None:
        self.show()
        self.raise_()
        self.activateWindow()
        self.engine.execute("dcpomatic.status", {}, on_reply=lambda r, _b: self.show_status(r), on_error=lambda m: self.show_status({"available": False, "error": m}))

    def show_status(self, status: Any) -> None:
        why = unavailable_reason(status)
        if not why and isinstance(status, dict) and not status.get("kdm"):
            why = tr("The DCP-o-matic that comes with CFA4 has no KDM tool.")
        self.create_button.setEnabled(not why)
        self.create_button.setToolTip(why)
        if why:
            self.report.setPlainText(why)

    def params(self) -> dict[str, Any]:
        """``dcpomatic.makeKdm``'s parameters from the rows (the engine checks them)."""
        p: dict[str, Any] = {
            "film": os.path.expanduser(self.film.text().strip()),
            "certificate": os.path.expanduser(self.certificate.text().strip()),
            "output": os.path.expanduser(self.output.text().strip()),
            "validFor": {"count": self.valid_count.value(), "unit": self.valid_unit.currentData()},
            "formulation": self.formulation.currentData(),
            "disableForensicMarkingPicture": self.no_forensic_picture.isChecked(),
            "disableForensicMarkingAudio": self.no_forensic_audio.isChecked(),
        }
        if not self.from_now.isChecked():
            p["validFrom"] = self.valid_from.dateTime().toUTC().toString("yyyy-MM-dd HH:mm:ss")
        for key, edit in (("cinema", self.cinema), ("screen", self.screen_name)):
            if edit.text().strip():
                p[key] = edit.text().strip()
        trusted = [os.path.expanduser(t.strip()) for t in self.trusted.text().split(";") if t.strip()]
        if trusted:
            p["trustedDevices"] = trusted
        return p

    def create_kdms(self) -> None:
        p = self.params()
        if not (p["film"] and p["certificate"] and p["output"]):
            self.report.setPlainText(tr("Choose the film folder, the projector certificate and the KDM folder."))
            return
        self.create_button.setEnabled(False)

        def got(r: Any, _b: bytes | None) -> None:
            self.create_button.setEnabled(True)
            self.report.setPlainText(describe(r))

        def failed(m: str) -> None:
            self.create_button.setEnabled(True)
            self.report.setPlainText(str(m))

        self.engine.execute("dcpomatic.makeKdm", p, on_reply=got, on_error=failed)
