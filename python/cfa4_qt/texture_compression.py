"""Tools ▸ Texture Compression: backends, GPU capabilities, compression jobs and asset validation.

CFA4-TECH-INTEL-TSNC-001 (R13, P9b). Every control drives an engine command (``texture.backends``,
``texture.capabilities``, ``texture.encode``, ``texture.cancel``, ``texture.validate``); the engine owns the
status of each backend, so this panel never decides what is supported. An engine error is shown in the
panel and the panel keeps working (never crash).
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtWidgets import (
    QComboBox,
    QDialog,
    QDialogButtonBox,
    QFormLayout,
    QGroupBox,
    QLabel,
    QLineEdit,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from .design import content_panels as CP
from .i18n import N_, fmt, tr

Execute = Callable[..., Any]

# the engine's status words, translated here (the engine stays English)
STATUS = {
    "SUPPORTED": N_("Supported"),
    "SUPPORTED_WITH_LIMITATIONS": N_("Supported with limitations"),
    "EXPERIMENTAL": N_("Experimental"),
    "UNSUPPORTED": N_("Unsupported"),
    "BLOCKED_LICENSE": N_("Blocked: not permitted"),
    "BLOCKED_RUNTIME": N_("Blocked: worker missing"),
}
VENDORS = ("intel", "nvidia", "amd", "other")
VENDOR_NAMES = {"intel": "Intel", "nvidia": "NVIDIA", "amd": "AMD", "other": N_("Other")}
MAX_SHOWN = 64


def status_text(word: Any) -> str:
    """The shown text of an engine status word; an unknown word is shown as it is, never hidden."""
    text = str(word or "")
    return tr(STATUS[text]) if text in STATUS else text


def dicts(value: Any) -> list[dict[str, Any]]:
    """The dict entries of a reply field; anything else (a number, a string, a missing field) is an empty list."""
    return [v for v in value if isinstance(v, dict)] if isinstance(value, list) else []


def split_list(text: str) -> list[str]:
    """A comma separated entry as a list; empty entries are dropped."""
    return [part.strip() for part in text.split(",") if part.strip()]


class TextureCompressionDialog(QDialog):
    """Non-modal, opened from Tools ▸ Texture Compression…"""

    def __init__(self, execute: Execute, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("dialog.textureCompression")
        self.setWindowTitle(tr("Texture Compression…").rstrip("…"))
        self.resize(680, 720)
        self._execute = execute
        self.job: int | None = None
        outer = QVBoxLayout(self)

        self.error = QLabel("", self)
        self.error.setObjectName("textureCompression.error")
        self.error.setWordWrap(True)
        self.error.setStyleSheet(f"color: {CP.ERROR_SOFT_RED};")
        self.error.hide()
        outer.addWidget(self.error)

        self.backends_box = QGroupBox(tr("Capabilities"), self)
        self.backends_form = QFormLayout(self.backends_box)
        outer.addWidget(self.backends_box)
        self.backend_labels: dict[str, QLabel] = {}

        gpu = QGroupBox(tr("Vendor"), self)
        gpu_form = QFormLayout(gpu)
        self.vendor = QComboBox(gpu)
        self.vendor.setObjectName("textureCompression.vendor")
        for v in VENDORS:
            self.vendor.addItem(tr(VENDOR_NAMES[v]) if v == "other" else VENDOR_NAMES[v], v)
        self.features = QLineEdit(gpu)
        self.features.setObjectName("textureCompression.features")
        self.features.setPlaceholderText(tr("GPU features, comma separated"))
        self.check = QPushButton(tr("Check"), gpu)
        self.check.setObjectName("textureCompression.check")
        self.check.clicked.connect(self.check_capabilities)
        gpu_form.addRow(tr("Vendor"), self.vendor)
        gpu_form.addRow(self.features)
        gpu_form.addRow(self.check)
        outer.addWidget(gpu)

        job = QGroupBox(tr("Compress"), self)
        job_form = QFormLayout(job)
        self.template = self._line(job, "template", tr("Template manifest"))
        self.sources = self._line(job, "sources", tr("Source files, comma separated"))
        self.store = self._line(job, "store", tr("Store directory"))
        self.staging = self._line(job, "staging", tr("Scratch directory"))
        for edit in (self.template, self.sources, self.store, self.staging):
            job_form.addRow(edit)
        self.start = QPushButton(tr("Start"), job)
        self.start.setObjectName("textureCompression.start")
        self.start.clicked.connect(self.start_job)
        self.cancel = QPushButton(tr("Cancel"), job)
        self.cancel.setObjectName("textureCompression.cancel")
        self.cancel.setEnabled(False)
        self.cancel.clicked.connect(self.cancel_job)
        job_form.addRow(self.start)
        job_form.addRow(self.cancel)
        self.job_state = QLabel("", job)
        self.job_state.setObjectName("textureCompression.jobState")
        self.job_state.setWordWrap(True)
        job_form.addRow(self.job_state)
        outer.addWidget(job)

        check = QGroupBox(tr("Validate"), self)
        check_form = QFormLayout(check)
        self.manifest = self._line(check, "manifest", tr("Manifest file"))
        self.validate_button = QPushButton(tr("Validate"), check)
        self.validate_button.setObjectName("textureCompression.validate")
        self.validate_button.clicked.connect(self.validate)
        self.validation = QLabel("", check)
        self.validation.setObjectName("textureCompression.validation")
        self.validation.setWordWrap(True)
        check_form.addRow(self.manifest)
        check_form.addRow(self.validate_button)
        check_form.addRow(self.validation)
        outer.addWidget(check)

        buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Close, self)
        self.refresh_button = QPushButton(tr("Refresh"), self)
        self.refresh_button.setObjectName("textureCompression.refresh")
        buttons.addButton(self.refresh_button, QDialogButtonBox.ButtonRole.ActionRole)
        self.refresh_button.clicked.connect(self.refresh)
        buttons.rejected.connect(self.close)
        outer.addWidget(buttons)

    def _line(self, parent: QWidget, name: str, placeholder: str) -> QLineEdit:
        edit = QLineEdit(parent)
        edit.setObjectName(f"textureCompression.{name}")
        edit.setPlaceholderText(placeholder)
        return edit

    # ----- engine -----
    def _show_error(self, message: str) -> None:
        self.error.setText(fmt("The engine did not answer: {message}", message=message))
        self.error.show()

    def refresh(self) -> None:
        self._execute("texture.backends", {}, on_reply=lambda r, _b: self.set_backends(r), on_error=self._show_error)

    def check_capabilities(self) -> None:
        params = {"vendor": self.vendor.currentData(), "features": split_list(self.features.text())}
        self._execute(
            "texture.capabilities", params, on_reply=lambda r, _b: self.set_backends(r), on_error=self._show_error
        )

    def start_job(self) -> None:
        template = self.template.text().strip()
        params: dict[str, Any] = {
            "templatePath": template,
            "sources": split_list(self.sources.text()),
            "store": self.store.text().strip(),
            "staging": self.staging.text().strip(),
        }
        self._execute("texture.encode", params, on_reply=lambda r, _b: self.set_started(r), on_error=self._show_error)

    def cancel_job(self) -> None:
        if self.job is not None:
            self._execute("texture.cancel", {"job": self.job}, on_reply=lambda _r, _b: None, on_error=self._show_error)

    def validate(self) -> None:
        self._execute(
            "texture.validate",
            {"manifest": self.manifest.text().strip()},
            on_reply=lambda r, _b: self.set_validation(r),
            on_error=self._show_error,
        )

    # ----- view -----
    def set_started(self, result: Any) -> None:
        self.error.hide()
        job = result.get("job") if isinstance(result, dict) else None
        if isinstance(job, int) and not isinstance(job, bool):
            self.job = job
            self.cancel.setEnabled(True)
            self.job_state.setText(fmt("Compression job {job} started", job=job))

    def set_validation(self, result: Any) -> None:
        self.error.hide()
        if not isinstance(result, dict):
            return
        problems = dicts(result.get("problems"))
        if result.get("valid") is True and not problems:
            self.validation.setText(fmt("Valid: {files} files checked", files=int(result.get("files") or 0)))
        else:
            shown = "\n".join(f"{p.get('file', '')}: {p.get('problem', '')}" for p in problems[:MAX_SHOWN])
            self.validation.setText(
                fmt("Not valid: {count} problems", count=len(problems)) + (f"\n{shown}" if shown else "")
            )

    def set_backends(self, result: Any) -> None:
        self.error.hide()
        backends = result.get("backends") if isinstance(result, dict) else None
        while self.backends_form.rowCount() > 0:
            self.backends_form.removeRow(0)
        self.backend_labels.clear()
        for b in dicts(backends)[:MAX_SHOWN]:
            bid = str(b.get("id") or "")
            lines = [status_text(b.get("status"))]
            if b.get("version"):
                lines.append(f"{tr('Version')}: {b['version']}")
            licence = b.get("licence")
            if isinstance(licence, dict) and licence.get("spdx"):
                lines.append(f"{tr('Licence')}: {licence['spdx']}")
            raw = b.get("missingRequiredFeatures")
            missing = [str(m) for m in raw] if isinstance(raw, list) else []
            if missing:
                lines.append(fmt("Missing GPU features: {features}", features=", ".join(missing)))
            label = QLabel("\n".join(lines), self.backends_box)
            label.setObjectName(f"textureCompression.{bid}.status")
            label.setWordWrap(True)
            self.backend_labels[bid] = label
            self.backends_form.addRow(bid, label)
