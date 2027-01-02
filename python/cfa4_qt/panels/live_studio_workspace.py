"""The Live Studio workspace (CFA4-LIVE-STUDIO-001 S1c, plan D5): scenes, sources and the program
picture of the live studio, in one window.

Everything shown here is the engine's: the scenes and their sources live in the project and are
read with ``live.studio.scenes``; every change is one engine command (``live.studio.scene.*``,
``live.studio.source.*``), so undo/redo, the control channel and agents see the same edits. The
picture is the S0 preview (``panels/live_studio.py``): the program frames of ``cfa4-studio-host``.
Selecting a scene puts it on the program (studio mode with a separate preview comes in S4).

Layout (D5): the program picture in the middle, the source's properties beside it, the scene list,
the source list of the current scene and the mixer of its sound sources (S3) below.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import QSignalBlocker, Qt, QTimer
from PySide6.QtGui import QColor
from PySide6.QtWidgets import (
    QCheckBox,
    QComboBox,
    QDoubleSpinBox,
    QFileDialog,
    QFormLayout,
    QGroupBox,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QMenu,
    QProgressBar,
    QPushButton,
    QSpinBox,
    QSplitter,
    QVBoxLayout,
    QWidget,
)

from ..engine import EngineClient
from ..interaction.color import get_color
from ..i18n import tr
from .camera_controls import controls_dialog
from .live_studio import LiveStudioPreview
from .live_studio_mixer import StudioMixer
from ..design import content_panels as CP
from ..interaction.spin import CalcDoubleSpinBox, CalcSpinBox

IMAGE_FILTER = "Pictures (*.png *.jpg *.jpeg *.webp *.tif *.tiff *.bmp *.gif *.exr *.dpx *.tga);;All files (*)"
SDP_FILTER = "SDP (*.sdp *.txt);;All files (*)"
MAX_SDP_FILE_BYTES = 16 * 1024  # the engine's limit for the SDP text
VIDEO_FILTER = "Video (*.mp4 *.mov *.mkv *.webm *.avi *.mxf *.mpg *.mpeg *.ts *.m2ts);;All files (*)"
SOURCE_TYPES = ("color", "image", "text", "media", "liveGraphics", "camera", "screen", "st2110", "audioInput", "audioOutput")
FILE_TYPES = ("image", "media", "st2110")  # sources that need a file before they can be added
CAPTURE_TYPES = ("camera", "screen", "st2110", "audioInput", "audioOutput")  # the host captures them (S2): they have a status
DEVICE_TYPES = ("camera", "audioInput", "audioOutput")  # sources that pick a device from `live.studio.device.list`
SOUND_TYPES = ("audioInput", "audioOutput")  # no picture: a level instead
STATUS_POLL_MS = 1000
LEVEL_POLL_MS = 100  # the mixer's meters (the host reports a level every 50 ms)
LEVEL_FLOOR_DB = -60.0  # the level bar is empty at and below this
REFRESH_DEBOUNCE_MS = 40
SCENE_ROLE = Qt.ItemDataRole.UserRole


def source_type_label(kind: str) -> str:
    """The user-facing name of a source type (``liveGraphics`` → "Live Graphics")."""
    return {
        "color": tr("Color"),
        "image": tr("Image"),
        "text": tr("Text"),
        "media": tr("Media File"),
        "liveGraphics": tr("Live Graphics"),
        "camera": tr("Camera"),
        "screen": tr("Screen"),
        "st2110": "ST 2110",  # a standard's name, the same in every language
        "audioInput": tr("Audio Input"),
        "audioOutput": tr("Audio Output"),
    }.get(kind, kind)


def state_label(state: str) -> str:
    """The user-facing name of a capture source's state (``live.studio.source.status``)."""
    return {
        "ok": tr("OK"),
        "waiting": tr("Waiting"),
        "lost": tr("Missing"),
        "error": tr("Error"),
        "idle": tr("Idle"),
    }.get(state, state)


def default_device_label(kind: str) -> str:
    """The entry for "no device named": a camera has to be chosen, a sound source follows the system."""
    return tr("None") if kind == "camera" else tr("System default")


def level_percent(peak_db: Any) -> int:
    """A sound source's peak level (dBFS, 0 is full scale) as 0-100 for the level bar; anything that
    is not a finite number gives 0 (silence)."""
    if isinstance(peak_db, bool) or not isinstance(peak_db, (int, float)) or peak_db != peak_db:
        return 0
    return int(round(100.0 * (min(0.0, max(LEVEL_FLOOR_DB, float(peak_db))) - LEVEL_FLOOR_DB) / -LEVEL_FLOOR_DB))


def devices_of(result: Any) -> list[tuple[str, str]]:
    """The ``(id, name)`` pairs of a ``live.studio.device.list`` reply; a malformed reply gives none."""
    if not isinstance(result, dict) or not isinstance(result.get("devices"), list):
        return []
    found: list[tuple[str, str]] = []
    for d in result["devices"]:
        if isinstance(d, dict) and isinstance(d.get("id"), str) and d["id"]:
            found.append((d["id"], str(d.get("name") or d["id"])))
    return found


