"""The separately launched Subtitler (SUBTITLE-STUDIO-PLAN-001 F3.5, VISION 2.7, decision D1).

``cfa4-qt --subtitles [FILE…]`` starts the same Qt GUI and the same engine, but shows only this
window: the Text panel's Captions tab, in a window of its own, without the video editor's
workspace. Nothing is copied: the window borrows the full editor's Text panel (as the quick-mode
window borrows the Program monitor), so the commands, the caption model, the revisions of F3.4 and
the settings are the editor's own. "Open in Full Editor" gives the panel back and shows the editor.

Until the ADR 0014 launcher exists the launch mode is ``cfa4-qt --subtitles``; only the
``Exec=`` line of ``packaging/linux/io.github.ubuntuokos.cfa4.subtitles.desktop`` will change.
Every interactive widget has an automation id (``subtitler.*``).
"""

from __future__ import annotations

from typing import Any, Protocol

from PySide6.QtGui import QAction, QCloseEvent, QDragEnterEvent, QDropEvent, QKeySequence
from PySide6.QtWidgets import QFileDialog, QMainWindow, QVBoxLayout, QWidget

from .i18n import tr
from .subtitle_files import OPEN_FILTER, SUBTITLE_SUFFIXES, subtitle_file, subtitle_files

class SubtitlerHost(Protocol):
    """What the window needs of the full editor's window."""

    settings: Any

    def borrow_text_panel(self) -> QWidget | None: ...
    def return_text_panel(self, panel: QWidget) -> None: ...
    def run_preset(self, cid: str, params: dict[str, Any]) -> None: ...
    def leave_subtitler(self) -> None: ...
    def quit_from_subtitler(self) -> None: ...


class SubtitlerWindow(QMainWindow):
    def __init__(self, host: SubtitlerHost, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.host = host
        self.panel: Any = None
        self._quitting = False
        self.setObjectName("subtitler")
        self.setWindowTitle("CFA4 " + tr("Subtitles"))
        self.setAcceptDrops(True)
        body = QWidget(self)
        body.setObjectName("subtitler.body")
        self.body_layout = QVBoxLayout(body)
        self.body_layout.setContentsMargins(0, 0, 0, 0)
        self.setCentralWidget(body)
        self._build_menu()

    def _build_menu(self) -> None:
        menu = self.menuBar().addMenu(tr("File"))
        menu.setObjectName("subtitler.menu.file")
        self.open_action = self._action(menu, "subtitler.file.open", tr("Open…"), self.choose_file, QKeySequence.StandardKey.Open)
        self.export_action = self._action(menu, "subtitler.file.export", tr("Export captions…"), self.export_captions)
        menu.addSeparator()
        self.full_editor_action = self._action(menu, "subtitler.file.fullEditor", tr("Open in Full Editor"), self.host.leave_subtitler)
        self.quit_action = self._action(menu, "subtitler.file.quit", tr("Quit"), self.host.quit_from_subtitler, QKeySequence.StandardKey.Quit)

    def _action(self, menu: Any, name: str, text: str, slot: Any, shortcut: QKeySequence.StandardKey | None = None) -> QAction:
        action: QAction = menu.addAction(text)
        action.setObjectName(name)
        if shortcut is not None:
            action.setShortcut(QKeySequence(shortcut))
        action.triggered.connect(lambda _checked=False: slot())
        return action

    # ----- the borrowed panel -----
    def enter(self, paths: list[str] | None = None) -> None:
        """Show the window with the Text panel's Captions tab in it, and open ``paths``."""
        if self.panel is None:
            self.panel = self.host.borrow_text_panel()
            if self.panel is not None:
                self.panel.tabs.hide()  # only the Captions tab is the Subtitler's
                self.panel.set_tab("Captions")
                self.body_layout.addWidget(self.panel)
                self.panel.show()
        self.show()
        self.raise_()
        self.activateWindow()
        self.open_files(paths or [])

    def give_back_panel(self) -> None:
        if self.panel is not None:
            self.body_layout.removeWidget(self.panel)
            self.panel.tabs.show()
            self.host.return_text_panel(self.panel)
            self.panel = None

    # ----- files -----
    def open_files(self, paths: list[str]) -> None:
        """Import each subtitle file as a caption track of the sequence the first one made; the
        engine says what did not come through (the panel shows the answer)."""
        for path in subtitle_files(paths):
            self.host.run_preset("captions.import", {"path": path})

    def choose_file(self) -> None:
        paths, _filter = QFileDialog.getOpenFileNames(self, tr("Open…"), "", OPEN_FILTER)
        self.open_files(paths)

    def export_captions(self) -> None:
        self.host.run_preset("captions.export", {})

    def dragEnterEvent(self, e: QDragEnterEvent) -> None:
        if any(subtitle_file(url.toLocalFile()) for url in e.mimeData().urls()):
            e.acceptProposedAction()

    def dropEvent(self, e: QDropEvent) -> None:
        self.open_files([url.toLocalFile() for url in e.mimeData().urls()])
        e.acceptProposedAction()

    # ----- closing -----
    def close_for_quit(self) -> None:
        """The application is quitting: close without asking again."""
        self._quitting = True
        self.close()

    def closeEvent(self, e: QCloseEvent) -> None:
        if self._quitting:
            e.accept()
            return
        # closing the Subtitler quits CFA4, through the editor's unsaved-changes question
        e.ignore()
        self.host.quit_from_subtitler()


__all__ = ["SUBTITLE_SUFFIXES", "SubtitlerWindow", "subtitle_file", "subtitle_files"]
