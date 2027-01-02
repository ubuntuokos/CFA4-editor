"""Recipe Browser (phase F5): search the recipe library, look at what a recipe does, change its
parameters and apply it to the selected clips.

A recipe is declarative data (``cfa4-recipe``); the engine turns it into the clip's own keyframes
(``recipe.apply``, one undo step). The panel only asks and shows:

* ``recipe.loadDir`` reads the library folder the user picks (remembered in the settings),
* ``recipe.search`` fills the list (search box, category and tag filters),
* ``recipe.get`` fills the details and the parameter inspector,
* ``recipe.curves`` draws the preview: the same native evaluation the render uses, so the curves
  are what the clip will do; the Source tab holds the recipe text and previews *it* as it is
  edited (the text is checked like an import and stored nowhere),
* Apply sends ``recipe.apply`` with the parameters and the selection.

An engine that cannot answer, a bad folder or bad text is shown as a message in the panel. Nothing
here can change a project except Apply, and a refused Apply changes nothing.

Automation ids: ``recipes.folder``, ``recipes.open``, ``recipes.search``, ``recipes.category``,
``recipes.tag``, ``recipes.list`` (rows are the parts ``recipes.item.<id>``), ``recipes.name``,
``recipes.summary``, ``recipes.meta``, ``recipes.slots``, ``recipes.param.<name>``,
``recipes.preview``, ``recipes.scrub``, ``recipes.values``, ``recipes.source``, ``recipes.save``, ``recipes.apply``,
``recipes.message``.
"""

from __future__ import annotations

import html
import json
import os
from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QRect, QRectF, QSettings, Qt, QTimer, Signal
from PySide6.QtGui import QColor, QFontMetrics, QPainter, QPen
from PySide6.QtWidgets import (
    QCheckBox,
    QComboBox,
    QDoubleSpinBox,
    QFileDialog,
    QFormLayout,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QMessageBox,
    QPlainTextEdit,
    QPushButton,
    QSizePolicy,
    QSlider,
    QSplitter,
    QTabWidget,
    QVBoxLayout,
    QWidget,
)

from ..design import content_panels as CP
from .. import theme
from ..i18n import N_, fmt, tr
from ..design import scale
from ..interaction.spin import CalcDoubleSpinBox

ALL = "all"
CATEGORIES = {
    "opening": N_("Opening"),
    "outro": N_("Outro"),
    "transition": N_("Transition"),
    "typography": N_("Typography"),
    "camera": N_("Camera"),
    "rhythm": N_("Rhythm"),
    "effects": N_("Effects"),
    "interaction": N_("Interaction"),
    "ui_entrance": N_("UI entrance"),
    "data": N_("Data"),
}
PROPERTIES = {
    "position_x": N_("Position X"),
    "position_y": N_("Position Y"),
    "scale_x": N_("Scale width"),
    "scale_y": N_("Scale height"),
    "rotation": N_("Rotation"),
    "opacity": N_("Opacity"),
    "blur": N_("Blur"),
    "anchor_x": N_("Anchor X"),
    "anchor_y": N_("Anchor Y"),
    "shutter_angle": N_("Motion blur angle"),
    "swivel": N_("Swivel"),
    "tilt": N_("Tilt"),
    "distance": N_("Distance to Image"),
    "mask_feather": N_("Mask feather"),
    "mask_opacity": N_("Mask opacity"),
    "mask_expansion": N_("Mask expansion"),
}
STATUSES = {
    "DRAFT": N_("Draft"),
    "PENDING_REVIEW": N_("In review"),
    "APPROVED": N_("Approved"),
}
SOURCE_DELAY_MS = 400  # the text is checked this long after the last key
MAX_ROWS = 500  # what an engine sends is untrusted
MAX_TRACKS = 64
MAX_POINTS = 600
SETTINGS_KEY = "panels/recipes/folder"
STYLES_KEY = "panels/recipes/styles"
FAVOURITES_KEY = "panels/recipes/favourites"
RECENT_KEY = "panels/recipes/recent"
MAX_FAVOURITES = 500
MAX_RECENT = 12
ORIGINS = {"own": N_("Own"), "imported": N_("Imported"), "user_made": N_("Mine")}
MOTIONS = {
    "position": N_("Position"),
    "scale": N_("Scale"),
    "rotation": N_("Rotation"),
    "opacity": N_("Opacity"),
    "blur": N_("Blur"),
    "anchor": N_("Anchor"),
    "shutter": N_("Motion blur"),
}
SHOW_ALL, SHOW_FAVOURITES, SHOW_RECENT = "all", "favourites", "recent"
SAMPLES = 120
REPLACE_HINT = "give `replace: true`"  # the engine's refusal text when keyframes would be overwritten (J-1)
EXISTS_HINT = "already exists in the folder"  # the engine's refusal text when recipe.save would overwrite a file
# one colour per curve, from the theme's chart-safe accents (cycled)
PALETTE = CP.CURVE_PALETTE


def _list(value: Any) -> list[Any]:
    return value if isinstance(value, list) else []


def _dict(value: Any) -> dict[str, Any]:
    return value if isinstance(value, dict) else {}


def _number(value: Any) -> float | None:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    f = float(value)
    return f if f == f and abs(f) != float("inf") else None


def clean_tracks(value: Any) -> list[dict[str, Any]]:
    """The curves an engine sent, reduced to what can be drawn: finite numbers only, bounded."""
    out: list[dict[str, Any]] = []
    for t in value if isinstance(value, list) else []:
        if not isinstance(t, dict) or len(out) >= MAX_TRACKS:
            continue
        pts = []
        for p in _list(t.get("points"))[:MAX_POINTS]:
            if isinstance(p, list) and len(p) == 2 and _number(p[0]) is not None and _number(p[1]) is not None:
                pts.append((float(p[0]), float(p[1])))
        keys = []
        for p in _list(t.get("keys"))[:MAX_POINTS]:
            if isinstance(p, list) and len(p) == 2 and _number(p[0]) is not None and _number(p[1]) is not None:
                keys.append((float(p[0]), float(p[1])))
        if len(pts) >= 2:
            out.append({"slot": str(t.get("slot") or ""), "property": str(t.get("property") or ""), "unit": str(t.get("unit") or ""), "points": pts, "keys": keys})
    return out


