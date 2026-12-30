"""The first-start offer of the PostgreSQL database, Qt side (CFA4-DATA-PG-001 §2.8, D-4; logic: :mod:`.db_offer`).

When the editor starts and the ``postgresql`` component of the system helper is missing, this dialog shows
what the helper would run (``system.plan``: every command and how it is undone, if it can be) and only the
plan on screen can be applied (``system.apply`` by its SHA-256; ``pkexec`` then asks for the password). Nothing
runs as root without that password. The editor works without the database; the choices are **Install and set
up** (or **Set up** when only the cluster is missing), **Not now** (asked again on the next start) and
**Don't ask again** (remembered in the Qt settings).

Automation ids: ``dbOffer``, ``dbOffer.info``, ``dbOffer.plan``, ``dbOffer.status``, ``dbOffer.apply``,
``dbOffer.later``, ``dbOffer.never``, ``dbOffer.close``.
"""

from __future__ import annotations

from typing import TYPE_CHECKING, Any

from PySide6.QtCore import QObject, QTimer
from PySide6.QtWidgets import QDialog, QHBoxLayout, QLabel, QPlainTextEdit, QPushButton, QVBoxLayout, QWidget

from .db_offer import COMPONENT, DECLINED_KEY, OFFER, TOO_OLD, classify, installs_server
from .i18n import N_, tr
from .panels.settings_system import SystemPage

if TYPE_CHECKING:
    from PySide6.QtCore import QSettings

INFO_SERVER = N_("The task queue and the AI features need a PostgreSQL database, which is not installed on this computer. Editing, playback and saving work without it.")
INFO_CLUSTER = N_("The task queue and the AI features need the CFA4 database cluster, which is not set up for you yet. Editing, playback and saving work without it.")
APPROVAL = N_("These commands run as administrator, only after you approve this plan and enter your password:")
TOO_OLD_TEXT = N_("PostgreSQL older than 18 is installed. CFA4 does not change or upgrade it, so the task queue and the AI features stay off. Editing is not affected.")


class _Page(SystemPage):
    """The system page's state machine, asked for the ``postgresql`` component only."""

    def event(self, message: dict[str, Any]) -> bool:
        return message.get("component") == COMPONENT and super().event(message)


class DbOfferDialog(QDialog):
    def __init__(self, engine: Any, settings: QSettings | None = None, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("dbOffer")
        self.setWindowTitle(tr("Database setup"))
        self.engine = engine
        self.settings = settings
        self.page = _Page(engine, lambda: None)
        self.finished_run = False
        lay = QVBoxLayout(self)
        self.info = QLabel(tr("Checking…"), self)
        self.info.setObjectName("dbOffer.info")
        self.info.setWordWrap(True)
        lay.addWidget(self.info)
        self.plan_text = QPlainTextEdit(self)
        self.plan_text.setObjectName("dbOffer.plan")
        self.plan_text.setReadOnly(True)
        self.plan_text.setMinimumHeight(140)
        lay.addWidget(self.plan_text)
        self.status = QLabel("", self)
        self.status.setObjectName("dbOffer.status")
        self.status.setWordWrap(True)
        lay.addWidget(self.status)
        row = QHBoxLayout()
        row.addStretch(1)
        self.never = QPushButton(tr("Don't ask again"), self)
        self.never.setObjectName("dbOffer.never")
        self.never.clicked.connect(self.decline_for_good)
        self.later = QPushButton(tr("Not now"), self)
        self.later.setObjectName("dbOffer.later")
        self.later.clicked.connect(self.reject)
        self.apply_button = QPushButton(tr("Set up"), self)
        self.apply_button.setObjectName("dbOffer.apply")
        self.apply_button.setEnabled(False)
        self.apply_button.clicked.connect(self.run_apply)
        self.close_button = QPushButton(tr("Close"), self)
        self.close_button.setObjectName("dbOffer.close")
        self.close_button.clicked.connect(self.accept)
        self.close_button.hide()
        for b in (self.never, self.later, self.apply_button, self.close_button):
            b.setAutoDefault(False)
            row.addWidget(b)
        lay.addLayout(row)
        signal = getattr(engine, "engine_event", None)
        if signal is not None:
            signal.connect(self.on_event)
        self.request_plan()

    # ----- the plan -----
    def request_plan(self) -> None:
        self.page.changed = self.refresh
        self.page.plan(COMPONENT)  # asks the helper; the page keeps the digest and the lines

    def refresh(self) -> None:
        shown = self.page.shown.get(COMPONENT)
        msg = self.page.messages.get(COMPONENT, "")
        if shown is not None and shown.actions > 0:
            installs = installs_server(shown.lines)
            self.info.setText(tr(INFO_SERVER if installs else INFO_CLUSTER) + "\n\n" + tr(APPROVAL))
            self.plan_text.setPlainText("\n".join(shown.lines))
            self.apply_button.setText(tr("Install and set up") if installs else tr("Set up"))
            self.apply_button.setEnabled(not self.finished_run and COMPONENT not in self.page.running.values())
        elif msg:
            self.status.setText(msg)
        if self.finished_run:
            self.status.setText(msg)

    # ----- the buttons -----
    def run_apply(self) -> None:
        self.apply_button.setEnabled(False)
        self.page.apply(COMPONENT)
        self.status.setText(self.page.messages.get(COMPONENT, ""))

    def decline_for_good(self) -> None:
        if self.settings is not None:
            self.settings.setValue(DECLINED_KEY, True)
        self.reject()

    def on_event(self, message: Any) -> None:
        if not isinstance(message, dict) or not self.page.event(message):
            return
        self.finished_run = True
        self.plan_text.clear()
        self.status.setText(self.page.messages.get(COMPONENT, ""))
        for b in (self.never, self.later, self.apply_button):
            b.hide()
        self.close_button.show()


class DbOffer(QObject):
    """Asks once per start; keeps the dialog alive while it is open."""

    def __init__(self, window: QWidget, engine: Any, settings: QSettings | None) -> None:
        super().__init__(window)
        self.window, self.engine, self.settings = window, engine, settings
        self.dialog: DbOfferDialog | None = None
        self.notice = ""
        self.asked = False

    def declined(self) -> bool:
        if self.settings is None:
            return False
        v = self.settings.value(DECLINED_KEY, False)
        return v is True or str(v).lower() == "true"

    def start(self, _hello: Any = None) -> None:
        if self.asked or self.declined():
            return
        self.asked = True
        call = getattr(self.engine, "call", None)
        if call is None:
            return
        call("system.components", {"component": COMPONENT}, lambda r, _b=None: self.decide(r), lambda _m: None)

    def decide(self, reply: Any) -> None:
        verdict = classify(reply)
        if verdict == OFFER:
            self.dialog = DbOfferDialog(self.engine, self.settings, self.window)
            self.dialog.open()
        elif verdict == TOO_OLD:
            self.notice = tr(TOO_OLD_TEXT)
            events = getattr(self.window, "events", None)
            if events is not None:
                events.log(self.notice, source="database")


def install_offer(window: QWidget, engine: Any, settings: QSettings | None) -> DbOffer:
    """Ask on the engine's first ``started`` (the window is up a moment later)."""
    offer = DbOffer(window, engine, settings)
    engine.started.connect(lambda hello: QTimer.singleShot(0, lambda: offer.start(hello)))
    return offer
