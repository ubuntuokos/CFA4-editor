"""Settings ▸ Control Surfaces ▸ Profile library (CFA4-CONTROL-SURFACE-001 F2-C).

The editor of the user's control-surface profiles, on the engine's F2-A commands: save the device's
assignments as a named profile (``surface.saveProfile``), delete one, import and export a profile
file, an editing session around the assignment changes (``surface.begin`` / ``surface.end`` /
``surface.cancelEditing``) with its own undo and redo (``surface.undo`` / ``surface.redo``), and the
bank of a profile with banks (``surface.bank``). Every widget has an automation id
``settings.controlSurfaces.library.<name>``. The engine's error text is shown as it is (it is not
interface text).
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtWidgets import (
    QFileDialog,
    QGroupBox,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..design import scale
from ..i18n import fmt, tr

PREFIX = "settings.controlSurfaces.library"


def bank_step(banks: int, bank: int, step: int) -> int:
    """The bank after moving ``step`` places from ``bank`` among ``banks`` (wraps round)."""
    return (bank + step) % banks if banks > 0 else 0


def can_flags(reply: Any) -> tuple[bool, bool]:
    """(can undo, can redo) from an engine reply; anything else is (False, False)."""
    if not isinstance(reply, dict):
        return False, False
    return reply.get("canUndo") is True, reply.get("canRedo") is True


class ProfileLibrary:
    """State of the card between rebuilds of the page; the host owns one."""

    def __init__(self) -> None:
        self.name = ""
        self.editing = False
        self.can_undo = False
        self.can_redo = False
        self.bank = 0
        self.banks = 1
        self.message = ""


def library_box(host: Any, parent: QWidget, device: str) -> QWidget:
    """The card for ``device`` (the device chosen under Assignments); ``host`` is the settings page:
    it gives ``engine``, ``_button``, ``_rebuild_if_shown`` and the loaded profile list."""
    state: ProfileLibrary = host.__dict__.setdefault("profile_library", ProfileLibrary())
    box = QGroupBox(tr("Profile"), parent)
    box.setObjectName(PREFIX)
    v = QVBoxLayout(box)

    def done(reload: bool = False) -> None:
        if reload:
            host.surface_profiles = None  # the next build reads the list again
        host._rebuild_if_shown()

    def failed(message: Any) -> None:
        state.message = str(message)
        host._rebuild_if_shown()

    def run(command: str, params: dict[str, Any], on_reply: Callable[[Any], None], reload: bool = False) -> None:
        state.message = ""

        def got(reply: Any, _body: Any = None) -> None:
            on_reply(reply)
            done(reload)

        host.engine.execute(command, params, on_reply=got, on_error=failed)

    def button(name: str, text: str, go: Callable[[], None], enabled: bool = True) -> QPushButton:
        b: QPushButton = host._button(f"{PREFIX}.{name}", text)
        b.setEnabled(enabled and bool(device))
        b.clicked.connect(lambda _c=False: go())
        return b

    # name, save, delete
    row = QHBoxLayout()
    row.addWidget(QLabel(tr("Name"), box))
    name = QLineEdit(box)
    name.setObjectName(f"{PREFIX}.name")
    name.setText(state.name)
    name.setEnabled(bool(device))
    name.textChanged.connect(lambda text: setattr(state, "name", str(text)))
    row.addWidget(name, 1)
    row.addWidget(button("save", tr("Save profile"),
                         lambda: run("surface.saveProfile", {"device": device, "name": state.name.strip()},
                                     lambda r: setattr(state, "name", str(r.get("name") or state.name) if isinstance(r, dict) else state.name),
                                     reload=True),
                         enabled=bool(state.name.strip())))
    row.addWidget(button("delete", tr("Delete profile"),
                         lambda: run("surface.deleteProfile", {"name": state.name.strip()}, lambda _r: None, reload=True),
                         enabled=bool(state.name.strip())))
    v.addLayout(row)

    # import and export of profile files
    files = QHBoxLayout()

    def pick_import() -> None:
        path, _filter = QFileDialog.getOpenFileName(box, tr("Import…"), "", "JSON (*.json)")
        if path:
            run("surface.import", {"path": path},
                lambda r: setattr(state, "name", str(r.get("name") or "") if isinstance(r, dict) else state.name), reload=True)

    def pick_export() -> None:
        path, _filter = QFileDialog.getSaveFileName(box, tr("Export…"), f"{state.name.strip()}.json", "JSON (*.json)")
        if path:
            run("surface.export", {"name": state.name.strip(), "path": path}, lambda _r: None)

    files.addWidget(button("import", tr("Import…"), pick_import))
    files.addWidget(button("export", tr("Export…"), pick_export, enabled=bool(state.name.strip())))
    files.addStretch(1)
    v.addLayout(files)

    # an editing session with its own undo and redo
    session = QHBoxLayout()

    def begin() -> None:
        def on(_r: Any) -> None:
            state.editing, state.can_undo, state.can_redo = True, False, False

        run("surface.begin", {"device": device}, on)

    def end() -> None:
        def on(r: Any) -> None:
            state.editing = False
            state.can_undo, state.can_redo = can_flags(r)

        run("surface.end", {"device": device}, on)

    def cancel() -> None:
        def on(_r: Any) -> None:
            state.editing = False

        run("surface.cancelEditing", {"device": device}, on)

    def step(command: str) -> None:
        def on(r: Any) -> None:
            state.can_undo, state.can_redo = can_flags(r)

        run(command, {"device": device}, on)

    if state.editing:
        session.addWidget(button("done", tr("Done"), end))
        session.addWidget(button("cancelEditing", tr("Cancel"), cancel))
    else:
        session.addWidget(button("edit", tr("Edit"), begin))
    session.addWidget(button("undo", tr("Undo"), lambda: step("surface.undo"), enabled=state.can_undo and not state.editing))
    session.addWidget(button("redo", tr("Redo"), lambda: step("surface.redo"), enabled=state.can_redo and not state.editing))
    session.addStretch(1)
    v.addLayout(session)

    # the bank of a profile with banks
    banks = QHBoxLayout()

    def move(step_by: int) -> None:
        def on(r: Any) -> None:
            if isinstance(r, dict):
                state.bank = int(r.get("bank") or 0)
                state.banks = max(int(r.get("banks") or 1), 1)

        run("surface.bank", {"device": device, "step": step_by}, on)

    banks.addWidget(button("bankPrev", "◀", lambda: move(-1), enabled=state.banks > 1))
    label = QLabel(fmt("Bank {bank} of {banks}", bank=state.bank + 1, banks=state.banks), box)
    label.setObjectName(f"{PREFIX}.bank")
    banks.addWidget(label)
    banks.addWidget(button("bankNext", "▶", lambda: move(1), enabled=state.banks > 1))
    banks.addStretch(1)
    v.addLayout(banks)

    if state.message:
        problem = QLabel(state.message, box)
        problem.setObjectName(f"{PREFIX}.problem")
        problem.setWordWrap(True)
        problem.setMinimumHeight(scale.px(18))
        v.addWidget(problem)
    return box
