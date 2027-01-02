"""Sound Effects (phase F7): search the licence-gated sound catalogue and place a sound.

A catalogue is a folder with an ``sfx.json`` and the sound files it lists (``cfa4-sfx``); no sound
ships with CFA4. The panel only asks and shows:

* ``sfx.loadDir`` reads the catalogue folder the user picks (remembered in the settings); a sound
  whose file is missing or changed, or whose licence is not open, is listed as refused with the reason,
* ``sfx.search`` fills the list (one search box over the id, name and tags),
* ``sfx.get`` fills the details: the licence, where the sound came from and the credit line,
* Find similar asks ``sfx.similar`` and shows the sounds most like the chosen one first (the engine
  analyses a large catalogue in steps; the panel asks again until none is left); typing in the
  search box goes back to the search,
* Place sends ``sfx.place`` (the engine checks the file again, records the licence on the project
  item and places the sound at the playhead, one undo step).

Automation ids: ``sfx.folder``, ``sfx.open``, ``sfx.search``, ``sfx.list`` (rows are the parts
``sfx.item.<id>``), ``sfx.similar``, ``sfx.name``, ``sfx.license``, ``sfx.source``, ``sfx.credit``, ``sfx.place``,
``sfx.message``.
"""

from __future__ import annotations

import os
from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QRect, QSettings, Qt, QUrl, Signal
from PySide6.QtGui import QFontMetrics
from PySide6.QtWidgets import (
    QFileDialog,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QComboBox,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..i18n import fmt, tr
from ..design import scale

SETTINGS_KEY = "sfx/folder"
MAX_ROWS = 500  # what an engine sends is untrusted


def _list(value: Any) -> list[Any]:
    return value if isinstance(value, list) else []


def _dict(value: Any) -> dict[str, Any]:
    return value if isinstance(value, dict) else {}


def _text(value: Any) -> str:
    return value if isinstance(value, str) else ""


def default_player() -> Any:
    """A Qt Multimedia player on the default output, or None when the machine has no audio output
    (or Qt Multimedia cannot load): the Listen button is then switched off, never an error.
    The backend was chosen at start-up by ``audio_backend.apply`` (PulseAudio when PipeWire is broken)."""
    try:
        from PySide6.QtMultimedia import QAudioOutput, QMediaDevices, QMediaPlayer

        if not QMediaDevices.audioOutputs():
            return None
        player = QMediaPlayer()
        out = QAudioOutput()
        player.setAudioOutput(out)
        player._cfa4_output = out  # type: ignore[attr-defined]  # keeps the output alive with the player
        return player
    except Exception:  # noqa: BLE001 - a missing or broken audio stack must not stop the panel
        return None


class SfxPanel(QWidget):
    """Window ▸ Sound Effects."""

    command = Signal(str, dict)
    message = Signal(str)

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.SoundEffects")
        self.engine = engine
        self.settings: QSettings | None = None
        self.folder = ""
        self.current: str | None = None
        self._similar_run = 0
        self._file = ""
        self._autoloaded = False
        # a file dialog tests replace: (title, start) -> folder or ""
        self.pick_folder: Callable[[str, str], str] = lambda title, start: QFileDialog.getExistingDirectory(self, title, start)
        # a file dialog tests replace: (title, start) -> a .zip file or ""
        self.pick_archive: Callable[[str, str], str] = lambda title, start: QFileDialog.getOpenFileName(self, title, start, "Zip (*.zip)")[0]
        # builds the player on first use; tests replace it
        self.make_player: Callable[[], Any] = default_player
        self.player: Any = None
        self._player_tried = False

        root = QVBoxLayout(self)
        root.setContentsMargins(scale.px(6), scale.px(6), scale.px(6), scale.px(6))
        top = QHBoxLayout()
        self.folder_label = QLabel(tr("No sound folder"), self)
        self.folder_label.setObjectName("sfx.folder")
        self.folder_label.setEnabled(False)
        top.addWidget(self.folder_label, 1)
        self.open_button = QPushButton(tr("Open folder…"), self)
        self.open_button.setObjectName("sfx.open")
        self.open_button.clicked.connect(self.choose_folder)
        top.addWidget(self.open_button)
        self.import_button = QPushButton(tr("Import pack…"), self)
        self.import_button.setObjectName("sfx.importPack")
        self.import_button.clicked.connect(self.import_pack)
        top.addWidget(self.import_button)
        root.addLayout(top)
        self.search = QLineEdit(self)
        self.search.setObjectName("sfx.search")
        self.search.setPlaceholderText(tr("Search sounds"))
        self.search.setClearButtonEnabled(True)
        self.search.textChanged.connect(lambda _t: self.refresh())
        root.addWidget(self.search)
        self.tag = QComboBox(self)
        self.tag.setObjectName("sfx.tag")
        self.tag.addItem(tr("All tags"), "")
        self.tag.currentIndexChanged.connect(lambda _i: self.refresh())
        root.addWidget(self.tag)
        self.list = QListWidget(self)
        self.list.setObjectName("sfx.list")
        self.list.currentItemChanged.connect(self._row_changed)
        root.addWidget(self.list, 1)
        self.count = QLabel("", self)
        self.count.setObjectName("sfx.count")
        self.count.setEnabled(False)
        root.addWidget(self.count)
        self.name = QLabel("", self)
        self.name.setObjectName("sfx.name")
        f = self.name.font()
        f.setBold(True)
        self.name.setFont(f)
        root.addWidget(self.name)
        self.license = QLabel("", self)
        self.license.setObjectName("sfx.license")
        self.source = QLabel("", self)
        self.source.setObjectName("sfx.source")
        self.source.setWordWrap(True)
        self.credit = QLabel("", self)
        self.credit.setObjectName("sfx.credit")
        self.credit.setWordWrap(True)
        for w in (self.license, self.source, self.credit):
            root.addWidget(w)
        self.similar_button = QPushButton(tr("Find similar"), self)
        self.similar_button.setObjectName("sfx.similar")
        self.similar_button.setEnabled(False)
        self.similar_button.clicked.connect(self.find_similar)
        root.addWidget(self.similar_button)
        self.listen_button = QPushButton(tr("Listen"), self)
        self.listen_button.setObjectName("sfx.listen")
        self.listen_button.setEnabled(False)
        self.listen_button.clicked.connect(self.listen)
        root.addWidget(self.listen_button)
        self.place_button = QPushButton(tr("Place at playhead"), self)
        self.place_button.setObjectName("sfx.place")
        self.place_button.setEnabled(False)
        self.place_button.clicked.connect(self.place)
        root.addWidget(self.place_button)
        self.note = QLabel("", self)
        self.note.setObjectName("sfx.message")
        self.note.setWordWrap(True)
        root.addWidget(self.note)

    def attach_settings(self, settings: QSettings | None) -> None:
        self.settings = settings

    def watch(self, shown: bool) -> None:
        """The first time the panel opens, load the folder remembered in the settings."""
        if not shown or self._autoloaded or not self._ready():
            return
        self._autoloaded = True
        saved = self.settings.value(SETTINGS_KEY, "") if self.settings is not None else ""
        if isinstance(saved, str) and saved:
            self.load_folder(saved)

    def choose_folder(self) -> None:
        path = self.pick_folder(tr("Open folder…"), self.folder)
        if path:
            self.load_folder(path)

    def import_pack(self) -> None:
        """Unpacks a zip of sounds into a new subfolder of the open sound folder (``pack.extract``), then reloads.

        With no folder open the person first picks the folder the pack is unpacked into."""
        if not self._ready():
            self._say(tr("The engine is not running."))
            return
        library = self.folder or self.pick_folder(tr("Open folder…"), "")
        if not library:
            return
        archive = self.pick_archive(tr("Import pack…"), library)
        if not archive:
            return
        stem = os.path.splitext(os.path.basename(archive))[0] or "pack"
        dest = os.path.join(library, stem)
        n = 2
        while os.path.exists(dest):  # never into an existing folder: the engine refuses it
            dest = os.path.join(library, f"{stem}-{n}")
            n += 1

        def unpacked(result: Any, _b: Any = None) -> None:
            count = len(_list(result.get("files"))) if isinstance(result, dict) else 0
            self.load_folder(library)
            self._say(fmt("{n} files unpacked into {dest}.", n=count, dest=dest))

        self.engine.execute("pack.extract", {"archive": archive, "dest": dest}, on_reply=unpacked, on_error=lambda m: self._say(str(m)))

    def load_folder(self, path: str) -> None:
        if not self._ready():
            self._say(tr("The engine is not running."))
            return
        self.engine.execute("sfx.loadDir", {"path": path}, on_reply=lambda r, _b=None: self._loaded(path, r), on_error=lambda m: self._say(str(m)))

    def _loaded(self, path: str, result: Any) -> None:
        if not isinstance(result, dict):
            return
        self.folder = path
        if self.settings is not None:
            self.settings.setValue(SETTINGS_KEY, path)
        self.folder_label.setText(path)
        self.folder_label.setToolTip(path)
        rejected = _list(result.get("rejected"))
        sounds = result.get("sounds")
        text = fmt("{n} sounds loaded.", n=int(sounds) if isinstance(sounds, int | float) else 0)
        if rejected:
            first = _dict(rejected[0])
            text += " " + fmt("{n} sounds were refused (first: {id}: {reason}).", n=len(rejected), id=_text(first.get("id")), reason=_text(first.get("reason")))
        self._say(text)
        self.current = None
        self._show_detail(None)
        self.refresh()

    def _ready(self) -> bool:
        return bool(getattr(self.engine, "running", False))

    def _say(self, text: str) -> None:
        self.note.setText(text)
        if text:
            self.message.emit(text)

    def refresh(self) -> None:
        if not self._ready():
            return
        self._similar_run += 1  # a search replaces a running "Find similar"
        params: dict[str, Any] = {"query": self.search.text(), "limit": 200}
        tag = self.tag.currentData()
        if isinstance(tag, str) and tag:
            params["tag"] = tag
        self.engine.execute("sfx.search", params, on_reply=self._searched, on_error=lambda m: self._say(str(m)))

    def _fill_tags(self, rows: list[Any]) -> None:
        """The tag list follows the sounds of the search; while a tag is chosen it stays as it is."""
        chosen = self.tag.currentData()
        if isinstance(chosen, str) and chosen:
            return
        tags = sorted({t for row in rows for t in _list(_dict(row).get("tags")) if isinstance(t, str) and t}, key=str.lower)
        self.tag.blockSignals(True)
        self.tag.clear()
        self.tag.addItem(tr("All tags"), "")
        for t in tags[:MAX_ROWS]:
            self.tag.addItem(t, t)
        self.tag.blockSignals(False)

    def _searched(self, result: Any, _b: Any = None) -> None:
        r = _dict(result)
        keep = self.current
        self._fill_tags(_list(r.get("sounds")))
        self._fill_list(_list(r.get("sounds")))
        total = r.get("total")
        self.count.setText(fmt("{n} sounds", n=int(total) if isinstance(total, int | float) else self.list.count()))
        if keep is not None:
            for i in range(self.list.count()):
                it = self.list.item(i)
                if it is not None and it.data(Qt.ItemDataRole.UserRole) == keep:
                    self.list.setCurrentRow(i)
                    return
        self.current = None
        self._show_detail(None)

    def _fill_list(self, rows: list[Any]) -> None:
        self.list.blockSignals(True)
        self.list.clear()
        for row in rows[:MAX_ROWS]:
            d = _dict(row)
            sid = _text(d.get("id"))
            if not sid:
                continue
            item = QListWidgetItem(_text(d.get("name")) or sid)
            item.setData(Qt.ItemDataRole.UserRole, sid)
            self.list.addItem(item)
        self.list.blockSignals(False)

    # ----- sounds like this one -----
    def find_similar(self) -> None:
        if self.current is None or not self._ready():
            return
        self._similar_run += 1
        self._similar_step(self._similar_run, self.current, self.name.text(), None)

    def _similar_step(self, run: int, sid: str, name: str, left: int | None) -> None:
        def got(result: Any, _b: Any = None) -> None:
            if run != self._similar_run:
                return  # the person searched or asked for another sound meanwhile
            r = _dict(result)
            pending = r.get("pending")
            # ask again while the engine is still analysing, but only while it gets somewhere
            if isinstance(pending, int) and pending > 0 and (left is None or pending < left):
                self._say(fmt("Analysing sounds: {n} left…", n=pending))
                self._similar_step(run, sid, name, pending)
                return
            self._fill_list(_list(r.get("sounds")))
            self.count.setText(fmt("{n} sounds", n=self.list.count()))
            self._say(fmt("Sounds similar to {name}", name=name))

        self.engine.execute("sfx.similar", {"sfx": sid, "limit": 50}, on_reply=got, on_error=lambda m: self._say(str(m)))

    def _row_changed(self, item: QListWidgetItem | None, _prev: Any = None) -> None:
        sid = item.data(Qt.ItemDataRole.UserRole) if item is not None else None
        if isinstance(sid, str):
            self.select(sid)

    def select(self, sid: str) -> None:
        self.current = sid
        if not self._ready():
            return
        self.engine.execute("sfx.get", {"sfx": sid}, on_reply=lambda r, _b=None: self._got(sid, r), on_error=lambda m: self._say(str(m)))

    def _got(self, sid: str, result: Any) -> None:
        if sid == self.current:
            self._show_detail(_dict(result) or None)

    def _show_detail(self, d: dict[str, Any] | None) -> None:
        if d is None:
            for w in (self.name, self.license, self.source, self.credit):
                w.setText("")
            self.place_button.setEnabled(False)
            self.similar_button.setEnabled(False)
            self._stop_listening()
            self.listen_button.setEnabled(False)
            return
        lic = _dict(d.get("license"))
        self.name.setText(_text(d.get("name")))
        self.license.setText(fmt("Licence: {spdx}", spdx=_text(lic.get("spdx"))))
        self.source.setText(fmt("Source: {source}", source=_text(lic.get("source"))))
        credit = _text(lic.get("attribution"))
        self.credit.setText(fmt("Credit: {credit}", credit=credit) if credit else "")
        self.place_button.setEnabled(True)
        self.similar_button.setEnabled(True)
        self._file = _text(d.get("file"))
        self._stop_listening()
        self.listen_button.setEnabled(bool(self._file) and self._get_player() is not None)

    # ----- listen before placing -----
    def _get_player(self) -> Any:
        if not self._player_tried:
            self._player_tried = True
            self.player = self.make_player()
            if self.player is not None:
                self.player.playbackStateChanged.connect(self._playback_changed)
        return self.player

    def listen(self) -> None:
        """Plays the chosen sound from the catalogue on the default output; a second click stops it.
        Nothing is imported or placed, and the project is not touched."""
        player = self._get_player()
        if player is None or not self._file:
            return
        if self.listen_button.text() == tr("Stop"):
            self._stop_listening()
            return
        try:
            player.setSource(QUrl.fromLocalFile(self._file))
            player.play()
        except Exception as e:  # noqa: BLE001 - playback trouble is shown, not raised
            self._say(str(e))
            return
        self.listen_button.setText(tr("Stop"))

    def _stop_listening(self) -> None:
        if self.player is not None:
            try:
                self.player.stop()
            except Exception:  # noqa: BLE001
                pass
        self.listen_button.setText(tr("Listen"))

    def _playback_changed(self, state: Any) -> None:
        # the sound ended by itself: the button goes back to Listen
        if getattr(state, "name", "") == "StoppedState" or state == 0:
            self.listen_button.setText(tr("Listen"))

    def place(self) -> None:
        if self.current is not None:
            self.command.emit("sfx.place", {"sfx": self.current})

    def automation_parts(self) -> list[tuple[str, QRect, str]]:
        out: list[tuple[str, QRect, str]] = []
        view = self.list.viewport()
        for i in range(self.list.count()):
            item = self.list.item(i)
            sid = item.data(Qt.ItemDataRole.UserRole) if item is not None else None
            if item is None or not isinstance(sid, str):
                continue
            r = self.list.visualItemRect(item).intersected(view.rect())
            if r.isValid():
                out.append((f"sfx.item.{sid}", r.translated(view.pos()), item.text()))
        return out

    def row_text(self, sid: str) -> str:
        for i in range(self.list.count()):
            item = self.list.item(i)
            if item is not None and item.data(Qt.ItemDataRole.UserRole) == sid:
                return QFontMetrics(self.font()).elidedText(item.text(), Qt.TextElideMode.ElideRight, 10_000)
        return ""
