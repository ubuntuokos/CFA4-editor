"""Credits template browser (F10-C17, CFA4-TITLE-CREDITS-001 3.2; Q7, Q16, Q17).

One browser for the credits templates (``.cfa4credtpl``: built in, the user's, the project's)
and the graphics templates (``.fcgt``) the title, chapter and lower-third pages fill. It filters
by the plan's ten content kinds and by film genre, shows a picture of the chosen template
(``graphics.credits.thumbnail`` of its sample, ``graphics.template.thumbnail`` of a graphic),
imports and exports template files, saves a template under a new name (a built-in one stays as
it is) and keeps the user's own genres. Everything is the engine's
(``crates/engine/src/credits.rs``); the browser only lists, asks and shows.
"""

from __future__ import annotations

import base64
from collections.abc import Callable
from pathlib import Path
from typing import Any, Protocol

from PySide6.QtCore import Qt, Signal
from PySide6.QtGui import QImage, QPixmap
from PySide6.QtWidgets import (
    QCheckBox,
    QComboBox,
    QDialog,
    QDialogButtonBox,
    QFileDialog,
    QFormLayout,
    QHBoxLayout,
    QInputDialog,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QPushButton,
    QSplitter,
    QVBoxLayout,
    QWidget,
)

from ..design import content_panels as CP
from ..i18n import N_, fmt, tr
from ..design import scale

Reply = Callable[[Any, bytes | None], None]
Failure = Callable[[str], None]


class Engine(Protocol):
    def execute(
        self,
        command: str,
        params: dict[str, Any] | None = None,
        on_reply: Reply | None = None,
        on_error: Failure | None = None,
    ) -> int: ...


TEMPLATE_FILTER = N_("Credits template (*.cfa4credtpl)")
GRAPHICS_FILTER = N_("Graphics template (*.fcgt)")

# The ten content kinds (the engine's ids); the names are translated here.
KINDS: dict[str, str] = {
    "opening": N_("Film Openings"),
    "closing": N_("Film Endings"),
    "classic": N_("Classic Credits"),
    "roll": N_("Rolling Credits"),
    "castIntro": N_("Cast Introductions"),
    "documentary": N_("Documentary Titles"),
    "lowerThird": N_("Lower Thirds"),
    "chapter": N_("Chapter Titles"),
    "animatedText": N_("Animated Text"),
    "broadcast": N_("Show and Broadcast Graphics"),
}

# The built-in genres (the engine's ids and English names); the user's own come from the engine.
GENRES: dict[str, str] = {
    "drama": N_("Drama"),
    "comedy": N_("Comedy"),
    "action": N_("Action"),
    "thriller": N_("Thriller and Crime"),
    "horror": N_("Horror"),
    "scifi": N_("Science Fiction"),
    "fantasy": N_("Fantasy"),
    "romance": N_("Romance"),
    "animation": N_("Animation"),
    "family": N_("Family and Children"),
    "documentary": N_("Documentary"),
    "historical": N_("Historical and Costume"),
    "war": N_("War"),
    "western": N_("Western"),
    "musical": N_("Music and Musical"),
    "dance": N_("Dance"),
    "parody": N_("Parody"),
    "short": N_("Short and Festival Film"),
    "live": N_("Live Show and Broadcast"),
    "news": N_("News"),
    "reality": N_("Reality Show"),
}

# Which graphics templates show under a kind: a word of their category.
GRAPHICS_KINDS: dict[str, str] = {
    "lowerThird": "lower",
    "broadcast": "lower",
    "opening": "title",
    "chapter": "title",
    "closing": "end credits",
    "roll": "end credits",
}

SOURCES: dict[str, str] = {"builtin": N_("built in"), "user": N_("mine"), "project": N_("this project")}


def genre_name(genre: dict[str, Any]) -> str:
    """A genre's name in the GUI language: the built-in ones are translated, the user's are not."""
    gid = str(genre.get("id") or "")
    name = str(genre.get("name") or gid)
    return tr(GENRES[gid]) if genre.get("builtin") and gid in GENRES else name


