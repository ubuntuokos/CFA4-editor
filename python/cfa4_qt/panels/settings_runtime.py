"""Local AI ▸ **Inference Runtime** (MAGNITUDE-RUNTIME-ADOPTION-001 F6): read only.

The page tells the user, up front and without a way to dismiss it, that the local inference
engine is for expert use. It shows what the runtime is, how it is isolated, and which
capabilities are offered (``Experimental``) or not (``Not available``). The runtime's enable
switch is shown OFF and disabled: the engine commands that would start and stop the runtime are
not in this build, and a switch that does nothing would be a false promise. The page makes no
engine call and no network call. Models are managed in the Model Manager, not here.

Object names: ``settings.runtime``, ``settings.runtime.warning``, ``settings.runtime.status``,
``settings.runtime.enable``, ``settings.runtime.capabilities.experimental``, ``settings.runtime.capabilities.unavailable``,
``settings.runtime.isolation``.
"""

from __future__ import annotations

from collections.abc import Callable

from PySide6.QtWidgets import QCheckBox, QFrame, QLabel, QVBoxLayout, QWidget

from .. import theme
from ..i18n import N_, tr

RUNTIME_PAGE = "localAiRuntime"
RUNTIME_TITLE = N_("Inference Runtime")

def warning_text() -> str:
    return tr("Experimental, for expert use only. This starts a local third-party inference engine on this computer. Use it only if you understand what that means for your memory, disk space and security.")


def runtime_page(parent: QWidget, label: Callable[..., QLabel]) -> QWidget:
    box = QWidget(parent)
    box.setObjectName("settings.runtime")
    col = QVBoxLayout(box)
    col.setContentsMargins(0, 0, 0, 0)
    col.setSpacing(10)

    warn = QFrame(box)
    warn.setFrameShape(QFrame.Shape.StyledPanel)
    warn.setStyleSheet(f"border: 2px solid {theme.current().accent};")
    wl = QVBoxLayout(warn)
    w = label(warn, "⚠ " + warning_text(), "settings.runtime.warning", bold=True)
    w.setWordWrap(True)
    wl.addWidget(w)
    col.addWidget(warn)  # never hidden, never dismissable

    col.addWidget(label(box, tr("Status: not installed. The runtime is off and cannot be switched on from here yet."), "settings.runtime.status"))
    enable = QCheckBox(tr("Enable the local inference runtime"), box)
    enable.setObjectName("settings.runtime.enable")
    enable.setChecked(False)
    enable.setEnabled(False)  # the engine commands that start and stop the runtime are not in this build
    col.addWidget(enable)
    col.addWidget(label(box, tr("Experimental, not verified: text generation, chat, image understanding, structured extraction."), "settings.runtime.capabilities.experimental"))
    col.addWidget(label(box, tr("Not available: embeddings, audio and video."), "settings.runtime.capabilities.unavailable", dim=True))
    iso = label(box, tr("The engine runs as a separate process that only this application can reach on this computer. It has no network access at run time, sends no telemetry and downloads no models. Only model files you supply yourself are used."), "settings.runtime.isolation")
    iso.setWordWrap(True)
    col.addWidget(iso)
    col.addWidget(label(box, tr("Models are managed in the Model Manager, not here."), dim=True))
    col.addStretch(1)
    return box
