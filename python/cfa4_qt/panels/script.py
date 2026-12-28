"""The Script panel (upstream #2726): a lined script. Rows of dialogue, the takes that cover them
drawn as vertical "candles" beside the text, a thumbnail per setup and frame-linked marks.

Every change is an engine command (``script.*``); the panel only draws ``script.inspect``."""

from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path
from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QPoint, QRect, Qt, QTimer, Signal
from PySide6.QtGui import (
    QColor,
    QContextMenuEvent,
    QDragEnterEvent,
    QDragMoveEvent,
    QDropEvent,
    QFontMetrics,
    QGuiApplication,
    QKeyEvent,
    QKeySequence,
    QMouseEvent,
    QPainter,
    QPaintEvent,
    QPalette,
    QPen,
    QResizeEvent,
    QShowEvent,
)
from PySide6.QtWidgets import (
    QApplication,
    QComboBox,
    QFileDialog,
    QHBoxLayout,
    QInputDialog,
    QLabel,
    QLineEdit,
    QMenu,
    QMessageBox,
    QPushButton,
    QScrollArea,
    QVBoxLayout,
    QWidget,
)

from ..i18n import fmt, tr
from .timeline import ITEM_MIME, LABEL_COLORS
from .timeline_media import TimelineMedia

# the engine's limit (ScriptDocument::MAX_TEXT_BYTES): a larger file is refused before reading
MAX_TEXT_BYTES = 4 * 1024 * 1024

COLORS = (
    "Default", "White", "Gray", "Violet", "Iris", "Caribbean", "Lavender", "Cerulean", "Forest", "Rose",
    "Mango", "Purple", "Blue", "Teal", "Magenta", "Tan", "Green", "Brown", "Yellow",
)

GUTTER = 72  # scene and page labels
PAD = 6
THUMB_W, THUMB_H = 96, 54
TAKE_GAP = 16  # between the candles of one setup
SETUP_W = THUMB_W + 24
CANDLE_W = 9
GRIP = 7  # candle ends: how near a press resizes the coverage


def _dicts(value: Any) -> list[dict[str, Any]]:
    return [v for v in value if isinstance(v, dict)] if isinstance(value, list) else []


def _int(value: Any, default: int = 0) -> int:
    return value if isinstance(value, int) and not isinstance(value, bool) else default


def script_items(project: Any) -> list[tuple[int, str]]:
    """Every Script item of ``project.inspect``'s bin tree."""
    out: list[tuple[int, str]] = []
    stack: list[tuple[Any, int]] = [((project or {}).get("root"), 0)]
    while stack:
        node, depth = stack.pop()
        if not isinstance(node, dict):
            continue
        item = node.get("item")
        if isinstance(item, int) and node.get("type") == "Script":
            out.append((item, str(node.get("name") or "")))
        if depth < 64:
            stack.extend((child, depth + 1) for child in reversed(node.get("children") or []))
    return out


@dataclass
class Candle:
    slate: int
    take: dict[str, Any]
    rect: QRect
    rows: tuple[int, int]
    marks: list[tuple[int, QPoint]] = field(default_factory=list)


@dataclass
class Setup:
    slate: int
    rect: QRect  # the thumbnail
    name: str
    take: dict[str, Any] | None
    label: str


