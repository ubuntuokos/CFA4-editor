"""Edit ▸ Command Search… (Ctrl+Shift+P, CFA4-BUI-ADAPTATION-001 S): every command, effect,
preset and panel, found by typing. Typing and choosing run nothing: Enter or a click does. A
destructive command asks for a second Enter; a ``human_only`` one is only shown."""

from __future__ import annotations

from typing import TYPE_CHECKING

from PySide6.QtCore import QEvent, QObject, QSettings, Qt
from PySide6.QtGui import QKeyEvent, QKeySequence, QShortcut
from PySide6.QtWidgets import QDialog, QLabel, QLineEdit, QListWidget, QListWidgetItem, QVBoxLayout, QWidget

from .. import theme
from ..commands import focused_panel, qt_shortcut
from ..design import scale
from ..i18n import fmt, tr
from ..interaction.search import Entry, rank

if TYPE_CHECKING:
    from ..main_window import MainWindow

FAVOURITES = "commandSearch/favourites"
RECENTS = "commandSearch/recents"
MAX_RECENTS = 10
MAX_ROWS = 200
PATH_SEP = " \u203a "


def _keys(settings: QSettings, name: str) -> list[str]:
    value = settings.value(name, [])
    if isinstance(value, str):
        value = [value]
    return [v for v in value if isinstance(v, str)] if isinstance(value, list) else []


def collect(win: MainWindow, panel: str | None) -> list[Entry]:
    """What can be found now. ``panel``: the one that had the focus before the search."""
    out: list[Entry] = []
    local = {cid: (label, menu, default) for cid, label, menu, default in win.local_commands()}
    for cid, cmd in win.registry.commands.items():
        out.append(Entry(
            f"command:{cid}", tr(cmd.label), PATH_SEP.join(tr(m) for m in cmd.menu),
            QKeySequence(qt_shortcut(cmd.shortcut)).toString(QKeySequence.SequenceFormat.NativeText),
            enabled=cmd.enabled, runnable=not cmd.human_only, destructive=cmd.destructive,
            terms=(cmd.label, cid), focused=panel is not None and any(p == panel for _k, p in cmd.panel_shortcuts)))
    for cid, (label, menu, default) in local.items():
        if cid in win.registry.commands:
            continue
        keys = win._local_keys(cid, default)
        out.append(Entry(f"command:{cid}", tr(label), PATH_SEP.join(tr(m) for m in menu),
                         QKeySequence(keys[0]).toString(QKeySequence.SequenceFormat.NativeText) if keys else "",
                         terms=(label, cid)))
    for e in win.effects.effects:
        eid, name = str(e.get("id") or ""), str(e.get("name") or e.get("id") or "")
        if eid:
            kind = "transition" if "Transition" in str(e.get("kind") or "") else "effect"
            path = PATH_SEP.join(tr(str(c)) for c in e.get("category") or [])
            out.append(Entry(f"{kind}:{eid}", tr(name), path, terms=(name, eid)))
    for p in win.effects.presets:
        name = str(p.get("name") or "")
        if name:
            out.append(Entry(f"preset:preset:{name}", name, tr("Presets")))
    for p in win.effects.lumetri.get("presets") or []:
        name = str(p.get("name") or "") if isinstance(p, dict) else ""
        if name:
            out.append(Entry(f"lumetri:lumetri:{name}", tr(name), tr("Lumetri Presets"), terms=(name,)))
    for name, dock in win.docks.items():
        out.append(Entry(f"panel:{name}", dock.windowTitle() or tr(name), tr("Window"), terms=(name,)))
    return out


