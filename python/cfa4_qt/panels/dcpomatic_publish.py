"""Tools ▸ Video Tools ▸ Publish ▸ DCP with DCP-o-matic…: a DCP from any video file on the
computer (plan CFA4-DCPOMATIC-001 phase 4, D3 a; owner decision D6: CFA4's design, never
DCP-o-matic's own window).

The window starts with a file chooser, then shows the DCP rows of the Export window in the same
form layout: the video file (and, for 3D, the right-eye file: DCP-o-matic takes the two eyes as
two files), the folder the DCP-o-matic film folder is made in and its name, resolution, container,
content kind, frame rate, the sound language (required: without it DCP-o-matic marks the sound
en-US, plan CFA4-DCPOMATIC-002 K3), an optional subtitle file and its language, and the DCP-o-matic rows
(:class:`~.dcpomatic_rows.DcpomaticRows`). Make DCP runs the engine's ``dcpomatic.makeDcp`` as a
background job; its progress and status show here (``jobs.list``), Cancel stops it
(``jobs.cancel``). The window holds no logic: the engine checks the request and answers.

Automation ids: ``publish.dcpomatic`` (the window), ``publish.content``, ``publish.contentBrowse``,
``publish.threeD``, ``publish.rightEye``, ``publish.rightEyeBrowse``, ``publish.folder``,
``publish.folderBrowse``, ``publish.name``, ``publish.resolution``, ``publish.container``,
``publish.contentKind``, ``publish.fps``, ``publish.audioLanguage``, ``publish.subtitles``,
``publish.subtitlesBrowse``, ``publish.subtitleLanguage``,
``publish.dcpomatic.*`` (the shared rows), ``publish.progress``, ``publish.status``,
``publish.make``, ``publish.cancel``, ``publish.close``.
"""

from __future__ import annotations

import os
from pathlib import Path
from typing import Any

