"""Sound Design (``CFA4-AUDIO-LAYER-MASTER-PLAN-001`` M5): layered procedural Foley, nature and
machine sounds, without any AI model.

The panel keeps the scene (a few layers) and only asks and shows:

* ``soundDesign.generators`` lists the generators and the ranges of their parameters,
* Listen sends ``soundDesign.preview`` and plays the file it returns (the project is not touched),
* Place sends ``soundDesign.create`` (a new file on an audio track at the playhead, one undo step).

Times are shown in seconds and sent as whole milliseconds.

Automation ids: ``soundDesign.length``, ``soundDesign.channels``, ``soundDesign.kind``,
``soundDesign.add``, ``soundDesign.remove``, ``soundDesign.layers`` (rows are the parts
``soundDesign.layer.<n>``), ``soundDesign.<parameter>``, ``soundDesign.listen``,
``soundDesign.place``, ``soundDesign.message``.
"""

from __future__ import annotations

import math
from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QRect, QUrl, Signal
from PySide6.QtWidgets import (
    QComboBox,
    QDoubleSpinBox,
    QFormLayout,
    QHBoxLayout,
    QLabel,
    QListWidget,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..design import scale
from ..i18n import N_, tr
from .sfx import default_player

KINDS = {
    "impact": N_("Impact"),
    "footstep": N_("Footstep"),
    "cloth_rustle": N_("Cloth rustle"),
    "wind": N_("Wind"),
    "rain": N_("Rain"),
    "water": N_("Water"),
    "engine_rpm": N_("Engine"),
    "mechanical_hum": N_("Mechanical hum"),
}
PARAMS = {
    "pitch_hz": N_("Pitch (Hz)"),
    "brightness": N_("Brightness"),
    "hardness": N_("Hardness"),
    "density": N_("Density"),
    "intensity": N_("Intensity"),
    "flow": N_("Water flow"),
    "rpm_start": N_("Start RPM"),
    "rpm_end": N_("End RPM"),
    "cylinders": N_("Cylinders"),
    "load": N_("Engine load"),
    "mains_hz": N_("Mains frequency (Hz)"),
    "fan_hz": N_("Fan speed (Hz)"),
}
# the common settings of a layer: key sent to the engine, label, unit, minimum, maximum, default,
# and the factor from the shown value to the sent whole number (None: sent as it is)
LAYER_FIELDS: tuple[tuple[str, str, str, float, float, float, int | None], ...] = (
    ("startMs", N_("Start"), "s", 0.0, 60.0, 0.0, 1000),
    ("durationMs", N_("Duration"), "s", 0.0, 60.0, 0.0, 1000),
    ("gain", N_("Gain"), "", 0.0, 4.0, 1.0, None),
    ("pan", N_("Pan"), "", -1.0, 1.0, 0.0, None),
    ("fadeInMs", N_("Fade In"), "s", 0.0, 60.0, 0.0, 1000),
    ("fadeOutMs", N_("Fade Out"), "s", 0.0, 60.0, 0.0, 1000),
    ("seed", N_("Seed"), "", 0.0, 999_999.0, 1.0, 1),
)
MAX_GENERATORS = 64  # what an engine sends is untrusted
DEFAULT_LAYERS = 64


def _list(value: Any) -> list[Any]:
    return value if isinstance(value, list) else []


def _dict(value: Any) -> dict[str, Any]:
    return value if isinstance(value, dict) else {}


def _number(value: Any, default: float = 0.0) -> float:
    if isinstance(value, bool) or not isinstance(value, int | float):
        return default
    return float(value) if math.isfinite(value) else default


class SoundDesignPanel(QWidget):
    """Window ▸ Sound Design."""

    command = Signal(str, dict)
    message = Signal(str)

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.SoundDesign")
        self.engine = engine
        self.generators: dict[str, list[dict[str, Any]]] = {}
        self.max_layers = DEFAULT_LAYERS
        self.layers: list[dict[str, Any]] = []
        self._param_boxes: dict[str, QDoubleSpinBox] = {}
        # builds the player on first use; tests replace it
        self.make_player: Callable[[], Any] = default_player
        self.player: Any = None
        self._player_tried = False

        root = QVBoxLayout(self)
        root.setContentsMargins(scale.px(6), scale.px(6), scale.px(6), scale.px(6))
        top = QFormLayout()
        self.length = self._spin("length", 0.1, 60.0, 2.0, 3, "s")
        top.addRow(tr("Length"), self.length)
        self.channels = QComboBox(self)
        self.channels.setObjectName("soundDesign.channels")
        self.channels.addItem(tr("Stereo"), 2)
        self.channels.addItem(tr("Mono"), 1)
        top.addRow(tr("Channels"), self.channels)
        root.addLayout(top)

        add = QHBoxLayout()
        self.kind = QComboBox(self)
        self.kind.setObjectName("soundDesign.kind")
        add.addWidget(self.kind, 1)
        self.add_button = QPushButton(tr("Add"), self)
        self.add_button.setObjectName("soundDesign.add")
        self.add_button.clicked.connect(self.add_layer)
        add.addWidget(self.add_button)
        self.remove_button = QPushButton(tr("Remove"), self)
        self.remove_button.setObjectName("soundDesign.remove")
        self.remove_button.clicked.connect(self.remove_layer)
        add.addWidget(self.remove_button)
        root.addLayout(add)

        self.list = QListWidget(self)
        self.list.setObjectName("soundDesign.layers")
        self.list.currentRowChanged.connect(self._show_layer)
        root.addWidget(self.list, 1)

        self.fields: dict[str, QDoubleSpinBox] = {}
        form = QFormLayout()
        for key, label, unit, low, high, default, factor in LAYER_FIELDS:
            box = self._spin(key, low, high, default, 0 if factor == 1 else 3, unit)
            if key == "durationMs":
                box.setSpecialValueText(tr("To the end"))
            box.valueChanged.connect(lambda v, k=key: self._changed(k, v))
            self.fields[key] = box
            form.addRow(tr(label), box)
        root.addLayout(form)
        self.params = QFormLayout()
        root.addLayout(self.params)

        buttons = QHBoxLayout()
        self.listen_button = QPushButton(tr("Listen"), self)
        self.listen_button.setObjectName("soundDesign.listen")
        self.listen_button.clicked.connect(self.listen)
        buttons.addWidget(self.listen_button)
        self.place_button = QPushButton(tr("Place at playhead"), self)
        self.place_button.setObjectName("soundDesign.place")
        self.place_button.clicked.connect(self.place)
        buttons.addWidget(self.place_button)
        root.addLayout(buttons)
        self.note = QLabel("", self)
        self.note.setObjectName("soundDesign.message")
        self.note.setWordWrap(True)
        root.addWidget(self.note)
        self._show_layer(-1)
        self._update_buttons()

    def _spin(self, name: str, low: float, high: float, value: float, decimals: int, unit: str) -> QDoubleSpinBox:
        box = QDoubleSpinBox(self)
        box.setObjectName(f"soundDesign.{name}")
        box.setDecimals(decimals)
        box.setRange(low, high)
        box.setSingleStep(1.0 if decimals == 0 else (0.1 if high - low <= 60.0 else 10.0))
        if unit:
            box.setSuffix(f" {unit}")
        box.setValue(value)
        return box

    def watch(self, shown: bool) -> None:
        """The first time the panel opens, ask the engine for its generators."""
        if shown and not self.generators and self._ready():
            self.engine.execute("soundDesign.generators", {}, on_reply=self._listed, on_error=lambda m: self._say(str(m)))

    def _listed(self, result: Any, _b: Any = None) -> None:
        r = _dict(result)
        self.generators = {}
        for row in _list(r.get("generators"))[:MAX_GENERATORS]:
            d = _dict(row)
            kind = d.get("kind")
            if isinstance(kind, str) and kind:
                self.generators[kind] = [p for p in map(_dict, _list(d.get("params"))) if isinstance(p.get("name"), str)]
        self.max_layers = max(1, min(int(_number(r.get("maxLayers"), DEFAULT_LAYERS)), DEFAULT_LAYERS))
        self.kind.clear()
        for kind in self.generators:
            self.kind.addItem(self._kind_name(kind), kind)
        self._update_buttons()

    @staticmethod
    def _kind_name(kind: str) -> str:
        return tr(KINDS[kind]) if kind in KINDS else kind

    # ----- layers -----
    def add_layer(self) -> None:
        kind = self.kind.currentData()
        if not isinstance(kind, str) or len(self.layers) >= self.max_layers:
            return
        # half gain: an impact or a footstep alone already reaches full scale at 1
        layer: dict[str, Any] = {"kind": kind, "seed": len(self.layers) + 1, "gain": 0.5}
        for p in self.generators.get(kind, []):
            layer[p["name"]] = _number(p.get("default"))
            if p.get("integer") is True:
                layer[p["name"]] = int(layer[p["name"]])
        self.layers.append(layer)
        self.list.addItem(self._kind_name(kind))
        self.list.setCurrentRow(len(self.layers) - 1)
        self._update_buttons()

    def remove_layer(self) -> None:
        row = self.list.currentRow()
        if not 0 <= row < len(self.layers):
            return
        del self.layers[row]
        self.list.takeItem(row)
        self._show_layer(self.list.currentRow())
        self._update_buttons()

    def _show_layer(self, row: int) -> None:
        layer = self.layers[row] if 0 <= row < len(self.layers) else None
        for key, _label, _unit, _low, _high, default, factor in LAYER_FIELDS:
            box = self.fields[key]
            box.blockSignals(True)
            value = default
            if layer is not None and key in layer:
                value = _number(layer[key], default) / (factor or 1)
            box.setValue(value)
            box.setEnabled(layer is not None)
            box.blockSignals(False)
        while self.params.rowCount():
            self.params.removeRow(0)
        self._param_boxes = {}
        if layer is None:
            return
        for p in self.generators.get(layer["kind"], []):
            name, integer = p["name"], p.get("integer") is True
            low, high = _number(p.get("min")), _number(p.get("max"), 1.0)
            box = self._spin(name, low, high, _number(layer.get(name)), 0 if integer else 2, "")
            if not integer and high - low <= 4.0:
                box.setSingleStep(0.05)
            box.valueChanged.connect(lambda v, k=name, i=integer: self._param_changed(k, int(v) if i else round(v, 2)))
            self._param_boxes[name] = box
            self.params.addRow(tr(PARAMS[name]) if name in PARAMS else name, box)

    def _param_changed(self, key: str, value: float) -> None:
        row = self.list.currentRow()
        if 0 <= row < len(self.layers):
            self.layers[row][key] = value

    def _changed(self, key: str, value: float) -> None:
        row = self.list.currentRow()
        if not 0 <= row < len(self.layers):
            return
        factor = next(f[6] for f in LAYER_FIELDS if f[0] == key)
        layer = self.layers[row]
        layer[key] = value if factor is None else int(round(value * factor))
        if key == "durationMs" and layer[key] == 0:
            del layer[key]  # to the end of the sound

    def scene(self) -> dict[str, Any]:
        return {
            "durationMs": int(round(self.length.value() * 1000)),
            "channels": self.channels.currentData(),
            "layers": [dict(layer) for layer in self.layers],
        }

    # ----- listen and place -----
    def _ready(self) -> bool:
        return bool(getattr(self.engine, "running", False))

    def _say(self, text: str) -> None:
        self.note.setText(text)
        if text:
            self.message.emit(text)

    def _update_buttons(self) -> None:
        self.add_button.setEnabled(self.kind.count() > 0 and len(self.layers) < self.max_layers)
        self.remove_button.setEnabled(bool(self.layers))
        self.listen_button.setEnabled(bool(self.layers))
        self.place_button.setEnabled(bool(self.layers))

    def _get_player(self) -> Any:
        if not self._player_tried:
            self._player_tried = True
            self.player = self.make_player()
        return self.player

    def listen(self) -> None:
        if not self.layers:
            return
        if not self._ready():
            self._say(tr("The engine is not running."))
            return
        self._say("")
        self.engine.execute("soundDesign.preview", {"scene": self.scene()}, on_reply=self._previewed, on_error=lambda m: self._say(str(m)))

    def _previewed(self, result: Any, _b: Any = None) -> None:
        r = _dict(result)
        if _number(r.get("peak")) > 1.0:
            self._say(tr("The sound is louder than full scale: lower the gain."))
        path = r.get("path")
        player = self._get_player()
        if player is None or not isinstance(path, str) or not path:
            return
        try:
            player.stop()
            player.setSource(QUrl.fromLocalFile(path))
            player.play()
        except Exception as e:  # noqa: BLE001 - playback trouble is shown, not raised
            self._say(str(e))

    def place(self) -> None:
        if self.layers:
            self.command.emit("soundDesign.create", {"scene": self.scene()})

    def automation_parts(self) -> list[tuple[str, QRect, str]]:
        out: list[tuple[str, QRect, str]] = []
        view = self.list.viewport()
        for i in range(self.list.count()):
            item = self.list.item(i)
            if item is None:
                continue
            r = self.list.visualItemRect(item).intersected(view.rect())
            if r.isValid():
                out.append((f"soundDesign.layer.{i}", r.translated(view.pos()), item.text()))
        return out