def template_name(t: dict[str, Any]) -> str:
    """A built-in template's name in the GUI language (the genre designs are named after their
    genre); the user's keep theirs."""
    name = str(t.get("name") or t.get("id") or "")
    return tr(name) if t.get("category") == "builtin" else name


def matches(entry: dict[str, Any], kind: str | None, genre: str | None, source: str | None, query: str) -> bool:
    """Does a browser entry (a credits template, or a graphics template with ``graphics: True``)
    pass the filters? Graphics templates have no genre; their kind follows their category."""
    q = query.strip().casefold()
    if (
        q
        and q not in str(entry.get("name", "")).casefold()
        and q not in str(entry.get("description", "")).casefold()
        and q not in template_name(entry).casefold()
    ):
        return False
    if entry.get("graphics"):
        if genre:
            return False
        if source and source != ("builtin" if entry.get("builtin") else "user"):
            return False
        if kind:
            cat = str(entry.get("category", "")).casefold()
            want = GRAPHICS_KINDS.get(kind, "")
            return bool(want) and want in cat
        return True
    if kind and kind not in (entry.get("kinds") or []):
        return False
    if genre and genre not in (entry.get("genres") or []):
        return False
    return not (source and entry.get("category") != source)


class GenreDialog(QDialog):
    """The genres: the user adds, renames and deletes their own; built-in ones are hidden and
    shown again, never deleted."""

    changed = Signal()

    def __init__(self, engine: Engine, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("credits.genres")
        self.setWindowTitle(tr("Genres"))
        self.engine = engine
        self.genres: list[dict[str, Any]] = []
        self.list = QListWidget(self)
        self.list.setObjectName("credits.genres.list")
        self.list.currentRowChanged.connect(lambda _r: self._update())
        self.status = QLabel(self)
        self.status.setWordWrap(True)
        self.add_button = QPushButton(tr("Add…"), self)
        self.add_button.setObjectName("credits.genres.add")
        self.add_button.clicked.connect(self._add)
        self.rename_button = QPushButton(tr("Rename…"), self)
        self.rename_button.setObjectName("credits.genres.rename")
        self.rename_button.clicked.connect(self._rename)
        self.remove_button = QPushButton(tr("Delete"), self)
        self.remove_button.setObjectName("credits.genres.remove")
        self.remove_button.clicked.connect(lambda: self.remove(self.current_id() or ""))
        self.show_button = QPushButton(tr("Show"), self)
        self.show_button.setObjectName("credits.genres.show")
        self.show_button.clicked.connect(lambda: self.show_genre(self.current_id() or ""))
        buttons = QVBoxLayout()
        for b in (self.add_button, self.rename_button, self.remove_button, self.show_button):
            buttons.addWidget(b)
        buttons.addStretch(1)
        row = QHBoxLayout()
        row.addWidget(self.list, 1)
        row.addLayout(buttons)
        close = QDialogButtonBox(QDialogButtonBox.StandardButton.Close, self)
        close.rejected.connect(self.reject)
        lay = QVBoxLayout(self)
        lay.addLayout(row, 1)
        lay.addWidget(self.status)
        lay.addWidget(close)
        self.load()

    def current(self) -> dict[str, Any] | None:
        i = self.list.currentRow()
        return self.genres[i] if 0 <= i < len(self.genres) else None

    def current_id(self) -> str | None:
        g = self.current()
        return str(g["id"]) if g else None

    def load(self, select: str | None = None) -> None:
        def done(result: Any, _b: bytes | None) -> None:
            items = result.get("genres") if isinstance(result, dict) else None
            if not isinstance(items, list):
                return
            keep = select or self.current_id()
            self.genres = [g for g in items if isinstance(g, dict) and g.get("id")]
            self.list.clear()
            for g in self.genres:
                text = genre_name(g)
                if g.get("hidden"):
                    text = fmt("{name} (hidden)", name=text)
                elif not g.get("builtin"):
                    text = f"{text} ({tr('mine')})"
                item = QListWidgetItem(text)
                item.setData(Qt.ItemDataRole.UserRole, g["id"])
                self.list.addItem(item)
            ids = [g["id"] for g in self.genres]
            self.list.setCurrentRow(ids.index(keep) if keep in ids else 0)
            self._update()

        self.engine.execute("graphics.credits.genres", {}, on_reply=done, on_error=self.status.setText)

    def _update(self) -> None:
        g = self.current()
        builtin = bool(g and g.get("builtin"))
        self.rename_button.setEnabled(bool(g) and not builtin)
        self.remove_button.setEnabled(bool(g) and not (g or {}).get("hidden"))
        self.remove_button.setText(tr("Hide") if builtin else tr("Delete"))
        self.show_button.setEnabled(bool(g and g.get("hidden")))

    def _changed(self, select: str | None = None) -> None:
        self.status.clear()
        self.load(select)
        self.changed.emit()

    def add(self, name: str) -> None:
        self.engine.execute(
            "graphics.credits.genre.add",
            {"name": name},
            on_reply=lambda r, _b: self._changed(str(r.get("id")) if isinstance(r, dict) else None),
            on_error=self.status.setText,
        )

    def rename(self, gid: str, name: str) -> None:
        self.engine.execute(
            "graphics.credits.genre.rename",
            {"id": gid, "name": name},
            on_reply=lambda _r, _b: self._changed(gid),
            on_error=self.status.setText,
        )

    def remove(self, gid: str) -> None:
        if gid:
            self.engine.execute(
                "graphics.credits.genre.remove",
                {"id": gid},
                on_reply=lambda _r, _b: self._changed(gid),
                on_error=self.status.setText,
            )

    def show_genre(self, gid: str) -> None:
        if gid:
            self.engine.execute(
                "graphics.credits.genre.remove",
                {"id": gid, "show": True},
                on_reply=lambda _r, _b: self._changed(gid),
                on_error=self.status.setText,
            )

    def _add(self) -> None:
        name, ok = QInputDialog.getText(self, tr("Add Genre…"), tr("Name of the genre:"))
        if ok and name.strip():
            self.add(name.strip())

    def _rename(self) -> None:
        g = self.current()
        if not g:
            return
        name, ok = QInputDialog.getText(self, tr("Rename Genre…"), tr("Name of the genre:"), text=genre_name(g))
        if ok and name.strip():
            self.rename(str(g["id"]), name.strip())


class SaveTemplateDialog(QDialog):
    """Save a template under a new name, with its kinds and genres."""

    def __init__(
        self,
        genres: list[dict[str, Any]],
        kinds: list[str],
        chosen: list[str],
        parent: QWidget | None = None,
        name: str = "",
    ) -> None:
        super().__init__(parent)
        self.setObjectName("credits.templates.saveAs")
        self.setWindowTitle(tr("Save as Template…"))
        self.name = QLineEdit(name, self)
        self.name.setObjectName("credits.templates.saveAs.name")
        self.where = QComboBox(self)
        self.where.setObjectName("credits.templates.saveAs.where")
        self.where.addItem(tr("My templates"), "user")
        self.where.addItem(tr("This project"), "project")
        self.kind_boxes: dict[str, QCheckBox] = {}
        kinds_box = QWidget(self)
        kl = QVBoxLayout(kinds_box)
        kl.setContentsMargins(0, 0, 0, 0)
        for kid, label in KINDS.items():
            box = QCheckBox(tr(label), kinds_box)
            box.setObjectName(f"credits.templates.saveAs.kind.{kid}")
            box.setChecked(kid in kinds)
            kl.addWidget(box)
            self.kind_boxes[kid] = box
        self.genre_list = QListWidget(self)
        self.genre_list.setObjectName("credits.templates.saveAs.genres")
        for g in genres:
            if g.get("hidden"):
                continue
            item = QListWidgetItem(genre_name(g))
            item.setData(Qt.ItemDataRole.UserRole, g["id"])
            item.setFlags(item.flags() | Qt.ItemFlag.ItemIsUserCheckable)
            item.setCheckState(Qt.CheckState.Checked if g["id"] in chosen else Qt.CheckState.Unchecked)
            self.genre_list.addItem(item)
        form = QFormLayout()
        form.addRow(tr("Name"), self.name)
        form.addRow(tr("Save in"), self.where)
        form.addRow(tr("Made for"), kinds_box)
        form.addRow(tr("Genres"), self.genre_list)
        buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Save | QDialogButtonBox.StandardButton.Cancel, self)
        buttons.accepted.connect(self.accept)
        buttons.rejected.connect(self.reject)
        lay = QVBoxLayout(self)
        lay.addLayout(form)
        lay.addWidget(buttons)

    def kinds(self) -> list[str]:
        return [k for k, b in self.kind_boxes.items() if b.isChecked()]

    def genres(self) -> list[str]:
        out: list[str] = []
        for i in range(self.genre_list.count()):
            item = self.genre_list.item(i)
            if item is not None and item.checkState() == Qt.CheckState.Checked:
                out.append(str(item.data(Qt.ItemDataRole.UserRole)))
        return out


