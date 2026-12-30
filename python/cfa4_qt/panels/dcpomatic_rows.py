"""The DCP-o-matic rows shared by the Export window and Publish ▸ DCP with DCP-o-matic… (plan
CFA4-DCPOMATIC-001 phase 4, owner decision D6: DCP-o-matic follows CFA4's design).

The rows are ordinary form rows of the Export window (no DCP-o-matic layout, window or style):
Standard (SMPTE or Interop), Audio channels, Video bit rate and Encrypt, with the note that an
encrypted DCP's film folder must be kept (every KDM is made from it). They hold no logic: their
values become the engine's ``dcpomatic`` parameters (``export.queue.add`` / ``export.resolve``,
``dcpomatic.makeDcp``), and what the engine answers is shown as it is.

``dcpomatic.status`` says whether the DCP-o-matic CFA4 ships is there; :func:`unavailable_reason`
turns its reply into the tooltip of a greyed control.

Automation ids: ``<prefix>.dcpomatic.standard``, ``<prefix>.dcpomatic.audioChannels``,
``<prefix>.dcpomatic.videoBitRate``, ``<prefix>.dcpomatic.encrypt``,
``<prefix>.dcpomatic.encryptNote``.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import QObject, Signal
from PySide6.QtWidgets import QCheckBox, QComboBox, QFormLayout, QLabel, QWidget

from ..export_summary import size
from ..i18n import N_, fmt, tr
from ..interaction.spin import CalcSpinBox

STANDARDS = (("smpte", "SMPTE"), ("interop", "Interop"))  # standard names, not translated
# None: DCP-o-matic's choice (the channels of the content); the even counts a DCP holds
AUDIO_CHANNELS: tuple[tuple[Any, str], ...] = ((None, N_("From the content")), (2, "2"), (6, "6 (5.1)"), (8, "8 (7.1)"), (12, "12"), (16, "16"))
BIT_RATE_MIN, BIT_RATE_MAX = 10, 250  # Mbit/s; 250 is the DCI maximum


def unavailable_reason(status: Any) -> str:
    """Why the DCP-o-matic CFA4 ships cannot be used, from ``dcpomatic.status``; empty when it can."""
    if not isinstance(status, dict):
        return tr("DCP-o-matic status is not known yet.")
    if status.get("available") is True:
        return ""
    if status.get("notInThisPackage") is True:
        # CFA4-DCPOMATIC-002 K5 (D6): the tar, AppImage and Flatpak carry no DCP-o-matic
        return tr("DCP-o-matic is only available in CFA4's .deb package.")
    why = str(status.get("error") or "")
    where = str(status.get("dir") or "")
    text = tr("The DCP-o-matic that comes with CFA4 is missing or damaged.")
    if where:
        text += " " + fmt("Looked in: {dir}", dir=where)
    if why:
        text += " " + why
    return text


class DcpomaticRows(QObject):
    """The four DCP-o-matic rows; ``changed`` fires when one is changed."""

    changed = Signal()

    def __init__(self, parent: QWidget, prefix: str) -> None:
        super().__init__(parent)
        self.form: QFormLayout | None = None  # the form the rows are in (the note's row follows Encrypt)
        self.standard = QComboBox(parent)
        self.standard.setObjectName(f"{prefix}.dcpomatic.standard")
        for key, label in STANDARDS:
            self.standard.addItem(label, key)
        self.standard.setToolTip(tr("Interop is the older packaging some cinema servers still need"))
        self.audio_channels = QComboBox(parent)
        self.audio_channels.setObjectName(f"{prefix}.dcpomatic.audioChannels")
        for value, label in AUDIO_CHANNELS:
            self.audio_channels.addItem(tr(label), value)
        self.bit_rate = CalcSpinBox(parent)
        self.bit_rate.setObjectName(f"{prefix}.dcpomatic.videoBitRate")
        # the minimum minus one shows "Default": DCP-o-matic's own bit rate
        self.bit_rate.setRange(BIT_RATE_MIN - 1, BIT_RATE_MAX)
        self.bit_rate.setSpecialValueText(tr("Default"))
        self.bit_rate.setSuffix(" Mbit/s")
        self.bit_rate.setValue(BIT_RATE_MIN - 1)
        self.encrypt = QCheckBox(tr("Encrypt the DCP (KDMs are needed to play it)"), parent)
        self.encrypt.setObjectName(f"{prefix}.dcpomatic.encrypt")
        self.encrypt_note = QLabel(tr("Keep the DCP-o-matic film folder: the content keys are only there, and every KDM is made from it."), parent)
        self.encrypt_note.setObjectName(f"{prefix}.dcpomatic.encryptNote")
        self.encrypt_note.setWordWrap(True)
        self.standard.currentIndexChanged.connect(self.changed)
        self.audio_channels.currentIndexChanged.connect(self.changed)
        self.bit_rate.valueChanged.connect(self.changed)
        self.encrypt.toggled.connect(self._encrypt_toggled)

    def widgets(self) -> list[QWidget]:
        return [self.standard, self.audio_channels, self.bit_rate, self.encrypt, self.encrypt_note]

    def add_to(self, form: QFormLayout) -> None:
        self.form = form
        form.addRow(tr("DCP standard"), self.standard)
        form.addRow(tr("Audio channels"), self.audio_channels)
        form.addRow(tr("Video bit rate"), self.bit_rate)
        form.addRow("", self.encrypt)
        form.addRow("", self.encrypt_note)
        form.setRowVisible(self.encrypt_note, False)

    def set_shown(self, form: QFormLayout, shown: bool) -> None:
        self.form = form
        for w in self.widgets():
            form.setRowVisible(w, shown)
        if shown:
            form.setRowVisible(self.encrypt_note, self.encrypt.isChecked())

    def _encrypt_toggled(self, on: bool) -> None:
        # the whole form row, never the label alone (a shown label in a hidden row overlaps the next)
        if self.form is not None:
            self.form.setRowVisible(self.encrypt_note, on and self.form.isRowVisible(self.encrypt))
        self.changed.emit()

    def params(self) -> dict[str, Any]:
        """The engine's ``dcpomatic`` object (``standard``, ``encrypt``, and the counts that are set)."""
        p: dict[str, Any] = {"standard": self.standard.currentData(), "encrypt": self.encrypt.isChecked()}
        channels = self.audio_channels.currentData()
        if isinstance(channels, int):
            p["audioChannels"] = channels
        if self.bit_rate.value() >= BIT_RATE_MIN:
            p["videoBitRateMbps"] = self.bit_rate.value()
        return p