def value_at(points: list[tuple[float, float]], t: float) -> float:
    """The sampled curve at ``t`` (ticks), straight between samples."""
    if t <= points[0][0]:
        return points[0][1]
    for (t0, v0), (t1, v1) in zip(points, points[1:], strict=False):
        if t <= t1:
            return v0 if t1 <= t0 else v0 + (v1 - v0) * (t - t0) / (t1 - t0)
    return points[-1][1]


def track_label(t: dict[str, Any]) -> str:
    name = tr(PROPERTIES.get(t["property"], t["property"]))
    return f"{t['slot']} · {name}" if t["slot"] else name


class CurvePreview(QWidget):
    """The recipe's curves over its duration, one line per animated property of each slot, each
    scaled to its own range (so a 0–100 % fade and a 200 px move can share the plot). The vertical
    line is the scrub position; the dots are the keyframes."""

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("recipes.preview")
        self.setMinimumHeight(scale.px(140))
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Expanding)
        self.tracks: list[dict[str, Any]] = []
        self.duration = 1.0
        self.position = 0.0  # 0..1
        self.setAccessibleName(tr("Preview"))

    def set_curves(self, tracks: list[dict[str, Any]], duration: float) -> None:
        self.tracks = tracks
        self.duration = duration if duration > 0 else 1.0
        self.update()

    def set_position(self, fraction: float) -> None:
        self.position = min(1.0, max(0.0, fraction))
        self.update()

    def paintEvent(self, _e: Any) -> None:  # noqa: N802 (Qt)
        t = theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        area = QRectF(self.rect()).adjusted(6, 6, -6, -6)
        p.fillRect(self.rect(), t.c("panel_bg"))
        p.setPen(QPen(t.c("text_faint"), 1))
        p.drawRect(area)
        if not self.tracks:
            p.setPen(t.c("text_faint"))
            p.drawText(area, Qt.AlignmentFlag.AlignCenter, tr("Nothing to preview"))
            p.end()
            return
        for i, tr_ in enumerate(self.tracks):
            pts = tr_["points"]
            vals = [v for _t, v in pts]
            lo, hi = min(vals), max(vals)
            span = hi - lo if hi > lo else 1.0

            def at(tk: float, v: float, lo: float = lo, span: float = span) -> tuple[float, float]:
                return area.left() + area.width() * min(1.0, max(0.0, tk / self.duration)), area.bottom() - area.height() * (v - lo) / span

            pen = QPen(QColor(PALETTE[i % len(PALETTE)]), 2)
            p.setPen(pen)
            prev = at(*pts[0])
            for q in pts[1:]:
                cur = at(*q)
                p.drawLine(int(prev[0]), int(prev[1]), int(cur[0]), int(cur[1]))
                prev = cur
            p.setBrush(QColor(PALETTE[i % len(PALETTE)]))
            for kt, kv in tr_["keys"]:
                x, y = at(kt, kv)
                p.drawEllipse(QRectF(x - 3, y - 3, 6, 6))
            p.setBrush(Qt.BrushStyle.NoBrush)
        x = area.left() + area.width() * self.position
        p.setPen(QPen(t.c("accent"), 1))
        p.drawLine(int(x), int(area.top()), int(x), int(area.bottom()))
        p.end()


