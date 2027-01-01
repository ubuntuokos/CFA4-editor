"""The speech model before the first Transcribe (gaps.md G19).

The release packages are built with speech-to-text, but the Whisper model is never bundled. When
Transcribe finds no installed model, this dialog shows the engine's record of the default model
(``transcript.models``: size, licence, source); only after the user ticks the licence acceptance
does **Download the speech model** run ``transcript.downloadModel`` with ``licenseAccepted: true``
(the engine refuses without it). The command is ``human_only`` (R5.12): only this person's click runs
it, and the control channel cannot operate the two widgets. Then the transcription starts with that model.

The choice of what to do is in :mod:`cfa4_qt.speech_models` (no Qt), tested in the plain Python job. Automation ids: ``speechModel.info``, ``speechModel.acceptLicence``,
``speechModel.download``, ``speechModel.cancel``, ``speechModel.status``.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtWidgets import QCheckBox, QDialog, QHBoxLayout, QLabel, QPushButton, QVBoxLayout, QWidget

from .human_only import HUMAN_ONLY_PROPERTY
from .i18n import tr
from .speech_models import describe


class SpeechModelDialog(QDialog):
    """Ask for the licence, download the model, then call ``on_ready(model_id)``."""

    def __init__(
        self, engine: Any, model: dict[str, Any], on_ready: Callable[[str], None], parent: QWidget | None = None
    ) -> None:
        super().__init__(parent)
        self.setObjectName("speechModel")
        self.setWindowTitle(tr("Speech model"))
        self.engine = engine
        self.model = model
        self.on_ready = on_ready
        lay = QVBoxLayout(self)
        name = QLabel(str(model.get("name") or model.get("id") or ""), self)
        name.setObjectName("speechModel.name")
        lay.addWidget(name)
        self.info = QLabel(describe(model), self)
        self.info.setObjectName("speechModel.info")
        self.info.setWordWrap(True)
        lay.addWidget(self.info)
        source = str(model.get("source") or "")
        if source:
            src = QLabel(f"{tr('Source:')} {source}", self)
            src.setObjectName("speechModel.source")
            src.setWordWrap(True)
            lay.addWidget(src)
        self.accept_licence = QCheckBox(tr("I have read the model's licence and accept it"), self)
        self.accept_licence.setObjectName("speechModel.acceptLicence")
        self.accept_licence.setProperty(HUMAN_ONLY_PROPERTY, True)
        self.accept_licence.toggled.connect(self._refresh)
        lay.addWidget(self.accept_licence)
        self.status = QLabel("", self)
        self.status.setObjectName("speechModel.status")
        self.status.setWordWrap(True)
        lay.addWidget(self.status)
        row = QHBoxLayout()
        row.addStretch(1)
        self.cancel = QPushButton(tr("Cancel"), self)
        self.cancel.setObjectName("speechModel.cancel")
        self.cancel.clicked.connect(self.reject)
        row.addWidget(self.cancel)
        self.download = QPushButton(tr("Download the speech model"), self)
        self.download.setObjectName("speechModel.download")
        self.download.setProperty(HUMAN_ONLY_PROPERTY, True)
        self.download.clicked.connect(self.run_download)
        row.addWidget(self.download)
        lay.addLayout(row)
        self._busy = False
        self._refresh()

    def _refresh(self, *_args: Any) -> None:
        self.download.setEnabled(self.accept_licence.isChecked() and not self._busy)

    def run_download(self) -> None:
        if not self.accept_licence.isChecked():
            self.status.setText(tr("Accept the licence first."))
            return
        self._busy = True
        self._refresh()
        self.status.setText(tr("Downloading the speech model…"))
        model_id = str(self.model.get("id") or "")

        def done(_result: Any, _blob: bytes | None) -> None:
            self._busy = False
            self.status.setText(tr("The speech model was downloaded."))
            self.accept()
            self.on_ready(model_id)

        def failed(message: str) -> None:
            self._busy = False
            self.status.setText(message)
            self._refresh()

        self.engine.execute_human(
            "transcript.downloadModel", {"model": model_id, "licenseAccepted": True}, on_reply=done, on_error=failed
        )
