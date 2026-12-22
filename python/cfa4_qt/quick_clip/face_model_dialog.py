"""The face model before the quick mode first follows faces (Quick Clip F2, CFA4-CFA3-CREATIVE-001 0.4 §3).

The YuNet face model is never bundled. When **Follow faces** finds it missing, this dialog shows the
engine's record (``face.model``: size, licence, source); only after the user ticks the licence
acceptance does **Download the face model** run ``face.downloadModel`` with ``licenseAccepted: true``
(the engine refuses without it). It is the speech model dialog with the face model's texts and
command. Automation ids: ``faceModel.acceptLicence``, ``faceModel.download``, ``faceModel.cancel``,
``faceModel.status``.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtWidgets import QWidget

from ..i18n import fmt, tr
from ..speech_model_dialog import SpeechModelDialog


def describe_face_model(model: dict[str, Any]) -> str:
    """The licence line of the dialog."""
    size = model.get("size")
    kb = f"{size / 1000:.0f}" if isinstance(size, int) and not isinstance(size, bool) and size >= 0 else "?"
    return fmt(
        "The face model ({kb} KB, {licence}) is not downloaded: read the licence, accept it, download it.",
        kb=kb,
        licence=str(model.get("license") or "?"),
    )


class FaceModelDialog(SpeechModelDialog):
    """Ask for the licence, download the face model, then call ``on_ready(model_id)``."""

    def __init__(
        self, engine: Any, model: dict[str, Any], on_ready: Callable[[str], None], parent: QWidget | None = None
    ) -> None:
        super().__init__(engine, model, on_ready, parent)
        self.setObjectName("faceModel")
        self.setWindowTitle(tr("Face model"))
        self.info.setText(describe_face_model(model))
        self.download.setText(tr("Download the face model"))
        for widget, oid in (
            (self.info, "faceModel.info"),
            (self.accept_licence, "faceModel.acceptLicence"),
            (self.status, "faceModel.status"),
            (self.cancel, "faceModel.cancel"),
            (self.download, "faceModel.download"),
        ):
            widget.setObjectName(oid)

    def run_download(self) -> None:
        if not self.accept_licence.isChecked():
            self.status.setText(tr("Accept the licence first."))
            return
        self._busy = True
        self._refresh()
        self.status.setText(tr("Downloading the face model…"))
        model_id = str(self.model.get("id") or "")

        def done(_result: Any, _blob: bytes | None) -> None:
            self._busy = False
            self.status.setText(tr("The face model was downloaded."))
            self.accept()
            self.on_ready(model_id)

        def failed(message: str) -> None:
            self._busy = False
            self.status.setText(message)
            self._refresh()

        self.engine.execute("face.downloadModel", {"licenseAccepted": True}, on_reply=done, on_error=failed)
