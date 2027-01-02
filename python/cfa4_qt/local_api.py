"""The local API for other programs (CFA4-DEV-OPENSET-LLM-002 H16, chapter 13A).

The engine owns the listener and the key; the GUI only lets the person open and close it, copies
the key to the clipboard on their click and, while it is open, pumps it from a timer
(``aiRuntime.api.pump``). The key is never shown. The switch and the copy button are
``human_only`` and have no automation id. The status bar says when the API is open
(``status.localApi``, ``status.localApi.close``).
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import QObject, QTimer, Signal
from PySide6.QtGui import QGuiApplication
from PySide6.QtWidgets import QCheckBox, QHBoxLayout, QLabel, QPushButton, QVBoxLayout, QWidget

from .ai_runtime_errors import error_text
from .human_only import HUMAN_ONLY_PROPERTY
from .i18n import fmt, tr

PUMP_MS = 100


def status_text(state: dict[str, Any]) -> str:
    """The one line about an open API; empty when it is closed."""
    if state.get("state") != "open":
        return ""
    text = fmt("Local API open: {address}", address=str(state.get("address", "")))
    return f"{text} · {tr('answering a request')}" if state.get("running") else text


class LocalApi(QObject):
    """The GUI's view of the engine's local API."""

    changed = Signal()

    def __init__(self, engine: Any) -> None:
        super().__init__(engine if isinstance(engine, QObject) else None)
        self.engine = engine
        self.state: dict[str, Any] = {"state": "closed"}
        self.error = ""
        self._key = ""
        self._pumping = False
        self.timer = QTimer(self)
        self.timer.setInterval(PUMP_MS)
        self.timer.timeout.connect(self.pump)

    @property
    def is_open(self) -> bool:
        return self.state.get("state") == "open"

    @property
    def has_key(self) -> bool:
        return bool(self._key)

    def open(self) -> None:
        """Only from the person's own click: the engine refuses every other path."""
        self.error = ""
        self.engine.execute_human("aiRuntime.api.enable", {}, on_reply=lambda r, _b=None: self._confirm(r), on_error=self._failed)

    def _confirm(self, reply: Any) -> None:
        challenge = reply.get("challenge") if isinstance(reply, dict) else None
        self.engine.execute_human("aiRuntime.api.enable", {"challenge": str(challenge or "")}, on_reply=lambda r, _b=None: self._opened(r), on_error=self._failed)

    def _opened(self, reply: Any) -> None:
        data = dict(reply) if isinstance(reply, dict) else {}
        self._key = str(data.pop("apiKey", ""))
        self._take(data)

    def close(self) -> None:
        self._take({"state": "closed"})
        self.engine.execute("aiRuntime.api.disable", {}, on_error=self._failed)

    def copy_key(self) -> None:
        if self._key:
            QGuiApplication.clipboard().setText(self._key)

    def pump(self) -> None:
        if self._pumping:
            return
        self._pumping = True
        self.engine.execute("aiRuntime.api.pump", {}, on_reply=lambda r, _b=None: self._pumped(r), on_error=self._pump_failed)

    def _pumped(self, reply: Any) -> None:
        self._pumping = False
        # a late answer must not reopen what was just closed
        if self.is_open and isinstance(reply, dict):
            self._take(reply)

    def _pump_failed(self, message: Any) -> None:
        self._pumping = False
        self._failed(message)
        self.close()

    def _failed(self, message: Any) -> None:
        self.error = error_text(message)
        self.changed.emit()

    def _take(self, state: dict[str, Any]) -> None:
        before = self.state
        self.state = state
        if self.is_open:
            if not self.timer.isActive():
                self.timer.start()
        else:
            self.timer.stop()
            self._key = ""
            self._pumping = False
        if state != before:
            self.changed.emit()


def local_api(engine: Any) -> LocalApi:
    """The one controller of this engine."""
    found = getattr(engine, "local_api_controller", None)
    if isinstance(found, LocalApi):
        return found
    made = LocalApi(engine)
    engine.local_api_controller = made
    return made


class Indicator(QWidget):
    """The status bar's permanent sign that other programs can reach the model."""

    def __init__(self, api: LocalApi, parent: QWidget) -> None:
        super().__init__(parent)
        self.api = api
        row = QHBoxLayout(self)
        row.setContentsMargins(0, 0, 0, 0)
        self.text = QLabel(self)
        self.text.setObjectName("status.localApi")
        row.addWidget(self.text)
        close = QPushButton(tr("Close API"), self)
        close.setObjectName("status.localApi.close")
        close.clicked.connect(api.close)
        row.addWidget(close)
        api.changed.connect(self.refresh)
        self.refresh()

    def refresh(self) -> None:
        self.text.setText(status_text(self.api.state))
        self.setVisible(self.api.is_open)


class SettingsBox(QWidget):
    """The switch in Settings ▸ Local AI ▸ Inference Runtime."""

    def __init__(self, api: LocalApi, parent: QWidget) -> None:
        super().__init__(parent)
        self.api = api
        col = QVBoxLayout(self)
        col.setContentsMargins(0, 0, 0, 0)
        # no object names: neither control is listed or operable for automation
        self.switch = QCheckBox(tr("Let other programs on this computer use the local model (API)"), self)
        self.copy = QPushButton(tr("Copy key"), self)
        for control in (self.switch, self.copy):
            control.setProperty(HUMAN_ONLY_PROPERTY, True)
        self.switch.clicked.connect(self._clicked)
        self.copy.clicked.connect(api.copy_key)
        col.addWidget(self.switch)
        note = QLabel(tr("Programs that have the key can use the API, and a program running under your own user account may be able to obtain it. It closes when CFA4 closes."), self)
        note.setWordWrap(True)
        col.addWidget(note)
        self.status = QLabel(self)
        self.status.setObjectName("settings.runtime.api.status")
        col.addWidget(self.status)
        col.addWidget(self.copy)
        self.error = QLabel(self)
        self.error.setObjectName("settings.runtime.api.error")
        self.error.setWordWrap(True)
        col.addWidget(self.error)
        api.changed.connect(self.refresh)
        self.refresh()

    def _clicked(self, on: bool) -> None:
        if on:
            self.api.open()
        else:
            self.api.close()

    def refresh(self) -> None:
        self.switch.setChecked(self.api.is_open)
        self.status.setText(status_text(self.api.state))
        self.status.setVisible(self.api.is_open)
        self.copy.setVisible(self.api.has_key)
        self.error.setText(self.api.error)
        self.error.setVisible(bool(self.api.error))
