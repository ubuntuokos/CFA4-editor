"""Spatial Analysis (CFA4-SPATIAL-MOTION-INTELLIGENCE-001, SMI-5 and SMI-7): what tracked objects
do on the picture of the active sequence, at its zones and lines and to each other.

*Objects* lists the project's tracked objects by class and switches their boxes on the Program
monitor. *Motion and Events* keeps the zones (drawn on the monitor, renamed by a double click),
runs ``spatial.analyze`` and lists the events or the stretches of motion. *Relations* lists how two
objects lie and move to each other, and which two may be one object that was hidden for a while. A
click goes to the row's time. Results come from the engine and are only filtered here, never
deleted; the project changes only by a button (``spatial.apply``, undoable). Nothing of this is in
the rendered picture.

Automation ids: ``spatial.tab.objects|events|relations``, ``spatial.objects``, ``spatial.showBoxes``,
``spatial.showLabels``, ``spatial.showZones``, ``spatial.showTrajectories``, ``spatial.zones``, ``spatial.drawZone``,
``spatial.drawLine``, ``spatial.removeZone``, ``spatial.anchor``, ``spatial.minDwell``,
``spatial.analyze``, ``spatial.list``, ``spatial.filterKind``, ``spatial.filterZone``,
``spatial.events``, ``spatial.addMarkers``, ``spatial.status``, ``spatial.relations``,
``spatial.addRelationMarkers``, ``spatial.joins``, ``spatial.join``, ``spatial.relationStatus``.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import QSignalBlocker, Qt, Signal
from PySide6.QtGui import QHideEvent, QShowEvent
from PySide6.QtWidgets import (
    QAbstractItemView,
    QCheckBox,
    QComboBox,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QStackedWidget,
    QTreeWidget,
    QTreeWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..design import scale
from ..engine import EngineClient
from ..i18n import N_, fmt, tr
from ..timecode import drop_frame, format_timecode, frame_ticks
from .tab_ids import IdTabBar
from ..interaction.spin import CalcDoubleSpinBox

TICKS_PER_SECOND = 254_016_000_000
# the lists of `spatial.results`: (`kind`, shown name)
KINDS = {
    "events": (
        ("zoneEnter", N_("Enters")), ("zoneExit", N_("Leaves")), ("zoneDwell", N_("Stays")), ("lineCross", N_("Crosses")),
        ("appear", N_("Appears")), ("disappear", N_("Disappears")), ("stop", N_("Stops")), ("approach", N_("Gets closer to")),
    ),
    "motion": (
        ("still", N_("Stands still")), ("steady", N_("Moves steadily")), ("accelerating", N_("Speeds up")),
        ("decelerating", N_("Slows down")), ("turning", N_("Turns")),
    ),
    "relations": (
        ("leftOf", N_("Left of")), ("rightOf", N_("Right of")), ("overlaps", N_("Overlaps")),
        ("approaching", N_("Gets closer to")), ("receding", N_("Moves away from")),
    ),
}
# rows about a moment: they show no end
MOMENTS = ("zoneEnter", "zoneExit", "lineCross", "appear", "disappear", "stop")
ARROWS = {"leftToRight": " →", "rightToLeft": " ←"}
ID = Qt.ItemDataRole.UserRole
ROW = Qt.ItemDataRole.UserRole + 1


def _dicts(v: Any) -> list[dict[str, Any]]:
    return [x for x in v if isinstance(x, dict)] if isinstance(v, list) else []


def _kind_name(kind: Any) -> str:
    return next((tr(name) for kinds in KINDS.values() for key, name in kinds if key == kind), str(kind or ""))


class SpatialAnalysisPanel(QWidget):
    command = Signal(str, dict)  # an engine command to run
    draw_armed = Signal(str)  # the Program monitor should take an "area" or a "line"; "" stops it

    def __init__(self, engine: EngineClient, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.SpatialAnalysis")
        self.engine = engine
        self.sequence: dict[str, Any] | None = None
        self.objects: list[dict[str, Any]] = []
        self.zones: list[dict[str, Any]] = []
        self.results: dict[str, Any] = {}  # of the list shown on the events page
        self.relations: dict[str, Any] = {}
        self.joins: dict[str, Any] = {}
        self.overlay: dict[str, Any] = {}
        self.tabs = IdTabBar(["spatial.tab.objects", "spatial.tab.events", "spatial.tab.relations"], self)
        self.tabs.setObjectName("spatial.tabs")
        self.tabs.addTab(tr("Objects"))
        self.tabs.addTab(tr("Motion and Events"))
        self.tabs.addTab(tr("Relations"))
        self.pages = QStackedWidget(self)
        self.pages.addWidget(self._objects_page())
        self.pages.addWidget(self._events_page())
        self.pages.addWidget(self._relations_page())
        self.tabs.currentChanged.connect(self.pages.setCurrentIndex)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(scale.px(6), scale.px(6), scale.px(6), scale.px(6))
        layout.addWidget(self.tabs)
        layout.addWidget(self.pages, 1)
        self._show_all()

    # ----- building -----
    def _check(self, text: str, name: str, key: str) -> QCheckBox:
        box = QCheckBox(text, self)
        box.setObjectName(name)
        box.clicked.connect(lambda on: self.command.emit("spatial.overlay.set", {key: bool(on)}))
        return box

    def _tree(self, name: str, columns: int) -> QTreeWidget:
        tree = QTreeWidget(self)
        tree.setObjectName(name)
        tree.setColumnCount(columns)
        tree.setHeaderHidden(True)
        tree.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        return tree

    def _note(self, name: str) -> QLabel:
        label = QLabel(self)
        label.setObjectName(name)
        label.setWordWrap(True)
        label.setTextFormat(Qt.TextFormat.PlainText)
        return label

    def _rows_tree(self, name: str, columns: int, button: QPushButton) -> QTreeWidget:
        """A list of results: a click goes to the row, the button acts on the selected ones."""
        tree = self._tree(name, columns)
        tree.setRootIsDecorated(False)
        tree.setSelectionMode(QAbstractItemView.SelectionMode.ExtendedSelection)
        tree.itemClicked.connect(self._go)
        tree.itemActivated.connect(self._go)
        tree.itemSelectionChanged.connect(lambda: button.setEnabled(bool(tree.selectedItems())))
        button.setEnabled(False)
        return tree

    def _button(self, text: str, name: str) -> QPushButton:
        button = QPushButton(text, self)
        button.setObjectName(name)
        return button

    def _objects_page(self) -> QWidget:
        page = QWidget(self)
        self.show_boxes = self._check(tr("Object Boxes"), "spatial.showBoxes", "objects")
        self.show_labels = self._check(tr("Labels"), "spatial.showLabels", "labels")
        self.no_objects = self._note("spatial.noObjects")
        self.no_objects.setText(tr("There are no tracked objects in this project."))
        self.object_tree = self._tree("spatial.objects", 1)
        self.object_tree.itemChanged.connect(lambda *_: self._classes_changed())
        row = QHBoxLayout()
        row.addWidget(self.show_boxes)
        row.addWidget(self.show_labels)
        row.addStretch(1)
        layout = QVBoxLayout(page)
        layout.setContentsMargins(0, 0, 0, 0)
        layout.addLayout(row)
        layout.addWidget(self.no_objects)
        layout.addWidget(self.object_tree, 1)
        return page

    def _events_page(self) -> QWidget:
        page = QWidget(self)
        self.show_zones = self._check(tr("Zones"), "spatial.showZones", "zones")
        self.show_trajectories = self._check(tr("Trajectories"), "spatial.showTrajectories", "trajectories")
        self.draw_zone = QPushButton(tr("Draw Zone"), self)
        self.draw_zone.setObjectName("spatial.drawZone")
        self.draw_zone.setToolTip(tr("Click the corners on the Program monitor. Enter closes the zone, Esc cancels."))
        self.draw_line = QPushButton(tr("Draw Line"), self)
        self.draw_line.setObjectName("spatial.drawLine")
        self.draw_line.setToolTip(tr("Click the two ends on the Program monitor. Esc cancels."))
        for button, shape, other in ((self.draw_zone, "area", self.draw_line), (self.draw_line, "line", self.draw_zone)):
            button.setCheckable(True)
            button.clicked.connect(lambda on, s=shape, o=other: self._arm(s if on else "", o))
        self.remove_button = QPushButton(tr("Remove"), self)
        self.remove_button.setObjectName("spatial.removeZone")
        self.remove_button.clicked.connect(self._remove_zone)
        self.zone_tree = self._tree("spatial.zones", 2)
        self.zone_tree.setRootIsDecorated(False)
        self.zone_tree.itemSelectionChanged.connect(self._enable)
        self.zone_tree.itemDoubleClicked.connect(lambda item, _c: self.zone_tree.editItem(item, 0))
        self.zone_tree.itemChanged.connect(self._zone_renamed)
        self.anchor = QComboBox(self)
        self.anchor.setObjectName("spatial.anchor")
        self.anchor.addItem(tr("Bottom Center"), "bottom")
        self.anchor.addItem(tr("Center"), "center")
        self.min_dwell = CalcDoubleSpinBox(self)
        self.min_dwell.setObjectName("spatial.minDwell")
        self.min_dwell.setRange(0.0, 3600.0)
        self.min_dwell.setSingleStep(0.5)
        self.min_dwell.setValue(1.0)
        self.min_dwell.setSuffix(" s")
        self.min_dwell.setToolTip(tr("Shortest stay that is listed"))
        self.analyze_button = QPushButton(tr("Analyze"), self)
        self.analyze_button.setObjectName("spatial.analyze")
        self.analyze_button.clicked.connect(self.analyze)
        self.list_choice = QComboBox(self)
        self.list_choice.setObjectName("spatial.list")
        self.list_choice.addItem(tr("Events"), "events")
        self.list_choice.addItem(tr("Motion"), "motion")
        self.filter_kind = QComboBox(self)
        self.filter_kind.setObjectName("spatial.filterKind")
        self._fill_kinds()
        self.list_choice.currentIndexChanged.connect(lambda _i: self._list_changed())
        self.filter_zone = QComboBox(self)
        self.filter_zone.setObjectName("spatial.filterZone")
        for combo in (self.filter_kind, self.filter_zone):
            combo.currentIndexChanged.connect(lambda _i: self._get_results())
        self.status = self._note("spatial.status")
        self.add_markers = self._button(tr("Add Markers"), "spatial.addMarkers")
        self.event_tree = self._rows_tree("spatial.events", 4, self.add_markers)
        self.add_markers.clicked.connect(lambda: self._apply(self.event_tree, self.results))

        layout = QVBoxLayout(page)
        layout.setContentsMargins(0, 0, 0, 0)
        rows: tuple[tuple[QWidget, ...], ...] = (
            (self.show_zones, self.show_trajectories),
            (self.draw_zone, self.draw_line, self.remove_button),
            (self.anchor, self.min_dwell, self.analyze_button),
            (self.list_choice, self.filter_kind, self.filter_zone, self.add_markers),
        )
        built = []
        for widgets in rows:
            row = QHBoxLayout()
            for w in widgets:
                row.addWidget(w)
            row.addStretch(1)
            built.append(row)
        layout.addLayout(built[0])
        layout.addLayout(built[1])
        layout.addWidget(self.zone_tree, 1)
        layout.addLayout(built[2])
        layout.addLayout(built[3])
        layout.addWidget(self.status)
        layout.addWidget(self.event_tree, 2)
        return page

    def _relations_page(self) -> QWidget:
        page = QWidget(self)
        self.relation_status = self._note("spatial.relationStatus")
        self.add_relation_markers = self._button(tr("Add Markers"), "spatial.addRelationMarkers")
        self.relation_tree = self._rows_tree("spatial.relations", 4, self.add_relation_markers)
        self.add_relation_markers.clicked.connect(lambda: self._apply(self.relation_tree, self.relations))
        self.join_note = self._note("spatial.joinNote")
        self.join_note.setText(tr("These may be the same object, hidden for a while:"))
        self.join_button = self._button(tr("Join Objects"), "spatial.join")
        self.join_tree = self._rows_tree("spatial.joins", 4, self.join_button)
        self.join_button.clicked.connect(lambda: self._apply(self.join_tree, self.joins))
        layout = QVBoxLayout(page)
        layout.setContentsMargins(0, 0, 0, 0)
        layout.addWidget(self.relation_status)
        layout.addWidget(self.relation_tree, 2)
        layout.addWidget(self.add_relation_markers, 0, Qt.AlignmentFlag.AlignLeft)
        layout.addWidget(self.join_note)
        layout.addWidget(self.join_tree, 1)
        layout.addWidget(self.join_button, 0, Qt.AlignmentFlag.AlignLeft)
        return page

    def _fill_kinds(self) -> None:
        with QSignalBlocker(self.filter_kind):
            self.filter_kind.clear()
            self.filter_kind.addItem(tr("All"), None)
            for key, name in KINDS[self.list_choice.currentData()]:
                self.filter_kind.addItem(tr(name), key)

    def _list_changed(self) -> None:
        self._fill_kinds()
        self.filter_zone.setEnabled(self.list_choice.currentData() == "events")
        self._get_results()

    # ----- the engine -----
    def set_sequence(self, sequence: dict[str, Any] | None) -> None:
        """The active sequence, after every project change."""
        if (sequence or {}).get("id") != (self.sequence or {}).get("id"):
            self.stop_drawing()
        self.sequence = sequence
        if self.isVisible():
            self.refresh()
        self._enable()

    def showEvent(self, e: QShowEvent) -> None:
        super().showEvent(e)
        self.refresh()

    def hideEvent(self, e: QHideEvent) -> None:
        super().hideEvent(e)
        self.stop_drawing()

    def refresh(self) -> None:
        if not self.engine.running:
            return
        self.engine.execute("objects.list", {}, on_reply=self._got_objects)
        self.engine.execute("spatial.overlay.set", {}, on_reply=self._got_overlay)  # no parameters: only reads
        if self.sequence is None:  # the engine refuses the query
            self._got_zones({}, None)
        else:
            self.engine.execute("spatial.zone.list", {}, on_reply=self._got_zones)
        self._get_results()
        self.engine.execute("spatial.results", {"list": "relations"}, on_reply=self._got_relations)
        self.engine.execute("spatial.results", {"list": "joins"}, on_reply=self._got_joins)

    def _get_results(self) -> None:
        if not self.engine.running:
            return
        params: dict[str, Any] = {"list": self.list_choice.currentData()}
        if self.filter_kind.currentData() is not None:
            params["kinds"] = [self.filter_kind.currentData()]
        if self.filter_zone.isEnabled() and self.filter_zone.currentData() is not None:
            params["zones"] = [self.filter_zone.currentData()]
        self.engine.execute("spatial.results", params, on_reply=self._got_results)

    def _got_objects(self, result: Any, _b: bytes | None) -> None:
        self.objects = _dicts((result or {}).get("objects")) if isinstance(result, dict) else []
        self._show_objects()

    def _got_overlay(self, result: Any, _b: bytes | None) -> None:
        self.overlay = result if isinstance(result, dict) else {}
        for box, key in ((self.show_boxes, "objects"), (self.show_labels, "labels"), (self.show_zones, "zones"),
                         (self.show_trajectories, "trajectories")):
            box.setChecked(self.overlay.get(key) is True)
        self._show_objects()

    def _got_zones(self, result: Any, _b: bytes | None) -> None:
        self.zones = _dicts(result.get("zones")) if isinstance(result, dict) else []
        self._show_zones()

    def _ours(self, result: Any) -> dict[str, Any]:
        """The results of another sequence stay in the engine but are not shown here."""
        if not isinstance(result, dict) or self.sequence is None or result.get("sequence") != self.sequence.get("id"):
            return {}
        return result

    def _got_results(self, result: Any, _b: bytes | None) -> None:
        self.results = self._ours(result)
        self._show_events()
        self._show_zones()

    def _got_relations(self, result: Any, _b: bytes | None) -> None:
        self.relations = self._ours(result)
        self._show_relations()

    def _got_joins(self, result: Any, _b: bytes | None) -> None:
        self.joins = self._ours(result)
        self._show_relations()

    # ----- showing -----
    def _show_all(self) -> None:
        self._show_objects()
        self._show_zones()
        self._show_events()
        self._show_relations()

    def _show_objects(self) -> None:
        hidden = self.overlay.get("hiddenClasses")
        hidden = hidden if isinstance(hidden, list) else []
        by_class: dict[str, list[dict[str, Any]]] = {}
        for o in self.objects:
            by_class.setdefault(str(o.get("class") or ""), []).append(o)
        with QSignalBlocker(self.object_tree):
            self.object_tree.clear()
            for name in sorted(by_class):
                top = QTreeWidgetItem([name or tr("No class")])
                top.setData(0, ID, name)
                top.setFlags(top.flags() | Qt.ItemFlag.ItemIsUserCheckable)
                top.setCheckState(0, Qt.CheckState.Unchecked if name in hidden else Qt.CheckState.Checked)
                for o in by_class[name]:
                    top.addChild(QTreeWidgetItem([str(o.get("label") or "")]))
                self.object_tree.addTopLevelItem(top)
            self.object_tree.expandAll()
        self.no_objects.setVisible(not self.objects)

    def _zone_counts(self, zone: Any) -> str:
        c = next((c for c in _dicts(self.results.get("counts")) if c.get("zone") == zone.get("id")), None)
        if c is None:
            return ""
        if "line" in zone:
            return f"{tr('Crosses')}: → {c.get('leftToRight', 0)} · ← {c.get('rightToLeft', 0)}"
        stay = int(c.get("dwell") or 0) / TICKS_PER_SECOND
        return f"{tr('Enters')}: {c.get('entered', 0)} · {tr('Leaves')}: {c.get('left', 0)} · {tr('Stays')}: {stay:.1f} s"

    def _show_zones(self) -> None:
        selected = self.selected_zone()
        with QSignalBlocker(self.zone_tree):
            self.zone_tree.clear()
            for z in self.zones:
                item = QTreeWidgetItem([str(z.get("name") or ""), self._zone_counts(z)])
                item.setData(0, ID, z.get("id"))
                item.setFlags(item.flags() | Qt.ItemFlag.ItemIsEditable)
                self.zone_tree.addTopLevelItem(item)
                item.setSelected(z.get("id") == selected)
            self.zone_tree.resizeColumnToContents(0)
        wanted = [(tr("All"), None), *((str(z.get("name") or ""), z.get("id")) for z in self.zones)]
        if wanted != [(self.filter_zone.itemText(i), self.filter_zone.itemData(i)) for i in range(self.filter_zone.count())]:
            keep = self.filter_zone.currentData()
            with QSignalBlocker(self.filter_zone):
                self.filter_zone.clear()
                for name, zone in wanted:
                    self.filter_zone.addItem(name, zone)
                self.filter_zone.setCurrentIndex(max(0, self.filter_zone.findData(keep)))
            if self.filter_zone.currentData() != keep:  # the zone it showed is gone
                self._get_results()
        self._enable()

    def _fill_rows(self, tree: QTreeWidget, results: dict[str, Any]) -> int:
        """Shows a result list: when, who, what, and the zone or the other object."""
        rows = _dicts(results.get(str(results.get("list"))))
        labels = {o.get("id"): str(o.get("label") or "") for o in self.objects}
        # the names the analysis was made with, so a removed zone still has one
        zones = {c.get("zone"): str(c.get("name") or "") for c in _dicts(results.get("counts"))}
        settings = (self.sequence or {}).get("settings")
        frame, drop = frame_ticks(settings), drop_frame(settings)
        tree.clear()
        for e in rows:
            start, length = int(e.get("start") or 0), int(e.get("duration") or 0)
            when = format_timecode(start, frame, drop)
            if e.get("kind") not in MOMENTS:
                when += f" – {format_timecode(start + length, frame, drop)}"
            if e.get("kind") == "join":
                what = f"{float(e.get('score') or 0):.0%}"
            else:
                what = _kind_name(e.get("kind")) + ARROWS.get(str(e.get("direction") or ""), "")
            whom = zones.get(e.get("zone"), "") or labels.get(e.get("otherObject"), "")
            item = QTreeWidgetItem([when, labels.get(e.get("object"), ""), what, whom])
            item.setData(0, ID, start)
            item.setData(0, ROW, e.get("id"))
            tree.addTopLevelItem(item)
        for column in range(3):
            tree.resizeColumnToContents(column)
        return len(rows)

    def _show_events(self) -> None:
        shown = self._fill_rows(self.event_tree, self.results)
        lines = self._status_lines(self.results, shown)
        if self.results.get("list") == "motion" and shown and self.results.get("cameraCompensated") is not True:
            lines.append(tr("Motion on the picture: the movement of the camera is included."))
        self.status.setText("\n".join(lines))
        self.add_markers.setEnabled(False)

    def _show_relations(self) -> None:
        shown = self._fill_rows(self.relation_tree, self.relations)
        lines = self._status_lines(self.relations, shown)
        if self.relations.get("tooManyToCompare") is True:
            lines.append(tr("Too many objects to compare with each other. Analyze fewer at once."))
        self.relation_status.setText("\n".join(lines))
        self.add_relation_markers.setEnabled(False)
        joins = self._fill_rows(self.join_tree, self.joins)
        self.join_button.setEnabled(False)
        for w in (self.join_note, self.join_tree, self.join_button):
            w.setVisible(joins > 0)

    def _status_lines(self, r: dict[str, Any], shown: int) -> list[str]:
        if not r:
            return [tr("Analyze the tracked objects to see results here.")]
        lines = []
        if r.get("stale") is True:
            lines.append(tr("The sequence changed since this analysis. Analyze again."))
        if not r.get("total"):
            lines.append(tr("Nothing was found."))
        else:
            lines.append(fmt("{shown} of {total} results", shown=shown, total=r.get("total")))
        return lines

    # ----- actions -----
    def selected_zone(self) -> int | None:
        items = self.zone_tree.selectedItems()
        value = items[0].data(0, ID) if items else None
        return value if isinstance(value, int) else None

    def _enable(self) -> None:
        has = self.sequence is not None
        for w in (self.draw_zone, self.draw_line):
            w.setEnabled(has)
        self.analyze_button.setEnabled(has and bool(self.objects))
        self.remove_button.setEnabled(self.selected_zone() is not None)

    def _classes_changed(self) -> None:
        tops = [self.object_tree.topLevelItem(i) for i in range(self.object_tree.topLevelItemCount())]
        listed = {str(t.data(0, ID)): t.checkState(0) == Qt.CheckState.Checked for t in tops if t is not None}
        before = self.overlay.get("hiddenClasses")
        # a class hidden earlier that no object has now stays hidden
        hidden = [c for c in before if c not in listed] if isinstance(before, list) else []
        hidden += [c for c, on in listed.items() if not on]
        self.command.emit("spatial.overlay.set", {"hiddenClasses": sorted(hidden)})

    def _zone_renamed(self, item: QTreeWidgetItem, _column: int) -> None:
        name = item.text(0).strip()
        old = next((z for z in self.zones if z.get("id") == item.data(0, ID)), None)
        if old is None or name == old.get("name"):
            return
        if name:
            self.command.emit("spatial.zone.set", {"id": old.get("id"), "name": name})
        else:
            self._show_zones()

    def _remove_zone(self) -> None:
        zone = self.selected_zone()
        if zone is not None:
            self.command.emit("spatial.zone.remove", {"id": zone})

    def _arm(self, shape: str, other: QPushButton) -> None:
        other.setChecked(False)
        self.draw_armed.emit(shape)

    def stop_drawing(self) -> None:
        """Drawing ended, or has to: the buttons come up and the monitor lets go."""
        if self.draw_zone.isChecked() or self.draw_line.isChecked():
            self.draw_zone.setChecked(False)
            self.draw_line.setChecked(False)
            self.draw_armed.emit("")

    def zone_drawn(self, shape: dict[str, Any]) -> None:
        """The monitor finished a shape: ``{"area": …}`` or ``{"line": …}`` in frame pixels."""
        self.stop_drawing()
        if self.overlay.get("zones") is not True:
            self.command.emit("spatial.overlay.set", {"zones": True})
        self.command.emit("spatial.zone.set", shape)

    def analyze(self) -> None:
        self.command.emit("spatial.analyze", {
            "anchor": self.anchor.currentData(),
            "minDwell": round(self.min_dwell.value() * TICKS_PER_SECOND),
        })

    def _apply(self, tree: QTreeWidget, results: dict[str, Any]) -> None:
        """The selected rows become markers, or one object (the joins)."""
        ids = [i.data(0, ROW) for i in tree.selectedItems()]
        if ids:
            self.command.emit("spatial.apply", {"run": results.get("run"), "list": results.get("list"), "ids": ids})

    def _go(self, item: QTreeWidgetItem) -> None:
        self.command.emit("playhead.set", {"time": int(item.data(0, ID) or 0)})
