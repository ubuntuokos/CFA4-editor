"""Local AI ▸ **Local AI Servers** (CFA4-AG-UI-INTEGRATION-001 F5).

The user's own OpenAI-compatible servers on this computer (Ollama, LM Studio…). Everything goes
through the ``ai.provider.*`` engine commands; the page opens no connection. A search runs only
when its button is pressed and adds nothing by itself. "Runs on this computer" is the person's
own statement (``human_only``, ADR 0017): it goes through ``execute_human`` and its check box
refuses input from the control channel.

Object names: ``settings.aiServers``, ``….note``, ``….name``, ``….url``, ``….add``,
``….search``, ``….message``, ``….server.<id>.runsHere``, ``….server.<id>.models``,
``….server.<id>.remove``, ``….found.<n>.add``.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtWidgets import QCheckBox, QHBoxLayout, QLabel, QLineEdit, QPushButton, QVBoxLayout, QWidget

from ..design import scale
from ..human_only import HUMAN_ONLY_PROPERTY
from ..i18n import N_, fmt, tr

AI_SERVERS_PAGE = "localAiServers"
AI_SERVERS_TITLE = N_("Local AI Servers")
DEFAULT_URL = "http://127.0.0.1:11434"


def error_text(message: Any) -> str:
    """A sentence for an ``AI_PROVIDER_<KIND>`` error of the engine."""
    text = str(message)
    if "AI_PROVIDER_ADDRESS" in text:
        return tr("Only an address on this computer is accepted, for example http://127.0.0.1:11434")
    if "AI_PROVIDER_NOT_INSTALLED" in text:
        return tr("The program that talks to AI servers is not installed.")
    return tr("The request to the AI server failed.")


def _rows(value: Any, key: str) -> list[dict[str, Any]]:
    found = value.get(key) if isinstance(value, dict) else None
    return [r for r in found if isinstance(r, dict)] if isinstance(found, list) else []


class ServersPage(QWidget):
    def __init__(self, parent: QWidget, label: Callable[..., QLabel], engine: Any) -> None:
        super().__init__(parent)
        self.setObjectName("settings.aiServers")
        self.engine = engine
        self._label = label
        col = QVBoxLayout(self)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(scale.px(8))
        note = label(self, tr("Mark a server only if it runs its models on this computer. CFA4 cannot check this, and text you send to it goes there."), "settings.aiServers.note")
        note.setWordWrap(True)
        col.addWidget(note)
        self.servers = QVBoxLayout()
        col.addLayout(self.servers)
        form = QHBoxLayout()
        self.name = QLineEdit(self)
        self.name.setObjectName("settings.aiServers.name")
        self.name.setPlaceholderText(tr("Name"))
        self.url = QLineEdit(DEFAULT_URL, self)
        self.url.setObjectName("settings.aiServers.url")
        form.addWidget(self.name)
        form.addWidget(self.url, 1)
        form.addWidget(self._button(tr("Add"), "settings.aiServers.add", self._add_typed))
        col.addLayout(form)
        search = QHBoxLayout()
        search.addWidget(self._button(tr("Search for Local Servers"), "settings.aiServers.search", self._search))
        search.addStretch(1)
        col.addLayout(search)
        self.found = QVBoxLayout()
        col.addLayout(self.found)
        self.message = label(self, "", "settings.aiServers.message", dim=True)
        self.message.setWordWrap(True)
        col.addWidget(self.message)
        col.addStretch(1)
        self.refresh()

    def _button(self, text: str, name: str, run: Callable[[], None]) -> QPushButton:
        button = QPushButton(text, self)
        button.setObjectName(name)
        button.setAutoDefault(False)
        button.clicked.connect(lambda _checked=False: run())
        return button

    # ----- engine -----
    def _run(self, command: str, params: dict[str, Any], done: Callable[[Any], None], human: bool = False) -> None:
        if self.engine is None:
            return
        run = self.engine.execute_human if human else self.engine.execute
        self.message.setText("")
        run(command, params, on_reply=lambda r, _b=None: done(r), on_error=self._failed)

    def _failed(self, message: Any) -> None:
        self.message.setText(error_text(message))
        self.refresh()

    def refresh(self) -> None:
        if self.engine is not None:
            self.engine.execute("ai.provider.list", {}, on_reply=lambda r, _b=None: self._paint(r), on_error=lambda _m: None)

    def _add(self, name: str, url: str) -> None:
        self._run("ai.provider.add", {"name": name, "url": url}, lambda _r: self.refresh())

    def _add_typed(self) -> None:
        url = self.url.text().strip()
        self._add(self.name.text().strip() or url, url)

    def _add_found(self, name: str, url: str, button: QPushButton) -> None:
        button.setEnabled(False)
        self._add(name, url)

    def _search(self) -> None:
        self._run("ai.provider.discover", {}, self._paint_found)

    # ----- painting -----
    @staticmethod
    def _clear(layout: QVBoxLayout) -> None:
        while layout.count():
            item = layout.takeAt(0)
            widget = item.widget() if item is not None else None
            if widget is not None:
                widget.setParent(None)
                widget.deleteLater()

    def _paint(self, reply: Any) -> None:
        self._clear(self.servers)
        for server in _rows(reply, "endpoints"):
            self.servers.addWidget(self._server_row(server))

    def _server_row(self, server: dict[str, Any]) -> QWidget:
        ident = str(server.get("id", ""))
        name = f"settings.aiServers.server.{ident}"
        row = QWidget(self)
        col = QVBoxLayout(row)
        col.setContentsMargins(0, 0, 0, 0)
        line = QHBoxLayout()
        title = QLabel(f"{server.get('name', '')}  ({server.get('address', '')})", row)
        line.addWidget(title, 1)
        check = QCheckBox(tr("Runs on this computer"), row)
        check.setObjectName(f"{name}.runsHere")
        check.setProperty(HUMAN_ONLY_PROPERTY, True)
        check.setChecked(bool(server.get("runsHere")))
        check.clicked.connect(lambda on: self._run("ai.provider.declareLocal", {"id": ident, "runsHere": bool(on)}, lambda _r: self.refresh(), human=True))
        line.addWidget(check)
        models = QLabel("", row)
        models.setObjectName(f"{name}.status")
        models.setWordWrap(True)
        line.addWidget(self._button(tr("Show Models"), f"{name}.models", lambda: self._run("ai.provider.status", {"id": ident}, lambda r: models.setText(status_text(r)))))
        line.addWidget(self._button(tr("Remove"), f"{name}.remove", lambda: self._run("ai.provider.remove", {"id": ident}, lambda _r: self.refresh())))
        col.addLayout(line)
        col.addWidget(models)
        return row

    def _paint_found(self, reply: Any) -> None:
        self._clear(self.found)
        servers = _rows(reply, "servers")
        if not servers:
            self.message.setText(tr("No local server found."))
        for n, server in enumerate(servers):
            row = QWidget(self)
            line = QHBoxLayout(row)
            line.setContentsMargins(0, 0, 0, 0)
            usual, url = str(server.get("usualName", "")), str(server.get("url", ""))
            line.addWidget(QLabel(f"{usual}  ({url})", row), 1)
            add = QPushButton(tr("Add"), row)
            add.setObjectName(f"settings.aiServers.found.{n}.add")
            add.setAutoDefault(False)
            add.setEnabled(not server.get("added"))
            add.clicked.connect(lambda _c=False, u=usual, a=url, b=add: self._add_found(u, a, b))
            line.addWidget(add)
            self.found.addWidget(row)


def status_text(reply: Any) -> str:
    """The models of a server, or why there are none. Cloud models are marked."""
    data = reply if isinstance(reply, dict) else {}
    if data.get("health") == "needs_key":
        return tr("The server asks for a key, which is not supported yet.")
    if data.get("health") != "reachable":
        return tr("The server does not answer.")
    names = [fmt(N_("{model} (runs in a cloud)"), model=str(m.get("id"))) if m.get("class") == "external" else str(m.get("id")) for m in _rows(data, "models")]
    return fmt(N_("Models: {list}"), list=", ".join(names))


def ai_servers_page(parent: QWidget, label: Callable[..., QLabel], engine: Any = None) -> QWidget:
    return ServersPage(parent, label, engine)
