"""CFA4-DEV-OPENSET-LLM-002 13A: the GUI opens the local API only from the person's click, never
shows the key, marks its controls ``human_only``, and says in the status bar when it is open."""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.human_only import HUMAN_ONLY_PROPERTY  # noqa: E402
from cfa4_qt.local_api import Indicator, SettingsBox, local_api  # noqa: E402

OPEN = {"state": "open", "address": "http://127.0.0.1:4711/v1", "requests": 0, "running": False}


class Engine:
    def __init__(self, refuse: str = "") -> None:
        self.sent: list[tuple[str, str, dict[str, Any]]] = []
        self.refuse = refuse

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.sent.append(("auto", command, params or {}))
        if on_reply:
            on_reply(OPEN if command.endswith(".pump") else {"state": "closed"}, None)
        return len(self.sent)

    def execute_human(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.sent.append(("human", command, params or {}))
        if self.refuse:
            on_error(self.refuse)
        elif not (params or {}).get("challenge"):
            on_reply({"challenge": "c1"}, None)
        else:
            on_reply({**OPEN, "apiKey": "k3y"}, None)
        return len(self.sent)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def test_the_switch_opens_copies_and_closes_without_showing_the_key(app: Any) -> None:
    engine = Engine()
    parent = QtWidgets.QWidget()
    api = local_api(engine)
    assert local_api(engine) is api
    box = SettingsBox(api, parent)
    sign = Indicator(api, parent)
    for control in (box.switch, box.copy):
        assert control.property(HUMAN_ONLY_PROPERTY) and not control.objectName()
    assert box.copy.isHidden() and sign.isHidden()

    box.switch.click()
    assert [(who, p) for who, _c, p in engine.sent] == [("human", {}), ("human", {"challenge": "c1"})]
    assert box.switch.isChecked() and not sign.isHidden() and api.timer.isActive()
    assert "127.0.0.1:4711" in sign.text.text()
    assert not any("k3y" in w.text() for w in parent.findChildren(QtWidgets.QLabel))
    box.copy.click()
    assert QtWidgets.QApplication.clipboard().text() == "k3y"

    api.pump()
    assert engine.sent[-1][1] == "aiRuntime.api.pump"
    close = sign.findChild(QtWidgets.QPushButton, "status.localApi.close")
    assert close is not None
    close.click()
    assert engine.sent[-1][1] == "aiRuntime.api.disable"
    assert not api.is_open and not api.has_key and not api.timer.isActive() and not box.switch.isChecked()


def test_a_refusal_leaves_the_switch_off_with_a_sentence(app: Any) -> None:
    parent = QtWidgets.QWidget()
    box = SettingsBox(local_api(Engine(refuse="AI_RUNTIME_API_NEEDS_GPU: no")), parent)
    box.switch.click()
    assert not box.switch.isChecked()
    assert "graphics card" in box.error.text()
