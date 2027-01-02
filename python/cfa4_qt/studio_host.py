"""Creative studios plugged into the Qt GUI (CFA4-CREATIVE-AI-WORKFLOW-001 phase A, ADR 0025).

A studio is an installed package with an entry point in the ``cfa4.studios`` group that names a
``register(host)`` function. It adds its dock panels and menu items through :class:`StudioHost` and
changes the project only through the engine (``plan.prepare`` / ``plan.commit`` / ``plan.discard``).
A studio that fails to load or to register is logged and removed; the editor runs on.
"""

from __future__ import annotations

from collections.abc import Callable, Iterable
from dataclasses import dataclass, field
from importlib.metadata import EntryPoint, entry_points
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtGui import QAction
from PySide6.QtWidgets import QDockWidget, QMenu, QWidget

from .i18n import tr
from .window_menu import PANELS

ENTRY_POINT_GROUP = "cfa4.studios"
ACTION_PREFIX = "studio."


@dataclass
class Studio:
    """What one studio added to the window."""

    name: str
    docks: list[str] = field(default_factory=list)
    tool_actions: list[QAction] = field(default_factory=list)
    new_project_actions: list[QAction] = field(default_factory=list)
    audio_track_actions: list[tuple[str, str, Callable[[int], None]]] = field(default_factory=list)


class StudioHost:
    """The part of the main window a studio may use."""

    def __init__(self, window: Any, studio: Studio) -> None:
        self._window = window
        self._studio = studio

    @property
    def engine(self) -> Any:
        """The window's engine client."""
        return self._window.engine

    def log(self, message: str, error: bool = False) -> None:
        self._window.events.log(message, error=error, source=self._studio.name)

    def add_panel(self, title: str, widget: QWidget) -> QDockWidget:
        """A dock panel, closed until Window ▸ <title>. ``title`` must be unused."""
        if not title or title in self._window.docks or any(title == p.title for p in PANELS):
            raise ValueError(f"panel title is empty or already used: {title!r}")
        dock: QDockWidget = self._window._dock(title, widget, Qt.DockWidgetArea.RightDockWidgetArea)
        dock.hide()
        self._studio.docks.append(title)
        return dock

    def add_menu_action(
        self, object_name: str, label: str, callback: Callable[[], None], *, new_project: bool = False
    ) -> QAction:
        """A Tools menu item, or with ``new_project`` a File ▸ New item. ``object_name`` starts
        with ``studio.`` and is the item's automation id."""
        _check_name(object_name)
        action = QAction(label, self._window)
        action.setObjectName(object_name)

        def run(_checked: bool = False) -> None:
            try:
                callback()
            except Exception as error:  # a studio's error is shown, the editor runs on
                self.log(f"{object_name}: {type(error).__name__}: {error}", error=True)

        action.triggered.connect(run)
        (self._studio.new_project_actions if new_project else self._studio.tool_actions).append(action)
        return action

    def add_audio_track_action(self, object_name: str, label: str, callback: Callable[[int], None]) -> None:
        """An item in the menu of an audio track's header in the Timeline; ``callback`` gets the
        track's id. ``object_name`` starts with ``studio.`` and is the item's automation id."""
        _check_name(object_name)

        def run(track: int) -> None:
            try:
                callback(track)
            except Exception as error:  # as for a menu item
                self.log(f"{object_name}: {type(error).__name__}: {error}", error=True)

        self._studio.audio_track_actions.append((object_name, label, run))


def _check_name(object_name: str) -> None:
    if not object_name.startswith(ACTION_PREFIX):
        raise ValueError(f"a studio action's object name starts with {ACTION_PREFIX!r}: {object_name!r}")


def installed_studios() -> Iterable[EntryPoint]:
    return entry_points(group=ENTRY_POINT_GROUP)


def load_studios(window: Any) -> list[Studio]:
    """Register every installed studio, in name order. Never raises for a broken studio."""
    try:
        found = sorted(installed_studios(), key=lambda e: e.name)
    except Exception as error:  # broken package metadata
        _report(window, ENTRY_POINT_GROUP, error)
        return []
    studios: list[Studio] = []
    for entry in found:
        if any(s.name == entry.name for s in studios):
            continue  # the same package installed twice (system and user site)
        studio = Studio(entry.name)
        try:
            entry.load()(StudioHost(window, studio))
        except (Exception, SystemExit) as error:
            _remove(window, studio)
            _report(window, entry.name, error)
            continue
        studios.append(studio)
    return studios


def add_to_menus(studios: list[Studio], docks: dict[str, QDockWidget], window_menu: QMenu,
                 tools_menu: QMenu, file_menu: QMenu | None) -> None:
    """Put the studios' items into freshly built menus (the menus are rebuilt on language and
    workspace changes; the actions stay)."""
    panels = [docks[title].toggleViewAction() for s in studios for title in s.docks if title in docks]
    if panels:
        window_menu.addSeparator()
        window_menu.addActions(panels)
    tools = [a for s in studios for a in s.tool_actions]
    if tools:
        tools_menu.addSeparator()
        tools_menu.addActions(tools)
    new = [a for s in studios for a in s.new_project_actions]
    if new and file_menu is not None:
        subs = (a.menu() for a in file_menu.actions())
        target = next((m for m in subs if isinstance(m, QMenu) and m.objectName() == "menu.File.New"), file_menu)
        target.addActions(new)


def _remove(window: Any, studio: Studio) -> None:
    """Undo a half-done registration."""
    for title in studio.docks:
        dock = window.docks.pop(title, None)
        if dock is not None:
            window.removeDockWidget(dock)
            dock.setObjectName("")
            dock.deleteLater()
    for action in (*studio.tool_actions, *studio.new_project_actions):
        action.setObjectName("")
        action.deleteLater()


def _report(window: Any, name: str, error: BaseException) -> None:
    detail = f"{type(error).__name__}: {error}"
    window.events.log(tr("The studio {name} could not be loaded: {error}").format(name=name, error=detail), error=True)