class ScriptCanvas(QWidget):
    """The rows, candles, thumbnails and marks, laid out top to bottom."""

    def __init__(self, panel: ScriptPanel) -> None:
        super().__init__(panel)
        self.panel = panel
        self.setObjectName("script.canvas")
        self.setAcceptDrops(True)
        self.setFocusPolicy(Qt.FocusPolicy.StrongFocus)
        self.rows: list[QRect] = []
        self.candles: list[Candle] = []
        self.setups: list[Setup] = []
        self.text_width = 320
        self.editor: QLineEdit | None = None
        self.edit_line: tuple[int, int] | None = None  # (script item, line id)
        self._drag: tuple[str, Any] | None = None
        self._press = QPoint()

    # ----- layout -----
    def relayout(self) -> None:
        lines = self.panel.lines()
        viewport = max(320, self.panel.area.viewport().width())
        slates = self.panel.slates()
        self.text_width = max(200, min(560, viewport * 55 // 100) - GUTTER)
        metrics = QFontMetrics(self.font())
        wrap = Qt.TextFlag.TextWordWrap.value
        top = THUMB_H + 24 if slates else PAD  # room for the thumbnails above the first row
        self.rows = []
        for line in lines:
            text = str(line.get("text") or "")
            bounds = metrics.boundingRect(QRect(0, 0, self.text_width - 2 * PAD, 10_000), wrap, text)
            height = max(metrics.height(), bounds.height()) + PAD
            self.rows.append(QRect(GUTTER, top, self.text_width, height))
            top += height
        index = {line.get("id"): i for i, line in enumerate(lines)}
        self.candles, self.setups = [], []
        auto_x = GUTTER + self.text_width + 12
        right = viewport
        for slate in slates:
            takes = _dicts(slate.get("takes"))
            sid = _int(slate.get("id"))
            width = max(SETUP_W, len(takes) * TAKE_GAP + 24)
            stored = slate.get("thumbnail_x")
            if isinstance(stored, (int, float)) and not isinstance(stored, bool):
                centre = int(min(float(stored), 10_000.0) * viewport)
            else:
                centre = auto_x + width // 2
                auto_x += width
            covered = [(index[t.get("start_line")], index[t.get("end_line")], t) for t in takes
                       if t.get("start_line") in index and t.get("end_line") in index]
            first = min((c[0] for c in covered), default=0)
            anchor = index.get(slate.get("thumbnail_line"), first)
            y = self.rows[anchor].top() - THUMB_H - 8 if self.rows else PAD
            thumb = QRect(centre - THUMB_W // 2, max(PAD, y), THUMB_W, THUMB_H)
            name = str(slate.get("name") or "")
            self.setups.append(Setup(sid, thumb, name, takes[0] if takes else None, name))
            right = max(right, thumb.right() + 12)
            x = centre - (len(takes) - 1) * TAKE_GAP // 2
            for a, b, take in covered:
                if a > b:
                    continue
                rect = QRect(x - CANDLE_W // 2, self.rows[a].top(), CANDLE_W, self.rows[b].bottom() - self.rows[a].top() + 1)
                candle = Candle(sid, take, rect, (a, b))
                for mark in _dicts(take.get("marks")):
                    row = index.get(mark.get("line"))
                    if row is not None and a <= row <= b:
                        candle.marks.append((_int(mark.get("id")), QPoint(x, self.rows[row].center().y())))
                self.candles.append(candle)
                right = max(right, rect.right() + 12)
                x += TAKE_GAP
        self.setMinimumSize(right, top + THUMB_H)
        self._place_editor()
        self.update()

    def row_at(self, y: int) -> int | None:
        for i, rect in enumerate(self.rows):
            if rect.top() <= y <= rect.bottom():
                return i
        return None

    def nearest_row(self, y: int) -> int | None:
        if not self.rows:
            return None
        row = self.row_at(y)
        return row if row is not None else (0 if y < self.rows[0].top() else len(self.rows) - 1)

    def candle_at(self, pos: QPoint) -> Candle | None:
        return next((c for c in reversed(self.candles) if c.rect.adjusted(-3, -2, 3, 2).contains(pos)), None)

    def mark_at(self, pos: QPoint) -> tuple[Candle, int] | None:
        for candle in reversed(self.candles):
            for mark, at in candle.marks:
                if abs(at.x() - pos.x()) <= 7 and abs(at.y() - pos.y()) <= 6:
                    return candle, mark
        return None

    def setup_at(self, pos: QPoint) -> Setup | None:
        return next((s for s in reversed(self.setups) if s.rect.contains(pos)), None)

    # ----- painting -----
    def _color(self, name: Any) -> QColor:
        palette = self.palette()
        if name == "White":
            return QColor("#f0f0f0")
        if name == "Gray":
            return QColor("#909090")
        return QColor(LABEL_COLORS.get(str(name), palette.color(QPalette.ColorRole.Text)))

    def paintEvent(self, _e: QPaintEvent) -> None:
        p = QPainter(self)
        palette = self.palette()
        text = palette.color(QPalette.ColorRole.Text)
        dim = palette.color(QPalette.ColorRole.PlaceholderText)
        accent = palette.color(QPalette.ColorRole.Highlight)
        p.fillRect(self.rect(), palette.color(QPalette.ColorRole.Base))
        lines = self.panel.lines()
        selected = self.panel.selected_rows()
        flags = Qt.TextFlag.TextWordWrap.value | Qt.AlignmentFlag.AlignLeft.value | Qt.AlignmentFlag.AlignVCenter.value
        for i, (line, rect) in enumerate(zip(lines, self.rows, strict=False)):
            if selected and selected[0] <= i <= selected[1]:
                fill = QColor(accent)
                fill.setAlpha(60)
                p.fillRect(rect, fill)
            label = " ".join(
                part for part in (
                    fmt("Sc. {scene}", scene=line["scene"]) if line.get("scene") else "",
                    fmt("p. {page}", page=line["page"]) if line.get("page") else "",
                ) if part
            )
            if label:
                p.setPen(dim)
                p.drawText(QRect(2, rect.top(), GUTTER - 6, rect.height()), Qt.AlignmentFlag.AlignVCenter.value, label)
            p.setPen(text)
            p.drawText(rect.adjusted(PAD, 0, -PAD, 0), flags, str(line.get("text") or ""))
        index = {line.get("id"): i for i, line in enumerate(lines)}
        for candle in self.candles:
            take = candle.take
            color = self._color(take.get("color"))
            if take.get("source") is None:
                color.setAlpha(90)
            own = {e.get("line"): e.get("color") for e in _dicts(take.get("line_colors"))}
            off = {index.get(v) for v in take.get("offscreen_lines") or []}
            for row in range(candle.rows[0], candle.rows[1] + 1):
                rect = self.rows[row]
                part = QRect(candle.rect.left(), rect.top(), CANDLE_W, rect.height())
                fill = self._color(own[lines[row].get("id")]) if lines[row].get("id") in own else color
                if row in off:  # off screen: a hollow, dashed passage
                    p.setPen(QPen(fill, 1.5, Qt.PenStyle.DashLine))
                    p.drawRect(part.adjusted(1, 0, -2, -1))
                else:
                    p.fillRect(part, fill)
            p.setPen(QPen(dim, 3))
            p.drawLine(candle.rect.left() - 2, candle.rect.top(), candle.rect.right() + 3, candle.rect.top())
            p.drawLine(candle.rect.left() - 2, candle.rect.bottom(), candle.rect.right() + 3, candle.rect.bottom())
            for mark, at in candle.marks:
                chosen = self.panel.picked == ("mark", _int(take.get("id")), mark)
                p.setPen(QPen(accent if chosen else text, 2))
                p.setBrush(palette.color(QPalette.ColorRole.Base))
                p.drawEllipse(at, 4, 4)
                p.setBrush(Qt.BrushStyle.NoBrush)
            if self.panel.picked == ("take", _int(take.get("id"))):
                p.setPen(QPen(accent, 2))
                p.drawRect(candle.rect.adjusted(-3, -3, 3, 3))
        for setup in self.setups:
            take = setup.take or {}
            source = take.get("source")
            image = None
            if isinstance(source, int):
                marks = _dicts(take.get("marks"))
                time = take.get("thumbnail_time")
                if not isinstance(time, int):
                    time = _int(marks[0].get("source_time")) if marks else 0
                image = self.panel.media.thumbnail(source, time, setup.rect.height())
            p.fillRect(setup.rect, palette.color(QPalette.ColorRole.AlternateBase))
            if image is not None and not image.isNull():
                p.drawImage(setup.rect, image)
            elif source is None:
                p.setPen(dim)
                p.drawText(setup.rect, Qt.AlignmentFlag.AlignCenter.value, tr("Missing source"))
            p.setPen(QPen(accent if self.panel.picked == ("setup", setup.slate) else dim, 2))
            p.drawRect(setup.rect)
            strip = QRect(setup.rect.left() + 1, setup.rect.bottom() - 16, setup.rect.width() - 2, 16)
            p.fillRect(strip, palette.color(QPalette.ColorRole.Base))
            p.setPen(text)
            name = p.fontMetrics().elidedText(setup.label, Qt.TextElideMode.ElideRight, strip.width())
            p.drawText(strip, Qt.AlignmentFlag.AlignCenter.value, name)
        p.end()

    def resizeEvent(self, e: QResizeEvent) -> None:
        super().resizeEvent(e)
        self._place_editor()

    # ----- in-place text editing -----
    def begin_edit(self, row: int) -> None:
        self.commit_edit()
        lines = self.panel.lines()
        if self.panel.item is None or not 0 <= row < len(lines):
            return
        self.edit_line = (self.panel.item, _int(lines[row].get("id")))
        self.editor = QLineEdit(str(lines[row].get("text") or ""), self)
        self.editor.setObjectName("script.lineEditor")
        self.editor.editingFinished.connect(self.commit_edit)
        self.editor.returnPressed.connect(self._enter)
        self.editor.installEventFilter(self.panel)
        self._place_editor()
        self.editor.show()
        self.editor.setFocus()

    def _place_editor(self) -> None:
        if self.editor is None or self.edit_line is None:
            return
        ids = [line.get("id") for line in self.panel.lines()]
        if self.edit_line[1] in ids and ids.index(self.edit_line[1]) < len(self.rows):
            rect = self.rows[ids.index(self.edit_line[1])]
            self.editor.setGeometry(rect)

    def _take_editor(self) -> tuple[int, int, str, int] | None:
        """Close the editor: (script item, line id, text, caret in characters)."""
        editor, self.editor = self.editor, None
        line, self.edit_line = self.edit_line, None
        if editor is None or line is None:
            return None
        text = editor.text()
        # QLineEdit counts UTF-16 units, the engine characters
        caret = len(text.encode("utf-16-le")[: 2 * editor.cursorPosition()].decode("utf-16-le", "ignore"))
        editor.hide()
        editor.deleteLater()
        return line[0], line[1], text, caret

    def commit_edit(self) -> None:
        taken = self._take_editor()
        if taken is None:
            return
        item, line, text, _caret = taken
        old = next((str(r.get("text") or "") for r in self.panel.lines() if r.get("id") == line), None)
        if item == self.panel.item and old is not None and old != text:
            self.panel.command.emit("script.editLine", {"item": item, "line": line, "text": text})

    def cancel_edit(self) -> None:
        self._take_editor()
        self.setFocus()

    def _enter(self) -> None:
        """Enter splits the row at the caret (at the end of the row it opens an empty one below)."""
        taken = self._take_editor()
        if taken is None:
            return
        item, line, text, caret = taken
        self.panel.command.emit("script.splitLine", {"item": item, "line": line, "text": text, "at": caret})
        self.setFocus()

    def join_previous(self) -> None:
        taken = self._take_editor()
        if taken is None:
            return
        item, line, text, _caret = taken
        self.panel.command.emit("script.mergeWithPrevious", {"item": item, "line": line, "text": text})
        self.setFocus()

    # ----- mouse -----
    def mousePressEvent(self, e: QMouseEvent) -> None:
        self.commit_edit()
        self.setFocus()
        pos = e.position().toPoint()
        self._press, self._drag = pos, None
        left = e.button() == Qt.MouseButton.LeftButton
        hit = self.mark_at(pos)
        if hit is not None:
            mark = hit[1]
            take = _int(hit[0].take.get("id"))
            self.panel.pick(("mark", take, mark))
            if left:
                self._drag = ("mark", (take, mark))
                self.panel.cue_mark(take, mark, focus=False)
            return
        candle = self.candle_at(pos)
        if candle is not None:
            take = _int(candle.take.get("id"))
            self.panel.pick(("take", take))
            if left and abs(pos.y() - candle.rect.top()) <= GRIP:
                self._drag = ("start", candle)
            elif left and abs(pos.y() - candle.rect.bottom()) <= GRIP:
                self._drag = ("end", candle)
            return
        setup = self.setup_at(pos)
        if setup is not None:
            self.panel.pick(("setup", setup.slate))
            if left:
                self._drag = ("setup", setup.slate)
            return
        self.panel.pick(None)
        row = self.row_at(pos.y())
        if e.button() == Qt.MouseButton.RightButton:
            chosen = self.panel.selected_rows()
            if row is not None and chosen is not None and chosen[0] <= row <= chosen[1]:
                return
        self.panel.select_row(row, bool(e.modifiers() & Qt.KeyboardModifier.ShiftModifier))

    def mouseReleaseEvent(self, e: QMouseEvent) -> None:
        drag, self._drag = self._drag, None
        pos = e.position().toPoint()
        item = self.panel.item
        if drag is None or item is None or (pos - self._press).manhattanLength() < 6:
            return
        row = self.nearest_row(pos.y())
        if row is None:
            return
        lines = self.panel.lines()
        line = _int(lines[row].get("id"))
        kind, what = drag
        if kind == "mark":
            take, mark = what
            self.panel.command.emit("script.moveMark", {"item": item, "take": take, "mark": mark, "line": line})
        elif kind in ("start", "end"):
            a, b = what.rows
            a, b = (min(row, b), b) if kind == "start" else (a, max(row, a))
            self.panel.command.emit("script.setCoverage", {
                "item": item, "take": _int(what.take.get("id")),
                "startLine": _int(lines[a].get("id")), "endLine": _int(lines[b].get("id")),
            })
        else:
            x = max(0.0, min(10_000.0, pos.x() / max(1, self.panel.area.viewport().width())))
            # the thumbnail floats above its row
            below = self.nearest_row(pos.y() + THUMB_H)
            line = _int(lines[below if below is not None else row].get("id"))
            self.panel.command.emit("script.moveThumbnail", {"item": item, "slate": what, "line": line, "x": x})

    def mouseDoubleClickEvent(self, e: QMouseEvent) -> None:
        pos = e.position().toPoint()
        self._drag = None
        hit = self.mark_at(pos)
        if hit is not None:
            self.panel.cue_mark(_int(hit[0].take.get("id")), hit[1], focus=True)
            return
        row = self.row_at(pos.y())
        candle = self.candle_at(pos)
        if candle is not None:
            if row is not None and self.panel.item is not None:
                self.panel.command.emit("script.cueLine", {
                    "item": self.panel.item, "take": _int(candle.take.get("id")),
                    "line": _int(self.panel.lines()[row].get("id")),
                })
            return
        setup = self.setup_at(pos)
        if setup is not None:
            if setup.take is not None:
                self.panel.cue_setup(setup.take)
            return
        if row is not None:
            self.begin_edit(row)

    def contextMenuEvent(self, e: QContextMenuEvent) -> None:
        menu = self.panel.context_menu(e.pos())
        if menu is not None:
            menu.popup(e.globalPos())

    # ----- dropping Project clips -----
    def dragEnterEvent(self, e: QDragEnterEvent) -> None:
        if self.panel.item is not None and e.mimeData().hasFormat(ITEM_MIME):
            e.acceptProposedAction()

    def dragMoveEvent(self, e: QDragMoveEvent) -> None:
        if self.panel.item is not None and e.mimeData().hasFormat(ITEM_MIME):
            e.acceptProposedAction()

    def dropEvent(self, e: QDropEvent) -> None:
        raw = bytes(e.mimeData().data(ITEM_MIME).data()).decode("utf-8", "replace")
        sources = [int(v) for v in raw.split(",") if v.isdigit()]
        if sources and self.panel.drop_sources(sources, e.position().toPoint()):
            e.acceptProposedAction()


class ScriptPanel(QWidget):
    """Window ▸ Script."""

    command = Signal(str, dict)

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.Script")
        self.engine: Any = None
        self.media = TimelineMedia(self)
        self.item: int | None = None
        self.items: list[tuple[int, str]] = []
        self.document: dict[str, Any] = {}
        self.anchor: int | None = None  # selected rows: anchor..cursor
        self.cursor_row: int | None = None
        self.picked: tuple[Any, ...] | None = None
        self.section: dict[str, Any] | None = None  # the section clipboard
        self.source_state: dict[str, Any] | None = None
        self.project_selection: Callable[[], list[int]] = list  # the Project panel's selected items
        self._revision: tuple[int, int | None] | None = None
        self._want_revision = 0
        self._found_row = -1

        self.scripts = QComboBox(self)
        self.scripts.setObjectName("script.list")
        self.scripts.activated.connect(self._choose)
        self.new_button = self._button("script.new", tr("New Script"), self.new_script)
        self.import_button = self._button("script.import", tr("Import Text…"), self.import_text)
        self.help_button = self._button("script.help", "?", self.show_help)
        self.help_button.setFixedWidth(28)
        top = QHBoxLayout()
        top.addWidget(self.scripts, 1)
        top.addWidget(self.new_button)
        top.addWidget(self.import_button)
        top.addWidget(self.help_button)

        self.scenes = QComboBox(self)
        self.scenes.setObjectName("script.scenes")
        self.scenes.activated.connect(lambda i: self.go_to(self.scenes.itemData(i)))
        self.pages = QComboBox(self)
        self.pages.setObjectName("script.pages")
        self.pages.activated.connect(lambda i: self.go_to(self.pages.itemData(i)))
        self.search = QLineEdit(self)
        self.search.setObjectName("script.search")
        self.search.setPlaceholderText(tr("Find in Script"))
        self.search.returnPressed.connect(self.find_next)
        second = QHBoxLayout()
        second.addWidget(QLabel(tr("Scene"), self))
        second.addWidget(self.scenes)
        second.addWidget(QLabel(tr("Page"), self))
        second.addWidget(self.pages)
        second.addWidget(self.search, 1)

        self.guide = QLabel(self)
        self.guide.setObjectName("script.guide")
        self.guide.setWordWrap(True)
        self.guide.setMargin(8)
        self.guide.setAlignment(Qt.AlignmentFlag.AlignTop | Qt.AlignmentFlag.AlignLeft)
        self.guide.setText(self.help_text())

        self.area = QScrollArea(self)
        self.area.setWidgetResizable(True)
        self.canvas = ScriptCanvas(self)
        self.area.setWidget(self.canvas)
        self.media.updated.connect(self.canvas.update)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(4, 4, 4, 4)
        layout.addLayout(top)
        layout.addLayout(second)
        layout.addWidget(self.guide, 1)
        layout.addWidget(self.area, 1)
        self._show_document()

    def _button(self, name: str, text: str, run: Any) -> QPushButton:
        button = QPushButton(text, self)
        button.setObjectName(name)
        button.clicked.connect(lambda _checked=False: run())
        return button

    @staticmethod
    def help_text() -> str:
        return "\n\n".join((
            tr("Create a script, import a text file, or paste plain text with Ctrl+V."),
            tr("Drag a clip from the Project panel onto the rows it covers: a vertical line marks its coverage."),
            tr("Double-click the vertical line to play that part of the clip in the Source monitor; right-click it to add marks."),
        ))

    def show_help(self) -> None:
        QMessageBox.information(self, tr("Script"), self.help_text())

    # ----- the engine's side -----
    def attach(self, engine: Any) -> None:
        self.engine = engine
        self.media.attach(engine)

    def set_project(self, project: Any, revision: int) -> None:
        items = script_items(project)
        ids = [i for i, _ in items]
        if items != self.items:
            fresh = [i for i in ids if i not in [j for j, _ in self.items]]
            self.items = items
            self.scripts.clear()
            for item, name in items:
                self.scripts.addItem(name, item)
            if fresh and self.items:
                self.item = fresh[-1]
                self._reset_selection()
            if self.item not in ids:
                self.item = ids[0] if ids else None
                self._reset_selection()
        if self.item is not None:
            self.scripts.setCurrentIndex(ids.index(self.item))
        self._want_revision = revision
        self.reload()

    def set_source(self, state: dict[str, Any] | None) -> None:
        self.source_state = state

    def clear(self) -> None:
        """Another project: its item ids mean other media."""
        self.media.clear()
        self.items, self.item, self.document, self.section = [], None, {}, None
        self.scripts.clear()
        self._reset_selection()
        self._revision = None
        self._show_document()

    def reload(self) -> None:
        if self.item is None:
            self.document, self._revision = {}, None
            self._show_document()
            return
        wanted = (self._want_revision, self.item)
        if not self.isVisible() or wanted == self._revision or self.engine is None:
            return
        self._revision = wanted
        item = self.item

        def done(reply: Any, _blob: bytes | None) -> None:
            if item != self.item or not isinstance(reply, dict):
                return
            document = reply.get("document")
            self.document = document if isinstance(document, dict) else {}
            self._show_document()

        self.engine.execute("script.inspect", {"item": item}, on_reply=done)

    def showEvent(self, e: QShowEvent) -> None:
        super().showEvent(e)
        QTimer.singleShot(0, self, self.reload)

    def resizeEvent(self, e: QResizeEvent) -> None:
        super().resizeEvent(e)
        self.canvas.relayout()

    # ----- the document -----
    def lines(self) -> list[dict[str, Any]]:
        return _dicts(self.document.get("lines"))

    def slates(self) -> list[dict[str, Any]]:
        return _dicts(self.document.get("slates"))

    def take(self, take_id: int) -> tuple[dict[str, Any], dict[str, Any]] | None:
        for slate in self.slates():
            for take in _dicts(slate.get("takes")):
                if take.get("id") == take_id:
                    return slate, take
        return None

    def _show_document(self) -> None:
        empty = self.item is None
        self.guide.setVisible(empty)
        self.area.setVisible(not empty)
        count = len(self.lines())
        if self.anchor is not None and (self.anchor >= count or (self.cursor_row or 0) >= count):
            self.anchor = self.cursor_row = None
        for combo, key in ((self.scenes, "scene"), (self.pages, "page")):
            combo.clear()
            for row, line in enumerate(self.lines()):
                if line.get(key):
                    combo.addItem(str(line[key]), row)
            combo.setCurrentIndex(-1)
        self.canvas.relayout()

    def _reset_selection(self) -> None:
        if self.canvas.editor is not None:
            self.canvas.cancel_edit()
        self.anchor = self.cursor_row = None
        self.picked = None
        self._found_row = -1

    def _choose(self, index: int) -> None:
        self.canvas.commit_edit()
        item = self.scripts.itemData(index)
        if isinstance(item, int) and item != self.item:
            self.item, self.document = item, {}
            self._reset_selection()
            self._show_document()
            self.reload()

    # ----- selection -----
    def selected_rows(self) -> tuple[int, int] | None:
        if self.anchor is None or self.cursor_row is None:
            return None
        return min(self.anchor, self.cursor_row), max(self.anchor, self.cursor_row)

    def select_row(self, row: int | None, extend: bool = False) -> None:
        if row is None:
            self.anchor = self.cursor_row = None
        elif extend and self.anchor is not None:
            self.cursor_row = row
        else:
            self.anchor = self.cursor_row = row
        self.canvas.update()

    def pick(self, what: tuple[Any, ...] | None) -> None:
        self.picked = what
        self.canvas.update()

    def go_to(self, row: Any) -> None:
        if isinstance(row, int) and 0 <= row < len(self.canvas.rows):
            self.select_row(row)
            rect = self.canvas.rows[row]
            self.area.ensureVisible(rect.left(), rect.center().y(), 0, self.area.viewport().height() // 3)

    def find_next(self) -> None:
        needle = self.search.text().casefold()
        lines = self.lines()
        if not needle or not lines:
            return
        for step in range(1, len(lines) + 1):
            row = (self._found_row + step) % len(lines)
            if needle in str(lines[row].get("text") or "").casefold():
                self._found_row = row
                self.go_to(row)
                return

    # ----- creating -----
    def _name(self) -> str:
        return fmt("Script {number}", number=len(self.items) + 1)

    def new_script(self) -> None:
        self.command.emit("script.create", {"name": self._name()})

    def import_text(self) -> None:
        path, _ = QFileDialog.getOpenFileName(self, tr("Import Text…"), "", tr("Text files") + " (*.txt *.fountain);;" + tr("All files") + " (*)")
        if path:
            self.import_file(path)

    def import_file(self, path: str) -> bool:
        try:
            with open(path, "rb") as handle:
                data = handle.read(MAX_TEXT_BYTES + 1)
        except OSError as error:
            QMessageBox.warning(self, tr("Script"), str(error))
            return False
        if len(data) > MAX_TEXT_BYTES:
            QMessageBox.warning(self, tr("Script"), tr("The text is larger than the 4 MiB limit."))
            return False
        text = data.decode("utf-8-sig", "replace")
        self.command.emit("script.importText", {"name": Path(path).stem[:200] or self._name(), "text": text})
        return True

    # ----- clipboard -----
    def paste_text(self) -> None:
        text = QGuiApplication.clipboard().text()
        if not text:
            return
        if self.item is None:
            self.command.emit("script.importText", {"name": self._name(), "text": text})
            return
        params: dict[str, Any] = {"item": self.item, "text": text}
        chosen = self.selected_rows()
        if chosen is not None:
            params["afterLine"] = self.lines()[chosen[1]].get("id")
        self.command.emit("script.pasteText", params)

    def copy_section(self) -> None:
        """The selected rows: their text on the system clipboard, with their takes kept for Paste
        Section."""
        chosen = self.selected_rows()
        if chosen is None or self.item is None or self.engine is None:
            return
        lines = self.lines()[chosen[0]: chosen[1] + 1]
        QGuiApplication.clipboard().setText("\n".join(str(line.get("text") or "") for line in lines))

        def done(reply: Any, _blob: bytes | None) -> None:
            self.section = reply if isinstance(reply, dict) else None

        self.engine.execute("script.copySection", {
            "item": self.item, "startLine": lines[0].get("id"), "endLine": lines[-1].get("id"),
            "slates": [s.get("id") for s in self.slates()],
        }, on_reply=done)

    def paste_section(self) -> None:
        if self.section is None or self.item is None:
            return
        chosen = self.selected_rows()
        params: dict[str, Any] = {"item": self.item, "section": self.section}
        if chosen is not None:
            params["afterLine"] = self.lines()[chosen[1]].get("id")
        self.command.emit("script.pasteSection", params)

    # ----- takes and marks -----
    def drop_sources(self, sources: list[int], pos: QPoint) -> bool:
        lines = self.lines()
        if self.item is None or not lines:
            return False
        setup = self.canvas.setup_at(pos)
        candle = self.canvas.candle_at(pos)
        slate = setup.slate if setup is not None else candle.slate if candle is not None else None
        chosen = self.selected_rows()
        if candle is not None and candle.take.get("source") is None:
            self.rebind(_int(candle.take.get("id")), sources[0])
            return True
        if setup is not None and setup.take is not None and setup.take.get("source") is None:
            self.rebind(_int(setup.take.get("id")), sources[0])
            return True
        if chosen is None:
            if candle is not None:
                chosen = candle.rows
            elif slate is not None and any(c.slate == slate for c in self.canvas.candles):
                chosen = [c for c in self.canvas.candles if c.slate == slate][-1].rows
            else:
                row = self.canvas.nearest_row(pos.y())
                if row is None:
                    return False
                chosen = (row, row)
        x = max(0.0, min(10_000.0, pos.x() / max(1, self.area.viewport().width())))
        for n, source in enumerate(sources[:32]):
            params: dict[str, Any] = {
                "item": self.item, "source": source,
                "startLine": lines[chosen[0]].get("id"), "endLine": lines[chosen[1]].get("id"),
            }
            if slate is not None:
                params["slate"] = slate
            elif pos.x() > self.canvas.text_width + GUTTER:
                params["x"] = min(10_000.0, x + n * SETUP_W / max(1, self.area.viewport().width()))
            self.command.emit("script.addTake", params)
        return True

    def rebind(self, take: int, source: int, discard: bool = False) -> None:
        if self.engine is None or self.item is None:
            return
        params = {"item": self.item, "take": take, "source": source, "discardMarks": discard, "allMatching": True}

        def failed(message: str) -> None:
            if not discard and "discardMarks" in message:
                answer = QMessageBox.question(
                    self, tr("Script"),
                    tr("This does not look like the same footage. Rebind it and remove the old marks?"))
                if answer == QMessageBox.StandardButton.Yes:
                    self.rebind(take, source, True)
            else:
                QMessageBox.warning(self, tr("Script"), message)

        self.engine.execute("script.rebindTake", params, on_error=failed)

    def cue_mark(self, take: int, mark: int, *, focus: bool) -> None:
        if self.item is not None:
            self.command.emit("script.cueMark", {"item": self.item, "take": take, "mark": mark, "focus": focus})

    def cue_setup(self, take: dict[str, Any]) -> None:
        marks = _dicts(take.get("marks"))
        if marks:
            self.cue_mark(_int(take.get("id")), _int(marks[0].get("id")), focus=True)
        elif self.item is not None:
            self.command.emit("script.cueLine", {"item": self.item, "take": take.get("id"), "line": take.get("start_line")})

    def source_time(self, take: dict[str, Any]) -> int | None:
        """The Source monitor's playhead, when it shows the take's clip."""
        state = self.source_state or {}
        if take.get("source") is None or state.get("item") != take.get("source"):
            return None
        return _int(state.get("playhead"))

    def delete_picked(self) -> bool:
        if self.item is None or self.picked is None:
            return False
        kind = self.picked[0]
        if kind == "mark":
            self.command.emit("script.deleteMark", {"item": self.item, "take": self.picked[1], "mark": self.picked[2]})
        elif kind == "take":
            found = self.take(self.picked[1])
            if found is not None and len(_dicts(found[0].get("takes"))) <= 1:  # the last one takes its setup along
                self.command.emit("script.deleteSlate", {"item": self.item, "slate": found[0].get("id")})
            else:
                self.command.emit("script.deleteTake", {"item": self.item, "take": self.picked[1]})
        else:
            self.command.emit("script.deleteSlate", {"item": self.item, "slate": self.picked[1]})
        self.picked = None  # a repeated key press must not delete something else
        return True

    def has_focus(self) -> bool:
        focus = QApplication.focusWidget()
        return focus is not None and (focus is self or self.isAncestorOf(focus))

    def clear_selected(self) -> bool:
        """Edit ▸ Clear with the panel focused never reaches the timeline."""
        if not self.has_focus():
            return False
        self.delete_picked()
        return True

    # ----- keys and menus -----
    def keyPressEvent(self, e: QKeyEvent) -> None:
        if e.matches(QKeySequence.StandardKey.Paste):
            self.paste_text()
        elif e.matches(QKeySequence.StandardKey.Copy):
            self.copy_section()
        elif e.key() in (Qt.Key.Key_Delete, Qt.Key.Key_Backspace):
            self.delete_picked()
        else:
            super().keyPressEvent(e)

    def eventFilter(self, watched: Any, event: Any) -> bool:
        if watched is self.canvas.editor and event.type() == event.Type.KeyPress:
            if event.key() == Qt.Key.Key_Escape:
                self.canvas.cancel_edit()
                return True
            editor = self.canvas.editor
            if (event.key() == Qt.Key.Key_Backspace and editor is not None and editor.cursorPosition() == 0
                    and not editor.hasSelectedText()):
                self.canvas.join_previous()
                return True
        return super().eventFilter(watched, event)

    def context_menu(self, pos: QPoint) -> QMenu | None:
        if self.item is None:
            return None
        menu = QMenu(self)
        menu.setObjectName("script.menu")
        hit = self.canvas.mark_at(pos)
        candle = hit[0] if hit is not None else self.canvas.candle_at(pos)
        setup = self.canvas.setup_at(pos)
        row = self.canvas.row_at(pos.y())
        item = self.item

        def add(text: str, run: Any, enabled: bool = True, to: QMenu | None = None) -> None:
            action = (to or menu).addAction(text)
            action.setEnabled(enabled)
            action.triggered.connect(lambda _checked=False: run())

        def send(command: str, **params: Any) -> None:
            self.command.emit(command, {"item": item, **params})

        if candle is not None:
            self._take_menu(menu, candle, hit[1] if hit is not None else None, row, add, send)
        elif setup is not None:
            selection = self.project_selection()
            take = setup.take
            add(tr("Rebind to Selected Project Clip"),
                lambda: self.rebind(_int((take or {}).get("id")), selection[0]), take is not None and len(selection) == 1)
            add(tr("Delete Setup"), lambda: send("script.deleteSlate", slate=setup.slate))
        else:
            self._row_menu(menu, row, add, send)
        return menu

    def _take_menu(self, menu: QMenu, candle: Candle, mark: int | None, row: int | None, add: Any, send: Any) -> None:
        take = candle.take
        take_id = _int(take.get("id"))
        lines = self.lines()
        chosen = self.selected_rows()
        if row is not None and (chosen is None or not chosen[0] <= row <= chosen[1]):
            chosen = (row, row)
        time = self.source_time(take)
        inside = row is not None and candle.rows[0] <= row <= candle.rows[1]
        if mark is not None:
            add(tr("Move Mark to Source Playhead"),
                lambda: send("script.setMarkTime", take=take_id, mark=mark, sourceTime=time), time is not None)
            add(tr("Delete Mark"), lambda: send("script.deleteMark", take=take_id, mark=mark))
        else:
            add(tr("Add Mark at Source Playhead"),
                lambda: send("script.addMark", take=take_id, line=lines[row or 0].get("id"), sourceTime=time),
                time is not None and inside)
        add(tr("Set Thumbnail to Source Playhead"),
            lambda: send("script.setThumbnailTime", take=take_id, time=time), time is not None)
        covered = [lines[r].get("id") for r in range(candle.rows[0], candle.rows[1] + 1)
                   if chosen is not None and chosen[0] <= r <= chosen[1]]
        off = list(take.get("offscreen_lines") or [])
        is_off = bool(covered) and all(v in off for v in covered)
        add(tr("On Screen") if is_off else tr("Off Screen"), lambda: send(
            "script.setTakeStyle", take=take_id,
            offscreenLines=[v for v in off if v not in covered] if is_off else off + [v for v in covered if v not in off],
        ), bool(covered))
        colors = menu.addMenu(tr("Color"))
        lined = menu.addMenu(tr("Color of Selected Lines"))
        lined.setEnabled(bool(covered))
        own = [e for e in _dicts(take.get("line_colors")) if e.get("line") not in covered]
        for name in COLORS:
            add(tr(name), lambda name=name: send("script.setTakeStyle", take=take_id, color=name), to=colors)
            add(tr(name), lambda name=name: send(
                "script.setTakeStyle", take=take_id,
                lineColors=own + [{"line": v, "color": name} for v in covered]), to=lined)
        menu.addSeparator()
        add(tr("Move Left"), lambda: send("script.moveTake", take=take_id, direction=-1))
        add(tr("Move Right"), lambda: send("script.moveTake", take=take_id, direction=1))
        selection = self.project_selection()
        add(tr("Rebind to Selected Project Clip"), lambda: self.rebind(take_id, selection[0]), len(selection) == 1)
        menu.addSeparator()
        add(tr("Delete Take"), lambda: send("script.deleteTake", take=take_id))
        add(tr("Delete Setup"), lambda: send("script.deleteSlate", slate=candle.slate))

    def _row_menu(self, menu: QMenu, row: int | None, add: Any, send: Any) -> None:
        lines = self.lines()
        line = lines[row] if row is not None and row < len(lines) else None
        if line is not None:
            index = row or 0
            add(tr("Edit Line"), lambda: self.canvas.begin_edit(index))
            add(tr("Insert Line Above"),
                lambda: send("script.insertLine", after=lines[index - 1].get("id") if index else None, text=""))
            add(tr("Insert Line Below"), lambda: send("script.insertLine", after=line.get("id"), text=""))
            add(tr("Delete Line"), lambda: send("script.deleteLine", line=line.get("id")))
            add(tr("Set Scene…"), lambda: self.ask_label(line, "scene", tr("Scene")))
            add(tr("Set Page…"), lambda: self.ask_label(line, "page", tr("Page")))
            menu.addSeparator()
        add(tr("Copy"), self.copy_section, self.selected_rows() is not None)
        add(tr("Paste"), self.paste_text, bool(QGuiApplication.clipboard().text()))
        add(tr("Paste Section"), self.paste_section, self.section is not None)

    def ask_label(self, line: dict[str, Any], key: str, title: str) -> None:
        text, ok = QInputDialog.getText(self, tr("Script"), title, text=str(line.get(key) or ""))
        if ok and self.item is not None:
            self.command.emit("script.setLabel", {"item": self.item, "line": line.get("id"), key: text.strip() or None})