from PySide6.QtCore import QTimer
from PySide6.QtWidgets import (
    QCheckBox,
    QComboBox,
    QDialog,
    QDialogButtonBox,
    QFileDialog,
    QFormLayout,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QProgressBar,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, fmt, tr
from .dcpomatic_rows import DcpomaticRows, unavailable_reason
from .export import DCP_LANGUAGES

RESOLUTIONS = (("2k", N_("2K")), ("4k", N_("4K")))
# DCP-o-matic 2.18.51's containers (`Container` in crates/dcpomatic): id, label
CONTAINERS = (
    ("flat", N_("Flat (1.85:1)")),
    ("scope", N_("Scope (2.39:1)")),
    ("1.78", N_("16:9 (1.78:1)")),
    ("1.66", "1.66:1"),
    ("1.38", "1.38:1"),
    ("1.37", N_("Academy (1.37:1)")),
    ("1.33", N_("4:3 (1.33:1)")),
    ("1.19", "1.19:1"),
)
KINDS = (
    ("feature", N_("Feature")),
    ("short", N_("Short")),
    ("trailer", N_("Trailer")),
    ("teaser", N_("Teaser")),
    ("advertisement", N_("Advertisement")),
    ("test", N_("Test")),
    ("transitional", N_("Transitional")),
    ("rating", N_("Rating")),
    ("policy", N_("Policy")),
    ("psa", N_("Public service announcement")),
)
FPS: tuple[tuple[Any, str], ...] = ((None, N_("From the content")), (24, "24"), (25, "25"), (30, "30"), (48, "48"), (50, "50"), (60, "60"))
VIDEO_FILTER = N_("Video files")
VIDEO_PATTERNS = "*.mov *.mp4 *.m4v *.mkv *.mxf *.avi *.webm *.mts *.m2ts *.ts *.mpg *.y4m *.dpx *.tif *.tiff *.png"
POLL_MS = 500


def _row(edit: QWidget, button: QPushButton) -> QHBoxLayout:
    row = QHBoxLayout()
    row.addWidget(edit, 1)
    row.addWidget(button)
    return row


class PublishDcpDialog(QDialog):
    """A DCP from a video file with the DCP-o-matic CFA4 ships."""

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.job: int | None = None
        self.film_dir = ""
        self.setObjectName("publish.dcpomatic")
        self.setWindowTitle(tr("DCP with DCP-o-matic"))
        self.content = QLineEdit(self)
        self.content.setObjectName("publish.content")
        content_browse = QPushButton(tr("Browse…"), self)
        content_browse.setObjectName("publish.contentBrowse")
        content_browse.clicked.connect(lambda: self._browse_video(self.content))
        self.three_d = QCheckBox(tr("3D: the file above is the left eye, the right eye is a second file"), self)
        self.three_d.setObjectName("publish.threeD")
        self.right_eye = QLineEdit(self)
        self.right_eye.setObjectName("publish.rightEye")
        self.right_browse = QPushButton(tr("Browse…"), self)
        self.right_browse.setObjectName("publish.rightEyeBrowse")
        self.right_browse.clicked.connect(lambda: self._browse_video(self.right_eye))
        self.folder = QLineEdit(self)
        self.folder.setObjectName("publish.folder")
        folder_browse = QPushButton(tr("Browse…"), self)
        folder_browse.setObjectName("publish.folderBrowse")
        folder_browse.clicked.connect(self._browse_folder)
        self.name = QLineEdit(self)
        self.name.setObjectName("publish.name")
        self.name.setPlaceholderText(tr("The film name; the DCP folder gets its ISDCF name"))
        self.resolution = self._combo("publish.resolution", RESOLUTIONS)
        self.container = self._combo("publish.container", CONTAINERS)
        self.kind = self._combo("publish.contentKind", KINDS)
        self.fps = self._combo("publish.fps", FPS)
        self.audio_language = self._language("publish.audioLanguage", tr("Required (RFC 5646 tag, e.g. hu-HU)"))
        self.subtitle_language = self._language("publish.subtitleLanguage", tr("As the sound (RFC 5646 tag, e.g. en-US)"))
        self.subtitles = QLineEdit(self)
        self.subtitles.setObjectName("publish.subtitles")
        self.subtitles.setPlaceholderText(tr("Optional: .srt, .ssa, .ass or DCP subtitle .xml"))
        subtitles_browse = QPushButton(tr("Browse…"), self)
        subtitles_browse.setObjectName("publish.subtitlesBrowse")
        subtitles_browse.clicked.connect(self._browse_subtitles)
        self.rows = DcpomaticRows(self, "publish")

        form = QFormLayout()
        form.addRow(tr("Video file"), _row(self.content, content_browse))
        form.addRow("", self.three_d)
        self.right_row = _row(self.right_eye, self.right_browse)
        form.addRow(tr("Right eye"), self.right_row)
        form.addRow(tr("Location"), _row(self.folder, folder_browse))
        form.addRow(tr("Film name"), self.name)
        form.addRow(tr("DCP resolution"), self.resolution)
        form.addRow(tr("DCP container"), self.container)
        form.addRow(tr("Content kind"), self.kind)
        form.addRow(tr("Frame rate"), self.fps)
        form.addRow(tr("Sound language"), self.audio_language)
        form.addRow(tr("Subtitles"), _row(self.subtitles, subtitles_browse))
        form.addRow(tr("Subtitle language"), self.subtitle_language)
        self.rows.add_to(form)
        self.form = form

        self.progress = QProgressBar(self)
        self.progress.setObjectName("publish.progress")
        self.progress.setRange(0, 1000)
        self.progress.setValue(0)
        self.status = QLabel(self)
        self.status.setObjectName("publish.status")
        self.status.setWordWrap(True)
        buttons = QDialogButtonBox(self)
        self.make_button = buttons.addButton(tr("Make DCP"), QDialogButtonBox.ButtonRole.AcceptRole)
        self.make_button.setObjectName("publish.make")
        self.cancel_button = buttons.addButton(tr("Cancel"), QDialogButtonBox.ButtonRole.RejectRole)
        self.cancel_button.setObjectName("publish.cancel")
        self.cancel_button.setEnabled(False)
        close = buttons.addButton(QDialogButtonBox.StandardButton.Close)
        close.setObjectName("publish.close")
        close.setText(tr("Close"))
        self.make_button.clicked.connect(self.make)
        self.cancel_button.clicked.connect(self.cancel)
        close.clicked.connect(self.close)

        lay = QVBoxLayout(self)
        lay.addLayout(form)
        lay.addWidget(self.progress)
        lay.addWidget(self.status)
        lay.addWidget(buttons)
        self.three_d.toggled.connect(self._three_d_toggled)
        self.content.textChanged.connect(self._content_changed)
        self._three_d_toggled(False)
        self._poll = QTimer(self)
        self._poll.setInterval(POLL_MS)
        self._poll.timeout.connect(self._poll_job)
        self.resize(640, 0)

    def _combo(self, name: str, choices: tuple[tuple[Any, str], ...]) -> QComboBox:
        c = QComboBox(self)
        c.setObjectName(name)
        for key, label in choices:
            c.addItem(tr(label), key)
        return c

    def _language(self, name: str, hint: str) -> QComboBox:
        c = QComboBox(self)
        c.setObjectName(name)
        c.setEditable(True)
        c.addItems(DCP_LANGUAGES)
        line = c.lineEdit()
        if line is not None:
            line.setPlaceholderText(hint)
        return c

    # ----- opening -----
    def open_with_file(self, choose: bool = True) -> None:
        """Show the window; with ``choose`` (the menu item), the file chooser comes first."""
        self.show()
        self.raise_()
        self.activateWindow()
        self.refresh_status()
        if choose and not self.content.text().strip():
            self._browse_video(self.content)

    def refresh_status(self) -> None:
        self.engine.execute("dcpomatic.status", {}, on_reply=lambda r, _b: self.show_status(r), on_error=lambda m: self.show_status({"available": False, "error": m}))

    def show_status(self, status: Any) -> None:
        why = unavailable_reason(status)
        busy = self.job is not None
        self.make_button.setEnabled(not why and not busy)
        self.make_button.setToolTip(why)
        if why and not busy:
            self.status.setText(why)

    # ----- choosing files -----
    def _browse_video(self, edit: QLineEdit) -> None:
        start = os.path.dirname(edit.text()) or os.path.expanduser("~")
        path, _f = QFileDialog.getOpenFileName(self, tr("Video file"), start, f"{tr(VIDEO_FILTER)} ({VIDEO_PATTERNS});;{tr('All files')} (*)")
        if path:
            edit.setText(path)

    def _browse_folder(self) -> None:
        path = QFileDialog.getExistingDirectory(self, tr("Location"), self.folder.text() or os.path.expanduser("~"))
        if path:
            self.folder.setText(path)

    def _browse_subtitles(self) -> None:
        path, _f = QFileDialog.getOpenFileName(self, tr("Subtitles"), os.path.dirname(self.subtitles.text()), f"{tr('Subtitles')} (*.srt *.ssa *.ass *.xml);;{tr('All files')} (*)")
        if path:
            self.subtitles.setText(path)

    def _content_changed(self, text: str) -> None:
        """A chosen file fills the folder (its own) and the name (its stem) while they are empty."""
        p = Path(os.path.expanduser(text.strip()))
        if not text.strip():
            return
        if not self.folder.text().strip():
            self.folder.setText(str(p.parent))
        if not self.name.text().strip():
            self.name.setText(p.stem)

    def _three_d_toggled(self, on: bool) -> None:
        self.form.setRowVisible(self.right_row, on)

    # ----- running -----
    def params(self) -> dict[str, Any]:
        """``dcpomatic.makeDcp``'s parameters from the rows (the engine checks them)."""
        left = os.path.expanduser(self.content.text().strip())
        name = self.name.text().strip()
        output = os.path.join(os.path.expanduser(self.folder.text().strip()), name) if name else ""
        content: list[Any]
        if self.three_d.isChecked():
            content = [{"path": left, "eye": "left"}, {"path": os.path.expanduser(self.right_eye.text().strip()), "eye": "right"}]
        else:
            content = [left]
        p: dict[str, Any] = {
            "content": content,
            "output": output,
            "name": name,
            "contentKind": self.kind.currentData(),
            "resolution": self.resolution.currentData(),
            "container": self.container.currentData(),
            "threeD": self.three_d.isChecked(),
            **self.rows.params(),
        }
        if self.fps.currentData() is not None:
            p["fps"] = self.fps.currentData()
        p["audioLanguage"] = self.audio_language.currentText().strip()
        if self.subtitle_language.currentText().strip():
            p["subtitleLanguage"] = self.subtitle_language.currentText().strip()
        subtitles = self.subtitles.text().strip()
        if subtitles:
            p["subtitles"] = [os.path.expanduser(subtitles)]
        return p

    def make(self) -> None:
        p = self.params()
        if not self.content.text().strip():
            self.status.setText(tr("Choose the video file."))
            return
        if not p["output"]:
            self.status.setText(tr("Choose the location and the film name."))
            return
        if self.three_d.isChecked() and not self.right_eye.text().strip():
            self.status.setText(tr("Choose the right-eye file."))
            return
        if not p["audioLanguage"]:
            self.status.setText(tr("Choose the sound language: without it DCP-o-matic would mark the sound as English (en-US)."))
            return
        self.make_button.setEnabled(False)
        self.status.setText(tr("Starting DCP-o-matic…"))
        self.engine.execute("dcpomatic.makeDcp", p, on_reply=self._started, on_error=self._failed)

    def _started(self, r: Any, _b: bytes | None) -> None:
        job = r.get("job") if isinstance(r, dict) else None
        if not isinstance(job, int) or isinstance(job, bool):
            self._failed(tr("The engine did not start a job."))
            return
        self.job = job
        self.film_dir = str(r.get("filmDir") or "")
        self.cancel_button.setEnabled(True)
        self.progress.setValue(0)
        note = r.get("keepFilmDir")
        if note:
            self.status.setText(tr("Keep the DCP-o-matic film folder: the content keys are only there, and every KDM is made from it."))
        self._poll.start()

    def _failed(self, message: str) -> None:
        self.job = None
        self._poll.stop()
        self.cancel_button.setEnabled(False)
        self.make_button.setEnabled(True)
        self.status.setText(str(message))

    def _poll_job(self) -> None:
        if self.job is None:
            self._poll.stop()
            return
        self.engine.execute("jobs.list", {}, on_reply=self._show_jobs, on_error=lambda _m: None)

    def _show_jobs(self, jobs: Any, _b: bytes | None) -> None:
        job = next((j for j in jobs if isinstance(j, dict) and j.get("id") == self.job), None) if isinstance(jobs, list) else None
        if job is None:
            return
        progress = job.get("progress")
        if isinstance(progress, (int, float)) and not isinstance(progress, bool):
            self.progress.setValue(round(max(0.0, min(1.0, float(progress))) * 1000))
        status = str(job.get("status") or "")
        if status:
            self.status.setText(status)
        if not job.get("finished"):
            return
        self._poll.stop()
        self.job = None
        self.cancel_button.setEnabled(False)
        self.make_button.setEnabled(True)
        got = job.get("result")
        result: dict[str, Any] = got if isinstance(got, dict) else {}
        error = result.get("error")
        if error == "cancelled":
            self.status.setText(tr("Cancelled"))
        elif error:
            self.status.setText(str(error))
        else:
            self.progress.setValue(1000)
            self.status.setText(fmt("DCP made: {path}", path=str(result.get("path") or self.film_dir)))

    def cancel(self) -> None:
        if self.job is not None:
            self.engine.execute("jobs.cancel", {"job": self.job}, on_reply=lambda _r, _b: None, on_error=self.status.setText)

    def closeEvent(self, event: Any) -> None:  # noqa: N802 (Qt)
        # a running DCP-o-matic job keeps running (the Tasks panel shows it); the window only hides
        # and goes on following it, so reopening shows where it is
        if self.job is None:
            self._poll.stop()
        super().closeEvent(event)
