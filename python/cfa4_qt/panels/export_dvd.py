"""The Export window's DVD menu rows (MPEG-2, DVD-Video container only): a switch for a title menu
(heading), and a second switch for a chapter menu with one button per chapter marker (the buttons'
texts are the engine's ``dvdMenu`` defaults; the engine parameter takes others). They make the engine's ``dvdMenu`` parameter; without the switch the disc has
no menu and plays the title at once.

Automation ids: ``export.video.dvdMenu`` (switch), ``export.video.dvdMenuTitle``,
``export.video.dvdChapterMenu``, ``export.video.dvdSubtitles`` (the first caption track as a
selectable DVD subtitle stream; the engine parameter ``dvdSubtitleLanguage`` sets its language).
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import QObject, Signal
from PySide6.QtWidgets import QCheckBox, QFormLayout, QLineEdit, QWidget

from ..i18n import tr

# the most chapters the chapter menu lists (crates/export/src/dvd_menu.rs MAX_MENU_CHAPTERS)
MAX_MENU_CHAPTERS = 8
MAX_TEXT = 40


class DvdMenuRows(QObject):
    """The rows; ``changed`` fires when the user edits one."""

    changed = Signal()

    def __init__(self, parent: QWidget) -> None:
        super().__init__(parent)
        self.enabled = QCheckBox(tr("DVD menu"), parent)
        self.enabled.setObjectName("export.video.dvdMenu")
        self.title = QLineEdit(parent)
        self.title.setObjectName("export.video.dvdMenuTitle")
        self.title.setMaxLength(MAX_TEXT)
        self.chapters = QCheckBox(tr("Chapter menu"), parent)
        self.chapters.setObjectName("export.video.dvdChapterMenu")
        self.subtitles = QCheckBox(tr("DVD subtitles"), parent)
        self.subtitles.setObjectName("export.video.dvdSubtitles")
        self.enabled.toggled.connect(self._sync)
        for w in (self.enabled, self.chapters, self.subtitles):
            w.toggled.connect(lambda _c: self.changed.emit())
        self.title.textEdited.connect(lambda _t: self.changed.emit())
        self._form: QFormLayout | None = None
        self._rows: list[QWidget] = [self.enabled, self.title, self.chapters, self.subtitles]
        self._sync()

    def add_to(self, form: QFormLayout) -> None:
        """Append the rows to ``form`` (hidden until :meth:`show`)."""
        self._form = form
        form.addRow("", self.enabled)
        form.addRow(tr("Title"), self.title)
        form.addRow("", self.chapters)
        form.addRow("", self.subtitles)
        self.show(False)

    def show(self, dvd: bool) -> None:
        """Show the rows for a DVD-Video export, hide them otherwise."""
        form = self._form
        for w in self._rows:
            if form is not None:
                label = form.labelForField(w)
                if label is not None:
                    label.setVisible(dvd)
            w.setVisible(dvd)
        if dvd:
            self._sync()

    def _sync(self) -> None:
        on = self.enabled.isChecked()
        for w in (self.title, self.chapters):
            w.setEnabled(on)

    def load(self, settings: dict[str, Any]) -> None:
        """Show the resolved ``dvdMenu`` setting (null: no menu)."""
        menu = settings.get("dvdMenu")
        for w in (self.enabled, self.chapters, self.title, self.subtitles):
            w.blockSignals(True)
        self.subtitles.setChecked(bool(settings.get("dvdSubtitles")))
        self.enabled.setChecked(isinstance(menu, dict))
        if isinstance(menu, dict):
            self.title.setText(str(menu.get("title") or ""))
            self.chapters.setChecked(bool(menu.get("chapterMenu")))
        for w in (self.enabled, self.chapters, self.title, self.subtitles):
            w.blockSignals(False)
        self._sync()

    def params(self) -> dict[str, Any]:
        """The ``dvdMenu`` parameter: an object, or null for no menu."""
        if not self.enabled.isChecked():
            return {"dvdMenu": None}
        return {"dvdMenu": {"title": self.title.text(), "chapterMenu": self.chapters.isChecked()}}

    def subtitle_params(self) -> dict[str, Any]:
        """The ``dvdSubtitles`` parameter."""
        return {"dvdSubtitles": self.subtitles.isChecked()}