class RecipeBrowserPanel(QWidget):
    """Window ▸ Recipes."""

    command = Signal(str, dict)
    message = Signal(str)

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.Recipes")
        self.engine = engine
        self.settings: QSettings | None = None
        self.folder = ""
        self.style_folder = ""
        self.styles: list[dict[str, Any]] = []
        self.recipes: list[dict[str, Any]] = []
        self.current: str | None = None  # the recipe id shown
        self._memory: dict[str, list[str]] = {}  # favourites and recent when there are no settings
        self.detail: dict[str, Any] | None = None
        self.params: dict[str, Any] = {}  # name → value as the engine takes it
        self.editors: dict[str, QWidget] = {}
        self.tracks: list[dict[str, Any]] = []
        self.duration = 1.0
        self.ticks_per_second = 254_016_000_000
        self._loading = False
        self._autoloaded = False
        # a file dialog tests replace: (title, start) -> folder or ""
        self.pick_folder: Callable[[str, str], str] = lambda title, start: QFileDialog.getExistingDirectory(self, title, start)
        # a file dialog tests replace: (title, start) -> a .zip file or ""
        self.pick_archive: Callable[[str, str], str] = lambda title, start: QFileDialog.getOpenFileName(self, title, start, "Zip (*.zip)")[0]

        root = QVBoxLayout(self)
        root.setContentsMargins(scale.px(6), scale.px(6), scale.px(6), scale.px(6))
        top = QHBoxLayout()
        self.folder_label = QLabel(tr("No recipe folder"), self)
        self.folder_label.setObjectName("recipes.folder")
        self.folder_label.setEnabled(False)
        top.addWidget(self.folder_label, 1)
        self.open_button = QPushButton(tr("Open folder…"), self)
        self.open_button.setObjectName("recipes.open")
        self.open_button.clicked.connect(self.choose_folder)
        top.addWidget(self.open_button)
        self.import_button = QPushButton(tr("Import pack…"), self)
        self.import_button.setObjectName("recipes.importPack")
        self.import_button.clicked.connect(self.import_pack)
        top.addWidget(self.import_button)
        root.addLayout(top)
        # the style: a folder of style packages; the chosen one fills the parameters the call leaves (F6c)
        style_row = QHBoxLayout()
        self.style_label = QLabel(tr("No style folder"), self)
        self.style_label.setObjectName("recipes.styleFolder")
        self.style_label.setEnabled(False)
        style_row.addWidget(self.style_label, 1)
        self.style_box = QComboBox(self)
        self.style_box.setObjectName("recipes.style")
        self.style_box.addItem(tr("No style"), "")
        self.style_box.currentIndexChanged.connect(lambda _i: self._style_changed())
        style_row.addWidget(self.style_box)
        self.style_button = QPushButton(tr("Open styles…"), self)
        self.style_button.setObjectName("recipes.openStyles")
        self.style_button.clicked.connect(self.choose_style_folder)
        style_row.addWidget(self.style_button)
        root.addLayout(style_row)
        self.style_note = QLabel("", self)
        self.style_note.setObjectName("recipes.styleNote")
        self.style_note.setWordWrap(True)
        self.style_note.setEnabled(False)
        root.addWidget(self.style_note)
        # the chosen style's tokens and prose (``style.get``), read-only
        self.style_detail = QPlainTextEdit(self)
        self.style_detail.setObjectName("recipes.styleDetail")
        self.style_detail.setReadOnly(True)
        self.style_detail.setMaximumHeight(scale.px(120))
        self.style_detail.setVisible(False)
        root.addWidget(self.style_detail)

        split = QSplitter(Qt.Orientation.Horizontal, self)
        root.addWidget(split, 1)
        # ----- left: search, filters, list -----
        left = QWidget(split)
        ll = QVBoxLayout(left)
        ll.setContentsMargins(0, 0, 0, 0)
        self.search = QLineEdit(left)
        self.search.setObjectName("recipes.search")
        self.search.setPlaceholderText(tr("Search recipes"))
        self.search.setClearButtonEnabled(True)
        self.search.textChanged.connect(lambda _t: self.refresh())
        ll.addWidget(self.search)
        filters = QHBoxLayout()
        self.category = QComboBox(left)
        self.category.setObjectName("recipes.category")
        self.category.currentIndexChanged.connect(lambda _i: self._filters_changed())
        self.tag = QComboBox(left)
        self.tag.setObjectName("recipes.tag")
        self.tag.currentIndexChanged.connect(lambda _i: self._filters_changed())
        filters.addWidget(self.category, 1)
        filters.addWidget(self.tag, 1)
        ll.addLayout(filters)
        more = QHBoxLayout()
        self.show_set = QComboBox(left)
        self.show_set.setObjectName("recipes.show")
        for key, label in ((SHOW_ALL, N_("All recipes")), (SHOW_FAVOURITES, N_("Favourites")), (SHOW_RECENT, N_("Recently used"))):
            self.show_set.addItem(tr(label), key)
        self.show_set.currentIndexChanged.connect(lambda _i: self._filters_changed())
        self.origin = QComboBox(left)
        self.origin.setObjectName("recipes.origin")
        self.origin.currentIndexChanged.connect(lambda _i: self._filters_changed())
        self.motion = QComboBox(left)
        self.motion.setObjectName("recipes.motion")
        self.motion.currentIndexChanged.connect(lambda _i: self._filters_changed())
        more.addWidget(self.show_set, 1)
        more.addWidget(self.origin, 1)
        more.addWidget(self.motion, 1)
        ll.addLayout(more)
        self.list = QListWidget(left)
        self.list.setObjectName("recipes.list")
        self.list.currentItemChanged.connect(self._row_changed)
        ll.addWidget(self.list, 1)
        self.count = QLabel("", left)
        self.count.setObjectName("recipes.count")
        self.count.setEnabled(False)
        ll.addWidget(self.count)
        self._fill_filters({}, {})
        # ----- right: details, inspector, preview / source -----
        right = QWidget(split)
        rl = QVBoxLayout(right)
        rl.setContentsMargins(0, 0, 0, 0)
        self.name = QLabel("", right)
        self.name.setObjectName("recipes.name")
        f = self.name.font()
        f.setBold(True)
        f.setPointSizeF(f.pointSizeF() * 1.2 if f.pointSizeF() > 0 else 12)
        self.name.setFont(f)
        rl.addWidget(self.name)
        self.summary = QLabel("", right)
        self.summary.setObjectName("recipes.summary")
        self.summary.setWordWrap(True)
        rl.addWidget(self.summary)
        self.meta = QLabel("", right)
        self.meta.setObjectName("recipes.meta")
        self.meta.setEnabled(False)
        self.meta.setWordWrap(True)
        rl.addWidget(self.meta)
        self.slots = QLabel("", right)
        self.slots.setObjectName("recipes.slots")
        self.slots.setWordWrap(True)
        rl.addWidget(self.slots)
        # which selected clip goes into which slot (``bind`` / ``from`` and ``to``); empty until the
        # recipe has several slots and the selection has at least that many clips
        self.selection: list[int] = []
        self.bind_host = QWidget(right)
        self.bind_form = QFormLayout(self.bind_host)
        self.bind_form.setContentsMargins(0, 0, 0, 0)
        self.bind_boxes: list[tuple[str, QComboBox]] = []
        self.bind_host.setVisible(False)
        rl.addWidget(self.bind_host)
        self.form_host = QWidget(right)
        self.form = QFormLayout(self.form_host)
        self.form.setContentsMargins(0, 0, 0, 0)
        rl.addWidget(self.form_host)
        self.tabs = QTabWidget(right)
        self.tabs.setObjectName("recipes.tabs")
        preview = QWidget(self.tabs)
        pl = QVBoxLayout(preview)
        pl.setContentsMargins(0, scale.px(4), 0, 0)
        self.preview = CurvePreview(preview)
        pl.addWidget(self.preview, 1)
        self.scrub = QSlider(Qt.Orientation.Horizontal, preview)
        self.scrub.setObjectName("recipes.scrub")
        self.scrub.setRange(0, 1000)
        self.scrub.valueChanged.connect(self._scrubbed)
        self.scrub.setAccessibleName(tr("Position"))
        pl.addWidget(self.scrub)
        self.values = QLabel("", preview)
        self.values.setObjectName("recipes.values")
        self.values.setTextFormat(Qt.TextFormat.RichText)
        self.values.setWordWrap(True)
        pl.addWidget(self.values)
        self.tabs.addTab(preview, tr("Preview"))
        source_page = QWidget(self.tabs)
        sl = QVBoxLayout(source_page)
        sl.setContentsMargins(0, 0, 0, 0)
        self.source = QPlainTextEdit(source_page)
        self.source.setObjectName("recipes.source")
        self.source.setAccessibleName(tr("Source"))
        self.source.textChanged.connect(self._source_edited)
        sl.addWidget(self.source, 1)
        self.save_button = QPushButton(tr("Save to library"), source_page)
        self.save_button.setObjectName("recipes.save")
        self.save_button.setToolTip(tr("Saves the text as <id>.json in the open recipe folder, after the same checks as an import. It enters the library as a draft."))
        self.save_button.clicked.connect(self.save_source)
        sl.addWidget(self.save_button)
        self.tabs.addTab(source_page, tr("Source"))
        rl.addWidget(self.tabs, 1)
        self.apply_button = QPushButton(tr("Apply to selected clips"), right)
        self.apply_button.setObjectName("recipes.apply")
        self.apply_button.setEnabled(False)
        self.apply_button.clicked.connect(self.apply)
        self.favourite = QPushButton(tr("Add to favourites"), right)
        self.favourite.setObjectName("recipes.favourite")
        self.favourite.setCheckable(True)
        self.favourite.setEnabled(False)
        self.favourite.clicked.connect(self.toggle_favourite)
        buttons = QHBoxLayout()
        buttons.addWidget(self.apply_button, 1)
        buttons.addWidget(self.favourite)
        rl.addLayout(buttons)
        self.note = QLabel("", right)
        self.note.setObjectName("recipes.message")
        self.note.setWordWrap(True)
        rl.addWidget(self.note)
        split.setStretchFactor(0, 2)
        split.setStretchFactor(1, 3)
        self._source_timer = QTimer(self)
        self._source_timer.setSingleShot(True)
        self._source_timer.setInterval(SOURCE_DELAY_MS)
        self._source_timer.timeout.connect(self._preview_source)
        self._show_detail(None)

    # ----- settings, folder -----
    def attach_settings(self, settings: QSettings | None) -> None:
        self.settings = settings

    def watch(self, shown: bool) -> None:
        """The first time the panel opens, load the folders remembered in the settings."""
        if not shown or self._autoloaded or not self._ready():
            return
        self._autoloaded = True
        saved = self.settings.value(SETTINGS_KEY, "") if self.settings is not None else ""
        if isinstance(saved, str) and saved:
            self.load_folder(saved)
        styles = self.settings.value(STYLES_KEY, "") if self.settings is not None else ""
        if isinstance(styles, str) and styles:
            self.load_styles(styles)

    # ----- styles (F6c) -----
    def choose_style_folder(self) -> None:
        path = self.pick_folder(tr("Open styles…"), self.style_folder)
        if path:
            self.load_styles(path)

    def load_styles(self, path: str) -> None:
        if not self._ready():
            self._say(tr("The engine is not running."))
            return
        self.engine.execute("style.loadDir", {"path": path}, on_reply=lambda r, _b=None: self._styles_loaded(path, r), on_error=lambda m: self._say(str(m)))

    def _styles_loaded(self, path: str, result: Any) -> None:
        r = _dict(result)
        self.style_folder = path
        if self.settings is not None:
            self.settings.setValue(STYLES_KEY, path)
        self.style_label.setText(path)
        self.style_label.setToolTip(path)
        keep = self.style_box.currentData()
        self.styles = [_dict(s) for s in _list(r.get("accepted"))[:MAX_ROWS] if isinstance(s, dict) and isinstance(s.get("id"), str) and isinstance(s.get("hash"), str)]
        self.style_box.blockSignals(True)
        self.style_box.clear()
        self.style_box.addItem(tr("No style"), "")
        for s in self.styles:
            self.style_box.addItem(str(s.get("name") or s["id"]), f"{s['id']}@{s['hash']}")
        i = self.style_box.findData(keep) if isinstance(keep, str) else -1
        self.style_box.setCurrentIndex(max(i, 0))
        self.style_box.blockSignals(False)
        rejected = _list(r.get("rejected"))
        text = fmt("{n} styles loaded.", n=len(self.styles))
        if rejected:
            first = _dict(rejected[0])
            text += " " + fmt("{n} styles were refused (first: {folder}: {message}).", n=len(rejected), folder=str(first.get("folder", "")), message=str(first.get("message", "")))
        self._say(text)
        self._style_changed()

    def style_reference(self) -> str:
        """``id@hash`` of the chosen style, or an empty string."""
        ref = self.style_box.currentData()
        return ref if isinstance(ref, str) else ""

    def _style_changed(self) -> None:
        ref = self.style_reference()
        chosen = next((s for s in self.styles if f"{s['id']}@{s['hash']}" == ref), None)
        if chosen is None:
            self.style_note.setText("")
            self.style_detail.clear()
            self.style_detail.setVisible(False)
            return
        roles = ", ".join(str(x) for x in _list(chosen.get("roles")))
        text = str(chosen.get("summary") or "")
        if roles:
            text = (text + " " if text else "") + fmt("Roles: {roles}", roles=roles)
        self.style_note.setText(text)
        self.style_note.setToolTip(str(chosen.get("license", "")))
        if self._ready():
            self.engine.execute("style.get", {"style": ref}, on_reply=lambda r, _b=None: self._style_got(ref, r), on_error=lambda m: self._say(str(m)))

    def _style_got(self, ref: str, result: Any) -> None:
        """Tokens (``recipe.parameter = value``), then the prose and any header diagnostics, as plain text."""
        if ref != self.style_reference() or not isinstance(result, dict):
            return
        tokens = result.get("tokens")
        lines: list[str] = []
        if isinstance(tokens, dict):
            lines += [f"{str(k)[:80]} = {str(v)[:80]}" for k, v in list(tokens.items())[:200]]
        prose = result.get("prose")
        if isinstance(prose, str) and prose.strip():
            lines += ["", prose.strip()[:4000]]
        for d in _list(result.get("diagnostics"))[:20]:
            d = _dict(d)
            lines.append(f"{d.get('line', '')}: {str(d.get('message', ''))[:200]}")
        self.style_detail.setPlainText("\n".join(lines))
        self.style_detail.setVisible(bool(lines))

    def choose_folder(self) -> None:
        path = self.pick_folder(tr("Open folder…"), self.folder)
        if path:
            self.load_folder(path)

    def import_pack(self) -> None:
        """Unpacks a zip of recipes into a new folder of the open recipe folder (``pack.extract``), then reloads."""
        if not self.folder:
            self._say(tr("Open a recipe folder first; the pack is unpacked into it."))
            return
        if not self._ready():
            self._say(tr("The engine is not running."))
            return
        archive = self.pick_archive(tr("Import pack…"), self.folder)
        if not archive:
            return
        stem = os.path.splitext(os.path.basename(archive))[0] or "pack"
        dest = os.path.join(self.folder, stem)
        n = 2
        while os.path.exists(dest):  # never into an existing folder: the engine refuses it
            dest = os.path.join(self.folder, f"{stem}-{n}")
            n += 1
        library = self.folder

        def unpacked(result: Any, _b: Any = None) -> None:
            count = len(_list(result.get("files"))) if isinstance(result, dict) else 0
            self.load_folder(library)
            self._say(fmt("{n} files unpacked into {dest}.", n=count, dest=dest))

        self.engine.execute("pack.extract", {"archive": archive, "dest": dest}, on_reply=unpacked, on_error=lambda m: self._say(str(m)))

    def load_folder(self, path: str) -> None:
        if not self._ready():
            self._say(tr("The engine is not running."))
            return
        self.engine.execute("recipe.loadDir", {"path": path}, on_reply=lambda r, _b=None: self._loaded(path, r), on_error=lambda m: self._say(str(m)))

    def _loaded(self, path: str, result: Any) -> None:
        if not isinstance(result, dict):
            return
        self.folder = path
        if self.settings is not None:
            self.settings.setValue(SETTINGS_KEY, path)
        self.folder_label.setText(path)
        self.folder_label.setToolTip(path)
        rejected = _list(result.get("rejected"))
        accepted = int(result["accepted"]) if _number(result.get("accepted")) is not None else 0
        text = fmt("{n} recipes loaded.", n=accepted)
        if rejected:
            first = rejected[0] if isinstance(rejected[0], dict) else {}
            text += " " + fmt("{n} files were refused (first: {file}: {code}).", n=len(rejected), file=str(first.get("file", "")), code=str(first.get("code", "")))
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

    # ----- the list -----
    def refresh(self) -> None:
        if not self._ready() or self._loading:
            return
        params: dict[str, Any] = {"query": self.search.text()}
        cat = self.category.currentData()
        if isinstance(cat, str) and cat != ALL:
            params["category"] = cat
        tag = self.tag.currentData()
        if isinstance(tag, str) and tag != ALL:
            params["tag"] = tag
        origin = self.origin.currentData()
        if isinstance(origin, str) and origin != ALL:
            params["origin"] = origin
        motion = self.motion.currentData()
        if isinstance(motion, str) and motion != ALL:
            params["property"] = motion
        show = self.show_set.currentData()
        if show == SHOW_FAVOURITES:
            params["ids"] = self._ids(FAVOURITES_KEY)
        elif show == SHOW_RECENT:
            params["ids"] = self._ids(RECENT_KEY)
        self.engine.execute("recipe.search", params, on_reply=self._searched, on_error=lambda m: self._say(str(m)))

    def _filters_changed(self) -> None:
        if not self._loading:
            self.refresh()

    def _fill_filters(self, categories: dict[str, Any], tags: dict[str, Any], origins: dict[str, Any] | None = None, motions: dict[str, Any] | None = None) -> None:
        self._loading = True
        try:
            sets: list[tuple[QComboBox, str, dict[str, Any], dict[str, str]]] = [
                (self.category, tr("All categories"), categories, dict(CATEGORIES)),
                (self.tag, tr("All tags"), tags, {}),
                (self.origin, tr("All origins"), origins or {}, dict(ORIGINS)),
                (self.motion, tr("All motion"), motions or {}, dict(MOTIONS)),
            ]
            for combo, label, facets, names in sets:
                keep = combo.currentData()
                combo.clear()
                combo.addItem(label, ALL)
                for key in sorted(facets, key=lambda k: (tr(str(names.get(k) or k)).casefold(), k)):
                    n = facets[key] if _number(facets[key]) is not None else 0
                    combo.addItem(f"{tr(names.get(key, key))} ({int(n)})", key)
                i = combo.findData(keep) if keep is not None else -1
                combo.setCurrentIndex(max(i, 0))
        finally:
            self._loading = False

    def _searched(self, result: Any, _b: Any = None) -> None:
        if not isinstance(result, dict):
            return
        rows = [r for r in _list(result.get("recipes"))[:MAX_ROWS] if isinstance(r, dict) and isinstance(r.get("id"), str)]
        self.recipes = rows
        self._fill_filters(_dict(result.get("categories")), _dict(result.get("tags")), _dict(result.get("origins")), _dict(result.get("motions")))
        if self.show_set.currentData() == SHOW_RECENT:
            order = self._ids(RECENT_KEY)
            rows.sort(key=lambda r: order.index(r["id"]) if r["id"] in order else len(order))
        self._loading = True
        try:
            self.list.clear()
            for r in rows:
                name = str(r.get("name") or r["id"])
                item = QListWidgetItem(f"{name}  ·  {tr(CATEGORIES.get(str(r.get('category')), str(r.get('category') or '')))}")
                item.setData(Qt.ItemDataRole.UserRole, r["id"])
                item.setToolTip(str(r.get("summary") or ""))
                self.list.addItem(item)
                if r["id"] == self.current:
                    self.list.setCurrentItem(item)
        finally:
            self._loading = False
        total = int(result["total"]) if _number(result.get("total")) is not None else len(rows)
        self.count.setText(fmt("{shown} of {total} recipes", shown=len(rows), total=total))
        if self.current is not None and not any(r["id"] == self.current for r in rows):
            self.current = None
            self._show_detail(None)

    def _row_changed(self, item: QListWidgetItem | None, _prev: Any = None) -> None:
        if self._loading:
            return
        rid = item.data(Qt.ItemDataRole.UserRole) if item is not None else None
        if isinstance(rid, str) and rid != self.current:
            self.select(rid)

    def select(self, rid: str) -> None:
        """Show recipe ``rid`` (its details, parameters and preview)."""
        if not self._ready():
            return
        self.current = rid
        for i in range(self.list.count()):
            item = self.list.item(i)
            if item is not None and item.data(Qt.ItemDataRole.UserRole) == rid and self.list.currentItem() is not item:
                self._loading = True
                try:
                    self.list.setCurrentItem(item)
                finally:
                    self._loading = False
        self.engine.execute("recipe.get", {"recipe": rid}, on_reply=lambda r, _b=None: self._got(rid, r), on_error=lambda m: self._say(str(m)))

    # ----- details, parameters -----
    def _got(self, rid: str, result: Any) -> None:
        if rid != self.current or not isinstance(result, dict) or not isinstance(result.get("recipe"), dict):
            return
        self.detail = result
        self._show_detail(result)
        self._request_curves()

    def _show_detail(self, result: dict[str, Any] | None) -> None:
        for i in reversed(range(self.form.rowCount())):
            self.form.removeRow(i)
        self.editors, self.params = {}, {}
        self.detail = result
        enabled = result is not None
        self.apply_button.setEnabled(enabled)
        self._sync_favourite()
        self.source.setEnabled(enabled)
        self.save_button.setEnabled(enabled)
        if result is None:
            self.name.setText(tr("Select a recipe"))
            self.summary.setText("")
            self.meta.setText("")
            self.slots.setText("")
            self.bind_boxes = []
            self.bind_host.setVisible(False)
            self.preview.set_curves([], 1.0)
            self.values.setText("")
            self._set_source("")
            return
        r = result["recipe"]
        self.name.setText(str(r.get("name") or ""))
        self.summary.setText(str(r.get("summary") or ""))
        lic = _dict(r.get("license"))
        prov = _dict(r.get("provenance"))
        status = tr(STATUSES.get(str(result.get("status")), str(result.get("status") or "")))
        self.meta.setText(" · ".join(x for x in (status, f"v{result.get('version', 1)}", str(prov.get("author") or ""), str(lic.get("spdx") or "")) if x))
        names = [str(s) for s in _list(result.get("slots"))]
        if len(names) > 1:
            self.slots.setText(fmt("This recipe animates {n} clips, in this order: {names}. Select that many clips.", n=len(names), names=", ".join(names)))
        else:
            self.slots.setText("")
        for p in _list(r.get("parameters")):
            self._add_parameter(p)
        self._rebuild_bind()
        self._set_source(json.dumps(r, indent=2, ensure_ascii=False))

    def set_selection(self, clips: Any) -> None:
        """The ids of the selected clips, in the engine's order (from the sequence)."""
        ids = [c for c in _list(clips) if isinstance(c, int) and not isinstance(c, bool)][:64]
        if ids == self.selection:
            return
        self.selection = ids
        self._rebuild_bind()

    def _rebuild_bind(self) -> None:
        """One row per slot, each a choice among the selected clips; the first slot starts on the first clip."""
        while self.bind_form.rowCount():
            self.bind_form.removeRow(0)
        self.bind_boxes = []
        names = [str(s) for s in _list(_dict(self.detail).get("slots"))][:16]
        if len(names) > 1 and len(self.selection) >= len(names):
            for i, name in enumerate(names):
                box = QComboBox(self.bind_host)
                box.setObjectName(f"recipes.bind.{name}")
                for clip in self.selection:
                    box.addItem(f"#{clip}", clip)
                box.setCurrentIndex(i)
                self.bind_form.addRow(name, box)
                self.bind_boxes.append((name, box))
        self.bind_host.setVisible(bool(self.bind_boxes))

    def bound_clips(self) -> dict[str, int] | None:
        """The slot-to-clip choice, or None when the panel shows no choice (the engine then takes the selection in order)."""
        out: dict[str, int] = {}
        for name, box in self.bind_boxes:
            clip = box.currentData()
            if not isinstance(clip, int):
                return None
            out[name] = clip
        return out or None

    def _set_source(self, text: str) -> None:
        self._loading = True
        try:
            if self.source.toPlainText() != text:
                self.source.setPlainText(text)
        finally:
            self._loading = False

    def _add_parameter(self, p: Any) -> None:
        if not isinstance(p, dict) or not isinstance(p.get("name"), str) or not isinstance(p.get("kind"), dict):
            return
        name, kind = p["name"], p["kind"]
        label = str(p.get("label") or name)
        k = kind.get("type")
        w: QWidget
        if k == "number" and all(_number(kind.get(x)) is not None for x in ("min", "max", "default")):
            sp = CalcDoubleSpinBox(self.form_host)
            sp.setDecimals(3)
            sp.setRange(float(kind["min"]), float(kind["max"]))
            sp.setValue(float(kind["default"]))
            sp.valueChanged.connect(lambda v, n=name: self._param(n, float(v)))
            self.params[name] = float(kind["default"])
            w = sp
        elif k == "duration" and all(_number(kind.get(x)) is not None for x in ("min", "max", "default")):
            tps = float(self.ticks_per_second)
            sp = CalcDoubleSpinBox(self.form_host)
            sp.setDecimals(3)
            sp.setSuffix(" s")
            sp.setRange(float(kind["min"]) / tps, float(kind["max"]) / tps)
            sp.setValue(float(kind["default"]) / tps)
            sp.valueChanged.connect(lambda v, n=name: self._param(n, int(round(v * tps))))
            self.params[name] = int(kind["default"])
            w = sp
        elif k == "toggle" and isinstance(kind.get("default"), bool):
            cb = QCheckBox(self.form_host)
            cb.setChecked(kind["default"])
            cb.toggled.connect(lambda v, n=name: self._param(n, bool(v)))
            self.params[name] = kind["default"]
            w = cb
        elif k == "choice" and isinstance(kind.get("options"), list) and isinstance(kind.get("default"), str):
            combo = QComboBox(self.form_host)
            for o in kind["options"]:
                combo.addItem(str(o), str(o))
            combo.setCurrentIndex(max(0, combo.findData(kind["default"])))
            combo.currentIndexChanged.connect(lambda _i, n=name, c=combo: self._param(n, str(c.currentData())))
            self.params[name] = kind["default"]
            w = combo
        else:
            return
        w.setObjectName(f"recipes.param.{name}")
        w.setAccessibleName(label)
        self.editors[name] = w
        self.form.addRow(label, w)

    def set_parameter(self, name: str, value: Any) -> None:
        """Set a parameter as the user would (for the control channel and tests)."""
        w = self.editors.get(name)
        if isinstance(w, QDoubleSpinBox):
            w.setValue(float(value) / (self.ticks_per_second if w.suffix() else 1))
        elif isinstance(w, QCheckBox):
            w.setChecked(bool(value))
        elif isinstance(w, QComboBox):
            w.setCurrentIndex(max(0, w.findData(str(value))))

    def _param(self, name: str, value: Any) -> None:
        self.params[name] = value
        self._request_curves()

    # ----- preview -----
    def _request_curves(self) -> None:
        if not self._ready() or self.current is None:
            return
        rid = self.current
        params = dict(self.params)
        self.engine.execute("recipe.curves", {"recipe": rid, "params": params, "samples": SAMPLES}, on_reply=lambda r, _b=None: self._curves(rid, r), on_error=lambda m: self._say(str(m)))

    def _curves(self, rid: str, result: Any) -> None:
        if rid != self.current or not isinstance(result, dict):
            return
        self._draw(result)
        self._say("")

    def _draw(self, result: dict[str, Any]) -> None:
        tps = _number(result.get("ticksPerSecond"))
        if tps and tps > 0:
            self.ticks_per_second = int(tps)
        dur = _number(result.get("duration"))
        self.duration = dur if dur and dur > 0 else 1.0
        self.tracks = clean_tracks(result.get("tracks"))
        self.preview.set_curves(self.tracks, self.duration)
        self._scrubbed(self.scrub.value())

    def _scrubbed(self, value: int) -> None:
        frac = min(1.0, max(0.0, value / 1000.0))
        self.preview.set_position(frac)
        at = frac * self.duration
        lines = [
            f"<span style='color:{PALETTE[i % len(PALETTE)]}'>■</span> {html.escape(track_label(t))}: {value_at(t['points'], at):.1f} {html.escape(t['unit'])}"
            for i, t in enumerate(self.tracks)
        ]
        secs = at / float(self.ticks_per_second or 1)
        self.values.setText("<br>".join([f"{secs:.2f} s"] + lines) if self.tracks else "")
        self.values.setToolTip("\n".join(f"{track_label(t)}: {value_at(t['points'], at):.1f} {t['unit']}".rstrip() for t in self.tracks))

    def _source_edited(self) -> None:
        if not self._loading and self.detail is not None:
            self._source_timer.start()

    def _preview_source(self) -> None:
        """Preview the text as it stands (``recipe.curves`` with ``source``); a text that fails the
        import checks shows the engine's error, and the last good preview stays."""
        if not self._ready():
            return
        self.engine.execute(
            "recipe.curves",
            {"source": self.source.toPlainText(), "params": {}, "samples": SAMPLES},
            on_reply=self._source_curves,
            on_error=lambda m: self._say(str(m)),
        )

    def _source_curves(self, result: Any, _b: Any = None) -> None:
        if isinstance(result, dict):
            self._draw(result)
            self._say(tr("The source text is valid; this is its preview. Apply uses the library recipe."))

    def save_source(self, replace: bool = False) -> None:
        """Files the Source text into the open library folder (``recipe.save``: checked like an import,
        never approved), then reloads the folder. An existing file of the same id is overwritten only
        after the user says yes (``recipes.confirmOverwrite``, No by default)."""
        if not self.folder:
            self._say(tr("Open a recipe folder first; the recipe is saved into it."))
            return
        if not self._ready():
            self._say(tr("The engine is not running."))
            return
        text = self.source.toPlainText()
        params: dict[str, Any] = {"source": text, "dir": self.folder}
        if replace is True:
            params["replace"] = True
        folder = self.folder

        def saved(result: Any, _b: Any = None) -> None:
            name = str(result.get("file", "")) if isinstance(result, dict) else ""
            self.load_folder(folder)
            self._say(fmt("{file} saved to the library as a draft; it needs approval like any import.", file=name))

        def refused(message: Any) -> None:
            msg = str(message)
            if replace is not True and EXISTS_HINT in msg:
                if self.confirm_overwrite(msg):
                    self.save_source(True)
                else:
                    self._say(tr("Nothing was saved: the file in the library stays as it was."))
                return
            self._say(msg)

        self.engine.execute("recipe.save", params, on_reply=saved, on_error=refused)

    def confirm_overwrite(self, message: str) -> bool:
        """The question (No by default); automation id ``recipes.confirmOverwrite``."""
        box = QMessageBox(
            QMessageBox.Icon.Question,
            tr("Overwrite recipe"),
            tr("A recipe file with this id is already in the library. Overwrite it with this text?") + "\n\n" + message,
            QMessageBox.StandardButton.Yes | QMessageBox.StandardButton.No,
            self,
        )
        box.setObjectName("recipes.confirmOverwrite")
        box.setDefaultButton(QMessageBox.StandardButton.No)
        return box.exec() == QMessageBox.StandardButton.Yes

    # ----- favourites and recently used (J-5): the user's own lists, kept in the settings -----
    def _ids(self, key: str) -> list[str]:
        raw: Any = self.settings.value(key, []) if self.settings is not None else self._memory.get(key, [])
        if isinstance(raw, str):
            raw = [raw] if raw else []
        return [x for x in raw if isinstance(x, str)][:MAX_FAVOURITES] if isinstance(raw, (list, tuple)) else []

    def _store_ids(self, key: str, ids: list[str]) -> None:
        if self.settings is not None:
            self.settings.setValue(key, ids)
        else:
            self._memory[key] = ids

    def is_favourite(self, rid: str) -> bool:
        return rid in self._ids(FAVOURITES_KEY)

    def toggle_favourite(self) -> None:
        if self.current is None:
            return
        ids = self._ids(FAVOURITES_KEY)
        if self.current in ids:
            ids.remove(self.current)
        else:
            ids.insert(0, self.current)
        self._store_ids(FAVOURITES_KEY, ids[:MAX_FAVOURITES])
        self._sync_favourite()
        if self.show_set.currentData() == SHOW_FAVOURITES:
            self.refresh()

    def _sync_favourite(self) -> None:
        on = self.current is not None and self.is_favourite(self.current)
        self.favourite.setChecked(on)
        self.favourite.setText(tr("Remove from favourites") if on else tr("Add to favourites"))
        self.favourite.setEnabled(self.current is not None and self.detail is not None)

    def remember_used(self, rid: str) -> None:
        ids = [x for x in self._ids(RECENT_KEY) if x != rid]
        self._store_ids(RECENT_KEY, ([rid] + ids)[:MAX_RECENT])

    # ----- apply -----
    def apply(self) -> None:
        if self.current is None:
            return
        self.remember_used(self.current)
        # a transition recipe goes across the edit of the two selected clips
        transition = any(r.get("id") == self.current and r.get("category") == "transition" for r in self.recipes)
        params: dict[str, Any] = {"recipe": self.current, "params": dict(self.params)}
        style = self.style_reference()
        if style:
            params["style"] = style
        bound = self.bound_clips()
        if bound is not None:
            if transition:
                if "from" in bound and "to" in bound:
                    params["from"], params["to"] = bound["from"], bound["to"]
            else:
                params["bind"] = bound
        self.command.emit("recipe.applyTransition" if transition else "recipe.apply", params)

    def apply_refused(self, command: str, params: dict[str, Any], message: str) -> bool:
        """The engine refused an Apply because the clip already has keyframes inside the recipe's
        time range (J-1). Ask once; on yes, send the same call again with ``replace`` (one undo
        step). True when it was sent again."""
        if command not in ("recipe.apply", "recipe.applyTransition") or params.get("replace") or REPLACE_HINT not in message:
            return False
        if not self.confirm_replace(message):
            self._say(tr("Nothing was changed: the clip keeps its keyframes."))
            return False
        self.command.emit(command, {**params, "replace": True})
        return True

    def confirm_replace(self, message: str) -> bool:
        """The question (No by default); automation id ``recipes.confirmReplace``."""
        box = QMessageBox(
            QMessageBox.Icon.Question,
            tr("Replace keyframes"),
            tr("The clip already has keyframes where this recipe animates. Replace them with the recipe's? One Undo brings them back.") + "\n\n" + message,
            QMessageBox.StandardButton.Yes | QMessageBox.StandardButton.No,
            self,
        )
        box.setObjectName("recipes.confirmReplace")
        box.setDefaultButton(QMessageBox.StandardButton.No)
        return box.exec() == QMessageBox.StandardButton.Yes

    # ----- control channel -----
    def automation_parts(self) -> list[tuple[str, QRect, str]]:
        out: list[tuple[str, QRect, str]] = []
        view = self.list.viewport()
        for i in range(self.list.count()):
            item = self.list.item(i)
            rid = item.data(Qt.ItemDataRole.UserRole) if item is not None else None
            if item is None or not isinstance(rid, str):
                continue
            r = self.list.visualItemRect(item).intersected(view.rect())
            if r.isValid():
                out.append((f"recipes.item.{rid}", r.translated(view.pos()), item.text()))
        return out

    def row_text(self, rid: str) -> str:
        for i in range(self.list.count()):
            item = self.list.item(i)
            if item is not None and item.data(Qt.ItemDataRole.UserRole) == rid:
                return QFontMetrics(self.font()).elidedText(item.text(), Qt.TextElideMode.ElideRight, 10_000)
        return ""
