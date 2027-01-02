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
``settings.runtime.isolation``. The switch of the local API for other programs is in
:mod:`cfa4_qt.local_api`.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtWidgets import QCheckBox, QFrame, QLabel, QVBoxLayout, QWidget

from .. import theme
from ..ai_runtime_errors import error_text
from ..i18n import N_, tr
from ..local_api import SettingsBox, local_api
from ..design import scale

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
        _wire(engine, status, confirm, enable, error)
        col.addWidget(SettingsBox(local_api(engine), box))
    col.addWidget(label(box, tr("Experimental, not verified: text generation, chat, image understanding, structured extraction."), "settings.runtime.capabilities.experimental"))
    col.addWidget(label(box, tr("Not available: embeddings, audio and video."), "settings.runtime.capabilities.unavailable", dim=True))
    iso = label(box, tr("The engine runs as a separate process that only this application can reach on this computer. It has no network access at run time, sends no telemetry and downloads no models. Only model files you supply yourself are used."), "settings.runtime.isolation")
    iso.setWordWrap(True)
    col.addWidget(iso)
    col.addWidget(label(box, tr("Models are managed in the Model Manager, not here."), dim=True))
    col.addStretch(1)
    return box


def _wire(engine: Any, status: QLabel, confirm: QCheckBox, enable: QCheckBox, error: QLabel) -> None:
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