def as_dict(value: Any) -> dict[str, Any]:
    return value if isinstance(value, dict) else {}


def color_of(value: Any) -> QColor:
    """A source's ``[r, g, b, a]`` as a QColor (a bad value gives opaque white)."""
    if isinstance(value, list) and len(value) == 4 and all(isinstance(v, int) and 0 <= v <= 255 for v in value):
        return QColor(value[0], value[1], value[2], value[3])
    return QColor(*CP.WHITE_RGBA)


def color_hex(color: QColor) -> str:
    """``#RRGGBBAA`` as the engine's colour parameter."""
    return f"#{color.red():02x}{color.green():02x}{color.blue():02x}{color.alpha():02x}"


def scenes_of(result: Any) -> tuple[list[dict[str, Any]], int | None]:
    """The scene list and the current scene id of a ``live.studio.scenes`` reply; a malformed reply
    gives no scenes (it is never shown half)."""
    if not isinstance(result, dict) or not isinstance(result.get("scenes"), list):
        return [], None
    scenes = [s for s in result["scenes"] if isinstance(s, dict) and isinstance(s.get("id"), int)]
    current = result.get("current")
    return scenes, current if isinstance(current, int) and not isinstance(current, bool) else None


def sources_of(scene: dict[str, Any] | None) -> list[dict[str, Any]]:
    """A scene's sources, top of the stack first (the engine lists the bottom first)."""
    if not scene or not isinstance(scene.get("sources"), list):
        return []
    return [s for s in reversed(scene["sources"]) if isinstance(s, dict) and isinstance(s.get("id"), int)]