def frame_rate_text(rate: Any) -> str:
    """``export.resolve``'s ``dcpomatic.frameRate`` as a warning, when DCP-o-matic drops every
    second frame: it makes a DCP of 24 to 60 fps only, so 96, 100 and 120 fps become 48, 50 and 60
    (plan CFA4-DCPOMATIC-002 K2). Empty when the rates agree."""
    if not isinstance(rate, dict):
        return ""
    source, dcp = rate.get("source"), rate.get("dcp")
    if not isinstance(source, (int, float)) or isinstance(source, bool) or not isinstance(dcp, int) or isinstance(dcp, bool) or dcp <= 0:
        return ""
    if source <= dcp * 1.5:
        return ""
    return fmt("DCP-o-matic makes this DCP at {dcp} fps, dropping every second frame; CFA4's own DCP engine keeps {source} fps",
               dcp=dcp, source=f"{source:g}")


def space_text(space: Any) -> str:
    """``export.resolve``'s ``dcpomatic.space`` as one line: what the master and the DCP need, and
    what is free (said as a problem when it is not enough)."""
    if not isinstance(space, dict):
        return ""
    needed = space.get("neededBytes")
    if not isinstance(needed, int) or isinstance(needed, bool):
        return ""
    text = fmt("Disk space needed: about {size} (intermediate master and DCP)", size=human_bytes(needed))
    free = space.get("freeBytes")
    if isinstance(free, int) and not isinstance(free, bool):
        text += "; " + fmt("{size} free", size=human_bytes(free))
        if space.get("enough") is False:
            text += " – " + tr("not enough")
    return text


def human_bytes(n: int) -> str:
    """Bytes as the engine writes sizes (``format_bytes``: ``1.2 GB``, ``350 MB``, ``12 KB``), with
    the language's decimal separator."""
    b = float(max(0, n))
    if b >= 1e9:
        text = f"{b / 1e9:.1f} GB"
    elif b >= 1e6:
        text = f"{b / 1e6:.0f} MB"
    else:
        text = f"{max(b / 1e3, 1.0):.0f} KB"
    return size(text)
