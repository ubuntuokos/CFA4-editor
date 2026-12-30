"""The dashboard page (G2-06): tiles in a grid, a change check before every refresh, a drill-down from every list or bar.

Tiles are plain QWidgets painted with QPainter (no chart module until a real chart is needed, G2-06 section 2). A tile that fails
shows only its own error; the others stay.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping
from typing import Any

from PySide6.QtCore import QRectF, Qt, QTimer, Signal
from PySide6.QtGui import QColor, QPainter
from PySide6.QtWidgets import QFrame, QGridLayout, QLabel, QListWidget, QListWidgetItem, QVBoxLayout, QWidget

from cfa4_qt import theme
from cfa4_qt.i18n import N_, fmt, tr

from .backend import Backend, BackendError

REFRESH_MS = 60_000
ROW_PX = 26
_TITLES = {
    "production.overview": N_("Productions"), "production.status": N_("Production"), "milestones.upcoming": N_("Milestones"),
    "tasks.matrix": N_("Tasks by type and state"), "tasks.overdue": N_("Overdue tasks"), "tasks.due_soon": N_("Due soon"),
    "tasks.mine": N_("My tasks"), "entities.progress": N_("Progress"), "changes.recent": N_("Recent changes"),
    "capacity.overloaded_resources": N_("Overloaded resources"), "capacity.utilization": N_("Utilization"),
}
_CATEGORY_NAMES = {"planned": N_("Planned"), "active": N_("Active"), "on_hold": N_("On hold"), "closed": N_("Done"), "cancelled": N_("Cancelled")}
_CATEGORY_COLORS = {"planned": "#7a8aa0", "active": "#3d8bd9", "on_hold": "#d9a53d", "closed": "#4caf70", "cancelled": "#8a5a5a"}


class MatrixBars(QWidget):
    """One stacked horizontal bar per task type (or per element and type): the widths are the counts of each state category."""

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("backlot.tile.tasks.matrix.bars")
        self.bars: list[tuple[str, dict[str, int]]] = []
        self.setMinimumHeight(60)

    def set_rows(self, rows: list[dict[str, Any]], categories: list[str]) -> None:
        self.categories = categories
        self.bars = []
        for row in rows:
            head = (row["entity"] or {}).get("code") or ""
            for task_type, cells in sorted(row["cells"].items()):
                self.bars.append((f"{head} {task_type}".strip(), {c: int(cells.get(c, 0)) for c in categories}))
        self.setMinimumHeight(max(60, 22 * len(self.bars) + 8))
        self.update()

    def paintEvent(self, _e: object) -> None:  # noqa: N802
        t = theme.current()
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        label_w = 130
        top = 4
        for name, counts in self.bars:
            p.setPen(QColor(t.text))
            p.drawText(QRectF(0, top, label_w - 6, 18), int(Qt.AlignmentFlag.AlignVCenter | Qt.AlignmentFlag.AlignRight), name)
            total = sum(counts.values()) or 1
            x, width = float(label_w), max(1.0, self.width() - label_w - 8)
            for cat, n in counts.items():
                if n:
                    w = width * n / total
                    p.fillRect(QRectF(x, top + 2, w, 14), QColor(_CATEGORY_COLORS.get(cat, "#888888")))
                    x += w
            top += 22
        p.end()


class ProgressRows(QWidget):
    """A progress bar per element: finished over all tasks but the cancelled ones."""

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("backlot.tile.entities.progress.bars")
        self.items: list[tuple[str, float | None]] = []
        self.setMinimumHeight(40)

    def set_items(self, entities: list[dict[str, Any]]) -> None:
        self.items = [(f"{e['entity']['code']}", e["percent"]) for e in entities]
        self.setMinimumHeight(max(40, 22 * len(self.items) + 8))
        self.update()

    def paintEvent(self, _e: object) -> None:  # noqa: N802
        t = theme.current()
        p = QPainter(self)
        top = 4
        for name, percent in self.items:
            p.setPen(QColor(t.text))
            p.drawText(QRectF(0, top, 110, 18), int(Qt.AlignmentFlag.AlignVCenter | Qt.AlignmentFlag.AlignRight), name)
            track = QRectF(116, top + 3, max(10.0, self.width() - 116 - 60), 12)
            p.fillRect(track, QColor(t.field_bg))
            if percent:
                p.fillRect(QRectF(track.x(), track.y(), track.width() * percent / 100.0, track.height()), QColor(_CATEGORY_COLORS["closed"]))
            p.setPen(QColor(t.text_dim))
            p.drawText(QRectF(track.right() + 6, top, 54, 18), int(Qt.AlignmentFlag.AlignVCenter), "–" if percent is None else f"{percent:g}%")
            top += 22
        p.end()


class TileView(QFrame):
    """One tile: a title, a body, and the drill-down it offers."""

    drill = Signal(dict)  # {"command": ..., "params": ...}
    open_production = Signal(str)

    def __init__(self, tile_id: str, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.tile_id = tile_id
        self.setObjectName(f"backlot.tile.{tile_id}")
        self.setFrameShape(QFrame.Shape.StyledPanel)
        self._drill: dict[str, Any] | None = None
        self.title = QLabel(tr(_TITLES.get(tile_id, tile_id)))
        self.title.setObjectName(f"backlot.tile.{tile_id}.title")
        self.summary = QLabel()
        self.summary.setObjectName(f"backlot.tile.{tile_id}.summary")
        self.error = QLabel()
        self.error.setObjectName(f"backlot.tile.{tile_id}.error")
        self.error.hide()
        self.list = QListWidget()
        self.list.setObjectName(f"backlot.tile.{tile_id}.list")
        self.list.itemDoubleClicked.connect(self._double)
        self.bars = MatrixBars() if tile_id == "tasks.matrix" else None
        self.progress = ProgressRows() if tile_id == "entities.progress" else None
        lay = QVBoxLayout(self)
        lay.setContentsMargins(6, 4, 6, 4)
        for w in (self.title, self.summary, self.error):
            lay.addWidget(w)
        for body in (self.bars, self.progress):
            if body is not None:
                lay.addWidget(body)
                self.list.hide()
        lay.addWidget(self.list, 1)
        self.state: dict[str, Any] = {}

    def ui_state(self) -> dict[str, Any]:
        return {"tile_id": self.tile_id, "summary": self.summary.text(), "error": self.error.text(), "rows": self.list.count()}

    def _double(self, item: QListWidgetItem) -> None:
        production = item.data(Qt.ItemDataRole.UserRole)
        if self.tile_id == "production.overview" and production:
            self.open_production.emit(str(production))
        elif self._drill:
            self.drill.emit(self._drill)

    def mousePressEvent(self, event: Any) -> None:  # noqa: N802
        if self._drill and self.tile_id in ("tasks.matrix", "entities.progress") and self.list.isHidden():
            self.drill.emit(self._drill)
        super().mousePressEvent(event)

    def show_error(self, code: str) -> None:
        self.error.setText(fmt("This tile failed: {code}", code=code))
        self.error.show()
        self.list.clear()
        self.summary.clear()

    def show_result(self, result: Mapping[str, Any]) -> None:
        self.error.hide()
        self._drill = result.get("drill")
        data = result.get("data", {})
        self.list.clear()
        self.summary.clear()
        render: Callable[[dict[str, Any]], None] = getattr(self, "_show_" + self.tile_id.replace(".", "_"), self._show_nothing)
        render(data)

    def _add(self, text: str, production_id: str | None = None) -> None:
        item = QListWidgetItem(text)
        item.setData(Qt.ItemDataRole.UserRole, production_id)
        self.list.addItem(item)

    def _show_nothing(self, _d: dict[str, Any]) -> None:
        return

    def _show_production_overview(self, d: dict[str, Any]) -> None:
        self.summary.setText(fmt("{n} active productions", n=len(d["productions"])))
        for p in d["productions"]:
            self._add(fmt("{code} {title}: {status}, next {next}, {late} late milestones, {over} overdue", code=p["code"], title=p["title"], status=p["status"],
                          next=p["next_milestone"] or "–", late=p["late_milestones"], over=p["overdue_tasks"]), p["production_id"])  # fmt: skip

    def _show_production_status(self, d: dict[str, Any]) -> None:
        self.summary.setText(f"{d['code']} {d['title']} · {d['status']} · {d['planned_start'] or '–'} → {d['planned_end'] or '–'}")
        for m in d["milestones"]:
            self._add(f"{'✓' if m['done'] else '·'} {m['due_date']}  {m['name']}")

    def _show_milestones_upcoming(self, d: dict[str, Any]) -> None:
        for m in d["milestones"]:
            self._add(f"{m['due_date']}  {m['name']}" + ("  " + tr(N_("(late)")) if m["late"] else ""))

    def _show_tasks_matrix(self, d: dict[str, Any]) -> None:
        if self.bars is not None:
            self.bars.set_rows(d["rows"], d["categories"])
        self.summary.setText("  ".join(f"■ {tr(_CATEGORY_NAMES[c])}" for c in d["categories"]))

    def _tasks(self, d: dict[str, Any]) -> None:
        self.summary.setText(fmt("{n} tasks", n=d["total"]))
        for t in d["tasks"]:
            self._add(f"{t['due_date'] or '–'}  {t['title']}  [{t['task_type']}, {t['status']}]")

    _show_tasks_overdue = _show_tasks_due_soon = _show_tasks_mine = _tasks

    def _show_entities_progress(self, d: dict[str, Any]) -> None:
        if self.progress is not None:
            self.progress.set_items(d["entities"])

    def _show_capacity_overloaded_resources(self, d: dict[str, Any]) -> None:
        self.summary.setText(fmt("{n} overloaded resources in the next {days} days", n=d["total"], days=d["days"]))
        for r in d["resources"]:
            self._add(f"{r['display_name'] or r['resource_id'][:8]}  {r['first']} → {r['last']}  (peak {r['peak_minutes']} min)")

    def _show_capacity_utilization(self, d: dict[str, Any]) -> None:
        self.summary.setText(fmt("Utilization: {p} % of the next {days} days", p="–" if d["percent"] is None else d["percent"], days=d["days"]))

    def _show_changes_recent(self, d: dict[str, Any]) -> None:
        for c in d["changes"]:
            who = (c["actor"] or {}).get("display_name") or (c["actor"] or {}).get("ref") or ""
            self._add(f"{str(c['at'])[:19]}  {c['action']}  {who}")


class DashboardPage(QWidget):
    """The tiles of one scope: the overview (no production) or one production. Opens, refreshes by hand and every minute."""

    drill = Signal(dict)
    open_production = Signal(str)
    failed = Signal(str)

    def __init__(self, backend: Backend, name: str, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName(f"backlot.dashboard.{name}")
        self.backend = backend
        self.production_id: str | None = None
        self.tiles: dict[str, TileView] = {}
        self._seq: int | None = None
        self._grid = QGridLayout(self)
        self._grid.setSpacing(6)
        self.timer = QTimer(self)
        self.timer.setInterval(REFRESH_MS)
        self.timer.timeout.connect(lambda: self.refresh(force=False))

    def ui_state(self) -> dict[str, Any]:
        return {"production_id": self.production_id, "seq": self._seq, "tiles": {k: v.ui_state() for k, v in self.tiles.items()}}

    def set_production(self, production_id: str | None) -> None:
        self.production_id = production_id
        self._rebuild()
        self.refresh(force=True)

    def _rebuild(self) -> None:
        for tile in self.tiles.values():
            tile.deleteLater()
        self.tiles = {}
        try:
            views = self.backend.call("backlot.dashboard.layout.list", {"production_id": self.production_id} if self.production_id else {})
        except BackendError as exc:
            self.failed.emit(exc.message())
            return
        layout = next((v for v in views if v["is_default"]), views[0])["layout"]
        for cell in layout:
            tile = TileView(cell["tile_id"])
            tile.drill.connect(self.drill)
            tile.open_production.connect(self.open_production)
            self._grid.addWidget(tile, cell["y"], cell["x"], cell["h"], cell["w"])
            self.tiles[cell["tile_id"]] = tile
        for row in range(0, 40):
            self._grid.setRowMinimumHeight(row, ROW_PX if row < 40 else 0)
        self._cells = {c["tile_id"]: c for c in layout}

    def showEvent(self, event: Any) -> None:  # noqa: N802
        self.timer.start()
        super().showEvent(event)

    def hideEvent(self, event: Any) -> None:  # noqa: N802
        self.timer.stop()
        super().hideEvent(event)

    def refresh(self, force: bool = True) -> None:
        """Recompute the tiles; without ``force`` only when the audit chain moved (one cheap read)."""
        if not self.tiles:
            return
        try:
            signal = self.backend.call("backlot.dashboard.changed", {} if self._seq is None or force else {"since_seq": self._seq})
        except BackendError as exc:
            self.failed.emit(exc.message())
            return
        if not force and not signal["changed"]:
            return
        self._seq = int(signal["seq"])
        for tile_id, tile in self.tiles.items():
            params: dict[str, Any] = {"tile_id": tile_id}
            if self.production_id:
                params["production_id"] = self.production_id
            cell_params = getattr(self, "_cells", {}).get(tile_id, {}).get("params") or {}
            if cell_params:
                params["params"] = cell_params
            try:
                tile.show_result(self.backend.call("backlot.dashboard.tile", params))
            except BackendError as exc:
                tile.show_error(exc.code)