class StudioWorkspace(QWidget):
    """Scenes, sources, properties and the program picture of the live studio."""

    def __init__(self, engine: EngineClient, parent: QWidget | None = None, auto_start: bool = True) -> None:
        super().__init__(parent)
        self.engine = engine
        self.auto_start = auto_start
        self.setObjectName("live_studio.workspace")
        self.setWindowTitle(tr("Live Studio"))
        self.scenes: list[dict[str, Any]] = []
        self.current_scene: int | None = None
        self.selected_source: int | None = None
        self._shown_source: tuple[int, str] | None = None  # (id, type) the property form was built for
        self._updating = False
        self._refresh_due = False
        self.error = ""
        self.states: dict[int, dict[str, Any]] = {}  # source id -> its last `live.studio.source.status` reply
        self.devices: dict[str, list[tuple[str, str]]] = {}  # device kind -> what the host offered last

        self.preview = LiveStudioPreview(engine, self)
        self.preview.setObjectName("live_studio.preview")

        # ----- scenes -----
        self.scene_list = QListWidget(self)
        self.scene_list.setObjectName("live_studio.scenes")
        self.scene_list.currentItemChanged.connect(self._scene_chosen)
        self.scene_list.itemChanged.connect(self._scene_edited)
        self.scene_add = self._button("live_studio.scene.add", tr("Add"), self.add_scene)
        self.scene_remove = self._button("live_studio.scene.remove", tr("Remove"), self.remove_scene)
        self.scene_up = self._button("live_studio.scene.up", tr("Up"), lambda: self.move_scene(-1))
        self.scene_down = self._button("live_studio.scene.down", tr("Down"), lambda: self.move_scene(1))
        scenes_box = self._group(
            tr("Scenes"), self.scene_list, [self.scene_add, self.scene_remove, self.scene_up, self.scene_down]
        )

        # ----- sources -----
        self.source_list = QListWidget(self)
        self.source_list.setObjectName("live_studio.sources")
        self.source_list.currentItemChanged.connect(self._source_chosen)
        self.source_list.itemChanged.connect(self._source_edited)
        self.source_add = QPushButton(tr("Add"), self)
        self.source_add.setObjectName("live_studio.source.add")
        add_menu = QMenu(self.source_add)
        add_menu.setObjectName("live_studio.source.add.menu")
        for kind in SOURCE_TYPES:
            action = add_menu.addAction(source_type_label(kind) + ("…" if kind in FILE_TYPES else ""))
            action.setObjectName(f"live_studio.source.add.{kind}")
            action.triggered.connect(lambda _c=False, k=kind: self.add_source_dialog(k))
        self.source_add.setMenu(add_menu)
        self.source_remove = self._button("live_studio.source.remove", tr("Remove"), self.remove_source)
        self.source_up = self._button("live_studio.source.up", tr("Up"), lambda: self.move_source(1))
        self.source_down = self._button("live_studio.source.down", tr("Down"), lambda: self.move_source(-1))
        sources_box = self._group(
            tr("Sources"), self.source_list, [self.source_add, self.source_remove, self.source_up, self.source_down]
        )

        self.mixer = StudioMixer(self._mix_edited, self)
        self._level_asked: set[int] = set()  # sources whose level reply has not arrived yet

        # ----- properties -----
        self.props = QGroupBox(tr("Properties"), self)
        self.props.setObjectName("live_studio.props")
        self.props_layout = QFormLayout(self.props)
        self.name_edit = QLineEdit(self)
        self.name_edit.setObjectName("live_studio.prop.name")
        self.name_edit.editingFinished.connect(self._name_edited)
        self.visible_box = QCheckBox(tr("Visible"), self)
        self.visible_box.setObjectName("live_studio.prop.visible")
        self.visible_box.toggled.connect(lambda on: self._set_source({"visible": bool(on)}))
        self.kind_form = QWidget(self)
        self.kind_form.setObjectName("live_studio.prop.kind")
        self.kind_layout = QFormLayout(self.kind_form)
        self.kind_layout.setContentsMargins(0, 0, 0, 0)
        self.kind_widgets: dict[str, Any] = {}
        self.transform_widgets: dict[str, Any] = {}
        self.props_layout.addRow(tr("Name"), self.name_edit)
        self.props_layout.addRow(self.visible_box)
        self.props_layout.addRow(self.kind_form)
        self.camera_button = self._button("live_studio.prop.cameraControls", tr("Camera controls…"), self.open_camera_controls)
        self.camera_button.hide()
        self.props_layout.addRow(self.camera_button)
        self.status_label = QLabel("", self)
        self.status_label.setObjectName("live_studio.prop.status")
        self.status_label.setWordWrap(True)
        self.level_bar = QProgressBar(self)
        self.level_bar.setObjectName("live_studio.prop.level")
        self.level_bar.setRange(0, 100)
        self.level_bar.setTextVisible(False)
        self.status_row = QWidget(self)
        status_layout = QFormLayout(self.status_row)
        status_layout.setContentsMargins(0, 0, 0, 0)
        status_layout.addRow(tr("Status"), self.status_label)
        status_layout.addRow(tr("Level"), self.level_bar)
        self.status_layout = status_layout
        self.props_layout.addRow(self.status_row)
        self.status_row.hide()
        self._build_transform()
        self.hint = QLabel(tr("Add a scene, then a source to it."), self)
        self.hint.setObjectName("live_studio.hint")
        self.hint.setWordWrap(True)
        self.message = QLabel("", self)
        self.message.setObjectName("live_studio.message")
        self.message.setWordWrap(True)

        # ----- layout -----
        side = QWidget(self)
        side_layout = QVBoxLayout(side)
        side_layout.setContentsMargins(0, 0, 0, 0)
        side_layout.addWidget(self.hint)
        side_layout.addWidget(self.props, 1)
        top = QSplitter(Qt.Orientation.Horizontal, self)
        top.addWidget(self.preview)
        top.addWidget(side)
        top.setStretchFactor(0, 3)
        top.setStretchFactor(1, 1)
        bottom = QSplitter(Qt.Orientation.Horizontal, self)
        bottom.addWidget(scenes_box)
        bottom.addWidget(sources_box)
        bottom.addWidget(self.mixer)
        main = QSplitter(Qt.Orientation.Vertical, self)
        main.addWidget(top)
        main.addWidget(bottom)
        main.setStretchFactor(0, 3)
        main.setStretchFactor(1, 1)
        layout = QVBoxLayout(self)
        layout.addWidget(main, 1)
        layout.addWidget(self.message)

        self._timer = QTimer(self)
        self._timer.setSingleShot(True)
        self._timer.setInterval(REFRESH_DEBOUNCE_MS)
        self._timer.timeout.connect(self.refresh)
        self._status_timer = QTimer(self)
        self._status_timer.setInterval(STATUS_POLL_MS)
        self._status_timer.timeout.connect(self.poll_status)
        self._level_timer = QTimer(self)
        self._level_timer.setInterval(LEVEL_POLL_MS)
        self._level_timer.timeout.connect(self.poll_levels)
        engine.engine_event.connect(self._on_event)
        self._update_buttons()
        self._show_properties(None)

    # ----- construction helpers -----
    def _button(self, name: str, text: str, slot: Any) -> QPushButton:
        button = QPushButton(text, self)
        button.setObjectName(name)
        button.clicked.connect(lambda _c=False: slot())
        return button

    def _group(self, title: str, view: QListWidget, buttons: list[QPushButton]) -> QGroupBox:
        box = QGroupBox(title, self)
        column = QVBoxLayout(box)
        column.addWidget(view, 1)
        row = QHBoxLayout()
        for b in buttons:
            row.addWidget(b)
        row.addStretch(1)
        column.addLayout(row)
        return box

    def _spin(self, key: str, whole: bool = False, tip: str = "", prefix: str = "") -> Any:
        spin: Any = CalcSpinBox(self) if whole else CalcDoubleSpinBox(self)
        spin.setObjectName(f"live_studio.prop.{key}")
        if whole:
            spin.setRange(0, 65535)
        else:
            scaled = key.startswith("scale")
            spin.setRange(-1000.0 if scaled else -1e6, 1000.0 if scaled else 1e6)
            spin.setDecimals(3 if scaled else 1)
            spin.setSingleStep(0.1 if scaled else 1.0)
        if tip:
            spin.setToolTip(tip)
        if prefix:
            spin.setPrefix(prefix + " ")
        edited = "crop" if key.startswith("crop") else key
        spin.valueChanged.connect(lambda _v, k=edited: self._transform_edited(k))
        self.transform_widgets[key] = spin
        return spin

    def _pair(self, spins: list[Any]) -> QWidget:
        row = QWidget(self)
        layout = QHBoxLayout(row)
        layout.setContentsMargins(0, 0, 0, 0)
        for spin in spins:
            layout.addWidget(spin)
        return row

    def _build_transform(self) -> None:
        """Position, scale, rotation and crop (the source's transform). The letters in front of the
        boxes are axis names (X, Y) and the first letters of the sides (tooltips: the full words)."""
        self.props_layout.addRow(tr("Position"), self._pair([self._spin("x", prefix="X"), self._spin("y", prefix="Y")]))
        self.props_layout.addRow(
            tr("Scale"), self._pair([self._spin("scaleX", prefix="X"), self._spin("scaleY", prefix="Y")])
        )
        self.props_layout.addRow(tr("Rotation"), self._spin("rotation"))
        sides = (tr("Left"), tr("Top"), tr("Right"), tr("Bottom"))
        self.props_layout.addRow(
            tr("Crop"),
            self._pair([self._spin(f"crop{i}", True, side, side[:1]) for i, side in enumerate(sides)]),
        )

    # ----- engine -----
    def refresh(self) -> None:
        if not self.engine.running:
            return
        self.engine.execute("live.studio.scenes", {}, on_reply=lambda r, _b: self.apply(r), on_error=self._failed)

    def schedule_refresh(self) -> None:
        if not self._timer.isActive():
            self._timer.start()

    def _on_event(self, event: Any) -> None:
        if isinstance(event, dict) and event.get("event") == "projectChanged":
            self.schedule_refresh()

    def _failed(self, message: str) -> None:
        self.error = message
        self.message.setText(message)
        self.schedule_refresh()  # the lists show what the project really holds

    def run(self, command: str, params: dict[str, Any], on_done: Any = None) -> None:
        """One engine command, then the lists are read again (an error is shown, never raised)."""

        def done(result: Any, _b: bytes | None) -> None:
            self.error = ""
            self.message.setText("")
            if on_done is not None:
                on_done(result)
            self.schedule_refresh()

        if self.engine.running:
            self.engine.execute(command, params, on_reply=done, on_error=self._failed)

    # ----- showing the project -----
    def apply(self, result: Any) -> None:
        """Show a ``live.studio.scenes`` reply: the scene list, the current scene's sources, the
        selected source's properties."""
        scenes, current = scenes_of(result)
        self.scenes = scenes
        self.current_scene = current
        self._updating = True
        try:
            with QSignalBlocker(self.scene_list):
                self.scene_list.clear()
                for scene in scenes:
                    item = QListWidgetItem(str(scene.get("name", "")))
                    item.setData(SCENE_ROLE, scene["id"])
                    if scene["id"] == current:  # the scene on the program is bold
                        font = item.font()
                        font.setBold(True)
                        item.setFont(font)
                    item.setFlags(item.flags() | Qt.ItemFlag.ItemIsEditable)
                    self.scene_list.addItem(item)
                    if scene["id"] == current:
                        self.scene_list.setCurrentItem(item)
            sources = sources_of(self._scene(current))
            with QSignalBlocker(self.source_list):
                self.source_list.clear()
                for src in sources:
                    item = QListWidgetItem(str(src.get("name", "")))
                    item.setData(SCENE_ROLE, src["id"])
                    item.setFlags(item.flags() | Qt.ItemFlag.ItemIsUserCheckable | Qt.ItemFlag.ItemIsEditable)
                    item.setCheckState(Qt.CheckState.Checked if src.get("visible", True) else Qt.CheckState.Unchecked)
                    item.setToolTip(self._tooltip(src))
                    self.source_list.addItem(item)
                    if src["id"] == self.selected_source:
                        self.source_list.setCurrentItem(item)
            ids = [s["id"] for s in sources]
            self.mixer.show_sources([s for s in sources if s.get("type") in SOUND_TYPES])
            if self.selected_source not in ids:
                self.selected_source = None
            self._show_properties(next((s for s in sources if s["id"] == self.selected_source), None))
        finally:
            self._updating = False
        self.hint.setVisible(not scenes or not sources)
        self.hint.setText(tr("Add a scene, then a source to it."))
        self._update_buttons()

    def _tooltip(self, src: dict[str, Any]) -> str:
        """The type of a source, and for a capture source how it is doing."""
        text = source_type_label(str(src.get("type", "")))
        state = self.states.get(src["id"], {}).get("state")
        if src.get("type") in CAPTURE_TYPES and isinstance(state, str):
            text += f" – {state_label(state)}"
        return text

    def _scene(self, scene_id: int | None) -> dict[str, Any] | None:
        return next((s for s in self.scenes if s["id"] == scene_id), None)

    def _source(self, source_id: int | None) -> dict[str, Any] | None:
        return next((s for s in sources_of(self._scene(self.current_scene)) if s["id"] == source_id), None)

    def open_camera_controls(self) -> None:
        """The hardware controls of the chosen camera source (CFA4-PRO-CAMERA-SYSTEM-001 P3)."""
        source = self._source(self.selected_source) if self.selected_source is not None else None
        if source is not None and source.get("type") == "camera":
            controls_dialog(self, self.engine, str(source.get("device") or "")).show()

    def _update_buttons(self) -> None:
        scene_row = self.scene_list.currentRow()
        source_row = self.source_list.currentRow()
        have_scene = scene_row >= 0
        have_source = source_row >= 0
        self.scene_remove.setEnabled(have_scene)
        self.scene_up.setEnabled(have_scene and scene_row > 0)
        self.scene_down.setEnabled(have_scene and scene_row < self.scene_list.count() - 1)
        self.source_add.setEnabled(self.current_scene is not None)
        self.source_remove.setEnabled(have_source)
        self.source_up.setEnabled(have_source and source_row > 0)
        self.source_down.setEnabled(have_source and source_row < self.source_list.count() - 1)

    # ----- scenes -----
    def add_scene(self, name: str | None = None) -> None:
        self.run("live.studio.scene.add", {"name": name} if name else {})

    def remove_scene(self) -> None:
        item = self.scene_list.currentItem()
        if item is not None:
            self.run("live.studio.scene.remove", {"id": item.data(SCENE_ROLE)})

    def move_scene(self, step: int) -> None:
        row = self.scene_list.currentRow()
        item = self.scene_list.currentItem()
        if item is not None and 0 <= row + step < self.scene_list.count():
            self.run("live.studio.scene.move", {"id": item.data(SCENE_ROLE), "index": row + step})

    def _scene_chosen(self, item: QListWidgetItem | None, _previous: QListWidgetItem | None) -> None:
        self._update_buttons()
        if self._updating or item is None:
            return
        scene_id = item.data(SCENE_ROLE)
        if scene_id != self.current_scene:
            self.selected_source = None
            self.run("live.studio.scene.select", {"id": scene_id})

    def _scene_edited(self, item: QListWidgetItem) -> None:
        if self._updating:
            return
        scene = self._scene(item.data(SCENE_ROLE))
        name = item.text().strip()
        if scene is not None and name and name != scene.get("name"):
            self.run("live.studio.scene.rename", {"id": scene["id"], "name": name})
        else:
            self.schedule_refresh()

    # ----- sources -----
    def add_source_dialog(self, kind: str) -> None:
        """Add Source ▸ type: file types ask for the file first."""
        if kind in FILE_TYPES:
            title = source_type_label(kind)
            path, _ = QFileDialog.getOpenFileName(self, title, "", self._filter_of(kind))
            if not path:
                return
            if kind == "st2110":
                sdp = self.read_sdp(path)
                if sdp is not None:
                    self.add_source(kind, {"sdp": sdp})
                return
            self.add_source(kind, {"path": path})
        else:
            self.add_source(kind)

    @staticmethod
    def _filter_of(kind: str) -> str:
        return {"image": IMAGE_FILTER, "st2110": SDP_FILTER}.get(kind, VIDEO_FILTER)

    def read_sdp(self, path: str) -> str | None:
        """The text of an SDP file, or ``None`` (and a hint) when it cannot be read: the engine takes the
        text, not the path, so the stream stays in the project when the file goes."""
        try:
            with open(path, "rb") as f:
                raw = f.read(MAX_SDP_FILE_BYTES + 1)
            if len(raw) > MAX_SDP_FILE_BYTES:
                raise ValueError("too long")
            return raw.decode("utf-8")
        except (OSError, ValueError):
            self.hint.setVisible(True)
            self.hint.setText(tr("The file could not be read."))
            return None

    def add_source(self, kind: str, params: dict[str, Any] | None = None) -> None:
        def added(result: Any) -> None:
            src = result.get("source") if isinstance(result, dict) else None
            if isinstance(src, dict) and isinstance(src.get("id"), int):
                self.selected_source = src["id"]

        self.run("live.studio.source.add", {"type": kind, **(params or {})}, added)

    def remove_source(self) -> None:
        item = self.source_list.currentItem()
        if item is not None:
            self.selected_source = None
            self.run("live.studio.source.remove", {"id": item.data(SCENE_ROLE)})

    def move_source(self, step: int) -> None:
        """``step`` +1 raises the source in the stack (up in the list), -1 lowers it."""
        item = self.source_list.currentItem()
        src = self._source(item.data(SCENE_ROLE)) if item is not None else None
        scene = self._scene(self.current_scene)
        if src is None or scene is None:
            return
        bottom_first = [s["id"] for s in scene.get("sources", []) if isinstance(s, dict)]
        if src["id"] not in bottom_first:
            return
        target = bottom_first.index(src["id"]) + step
        if 0 <= target < len(bottom_first):
            self.run("live.studio.source.move", {"id": src["id"], "index": target})

    def _source_chosen(self, item: QListWidgetItem | None, _previous: QListWidgetItem | None) -> None:
        self._update_buttons()
        if self._updating:
            return
        self.selected_source = item.data(SCENE_ROLE) if item is not None else None
        self._show_properties(self._source(self.selected_source))

    def _source_edited(self, item: QListWidgetItem) -> None:
        if self._updating:
            return
        src = self._source(item.data(SCENE_ROLE))
        if src is None:
            return
        params: dict[str, Any] = {"id": src["id"]}
        visible = item.checkState() == Qt.CheckState.Checked
        if visible != src.get("visible", True):
            params["visible"] = visible
        name = item.text().strip()
        if name and name != src.get("name"):
            params["name"] = name
        if len(params) > 1:
            self.run("live.studio.source.set", params)
        else:
            self.schedule_refresh()

    # ----- properties -----
    def _set_source(self, fields: dict[str, Any], merge: str | None = None) -> None:
        """Change the selected source (``merge``: edits with this key share one undo step)."""
        if self._updating or self.selected_source is None:
            return
        params: dict[str, Any] = {"id": self.selected_source, **fields}
        if merge:
            params["merge"] = merge
        self.run("live.studio.source.set", params)

    def _name_edited(self) -> None:
        src = self._source(self.selected_source)
        name = self.name_edit.text().strip()
        if src is not None and name and name != src.get("name"):
            self._set_source({"name": name})

    def _transform_edited(self, key: str) -> None:
        if self._updating:
            return
        if key == "crop":
            crop = [int(self.transform_widgets[f"crop{i}"].value()) for i in range(4)]
            self._set_source({"transform": {"crop": crop}}, "transform.crop")
        else:
            self._set_source({"transform": {key: float(self.transform_widgets[key].value())}}, f"transform.{key}")

    def _clear_kind_form(self) -> None:
        while self.kind_layout.rowCount():
            self.kind_layout.removeRow(0)
        self.kind_widgets.clear()

    def _show_properties(self, src: dict[str, Any] | None) -> None:
        """Fill the property form with ``src`` (None: nothing selected, the form is disabled). The
        type-specific rows are rebuilt only when another source or type is chosen, so typing in a
        field is not interrupted by the refresh that follows each change."""
        self.props.setEnabled(src is not None)
        self.camera_button.setVisible(src is not None and src.get("type") == "camera")
        self.status_row.setVisible(src is not None and src.get("type") in CAPTURE_TYPES)
        if src is not None:
            self._show_status(src)
        was = self._updating
        self._updating = True
        try:
            if src is None:
                self._shown_source = None
                self._clear_kind_form()
                self.name_edit.clear()
                return
            kind = str(src.get("type", ""))
            if self._shown_source != (src["id"], kind):
                self._shown_source = (src["id"], kind)
                self._clear_kind_form()
                self._build_kind_form(kind)
                if kind in DEVICE_TYPES:
                    self.load_devices(kind)
            if not self.name_edit.hasFocus():
                self.name_edit.setText(str(src.get("name", "")))
            self.visible_box.setChecked(bool(src.get("visible", True)))
            self._load_kind(src)
            transform = as_dict(src.get("transform"))
            for key in ("x", "y", "scaleX", "scaleY", "rotation"):
                spin = self.transform_widgets[key]
                if not spin.hasFocus():
                    spin.setValue(float(transform.get(key, 1.0 if key.startswith("scale") else 0.0)))
            crop_value = transform.get("crop")
            crop: list[Any] = crop_value if isinstance(crop_value, list) else [0, 0, 0, 0]
            for i in range(4):
                spin = self.transform_widgets[f"crop{i}"]
                if not spin.hasFocus():
                    spin.setValue(int(crop[i]) if i < len(crop) and isinstance(crop[i], int) else 0)
        finally:
            self._updating = was

    def _build_kind_form(self, kind: str) -> None:
        """The rows of one source type: colour and size, file, text, … ."""
        layout = self.kind_layout
        if kind in ("color", "text"):
            button = QPushButton(self)
            button.setObjectName("live_studio.prop.color")
            button.clicked.connect(lambda _c=False: self.choose_color())
            self.kind_widgets["color"] = button
            layout.addRow(tr("Color"), button)
        if kind == "color":
            for key, label in (("width", tr("Width")), ("height", tr("Height"))):
                side = CalcSpinBox(self)
                side.setObjectName(f"live_studio.prop.{key}")
                side.setRange(1, 16384)
                side.valueChanged.connect(lambda _v, k=key: self._set_source({k: self.kind_widgets[k].value()}, k))
                self.kind_widgets[key] = side
                layout.addRow(label, side)
        if kind in ("image", "media"):
            row = QWidget(self)
            row_layout = QHBoxLayout(row)
            row_layout.setContentsMargins(0, 0, 0, 0)
            path = QLineEdit(row)
            path.setObjectName("live_studio.prop.path")
            path.editingFinished.connect(
                lambda: self._set_source({"path": path.text().strip()}) if path.text().strip() else None
            )
            browse = QPushButton(tr("Browse…"), row)
            browse.setObjectName("live_studio.prop.browse")
            browse.clicked.connect(lambda _c=False, k=kind: self._browse(k))
            row_layout.addWidget(path, 1)
            row_layout.addWidget(browse)
            self.kind_widgets["path"] = path
            layout.addRow(tr("File"), row)
        if kind == "st2110":
            load = QPushButton(tr("Browse…"), self)
            load.setObjectName("live_studio.prop.sdp")
            load.clicked.connect(lambda _c=False: self._browse("st2110"))
            offset = CalcSpinBox(self)
            offset.setObjectName("live_studio.prop.linkOffsetUs")
            offset.setRange(0, 1_000_000)
            offset.setSpecialValueText(tr("Automatic"))
            offset.valueChanged.connect(lambda v: self._set_source({"linkOffsetUs": int(v)}, "linkOffsetUs"))
            self.kind_widgets["linkOffsetUs"] = offset
            layout.addRow("SDP", load)
            layout.addRow(tr("Link offset (µs)"), offset)
        if kind == "media":
            loop = QCheckBox(tr("Loop"), self)
            loop.setObjectName("live_studio.prop.loop")
            loop.toggled.connect(lambda on: self._set_source({"loop": bool(on)}))
            self.kind_widgets["loop"] = loop
            layout.addRow(loop)
        if kind == "text":
            text = QLineEdit(self)
            text.setObjectName("live_studio.prop.text")
            text.editingFinished.connect(lambda: self._set_source({"text": text.text()}))
            size = CalcDoubleSpinBox(self)
            size.setObjectName("live_studio.prop.size")
            size.setRange(1.0, 4096.0)
            size.valueChanged.connect(lambda v: self._set_source({"size": float(v)}, "size"))
            self.kind_widgets["text"] = text
            self.kind_widgets["size"] = size
            layout.addRow(tr("Text"), text)
            layout.addRow(tr("Size"), size)
        if kind in DEVICE_TYPES:
            row = QWidget(self)
            row_layout = QHBoxLayout(row)
            row_layout.setContentsMargins(0, 0, 0, 0)
            combo = QComboBox(row)
            combo.setObjectName("live_studio.prop.device")
            combo.addItem(default_device_label(kind), "")
            combo.activated.connect(lambda _i: self._set_source({"device": str(combo.currentData() or "")}))
            refresh = QPushButton(tr("Refresh"), row)
            refresh.setObjectName("live_studio.prop.deviceRefresh")
            refresh.clicked.connect(lambda _c=False, k=kind: self.load_devices(k))
            row_layout.addWidget(combo, 1)
            row_layout.addWidget(refresh)
            self.kind_widgets["device"] = combo
            layout.addRow(tr("Device"), row)
        if kind == "camera":
            # 0 is the camera's own mode: the boxes say "Automatic" there
            for key, label, top in (("width", tr("Width"), 16384), ("height", tr("Height"), 16384), ("fps", tr("Frame rate"), 240)):
                box = CalcSpinBox(self)
                box.setObjectName(f"live_studio.prop.{key}")
                box.setRange(0, top)
                box.setSpecialValueText(tr("Automatic"))
                box.valueChanged.connect(lambda _v, k=key: self._set_source({k: self.kind_widgets[k].value()}, k))
                self.kind_widgets[key] = box
                layout.addRow(label, box)
        if kind == "screen":
            target = QComboBox(self)
            target.setObjectName("live_studio.prop.target")
            for value, label in (("either", tr("Any")), ("monitor", tr("Monitor")), ("window", tr("Window"))):
                target.addItem(label, value)
            target.activated.connect(lambda _i: self._set_source({"target": str(target.currentData())}))
            cursor = QCheckBox(tr("Cursor"), self)
            cursor.setObjectName("live_studio.prop.cursor")
            cursor.toggled.connect(lambda on: self._set_source({"cursor": bool(on)}))
            self.kind_widgets["target"] = target
            self.kind_widgets["cursor"] = cursor
            layout.addRow(tr("Source"), target)
            layout.addRow(cursor)

    def _load_kind(self, src: dict[str, Any]) -> None:
        kind_data = as_dict(src.get("kind"))
        for key, widget in self.kind_widgets.items():
            if widget.hasFocus():
                continue
            if key == "color" and isinstance(widget, QPushButton):
                color = color_of(kind_data.get("color"))
                widget.setText(color_hex(color).upper())
                widget.setStyleSheet(
                    f"background: {color.name()}; color: {'black' if color.lightness() > 128 else 'white'};"
                )
            elif isinstance(widget, QComboBox):
                self._select_combo(widget, str(kind_data.get(key, "")))
            elif isinstance(widget, QSpinBox):
                widget.setValue(int(kind_data.get(key, widget.minimum())))
            elif isinstance(widget, QDoubleSpinBox):
                widget.setValue(float(kind_data.get(key, widget.minimum())))
            elif isinstance(widget, QLineEdit):
                widget.setText(str(kind_data.get(key, "")))
            elif isinstance(widget, QCheckBox):
                widget.setChecked(bool(kind_data.get(key, key == "loop")))

    @staticmethod
    def _select_combo(combo: QComboBox, value: str) -> None:
        """Choose the entry whose data is ``value``; a device that is not on the list (unplugged) is
        added under its own id, so the project's choice is shown and kept."""
        index = combo.findData(value)
        if index < 0:
            combo.addItem(value, value)
            index = combo.count() - 1
        combo.setCurrentIndex(index)

    # ----- capture sources (S2) -----
    def load_devices(self, kind: str) -> None:
        """Ask the host what devices ``kind`` has and fill the device box. Without a running host there
        is no list: the box keeps the default entry and the chosen device."""
        if not self.engine.running:
            return

        def listed(result: Any, _b: bytes | None) -> None:
            self.devices[kind] = devices_of(result)
            self._fill_devices(kind)

        def unavailable(_message: str) -> None:
            self.devices[kind] = []
            self._fill_devices(kind)

        self.engine.execute("live.studio.device.list", {"kind": kind}, on_reply=listed, on_error=unavailable)

    def _fill_devices(self, kind: str) -> None:
        combo = self.kind_widgets.get("device")
        src = self._source(self.selected_source)
        if not isinstance(combo, QComboBox) or src is None or src.get("type") != kind:
            return
        chosen = str(as_dict(src.get("kind")).get("device", ""))
        was = self._updating
        self._updating = True
        try:
            with QSignalBlocker(combo):
                combo.clear()
                combo.addItem(default_device_label(kind), "")
                for device_id, name in self.devices.get(kind, []):
                    combo.addItem(name, device_id)
                self._select_combo(combo, chosen)
        finally:
            self._updating = was

    def _show_status(self, src: dict[str, Any]) -> None:
        status = self.states.get(src["id"], {})
        state = status.get("state")
        message = status.get("message")
        text = state_label(state) if isinstance(state, str) else ""
        if isinstance(message, str) and message:
            text += f": {message}"
        self.status_label.setText(text)
        sound = src.get("type") in SOUND_TYPES
        self.status_layout.setRowVisible(self.level_bar, sound)
        self.level_bar.setValue(level_percent(status.get("peakDb")) if sound else 0)

    def poll_status(self) -> None:
        """Ask for the state of every capture source of the current scene (the host may lose a camera
        or end a shared screen at any time) and show it in the source list and the property form."""
        if not self.engine.running or not self.isVisible():
            return
        for src in sources_of(self._scene(self.current_scene)):
            if src.get("type") in CAPTURE_TYPES:
                self._ask_status(src["id"])

    def _ask_status(self, source_id: int) -> None:
        def arrived(result: Any, _b: bytes | None) -> None:
            self._status_arrived(source_id, result)

        def failed(_message: str) -> None:
            self._status_arrived(source_id, {"state": "idle"})

        self.engine.execute("live.studio.source.status", {"id": source_id}, on_reply=arrived, on_error=failed)

    def poll_levels(self) -> None:
        """Ask for the level of every sound source of the current scene; a source whose last answer
        is still on the way is not asked again."""
        if not self.engine.running or not self.isVisible():
            return
        for source_id in list(self.mixer.strips):
            if source_id not in self._level_asked:
                self._level_asked.add(source_id)
                self._ask_status(source_id)

    def _mix_edited(self, source_id: int, fields: dict[str, Any], merge: str | None) -> None:
        """A mixer control changed (``merge``: edits with this key share one undo step)."""
        params: dict[str, Any] = {"id": source_id, **fields}
        if merge:
            params["merge"] = merge
        self.run("live.studio.source.set", params)

    def _status_arrived(self, source_id: int, result: Any) -> None:
        self._level_asked.discard(source_id)
        if not isinstance(result, dict):
            return
        self.states[source_id] = result
        self.mixer.set_level(source_id, level_percent(result.get("peakDb")))
        src = self._source(source_id)
        if src is None:
            return
        for row in range(self.source_list.count()):
            item = self.source_list.item(row)
            if item.data(SCENE_ROLE) == source_id:
                item.setToolTip(self._tooltip(src))
        if source_id == self.selected_source:
            self._show_status(src)

    def choose_color(self) -> None:
        src = self._source(self.selected_source)
        if src is None:
            return
        kind_data = as_dict(src.get("kind"))
        color = get_color(color_of(kind_data.get("color")), self, tr("Color"), alpha=True)
        if color.isValid():
            self._set_source({"color": color_hex(color)})

    def _browse(self, kind: str) -> None:
        title = source_type_label(kind)
        path, _ = QFileDialog.getOpenFileName(self, title, "", self._filter_of(kind))
        if not path:
            return
        if kind == "st2110":
            sdp = self.read_sdp(path)
            if sdp is not None:
                self._set_source({"sdp": sdp})
            return
        self._set_source({"path": path})

    # ----- window -----
    def showEvent(self, event: Any) -> None:
        super().showEvent(event)
        self.refresh()
        self._status_timer.start()
        self._level_timer.start()
        if self.auto_start and self.engine.running and not self.preview.frame_timer.isActive():
            self.preview.start_host()

    def hideEvent(self, event: Any) -> None:
        self._status_timer.stop()
        self._level_timer.stop()
        self._level_asked.clear()
        super().hideEvent(event)

    def closeEvent(self, event: Any) -> None:
        self._timer.stop()
        self._status_timer.stop()
        self._level_timer.stop()
        self.preview.close()
        super().closeEvent(event)