class TemplateBrowser(QDialog):
    """The credits template manager: credits and graphics templates in one list."""

    # a credits template chosen for the Credits window (its id or file)
    template_chosen = Signal(str)

    def __init__(self, engine: Engine, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("credits.templates")
        self.setWindowTitle(tr("Credits Templates"))
        self.resize(980, 620)
        self.engine = engine
        self.credits: list[dict[str, Any]] = []
        self.graphics: list[dict[str, Any]] = []
        self.genres: list[dict[str, Any]] = []
        self.entries: list[dict[str, Any]] = []
        self._preview_for: str | None = None

        # ----- filters -----
        self.kind = QComboBox(self)
        self.kind.setObjectName("credits.templates.kind")
        self.kind.addItem(tr("All kinds"), None)
        for kid, label in KINDS.items():
            self.kind.addItem(tr(label), kid)
        self.genre = QComboBox(self)
        self.genre.setObjectName("credits.templates.genre")
        self.source = QComboBox(self)
        self.source.setObjectName("credits.templates.source")
        self.source.addItem(tr("Everywhere"), None)
        for sid, label in SOURCES.items():
            self.source.addItem(tr(label), sid)
        self.show_graphics = QCheckBox(tr("Graphics templates too"), self)
        self.show_graphics.setObjectName("credits.templates.graphics")
        self.show_graphics.setChecked(True)
        self.query = QLineEdit(self)
        self.query.setObjectName("credits.templates.query")
        self.query.setPlaceholderText(tr("Search"))
        self.query.setClearButtonEnabled(True)
        for c in (self.kind, self.genre, self.source):
            c.currentIndexChanged.connect(lambda _i: self.fill())
        self.show_graphics.toggled.connect(lambda _c: self.fill())
        self.query.textChanged.connect(lambda _t: self.fill())
        filters = QFormLayout()
        filters.addRow(tr("Made for"), self.kind)
        filters.addRow(tr("Genre"), self.genre)
        filters.addRow(tr("Source"), self.source)
        filters.addRow("", self.show_graphics)
        filters.addRow(tr("Search"), self.query)
        self.genres_button = QPushButton(tr("Genres…"), self)
        self.genres_button.setObjectName("credits.templates.genres")
        self.genres_button.clicked.connect(self.edit_genres)
        left = QWidget(self)
        ll = QVBoxLayout(left)
        ll.addLayout(filters)
        ll.addWidget(self.genres_button)
        ll.addStretch(1)

        # ----- list and preview -----
        self.list = QListWidget(self)
        self.list.setObjectName("credits.templates.list")
        self.list.currentRowChanged.connect(lambda _r: self.show_current())
        self.list.itemDoubleClicked.connect(lambda _i: self.use())
        self.preview = QLabel(self)
        self.preview.setObjectName("credits.templates.preview")
        self.preview.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.preview.setMinimumSize(scale.px(384), scale.px(216))
        self.preview.setStyleSheet(f"background: {CP.CREDITS_PREVIEW_BG};")
        self.details = QLabel(self)
        self.details.setObjectName("credits.templates.details")
        self.details.setWordWrap(True)
        self.details.setTextFormat(Qt.TextFormat.PlainText)
        self.details.setAlignment(Qt.AlignmentFlag.AlignTop | Qt.AlignmentFlag.AlignLeft)
        right = QWidget(self)
        rl = QVBoxLayout(right)
        rl.addWidget(self.preview)
        rl.addWidget(self.details, 1)
        split = QSplitter(self)
        split.addWidget(left)
        split.addWidget(self.list)
        split.addWidget(right)
        split.setStretchFactor(1, 1)
        split.setStretchFactor(2, 1)

        # ----- actions -----
        self.use_button = QPushButton(tr("Use"), self)
        self.use_button.setObjectName("credits.templates.use")
        self.use_button.setToolTip(
            tr("Use this template in the Credits window (a graphics template is placed at the playhead)")
        )
        self.use_button.clicked.connect(self.use)
        self.save_button = QPushButton(tr("Save as…"), self)
        self.save_button.setObjectName("credits.templates.saveAs")
        self.save_button.setToolTip(
            tr("Save a copy under a new name, with its kinds and genres; a built-in template stays as it is")
        )
        self.save_button.clicked.connect(self._save_as)
        self.import_button = QPushButton(tr("Import…"), self)
        self.import_button.setObjectName("credits.templates.import")
        self.import_button.clicked.connect(self._import)
        self.export_button = QPushButton(tr("Export…"), self)
        self.export_button.setObjectName("credits.templates.export")
        self.export_button.clicked.connect(self._export)
        self.delete_button = QPushButton(tr("Delete"), self)
        self.delete_button.setObjectName("credits.templates.delete")
        self.delete_button.clicked.connect(self.delete)
        self.status = QLabel(self)
        self.status.setObjectName("credits.templates.status")
        self.status.setWordWrap(True)
        actions = QHBoxLayout()
        for b in (self.use_button, self.save_button, self.import_button, self.export_button, self.delete_button):
            actions.addWidget(b)
        actions.addStretch(1)
        close = QDialogButtonBox(QDialogButtonBox.StandardButton.Close, self)
        close.rejected.connect(self.reject)
        actions.addWidget(close)

        lay = QVBoxLayout(self)
        lay.addWidget(split, 1)
        lay.addWidget(self.status)
        lay.addLayout(actions)
        self.reload()

    # ----- loading -----
    def reload(self, select: str | None = None) -> None:
        """Ask the engine for the genres, the credits templates and the graphics templates."""

        def got_genres(result: Any, _b: bytes | None) -> None:
            items = result.get("genres") if isinstance(result, dict) else None
            if isinstance(items, list):
                self.genres = [g for g in items if isinstance(g, dict) and g.get("id")]
                current = self.genre.currentData()
                self.genre.blockSignals(True)
                self.genre.clear()
                self.genre.addItem(tr("All genres"), None)
                for g in self.genres:
                    if not g.get("hidden"):
                        self.genre.addItem(genre_name(g), g["id"])
                self.genre.setCurrentIndex(max(0, self.genre.findData(current)) if current else 0)
                self.genre.blockSignals(False)
                self.fill(select)

        def got_credits(result: Any, _b: bytes | None) -> None:
            items = result.get("templates") if isinstance(result, dict) else None
            if isinstance(items, list):
                self.credits = [t for t in items if isinstance(t, dict) and t.get("id")]
                self.fill(select)

        def got_graphics(result: Any, _b: bytes | None) -> None:
            if isinstance(result, list):
                self.graphics = [
                    dict(e, graphics=True, builtin=e.get("source") == "builtin")
                    for e in result
                    if isinstance(e, dict) and e.get("id")
                ]
                self.fill(select)

        self.engine.execute("graphics.credits.genres", {}, on_reply=got_genres, on_error=self.status.setText)
        self.engine.execute("graphics.credits.templates", {}, on_reply=got_credits, on_error=self.status.setText)
        self.engine.execute("graphics.template.list", {}, on_reply=got_graphics, on_error=lambda _m: None)

    def fill(self, select: str | None = None) -> None:
        """The list, as the filters have it."""
        kind, genre, source = self.kind.currentData(), self.genre.currentData(), self.source.currentData()
        keep = select or (self.current() or {}).get("id")
        pool = self.credits + (self.graphics if self.show_graphics.isChecked() else [])
        self.entries = [e for e in pool if matches(e, kind, genre, source, self.query.text())]
        self.list.blockSignals(True)
        self.list.clear()
        for e in self.entries:
            if e.get("graphics"):
                text = fmt("{name} (graphics template)", name=str(e.get("name") or e.get("id")))
            else:
                where = tr(SOURCES.get(str(e.get("category")), ""))
                text = f"{template_name(e)} ({where})" if where else template_name(e)
            item = QListWidgetItem(text)
            item.setData(Qt.ItemDataRole.UserRole, e.get("id"))
            self.list.addItem(item)
        ids = [e.get("id") for e in self.entries]
        self.list.setCurrentRow(ids.index(keep) if keep in ids else (0 if ids else -1))
        self.list.blockSignals(False)
        self.show_current()

    def current(self) -> dict[str, Any] | None:
        i = self.list.currentRow()
        return self.entries[i] if 0 <= i < len(self.entries) else None

    # ----- details and picture -----
    def describe(self, e: dict[str, Any]) -> str:
        if e.get("graphics"):
            lines = [
                str(e.get("name") or ""),
                str(e.get("description") or ""),
                str(e.get("category") or ""),
            ]
        else:
            kinds = ", ".join(tr(KINDS[k]) for k in e.get("kinds") or [] if k in KINDS)
            names = {str(g.get("id")): genre_name(g) for g in self.genres}
            names.update(
                {
                    str(g.get("id")): str(g.get("name"))
                    for g in e.get("genreNames") or []
                    if isinstance(g, dict) and str(g.get("id")) not in names
                }
            )
            genres = ", ".join(names.get(str(g), str(g)) for g in e.get("genres") or [])
            lines = [template_name(e), str(e.get("description") or "")]
            if kinds:
                lines.append(fmt("Made for: {kinds}", kinds=kinds))
            if genres:
                lines.append(fmt("Genres: {genres}", genres=genres))
            graphics = ", ".join(str(g.get("name")) for g in e.get("graphics") or [] if isinstance(g, dict))
            if graphics:
                lines.append(fmt("Graphics templates inside: {names}", names=graphics))
        if e.get("license"):
            lines.append(str(e.get("license")))
        return "\n".join(x for x in lines if x)

    def show_current(self) -> None:
        e = self.current()
        builtin = bool(e and (e.get("builtin") or e.get("category") == "builtin"))
        self.use_button.setEnabled(e is not None)
        self.save_button.setEnabled(bool(e) and not (e or {}).get("graphics"))
        self.export_button.setEnabled(bool(e) and not (e or {}).get("graphics"))
        self.delete_button.setEnabled(bool(e) and not builtin)
        self.details.setText(self.describe(e) if e else tr("No template matches."))
        self.preview.clear()
        if not e:
            return
        key = str(e.get("id"))
        self._preview_for = key

        def show(result: Any, _b: bytes | None) -> None:
            if self._preview_for != key or not isinstance(result, dict):
                return
            data = result.get("pngBase64")
            img = QImage.fromData(base64.b64decode(data)) if isinstance(data, str) else QImage()
            if not img.isNull():
                self.preview.setPixmap(
                    QPixmap.fromImage(img).scaled(
                        self.preview.size(),
                        Qt.AspectRatioMode.KeepAspectRatio,
                        Qt.TransformationMode.SmoothTransformation,
                    )
                )

        if e.get("graphics"):
            self.engine.execute(
                "graphics.template.thumbnail", {"template": key, "width": 480}, on_reply=show, on_error=lambda _m: None
            )
            return

        def sample(result: Any, _b: bytes | None) -> None:
            csv = result.get("sampleCsv") if isinstance(result, dict) else None
            if self._preview_for == key and isinstance(csv, str) and csv.strip():
                self.engine.execute(
                    "graphics.credits.thumbnail",
                    {"csv": csv, "template": key, "page": 0, "width": 480},
                    on_reply=show,
                    on_error=lambda _m: None,
                )

        self.engine.execute("graphics.credits.template.get", {"id": key}, on_reply=sample, on_error=lambda _m: None)

    # ----- actions -----
    def use(self) -> None:
        e = self.current()
        if not e:
            return
        if e.get("graphics"):
            self.engine.execute(
                "graphics.template.apply",
                {"template": e["id"]},
                on_reply=lambda _r, _b: self.status.clear(),
                on_error=self.status.setText,
            )
            return
        self.template_chosen.emit(str(e["id"]))
        self.accept()

    def save_as(
        self, name: str, where: str = "user", kinds: list[str] | None = None, genres: list[str] | None = None
    ) -> None:
        e = self.current()
        if not e or e.get("graphics"):
            return
        params: dict[str, Any] = {"name": name, "where": where, "basedOn": e["id"]}
        if kinds is not None:
            params["kinds"] = kinds
        if genres is not None:
            params["genres"] = genres

        def done(result: Any, _b: bytes | None) -> None:
            self.status.setText(fmt("Template saved: {name}", name=name))
            self.reload(select=str(result.get("id")) if isinstance(result, dict) else None)

        self.engine.execute("graphics.credits.template.save", params, on_reply=done, on_error=self.status.setText)

    def _save_as(self) -> None:
        e = self.current()
        if not e:
            return
        dlg = SaveTemplateDialog(
            self.genres,
            list(e.get("kinds") or []),
            list(e.get("genres") or []),
            self,
            name=fmt("{name} (copy)", name=template_name(e)),
        )
        if dlg.exec() == QDialog.DialogCode.Accepted and dlg.name.text().strip():
            self.save_as(dlg.name.text().strip(), str(dlg.where.currentData()), dlg.kinds(), dlg.genres())

    def import_file(self, path: str, where: str = "user") -> None:
        if path.lower().endswith(".fcgt"):
            self.engine.execute(
                "graphics.template.install",
                {"path": path},
                on_reply=lambda r, _b: self.reload(select=str(r.get("id")) if isinstance(r, dict) else None),
                on_error=self.status.setText,
            )
            return

        def done(result: Any, _b: bytes | None) -> None:
            self.status.setText(fmt("Template saved: {name}", name=Path(path).stem))
            self.reload(select=str(result.get("id")) if isinstance(result, dict) else None)

        self.engine.execute(
            "graphics.credits.template.import",
            {"path": path, "where": where},
            on_reply=done,
            on_error=self.status.setText,
        )

    def _import(self) -> None:
        path, _ = QFileDialog.getOpenFileName(
            self, tr("Import…"), str(Path.home()), f"{tr(TEMPLATE_FILTER)};;{tr(GRAPHICS_FILTER)}"
        )
        if path:
            self.import_file(path)

    def export_to(self, path: str) -> None:
        e = self.current()
        if not e or e.get("graphics"):
            return
        self.engine.execute(
            "graphics.credits.template.export",
            {"id": e["id"], "to": path},
            on_reply=lambda _r, _b: self.status.setText(fmt("Template saved: {name}", name=path)),
            on_error=self.status.setText,
        )

    def _export(self) -> None:
        e = self.current()
        if not e:
            return
        start = Path.home() / f"{e.get('id')}.cfa4credtpl"
        path, _ = QFileDialog.getSaveFileName(self, tr("Export…"), str(start), tr(TEMPLATE_FILTER))
        if path:
            self.export_to(path)

    def delete(self) -> None:
        e = self.current()
        if not e or e.get("builtin") or e.get("category") == "builtin":
            return
        if e.get("graphics"):
            self.engine.execute(
                "graphics.template.remove",
                {"template": e["id"]},
                on_reply=lambda _r, _b: self.reload(),
                on_error=self.status.setText,
            )
        else:
            self.engine.execute(
                "graphics.credits.template.delete",
                {"id": e["id"]},
                on_reply=lambda _r, _b: self.reload(),
                on_error=self.status.setText,
            )

    def edit_genres(self) -> None:
        dlg = GenreDialog(self.engine, self)
        dlg.changed.connect(self.reload)
        dlg.exec()
