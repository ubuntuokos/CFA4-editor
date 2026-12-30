"""Settings ▸ Control Surfaces ▸ OSC remote control (CFA4-CONTROL-SURFACE-001 F-OSC-5).

On/off and port go to the settings draft (``controlSurfaces.osc`` and ``controlSurfaces.oscPort``; OK
applies them). The permission to receive from other computers is a human decision (R5.12): it is set at
once with the ``human_only`` command ``surface.osc.lan.set`` through the GUI's own gesture path, with
the list of allowed senders. Every widget has an automation id ``settings.controlSurfaces.osc.<name>``;
the ``human_only`` controls are not for automation. The engine's error text is shown as it is.
"""

from __future__ import annotations

import re
from collections.abc import Callable
from typing import Any

from PySide6.QtWidgets import (
    QCheckBox,
    QGroupBox,
    QHBoxLayout,
    QLabel,
    QPlainTextEdit,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..design import scale
from ..i18n import fmt, tr
from ..interaction.spin import CalcSpinBox

PREFIX = "settings.controlSurfaces.osc"
#: The engine accepts at most this many allowed senders.
MAX_SENDERS = 16


def parse_senders(text: str) -> list[str]:
    """The addresses written in ``text`` (separated by lines, spaces or commas), each once, in order."""
    seen: list[str] = []
    for token in re.split(r"[\s,;]+", text):
        if token and token not in seen:
            seen.append(token)
    return seen


def status_text(osc: Any) -> str:
    """The line under the switch from the ``osc`` object of ``surface.state`` (``Off`` when it is not running)."""
    if not isinstance(osc, dict) or osc.get("running") is not True:
        return tr("Off")

    def n(key: str) -> int:
        got = osc.get(key)
        return int(got) if isinstance(got, int) and not isinstance(got, bool) else 0

    return fmt("OSC on {address}: {messages} messages, {rejected} rejected, {malformed} malformed",
               address=str(osc.get("address") or ""), messages=n("messages"), rejected=n("rejected"), malformed=n("malformed"))


class OscCard:
    """State of the card between rebuilds of the page; the host owns one."""

    def __init__(self) -> None:
        self.lan: dict[str, Any] | None = None  # the stored permission, read once
        self.enabled = False
        self.text = ""
        self.message = ""


def osc_box(host: Any, parent: QWidget, get_value: Callable[[str], Any], put_value: Callable[[str, Any], None]) -> QWidget:
    """The card; ``host`` is the settings page (``engine``, ``_button``, ``_note``, ``_rebuild_if_shown``,
    ``surface_state``)."""
    state: OscCard = host.__dict__.setdefault("osc_card", OscCard())
    box = QGroupBox(tr("OSC remote control"), parent)
    box.setObjectName(PREFIX)
    v = QVBoxLayout(box)

    row = QHBoxLayout()
    use = QCheckBox(tr("Use"), box)
    use.setObjectName(f"{PREFIX}.use")
    use.setChecked(bool(get_value("controlSurfaces.osc")))
    use.toggled.connect(lambda on: put_value("controlSurfaces.osc", bool(on)))
    row.addWidget(use)
    row.addWidget(QLabel(tr("Port"), box))
    port = CalcSpinBox(box)
    port.setObjectName(f"{PREFIX}.port")
    port.setRange(1024, 65535)
    stored = get_value("controlSurfaces.oscPort")
    port.setValue(int(stored) if isinstance(stored, int) and not isinstance(stored, bool) and 1024 <= stored <= 65535 else 9000)
    port.valueChanged.connect(lambda n: put_value("controlSurfaces.oscPort", int(n)))
    row.addWidget(port)
    row.addStretch(1)
    v.addLayout(row)

    status = QLabel(status_text(host.surface_state.get("osc") if isinstance(host.surface_state, dict) else None), box)
    status.setObjectName(f"{PREFIX}.status")
    status.setWordWrap(True)
    v.addWidget(status)

    def failed(message: Any) -> None:
        state.message = str(message)
        host._rebuild_if_shown()

    if state.lan is None:
        def got(reply: Any, _body: Any = None) -> None:
            lan = reply if isinstance(reply, dict) else {}
            state.lan = lan
            state.enabled = lan.get("enabled") is True
            state.text = "\n".join(str(a) for a in lan.get("allow") or [])
            host._rebuild_if_shown()

        host.engine.execute("surface.osc.lan.get", {}, on_reply=got, on_error=failed)
        return box

    lan_on = QCheckBox(tr("Allow other computers"), box)
    lan_on.setObjectName(f"{PREFIX}.lan")
    lan_on.setChecked(state.enabled)
    lan_on.toggled.connect(lambda on: setattr(state, "enabled", bool(on)))
    v.addWidget(lan_on)
    v.addWidget(host._note(box, "Other computers can control CFA4 only from the addresses listed here. Leave it off unless you trust your network."))
    v.addWidget(QLabel(tr("Allowed senders (one IP address per line)"), box))
    senders = QPlainTextEdit(box)
    senders.setObjectName(f"{PREFIX}.senders")
    senders.setPlainText(state.text)
    senders.setMaximumHeight(scale.px(72))
    senders.textChanged.connect(lambda: setattr(state, "text", senders.toPlainText()))
    v.addWidget(senders)

    def apply() -> None:
        state.message = ""
        allow = parse_senders(state.text)
        run = getattr(host.engine, "execute_human", None)
        if not callable(run):
            failed("HUMAN_ONLY_REFUSED: the network permission needs the GUI user-gesture path")
            return

        def done(reply: Any, _body: Any = None) -> None:
            if isinstance(reply, dict):
                state.enabled = reply.get("enabled") is True
                state.text = "\n".join(str(a) for a in reply.get("allow") or [])
            host._rebuild_if_shown()

        run("surface.osc.lan.set", {"enabled": state.enabled, "allow": allow[: MAX_SENDERS + 1]}, on_reply=done, on_error=failed)

    apply_button: QPushButton = host._button(f"{PREFIX}.apply", tr("Apply"))
    apply_button.clicked.connect(lambda _c=False: apply())
    v.addWidget(apply_button)
    if state.message:
        problem = QLabel(state.message, box)
        problem.setObjectName(f"{PREFIX}.problem")
        problem.setWordWrap(True)
        v.addWidget(problem)
    return box