class CommandSearch(QDialog):
    def __init__(self, win: MainWindow) -> None:
        super().__init__(win)
        self.win = win
        self.setObjectName("commandSearch")
        self.setWindowTitle(tr("Command Search"))
        self.setAttribute(Qt.WidgetAttribute.WA_DeleteOnClose)
        self.entries = collect(win, focused_panel())
        self.shown: list[Entry] = []
        self.armed: str | None = None  # a destructive command waiting for the second Enter
        self.query = QLineEdit(self)
        self.query.setObjectName("commandSearch.query")
        self.query.setPlaceholderText(tr("Search commands, effects and panels"))
        self.query.setAccessibleName(tr("Search commands, effects and panels"))
        self.query.textChanged.connect(lambda _t: self.refill())
        self.query.installEventFilter(self)
        self.list = QListWidget(self)
        self.list.setObjectName("commandSearch.results")
        self.list.setUniformItemSizes(True)
        self.list.installEventFilter(self)
        self.list.itemClicked.connect(lambda it: self.activate(self.list.row(it)))
        self.list.itemActivated.connect(lambda it: self.activate(self.list.row(it)))
        self.list.currentRowChanged.connect(lambda _r: self.disarm())
        self.note = QLabel(tr("Enter: run · Ctrl+D: favourite"), self)
        self.note.setObjectName("commandSearch.note")
        layout = QVBoxLayout(self)
        layout.addWidget(self.query)
        layout.addWidget(self.list, 1)
        layout.addWidget(self.note)
        QShortcut(QKeySequence("Ctrl+D"), self, self.toggle_favourite)
        self.resize(scale.px(640), scale.px(420))
        self.refill()
        self.query.setFocus()

    # ----- the list -----
    def refill(self) -> None:
        self.disarm()
        favourites = _keys(self.win.settings, FAVOURITES)
        self.shown = rank(self.entries, self.query.text(), favourites, _keys(self.win.settings, RECENTS))[:MAX_ROWS]
        self.list.clear()
        dim = theme.current().c("text_dim")
        for e in self.shown:
            parts = ["\u2605 " + e.title if e.key in favourites else e.title]
            if e.path:
                parts.append(e.path)
            if e.shortcut:
                parts.append(e.shortcut)
            if not e.runnable:
                parts.append(tr("only from its menu"))
            it = QListWidgetItem("   \u00b7   ".join(parts))
            if not (e.enabled and e.runnable):
                it.setForeground(dim)
            self.list.addItem(it)
        if self.shown:
            self.list.setCurrentRow(0)

    def disarm(self) -> None:
        if self.armed is not None:
            self.armed = None
            self.note.setText(tr("Enter: run · Ctrl+D: favourite"))

    def current(self) -> Entry | None:
        row = self.list.currentRow()
        return self.shown[row] if 0 <= row < len(self.shown) else None

    def toggle_favourite(self) -> None:
        e = self.current()
        if e is None:
            return
        keys = _keys(self.win.settings, FAVOURITES)
        keys = [k for k in keys if k != e.key] if e.key in keys else [*keys, e.key]
        self.win.settings.setValue(FAVOURITES, keys)
        self.refill()
        for i, other in enumerate(self.shown):
            if other.key == e.key:
                self.list.setCurrentRow(i)

    KEYS = (Qt.Key.Key_Up, Qt.Key.Key_Down, Qt.Key.Key_PageUp, Qt.Key.Key_PageDown, Qt.Key.Key_Return, Qt.Key.Key_Enter)

    def eventFilter(self, watched: QObject, e: QEvent) -> bool:
        # these keys work the list; they are not the main window's shortcuts while the search is open
        if e.type() == QEvent.Type.ShortcutOverride and isinstance(e, QKeyEvent) and e.key() in self.KEYS:
            e.accept()
            return True
        if watched is self.query and e.type() == QEvent.Type.KeyPress and isinstance(e, QKeyEvent):
            key = e.key()
            if key in (Qt.Key.Key_Up, Qt.Key.Key_Down, Qt.Key.Key_PageUp, Qt.Key.Key_PageDown):
                step = {Qt.Key.Key_Up: -1, Qt.Key.Key_Down: 1, Qt.Key.Key_PageUp: -10, Qt.Key.Key_PageDown: 10}[Qt.Key(key)]
                if self.shown:
                    self.list.setCurrentRow(max(0, min(len(self.shown) - 1, self.list.currentRow() + step)))
                return True
            if key in (Qt.Key.Key_Return, Qt.Key.Key_Enter):
                if not e.isAutoRepeat():
                    self.activate(self.list.currentRow())
                return True
        return super().eventFilter(watched, e)

    def keyPressEvent(self, e: QKeyEvent) -> None:
        if e.key() in (Qt.Key.Key_Return, Qt.Key.Key_Enter):
            return  # handled by the field and the list; a dialog has no default button here
        super().keyPressEvent(e)

    # ----- running -----
    def activate(self, row: int) -> None:
        if not 0 <= row < len(self.shown):
            return
        e = self.shown[row]
        if not (e.enabled and e.runnable):
            return
        if e.destructive and self.armed != e.key:
            self.armed = e.key
            self.note.setText(fmt("{name} cannot simply be taken back. Press Enter again to run it.", name=e.title))
            return
        recents = [e.key, *(k for k in _keys(self.win.settings, RECENTS) if k != e.key)]
        self.win.settings.setValue(RECENTS, recents[:MAX_RECENTS])
        self.close()
        run(self.win, e.key)


def run(win: MainWindow, key: str) -> None:
    """Do what the entry ``key`` stands for, as its menu item or panel row does."""
    kind, _, rest = key.partition(":")
    if kind == "panel":
        dock = win.docks.get(rest)
        if dock is not None:
            dock.show()
            dock.raise_()
            if dock.isFloating():
                dock.activateWindow()
            body: QWidget | None = dock.widget()
            if body is not None:
                body.setFocus(Qt.FocusReason.OtherFocusReason)
        return
    if kind == "command":
        local = win.registry.local_actions.get(rest)
        if local is not None:
            local.trigger()
            return
        cmd = win.registry.commands.get(rest)
        if cmd is not None and cmd.enabled and not cmd.human_only:
            win.run_command(cmd)
        return
    if kind in ("effect", "transition", "preset", "lumetri"):
        win.effects.apply_entry(rest, kind)
