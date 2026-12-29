"""The first-start PostgreSQL offer in the Qt editor (CFA4-DATA-PG-001 §2.8, D-4): the dialog shows the helper's
exact plan, Apply sends only its digest, ``systemHelperDone`` reports the result, "Don't ask again" is
remembered, and a missing, set-up or too old server shows no dialog. A stub engine answers; nothing runs as root.
"""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtCore, QtWidgets
else:
    QtCore = pytest.importorskip("PySide6.QtCore", exc_type=ImportError)
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.db_offer import DECLINED_KEY  # noqa: E402
from cfa4_qt.db_offer_dialog import DbOffer, DbOfferDialog  # noqa: E402


def components(state: str, can_apply: bool = True) -> dict[str, Any]:
    return {"ok": True, "components": [{"check": {"component": "postgresql", "state": state, "details": [], "guidance": [], "can_apply": can_apply}}]}


def plan(install: bool) -> dict[str, Any]:
    actions = [{"describe": "Install PostgreSQL 18", "argv": ["apt-get", "install", "-y", "postgresql", "postgresql-18-pgvector"], "undo": None}] if install else []
    actions.append({"describe": "Set up the CFA4 PostgreSQL cluster for user alice", "argv": ["cfa4-db-setup", "--os-user", "alice"], "undo": None})
    return {"ok": True, "plan": {"component": "postgresql", "kind": "apply", "actions": actions, "notes": ["no undo"]}, "digest": "ab" * 32}


class StubEngine(QtCore.QObject):
    engine_event = QtCore.Signal(object)
    started = QtCore.Signal(object)

    def __init__(self, state: str = "missing", can_apply: bool = True, install: bool = True) -> None:
        super().__init__()
        self.sent: list[tuple[str, dict[str, Any]]] = []
        self.state, self.can_apply, self.install = state, can_apply, install

    def call(self, method: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        p = params or {}
        self.sent.append((method, p))
        if method == "system.components":
            on_reply(components(self.state, self.can_apply), None)
        elif method == "system.plan":
            on_reply(plan(self.install), None)
        elif method == "system.apply":
            on_reply({"started": True, "job": 9}, None)
        return len(self.sent)


class Events:
    def __init__(self) -> None:
        self.lines: list[str] = []

    def log(self, text: str, source: str = "") -> None:
        self.lines.append(text)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def settings(tmp_path: Any) -> Any:
    return QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)


def find(d: Any, name: str) -> Any:
    w = d.findChild(QtWidgets.QWidget, name)
    assert w is not None, name
    return w


def test_the_dialog_shows_the_exact_plan_and_applies_only_its_digest(app: Any) -> None:
    engine = StubEngine()
    d = DbOfferDialog(engine)
    text = find(d, "dbOffer.plan").toPlainText()
    assert "$ apt-get install -y postgresql postgresql-18-pgvector" in text and "$ cfa4-db-setup --os-user alice" in text
    apply = find(d, "dbOffer.apply")
    assert apply.isEnabled() and apply.text() == "Install and set up"
    apply.click()
    assert ("system.apply", {"component": "postgresql", "digest": "ab" * 32}) in engine.sent
    assert not apply.isEnabled()
    engine.engine_event.emit({"event": "systemHelperDone", "job": 9, "component": "postgresql", "result": {"ok": True}})
    assert find(d, "dbOffer.status").text() == "Done."
    assert not find(d, "dbOffer.close").isHidden() and find(d, "dbOffer.apply").isHidden()


def test_a_cluster_only_plan_says_set_up(app: Any) -> None:
    d = DbOfferDialog(StubEngine(install=False))
    assert find(d, "dbOffer.apply").text() == "Set up"
    assert "database cluster" in find(d, "dbOffer.info").text()


def test_a_cancelled_password_changes_nothing(app: Any) -> None:
    engine = StubEngine()
    d = DbOfferDialog(engine)
    find(d, "dbOffer.apply").click()
    engine.engine_event.emit({"event": "systemHelperDone", "job": 9, "component": "postgresql", "result": {"cancelled": True}})
    assert find(d, "dbOffer.status").text() == "Cancelled: nothing was changed."


def test_another_components_event_is_not_ours(app: Any) -> None:
    engine = StubEngine()
    d = DbOfferDialog(engine)
    engine.engine_event.emit({"event": "systemHelperDone", "job": 3, "component": "gpu-access", "result": {"ok": True}})
    assert find(d, "dbOffer.close").isHidden() and find(d, "dbOffer.status").text() == ""


def test_not_now_asks_again_and_dont_ask_again_is_remembered(app: Any, tmp_path: Any) -> None:
    s = settings(tmp_path)
    window = QtWidgets.QWidget()
    DbOfferDialog(StubEngine(), s).later.click()
    assert not s.value(DECLINED_KEY, False, type=bool)
    DbOfferDialog(StubEngine(), s).never.click()
    assert s.value(DECLINED_KEY, False, type=bool)
    engine = StubEngine()
    DbOffer(window, engine, s).start()
    assert engine.sent == []  # not even asked


def test_only_a_missing_server_opens_the_dialog(app: Any, tmp_path: Any) -> None:
    window = QtWidgets.QWidget()
    for state, can_apply, shown in (("ok", True, False), ("missing", True, True), ("missing", False, False), ("not_checked", True, False)):
        offer = DbOffer(window, StubEngine(state, can_apply), settings(tmp_path))
        offer.start()
        assert (offer.dialog is not None) is shown, state
    old = DbOffer(window, StubEngine("missing", False), settings(tmp_path))
    window.events = Events()  # type: ignore[attr-defined]
    old.start()
    assert old.dialog is None and "older than 18" in window.events.lines[0]  # type: ignore[attr-defined]


def test_a_second_started_does_not_ask_again(app: Any, tmp_path: Any) -> None:
    engine = StubEngine("ok")
    offer = DbOffer(QtWidgets.QWidget(), engine, settings(tmp_path))
    offer.start()
    offer.start()
    assert [m for m, _ in engine.sent].count("system.components") == 1
