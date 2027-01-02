"""Local AI ▸ **Inference Runtime** (MAGNITUDE-RUNTIME-ADOPTION-001 F6).

The page tells the user, up front and without a way to dismiss it, that the local inference
engine is for expert use. It shows what the runtime is, how it is isolated, and which
capabilities are offered (``Experimental``) or not (``Not available``). The enable switch is
OFF and disabled until the engine reports the runtime installed (``aiRuntime.status``) and the
user ticks the expert-use confirmation; then it starts and stops the runtime through
``aiRuntime.start`` (with ``confirmExpert``) and ``aiRuntime.stop``. The page makes no HTTP and no
network call: everything goes through the engine commands. A build whose engine does not know
the commands shows the runtime as not installed. Models are managed in the Model Manager.

Object names: ``settings.runtime``, ``settings.runtime.warning``, ``settings.runtime.status``,
``settings.runtime.confirm``, ``settings.runtime.enable``, ``settings.runtime.error``, ``settings.runtime.capabilities.experimental``, ``settings.runtime.capabilities.unavailable``,
``settings.runtime.isolation``.

Below the switch the page shows the execution report of the last model job
(``aiRuntime.jobStatus``, MR-25.5): ``settings.runtime.job`` and ``settings.runtime.job.refresh``.
Then the six views of MR-13 (``settings_runtime_views``), read when the runtime is running.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtWidgets import QCheckBox, QFrame, QLabel, QPushButton, QVBoxLayout, QWidget

from .. import theme
from ..ai_runtime_errors import error_text
from ..i18n import N_, tr
from ..design import scale
from .settings_runtime_views import RuntimeViews

RUNTIME_PAGE = "localAiRuntime"
RUNTIME_TITLE = N_("Inference Runtime")

def warning_text() -> str:
    return tr("Experimental, for expert use only. This starts a local third-party inference engine on this computer. Use it only if you understand what that means for your memory, disk space and security.")


def runtime_page(parent: QWidget, label: Callable[..., QLabel], engine: Any = None) -> QWidget:
    box = QWidget(parent)
    box.setObjectName("settings.runtime")
    col = QVBoxLayout(box)
    col.setContentsMargins(0, 0, 0, 0)
    col.setSpacing(scale.px(10))

    warn = QFrame(box)
    warn.setFrameShape(QFrame.Shape.StyledPanel)
    warn.setStyleSheet(f"border: 2px solid {theme.current().accent};")
    wl = QVBoxLayout(warn)
    w = label(warn, "⚠ " + warning_text(), "settings.runtime.warning", bold=True)
    w.setWordWrap(True)
    wl.addWidget(w)
    col.addWidget(warn)  # never hidden, never dismissable

    status = label(box, tr("Status: not installed. The runtime is off."), "settings.runtime.status")
    col.addWidget(status)
    confirm = QCheckBox(tr("I understand the warning above and want to use the runtime."), box)
    confirm.setObjectName("settings.runtime.confirm")
    confirm.setEnabled(False)
    col.addWidget(confirm)
    enable = QCheckBox(tr("Enable the local inference runtime"), box)
    enable.setObjectName("settings.runtime.enable")
    enable.setChecked(False)
    enable.setEnabled(False)  # needs an installed runtime and the confirmation
    col.addWidget(enable)
    error = label(box, "", "settings.runtime.error", dim=True)
    error.setWordWrap(True)
    error.setVisible(False)
    col.addWidget(error)
    if engine is not None:
        views = RuntimeViews(engine, box)
        _wire(engine, status, confirm, enable, error, views.refresh)
        _wire_job(engine, box, col, label)
        col.addWidget(views.box)
    col.addWidget(label(box, tr("Experimental, not verified: text generation, chat, image understanding, structured extraction."), "settings.runtime.capabilities.experimental"))
    col.addWidget(label(box, tr("Not available: embeddings, audio and video."), "settings.runtime.capabilities.unavailable", dim=True))
    iso = label(box, tr("The engine runs as a separate process that only this application can reach on this computer. It has no network access at run time, sends no telemetry and downloads no models. Only model files you supply yourself are used."), "settings.runtime.isolation")
    iso.setWordWrap(True)
    col.addWidget(iso)
    col.addWidget(label(box, tr("Models are managed in the Model Manager, not here."), dim=True))
    col.addStretch(1)
    return box


def _wire(engine: Any, status: QLabel, confirm: QCheckBox, enable: QCheckBox, error: QLabel, on_running: Callable[[], None]) -> None:
    """Connect the switch to ``aiRuntime.status|start|stop``; the engine is the only authority."""
    state = {"installed": False}

    def paint(reply: Any) -> None:
        data = reply if isinstance(reply, dict) else {}
        kind = str(data.get("state", "notInstalled"))
        state["installed"] = bool(data.get("installed")) or kind == "running"
        running = kind == "running"
        status.setText(tr("Status: running.") if running else tr("Status: installed and off.") if state["installed"] else tr("Status: not installed. The runtime is off."))
        for box_, on in ((enable, running),):
            box_.blockSignals(True)
            box_.setChecked(on)
            box_.blockSignals(False)
        confirm.setEnabled(state["installed"] and not running)
        enable.setEnabled(running or (state["installed"] and confirm.isChecked()))
        if running:
            on_running()

    def failed(message: Any) -> None:
        error.setText(error_text(message))
        error.setVisible(True)
        refresh()

    def refresh() -> None:
        engine.execute("aiRuntime.status", {}, on_reply=lambda r, _b=None: paint(r), on_error=lambda _m: paint({}))

    def toggled(on: bool) -> None:
        error.setVisible(False)
        if on:
            engine.execute("aiRuntime.start", {"confirmExpert": True}, on_reply=lambda _r, _b=None: refresh(), on_error=failed)
        else:
            engine.execute("aiRuntime.stop", {}, on_reply=lambda _r, _b=None: refresh(), on_error=failed)

    confirm.toggled.connect(lambda _on: enable.setEnabled(state["installed"] and confirm.isChecked() or enable.isChecked()))
    enable.toggled.connect(toggled)
    refresh()


def job_text(reply: Any) -> str:
    """The last job and its execution report as lines; values the service did not measure are left out."""
    data = reply if isinstance(reply, dict) else {}
    phases = {"pending": tr("Pending"), "running": tr("Running"), "succeeded": tr("Done"), "failed": tr("Failed"), "cancelled": tr("Cancelled")}
    phase = phases.get(str(data.get("phase")))
    if phase is None:
        return tr("No job has run yet.")
    lines = [f"{tr('Job')}: {phase}"]
    report = data.get("report")
    if isinstance(report, dict):
        lines.append(f"{tr('Model')}: {str(report.get('model_id', ''))[:128]}")
        device = report.get("device_used") or tr("Unknown")
        lines.append(f"{tr('Device')}: {str(device)[:64]} ({str(report.get('backend', ''))[:64]})")
        states = {"Validated": tr("Validated"), "Experimental": tr("Experimental")}
        state = states.get(str(report.get("compatibility")))
        if state is not None:
            lines.append(f"{tr('Compatibility')}: {state}")
        if isinstance(report.get("inference_ms"), int):
            lines.append(f"{tr('Time')}: {report['inference_ms']} ms")
    if data.get("error"):
        lines.append(f"{tr('Error')}: {str(data['error'])[:300]}")
    return "\n".join(lines)


def _wire_job(engine: Any, box: QWidget, col: QVBoxLayout, label: Callable[..., QLabel]) -> None:
    report = label(box, "", "settings.runtime.job")
    report.setWordWrap(True)
    report.setVisible(False)
    button = QPushButton(tr("Refresh"), box)
    button.setObjectName("settings.runtime.job.refresh")

    def show(text: str) -> None:
        report.setText(text)
        report.setVisible(True)

    button.clicked.connect(lambda _checked=False: engine.execute("aiRuntime.jobStatus", {}, on_reply=lambda r, _b=None: show(job_text(r)), on_error=lambda m: show(error_text(m))))
    col.addWidget(button)
    col.addWidget(report)
