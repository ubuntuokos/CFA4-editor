"""Settings ▸ Control Surfaces ▸ Mouse Gestures (CFA4-CONTROL-SURFACE-GESTURE-001, MG3).

The widgets only send ``surface.gesture.*`` commands. The engine recognises the stroke
and, when a gesture is bound, emits ``surfaceAction``. MIDI Learn is not used.
"""

from __future__ import annotations

import copy
from typing import Any

from PySide6.QtCore import QEvent, QObject, Qt
from PySide6.QtGui import QMouseEvent, QWheelEvent
from PySide6.QtWidgets import (
    QCheckBox,
    QComboBox,
    QCompleter,
    QFormLayout,
    QGridLayout,
    QGroupBox,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QPushButton,
    QSpinBox,
    QVBoxLayout,
    QWidget,
)

from ..gesture_errors import engine_error_text
from ..gesture_hud import (
    NATIVE_GESTURE_IDS,
    button_label,
    engine_modifiers,
    gesture_capabilities,
    tablet_capabilities,
    gesture_word,
    warning_text,
)
from ..i18n import fmt, tr
from ..design import scale


def qt_int(value: object) -> int:
    number = getattr(value, "value", None)
    return number if isinstance(number, int) else 0

POINTER = "pointer:seat"
_COMMANDS = (
    "playback.toggle",
    "playback.stop",
    "playback.play",
    "playhead.start",
    "playhead.end",
    "playhead.stepForward",
    "playhead.stepBack",
    "window.controlSurfaces",
)


class StrokePad(QWidget):
    """The editor pad. It accepts the stroke so Button Learn does not fall through to a panel."""

    def __init__(self, name: str, page: GesturePage) -> None:
        super().__init__(page)
        self.setObjectName(name)
        self.setMinimumHeight(scale.px(72))
        self.setMouseTracking(True)
        self.setFocusPolicy(Qt.FocusPolicy.ClickFocus)
        self._page = page
        self._down = False
        self._code = 0

    def mousePressEvent(self, event: QMouseEvent) -> None:
        self._down = True
        self._code = qt_int(event.button())
        self._page.sample("press", self._code, event)
        event.accept()

    def mouseMoveEvent(self, event: QMouseEvent) -> None:
        if self._down:
            self._page.sample("move", self._code, event)
        event.accept()

    def mouseReleaseEvent(self, event: QMouseEvent) -> None:
        self._down = False
        self._page.sample("release", qt_int(event.button()) or self._code, event)
        event.accept()

    def wheelEvent(self, event: QWheelEvent) -> None:
        # MG5: in the editor every wheel step is a sample, with or without a button held.
        delta = event.angleDelta()
        self._page.sample_body(
            {"op": "wheel", "dx": int(delta.x()), "dy": int(delta.y()), "from": "editor", "modifiers": engine_modifiers(event.modifiers())}
        )
        event.accept()

    def keyPressEvent(self, event: Any) -> None:
        if event.key() == Qt.Key.Key_Escape:
            self._page.sample_body({"op": "cancel", "from": "editor"})
            self._down = False
        event.accept()


class GesturePage(QGroupBox):
    """The Mouse Gestures section of the Control Surfaces page."""

    def __init__(self, dialog: Any, parent: QWidget) -> None:
        super().__init__(tr("Mouse Gestures"), parent)
        self.setObjectName("settings.controlSurfaces.gesture")
        self._dialog = dialog
        self._snapshot: dict[str, Any] | None = None
        self._state: dict[str, Any] = {}
        self._filling = False
        # MG0 decision 6 and its V-19 amendment, as the engine reports them (``commandRules``).
        self._rules: dict[str, Any] = {}
        self._command_combos: list[QComboBox] = []
        root = QVBoxLayout(self)
        root.addWidget(self._switch_row())
        root.addWidget(self._profiles())
        root.addWidget(self._editor())
        root.addWidget(self._learn_box())
        root.addWidget(self._buttons())
        root.addWidget(self._combo_box())
        root.addWidget(self._mapping())
        root.addWidget(self._hud())
        root.addWidget(self._thresholds())
        root.addWidget(self._access())
        self._status = QLabel("", self)
        self._status.setObjectName("settings.controlSurfaces.gesture.status")
        self._status.setWordWrap(True)
        root.addWidget(self._status)
        rejected = getattr(dialog, "rejected", None)
        if rejected is not None:
            rejected.connect(self._revert)
        self._ask("surface.gesture.inspect", {}, self._filled)
        self._top: QWidget | None = None

    def showEvent(self, event: Any) -> None:
        # MG7 E7 (plan 3.6, decision 6/6): Preferences is a CFA4 window too; Button Test and the
        # calibrating Learn read the evdev path only while it is active. The page is in its
        # dialog only once shown.
        super().showEvent(event)
        top = self.window()
        if top is not self._top:
            if self._top is not None:
                self._top.removeEventFilter(self)
            self._top = top
            top.installEventFilter(self)
            if top.isActiveWindow():
                self.sample_body({"op": "activate", "from": "window"})

    def eventFilter(self, watched: QObject, event: QEvent) -> bool:
        if watched is getattr(self, "_top", None):
            if event.type() == QEvent.Type.WindowActivate:
                self.sample_body({"op": "activate", "from": "window"})
            elif event.type() == QEvent.Type.WindowDeactivate:
                self.sample_body({"op": "focus", "from": "window"})
        return False

    def sample(self, op: str, code: int, event: QMouseEvent) -> None:
        pos = event.position()
        body: dict[str, Any] = {
            "op": op,
            "code": code,
            "x": int(pos.x()),
            "y": int(pos.y()),
            "from": "editor",
            "modifiers": engine_modifiers(event.modifiers()),
        }
        self.sample_body(body)

    def sample_body(self, body: dict[str, Any]) -> None:
        self._ask("surface.gesture.sample", body, self._filled)

    def _switch_row(self) -> QWidget:
        row = QWidget(self)
        layout = QHBoxLayout(row)
        layout.setContentsMargins(0, 0, 0, 0)
        self._enabled = self._check(row, "settings.controlSurfaces.gesture.enabled", tr("Mouse Gestures"), self._toggle_enabled)
        self._armed = self._check(row, "settings.controlSurfaces.gesture.armed", tr("Use gestures in the window"), self._toggle_armed)
        layout.addWidget(self._enabled)
        layout.addWidget(self._armed)
        layout.addStretch(1)
        return row

    def _profiles(self) -> QGroupBox:
        box = QGroupBox(tr("Gesture profiles"), self)
        box.setObjectName("settings.controlSurfaces.gesture.profiles")
        form = QFormLayout(box)
        self._hand = QComboBox(box)
        self._hand.setObjectName("settings.controlSurfaces.gesture.hand")
        for value, label in (("follow", tr("Follow the system")), ("right", tr("Right-handed")), ("left", tr("Left-handed"))):
            self._hand.addItem(label, value)
        self._hand.activated.connect(lambda _i: self._configure({"hand": str(self._hand.currentData() or "follow")}))
        form.addRow(tr("Hand"), self._hand)
        self._mirror = self._check(box, "settings.controlSurfaces.gesture.mirror", tr("Mirror ergonomic gestures"), self._toggle_mirror)
        form.addRow(self._mirror)
        buttons = QHBoxLayout()
        buttons.addWidget(self._button(box, "settings.controlSurfaces.gesture.save", tr("Save profile"), lambda: self._profile("save")))
        buttons.addWidget(self._button(box, "settings.controlSurfaces.gesture.load", tr("Load profile"), self._load))
        buttons.addWidget(self._button(box, "settings.controlSurfaces.gesture.import", tr("Import…"), self._import))
        buttons.addWidget(self._button(box, "settings.controlSurfaces.gesture.export", tr("Export…"), self._export))
        buttons.addWidget(self._button(box, "settings.controlSurfaces.gesture.delete", tr("Delete profile"), lambda: self._profile("delete")))
        form.addRow(buttons)
        return box

    def _editor(self) -> QGroupBox:
        box = QGroupBox(tr("Gesture editor"), self)
        box.setObjectName("settings.controlSurfaces.gesture.editor")
        layout = QVBoxLayout(box)
        self._templates = QListWidget(box)
        self._templates.setObjectName("settings.controlSurfaces.gesture.templates")
        layout.addWidget(self._templates)
        row = QHBoxLayout()
        self._spatial = self._check(box, "settings.controlSurfaces.gesture.spatial", tr("Spatial gesture"), None)
        row.addWidget(self._spatial)
        row.addWidget(self._button(box, "settings.controlSurfaces.gesture.templateRemove", tr("Remove"), self._remove_template))
        layout.addLayout(row)
        return box

    def _learn_box(self) -> QGroupBox:
        box = QGroupBox(tr("Gesture Learn"), self)
        box.setObjectName("settings.controlSurfaces.gesture.learn")
        layout = QVBoxLayout(box)
        layout.addWidget(self._note(box, tr("Draw the gesture with a button held.")))
        self._pad = StrokePad("settings.controlSurfaces.gesture.learnCanvas", self)
        layout.addWidget(self._pad)
        row = QHBoxLayout()
        self._learn_name = QLineEdit(box)
        self._learn_name.setObjectName("settings.controlSurfaces.gesture.learnName")
        self._learn_name.setPlaceholderText(tr("Name"))
        row.addWidget(self._learn_name, 1)
        row.addWidget(self._button(box, "settings.controlSurfaces.gesture.learnStart", tr("Start"), lambda: self._learn("gesture", "begin")))
        row.addWidget(self._button(box, "settings.controlSurfaces.gesture.learnSave", tr("Save gesture"), self._save_gesture))
        layout.addLayout(row)
        return box

    def _buttons(self) -> QGroupBox:
        box = QGroupBox(tr("Detected buttons"), self)
        box.setObjectName("settings.controlSurfaces.gesture.buttonsBox")
        layout = QVBoxLayout(box)
        self._button_list = QListWidget(box)
        self._button_list.setObjectName("settings.controlSurfaces.gesture.buttons")
        layout.addWidget(self._button_list)
        self._empty = self._note(box, tr("No buttons yet. Press one in Button Learn or Button Test."))
        self._empty.setObjectName("settings.controlSurfaces.gesture.buttons.empty")
        layout.addWidget(self._empty)
        row = QHBoxLayout()
        self._button_name = QLineEdit(box)
        self._button_name.setObjectName("settings.controlSurfaces.gesture.buttonName")
        self._button_name.setPlaceholderText(tr("Button name"))
        row.addWidget(self._button_name, 1)
        row.addWidget(self._button(box, "settings.controlSurfaces.gesture.buttonLearn", tr("Button Learn"), lambda: self._learn("button", "begin")))
        row.addWidget(self._button(box, "settings.controlSurfaces.gesture.buttonLearnStop", tr("Stop"), lambda: self._learn("off", "end")))
        row.addWidget(self._button(box, "settings.controlSurfaces.gesture.buttonNameSave", tr("Name"), self._name_button))
        layout.addLayout(row)
        test = QGroupBox(tr("Button Test"), box)
        test.setObjectName("settings.controlSurfaces.gesture.test")
        test_layout = QVBoxLayout(test)
        self._test_status = QLabel(tr("Idle"), test)
        self._test_status.setObjectName("settings.controlSurfaces.gesture.testStatus")
        test_layout.addWidget(self._test_status)
        # MG7 E7 (decision 6/9): the evdev fields of the last evdev-related button
        self._test_evdev = QLabel("", test)
        self._test_evdev.setObjectName("settings.controlSurfaces.gesture.testEvdev")
        self._test_evdev.setWordWrap(True)
        test_layout.addWidget(self._test_evdev)
        self._test_pad = StrokePad("settings.controlSurfaces.gesture.testCanvas", self)
        test_layout.addWidget(self._test_pad)
        test_layout.addWidget(self._button(test, "settings.controlSurfaces.gesture.testStart", tr("Test"), lambda: self._learn("test", "begin")))
        layout.addWidget(test)
        return box

    def _combo_box(self) -> QGroupBox:
        box = QGroupBox(tr("Combination editor"), self)
        box.setObjectName("settings.controlSurfaces.gesture.combinations")
        layout = QVBoxLayout(box)
        self._combo_list = QListWidget(box)
        self._combo_list.setObjectName("settings.controlSurfaces.gesture.combos")
        layout.addWidget(self._combo_list)
        row = QHBoxLayout()
        self._combo_roles = QLineEdit(box)
        self._combo_roles.setObjectName("settings.controlSurfaces.gesture.comboRoles")
        self._combo_roles.setPlaceholderText(tr("Roles"))
        self._combo_hold = QCheckBox(tr("Hold"), box)
        self._combo_hold.setObjectName("settings.controlSurfaces.gesture.comboHold")
        self._combo_command = self._commands(box, "settings.controlSurfaces.gesture.comboCommand")
        row.addWidget(self._combo_roles)
        row.addWidget(self._combo_hold)
        row.addWidget(self._combo_command, 1)
        row.addWidget(self._button(box, "settings.controlSurfaces.gesture.comboAdd", tr("Add combination"), self._add_combo))
        row.addWidget(self._button(box, "settings.controlSurfaces.gesture.comboRemove", tr("Remove"), self._remove_combo))
        layout.addLayout(row)
        layout.addLayout(self._advanced_row(box))
        self._combo_warnings = QLabel("", box)
        self._combo_warnings.setObjectName("settings.controlSurfaces.gesture.comboWarnings")
        self._combo_warnings.setWordWrap(True)
        layout.addWidget(self._combo_warnings)
        return box

    def _advanced_row(self, box: QWidget) -> QHBoxLayout:
        """MG5: wheel, rocker, multi-button gesture and area selection (plan §10–§13)."""
        row = QHBoxLayout()
        self._combo_trigger = QComboBox(box)
        self._combo_trigger.setObjectName("settings.controlSurfaces.gesture.comboTrigger")
        for key, label in (
            ("chord", tr("Combination")),
            ("wheel", tr("Wheel")),
            ("rocker", tr("Rocker")),
            ("gesture", tr("Multi-button gesture")),
            ("area", tr("Area selection")),
        ):
            self._combo_trigger.addItem(label, key)
        self._combo_wheel = QComboBox(box)
        self._combo_wheel.setObjectName("settings.controlSurfaces.gesture.comboWheel")
        for key, label in (("up", tr("Wheel up")), ("down", tr("Wheel down")), ("left", tr("Wheel left")), ("right", tr("Wheel right"))):
            self._combo_wheel.addItem(label, key)
        self._combo_gesture = QLineEdit(box)
        self._combo_gesture.setObjectName("settings.controlSurfaces.gesture.comboGesture")
        self._combo_gesture.setPlaceholderText(tr("Gesture"))
        self._combo_timeout = QSpinBox(box)
        self._combo_timeout.setObjectName("settings.controlSurfaces.gesture.comboTimeout")
        self._combo_timeout.setRange(0, 10_000)
        self._combo_timeout.setSuffix(" ms")
        self._combo_timeout.setSpecialValueText(tr("Default"))
        self._combo_release = QCheckBox(tr("On release"), box)
        self._combo_release.setObjectName("settings.controlSurfaces.gesture.comboRelease")
        self._combo_area = QComboBox(box)
        self._combo_area.setObjectName("settings.controlSurfaces.gesture.comboArea")
        for key, label in (("select", tr("Select")), ("add", tr("Add to selection")), ("deselect", tr("Deselect"))):
            self._combo_area.addItem(label, key)
        self._combo_modifiers: dict[int, QCheckBox] = {}
        for bit, label, name in ((1, gesture_word("modifier", "Ctrl"), "Ctrl"), (2, gesture_word("modifier", "Shift"), "Shift"), (4, gesture_word("modifier", "Alt"), "Alt"), (8, gesture_word("modifier", "Meta"), "Meta")):
            check = QCheckBox(label, box)
            check.setObjectName(f"settings.controlSurfaces.gesture.combo{name}")
            self._combo_modifiers[bit] = check
        row.addWidget(self._combo_trigger)
        row.addWidget(self._combo_wheel)
        row.addWidget(self._combo_gesture)
        row.addWidget(self._combo_timeout)
        row.addWidget(self._combo_release)
        row.addWidget(self._combo_area)
        for check in self._combo_modifiers.values():
            row.addWidget(check)
        return row

    def _mapping(self) -> QGroupBox:
        box = QGroupBox(tr("Mapping"), self)
        box.setObjectName("settings.controlSurfaces.gesture.mapping")
        layout = QVBoxLayout(box)
        self._maps = QListWidget(box)
        self._maps.setObjectName("settings.controlSurfaces.gesture.mappings")
        layout.addWidget(self._maps)
        row = QHBoxLayout()
        self._map_id = QLineEdit(box)
        self._map_id.setObjectName("settings.controlSurfaces.gesture.mapGesture")
        self._map_id.setPlaceholderText(tr("Gesture"))
        self._map_id.setCompleter(QCompleter(list(NATIVE_GESTURE_IDS), box))
        self._map_context = QLineEdit(box)
        self._map_context.setObjectName("settings.controlSurfaces.gesture.mapContext")
        self._map_context.setPlaceholderText(tr("Context"))
        self._map_context.setText("global")
        self._map_command = self._commands(box, "settings.controlSurfaces.gesture.mapCommand")
        # MG7 E7 (plan 3.8, AC-11, GDR-18): a mapping for every mouse, or one evdev mouse's own
        self._map_device = QComboBox(box)
        self._map_device.setObjectName("settings.controlSurfaces.gesture.mapDevice")
        self._map_device.addItem(tr("All mice"), "")
        row.addWidget(self._map_id)
        row.addWidget(self._map_context)
        row.addWidget(self._map_device)
        row.addWidget(self._map_command, 1)
        row.addWidget(self._button(box, "settings.controlSurfaces.gesture.mapAdd", tr("Add mapping"), self._add_map))
        row.addWidget(self._button(box, "settings.controlSurfaces.gesture.mapRemove", tr("Remove"), self._remove_map))
        layout.addLayout(row)
        return box

    def _hud(self) -> QGroupBox:
        box = QGroupBox(tr("HUD"), self)
        box.setObjectName("settings.controlSurfaces.gesture.hud")
        grid = QGridLayout(box)
        flags = (
            ("show", "settings.controlSurfaces.gesture.hud.show", tr("Show the gesture HUD")),
            ("trail", "settings.controlSurfaces.gesture.hud.trail", tr("Trail")),
            ("direction", "settings.controlSurfaces.gesture.hud.direction", tr("Direction")),
            ("preview", "settings.controlSurfaces.gesture.hud.preview", tr("Recognition preview")),
            ("hint", "settings.controlSurfaces.gesture.hud.hint", tr("Action hint")),
            ("execution", "settings.controlSurfaces.gesture.hud.execution", tr("Execution feedback")),
            ("error", "settings.controlSurfaces.gesture.hud.error", tr("Error feedback")),
            ("cancel", "settings.controlSurfaces.gesture.hud.cancel", tr("Cancel feedback")),
            ("reduced", "settings.controlSurfaces.gesture.hud.reduced", tr("Reduced animation")),
            ("contrast", "settings.controlSurfaces.gesture.hud.contrast", tr("High contrast")),
        )
        self._hud_boxes: dict[str, QCheckBox] = {}
        for index, (key, name, label) in enumerate(flags):
            box_widget = self._check(box, name, label, lambda _on, key=key: self._hud_changed(key))
            self._hud_boxes[key] = box_widget
            grid.addWidget(box_widget, index // 2, index % 2)
        return box

    def _thresholds(self) -> QGroupBox:
        box = QGroupBox(tr("Thresholds"), self)
        box.setObjectName("settings.controlSurfaces.gesture.thresholds")
        form = QFormLayout(box)
        self._spins: dict[str, QSpinBox] = {}
        specs = (
            ("minLengthPx", "settings.controlSurfaces.gesture.threshold.minLength", tr("Minimum length"), 1, 100_000, "px"),
            ("maxLengthPx", "settings.controlSurfaces.gesture.threshold.maxLength", tr("Maximum length"), 1, 100_000, "px"),
            ("slopPx", "settings.controlSurfaces.gesture.threshold.slop", tr("Slop"), 0, 10_000, "px"),
            ("minMs", "settings.controlSurfaces.gesture.threshold.minMs", tr("Minimum time"), 1, 60_000, "ms"),
            ("maxMs", "settings.controlSurfaces.gesture.threshold.maxMs", tr("Maximum time"), 1, 60_000, "ms"),
            ("angleMilliDeg", "settings.controlSurfaces.gesture.threshold.angle", tr("Angle"), 0, 180_000, "mdeg"),
            ("holdMs", "settings.controlSurfaces.gesture.threshold.holdMs", tr("Hold time"), 1, 60_000, "ms"),
        )
        for key, name, label, low, high, unit in specs:
            spin = QSpinBox(box)
            spin.setObjectName(name)
            spin.setRange(low, high)
            spin.setSuffix(" " + unit)
            spin.editingFinished.connect(self._thresholds_changed)
            self._spins[key] = spin
            form.addRow(label, spin)
        return box

    def _access(self) -> QGroupBox:
        box = QGroupBox(tr("Input access"), self)
        box.setObjectName("settings.controlSurfaces.gesture.access")
        layout = QVBoxLayout(box)
        self._qt_path = QLabel(tr("Qt pointer (this application)"), box)
        self._qt_path.setObjectName("settings.controlSurfaces.gesture.input.qt")
        layout.addWidget(self._qt_path)
        # G3: what this machine reports; a missing capability is said, not imitated
        screen, touchpad = gesture_capabilities()
        for name, text in (
            ("touchScreen", tr("Touch screen: detected") if screen else tr("Touch screen: not detected")),
            ("touchpad", tr("Touchpad gestures: detected") if touchpad else tr("Touchpad gestures: not detected")),
        ):
            report = QLabel(text, box)
            report.setObjectName(f"settings.controlSurfaces.gesture.input.{name}")
            layout.addWidget(report)
        # G5: tablet pressure is optional; a missing capability is said, not simulated
        tablet, pressure = tablet_capabilities()
        for name, text in (
            ("tablet", tr("Tablet: detected") if tablet else tr("Tablet: not detected")),
            ("tabletPressure", tr("Tablet pressure: reported") if pressure else tr("Tablet pressure: not reported")),
        ):
            report = QLabel(text, box)
            report.setObjectName(f"settings.controlSurfaces.gesture.input.{name}")
            layout.addWidget(report)
        # MG7 E7 (plan 3.5, 3.8, t146u (4), t149u): one row per evdev pointer, switched one by one
        layout.addWidget(QLabel(tr("Evdev devices"), box))
        self._devices = QListWidget(box)
        self._devices.setObjectName("settings.controlSurfaces.gesture.input.evdev")
        self._devices.itemChanged.connect(self._device_switched)
        self._devices.currentRowChanged.connect(lambda _row: self._device_selected())
        layout.addWidget(self._devices)
        self._device_access = self._note(box, "")
        self._device_access.setObjectName("settings.controlSurfaces.gesture.input.access")
        layout.addWidget(self._device_access)
        self._keyboard_note = self._note(box, tr("This device also reports as a keyboard and may send keystrokes. CFA4 processes only the learned button codes, but the system permission covers the whole device."))
        self._keyboard_note.setObjectName("settings.controlSurfaces.gesture.input.keyboardWarning")
        layout.addWidget(self._keyboard_note)
        self._rule = QLineEdit(box)
        self._rule.setObjectName("settings.controlSurfaces.gesture.input.rule")
        self._rule.setReadOnly(True)
        layout.addWidget(self._rule)
        offer = QHBoxLayout()
        self._offer = self._note(box, "")
        self._offer.setObjectName("settings.controlSurfaces.gesture.input.offer")
        offer.addWidget(self._offer, 1)
        self._take_over = self._button(box, "settings.controlSurfaces.gesture.input.takeOver", tr("Take over"), self._take_over_device)
        offer.addWidget(self._take_over)
        layout.addLayout(offer)
        row = QHBoxLayout()
        self._swap = QComboBox(box)
        self._swap.setObjectName("settings.controlSurfaces.gesture.input.swap")
        for value, label in (("auto", tr("Automatic")), ("swaps", tr("Swapped")), ("keeps", tr("Not swapped"))):
            self._swap.addItem(label, value)
        self._swap.activated.connect(lambda _i: self._device_swap())
        row.addWidget(QLabel(tr("Left/right swap"), box))
        row.addWidget(self._swap, 1)
        row.addWidget(self._button(box, "settings.controlSurfaces.gesture.input.calibrate", tr("Calibrate left/right"), self._calibrate))
        row.addWidget(self._button(box, "settings.controlSurfaces.gesture.input.refresh", tr("Refresh devices"), self._refresh_devices))
        layout.addLayout(row)
        layout.addWidget(self._note(box, tr("Calibration: press the left button, then the right button, on the selected mouse, then Stop.")))
        self._device_info = self._note(box, "")
        self._device_info.setObjectName("settings.controlSurfaces.gesture.input.deviceInfo")
        layout.addWidget(self._device_info)
        self._pair_warning = self._note(box, "")
        self._pair_warning.setObjectName("settings.controlSurfaces.gesture.input.pairWarning")
        layout.addWidget(self._pair_warning)
        # t149u (1): the old single-device fields are shown, never written
        self._legacy = self._note(box, "")
        self._legacy.setObjectName("settings.controlSurfaces.gesture.input.legacy")
        layout.addWidget(self._legacy)
        self._warning = self._note(box, tr("Evdev reads only the devices switched on here, and only while a CFA4 window is active."))
        self._warning.setObjectName("settings.controlSurfaces.gesture.input.warning")
        layout.addWidget(self._warning)
        layout.addWidget(self._note(box, tr("Gestures stay off until you turn them on. Turning them on does not block the panel menu.")))
        return box

    def _device_rows(self) -> list[dict[str, Any]]:
        """The listed nodes (``surface.devices`` ▸ ``pointers``), then the stored devices that are
        not plugged in (plan 9.2 R6: they stay listed with their settings)."""
        surfaces = getattr(self._dialog, "surfaces", None)
        listed = [dict(row) for row in (surfaces.get("pointers") if isinstance(surfaces, dict) else None) or [] if isinstance(row, dict)]
        engine = {str(row.get("device")): row for row in (self._state.get("evdevPath") or {}).get("devices") or [] if isinstance(row, dict)}
        rows: list[dict[str, Any]] = []
        for row in listed:
            known = engine.get(str(row.get("device")))
            if known is not None:
                row["enabled"] = bool(known.get("enabled"))
                row["engine"] = known
            rows.append(row)
        seen = {str(row.get("device")) for row in rows}
        for ident, known in engine.items():
            if ident not in seen:
                rows.append({"device": ident, "name": ident, "enabled": bool(known.get("enabled")), "unplugged": not known.get("connected"), "engine": known})
        return rows

    def _fill_devices(self) -> None:
        rows = self._device_rows()
        current = self._selected_device()
        self._devices.blockSignals(True)
        self._devices.clear()
        for row in rows:
            kind = tr("keyboard interface") if row.get("kind") == "keyboardInterface" else tr("mouse")
            where = tr("unplugged") if row.get("unplugged") else f"{row.get('event') or ''}, {kind}"
            item = QListWidgetItem(f"{row.get('name') or row.get('device')} ({where})")
            item.setData(Qt.ItemDataRole.UserRole, str(row.get("device") or ""))
            item.setFlags(item.flags() | Qt.ItemFlag.ItemIsUserCheckable)
            item.setCheckState(Qt.CheckState.Checked if row.get("enabled") else Qt.CheckState.Unchecked)
            self._devices.addItem(item)
            if row.get("device") == current:
                self._devices.setCurrentItem(item)
        self._devices.blockSignals(False)
        self._rows = rows
        chosen = self._map_device.currentData()
        self._map_device.blockSignals(True)
        self._map_device.clear()
        self._map_device.addItem(tr("All mice"), "")
        for row in rows:
            self._map_device.addItem(str(row.get("name") or row.get("device")), str(row.get("device") or ""))
        index = self._map_device.findData(chosen)
        self._map_device.setCurrentIndex(max(index, 0))
        self._map_device.blockSignals(False)
        surfaces = getattr(self._dialog, "surfaces", None)
        access = str(surfaces.get("pointerAccess") or "ok") if isinstance(surfaces, dict) else "ok"
        self._device_access.setText(_access_text(access))
        self._device_access.setVisible(access != "ok")
        self._pair_warning.setText(_pair_warning([row.get("engine") or {} for row in rows]))
        self._device_selected()

    def _selected_device(self) -> str:
        item = self._devices.currentItem()
        return str(item.data(Qt.ItemDataRole.UserRole) or "") if item is not None else ""

    def _selected_row(self) -> dict[str, Any]:
        ident = self._selected_device()
        return next((row for row in getattr(self, "_rows", []) if row.get("device") == ident), {})

    def _device_selected(self) -> None:
        row = self._selected_row()
        keyboard = row.get("kind") == "keyboardInterface"
        self._keyboard_note.setVisible(keyboard)
        self._rule.setVisible(keyboard)
        if keyboard:
            vid, pid = row.get("vendor") or "", row.get("product") or ""
            self._rule.setText(
                f'SUBSYSTEM=="input", KERNEL=="event[0-9]*", ATTRS{{idVendor}}=="{vid}", ATTRS{{idProduct}}=="{pid}", ENV{{ID_INPUT_KEYBOARD}}=="1", TAG+="uaccess"'
            )
        offer = row.get("offer")
        self._offer.setText(tr("The same device in another port? It was {device}.").format(device=offer) if offer else "")
        self._offer.setVisible(bool(offer))
        self._take_over.setVisible(bool(offer))
        state = str(row.get("access") or "ok")
        if state == "noPermission":
            self._device_access.setText(_access_text(state))
            self._device_access.setVisible(True)
        engine = row.get("engine") or {}
        hand = engine.get("hand") or {}
        manual = hand.get("manual")
        index = self._swap.findData("auto" if manual is None else ("swaps" if manual else "keeps"))
        if index >= 0:
            self._swap.setCurrentIndex(index)
        notes = []
        if hand.get("conflict"):
            notes.append(tr("The two paths would give different roles."))
        if (engine.get("middleEmulation") or {}).get("active"):
            notes.append(tr("Middle-button emulation is on for this mouse."))
        self._device_info.setText(" ".join(notes))

    def _device_switched(self, item: QListWidgetItem) -> None:
        ident = str(item.data(Qt.ItemDataRole.UserRole) or "")
        if ident:
            self._ask("surface.gesture.evdevDevice", {"device": ident, "enabled": item.checkState() == Qt.CheckState.Checked}, self._edited)

    def _device_swap(self) -> None:
        ident = self._selected_device()
        if ident:
            self._ask("surface.gesture.evdevDevice", {"device": ident, "swap": str(self._swap.currentData() or "auto")}, self._edited)

    def _take_over_device(self) -> None:
        row = self._selected_row()
        if row.get("offer"):
            self._ask("surface.gesture.evdevDevice", {"device": row.get("device"), "takeOver": row.get("offer")}, self._edited)

    def _calibrate(self) -> None:
        # plan 4 (b), 8.4/4: the calibrating Learn is Button Learn with the left and right button
        self._learn("button", "begin")

    def _refresh_devices(self) -> None:
        refresh = getattr(self._dialog, "_refresh_surfaces", None)
        if callable(refresh):
            refresh()

    def _filled(self, state: Any, _binary: Any) -> None:
        if not isinstance(state, dict):
            return
        self._state = state
        if self._snapshot is None and isinstance(state.get("state"), dict):
            self._snapshot = copy.deepcopy(state["state"])
            self._remember(state, dirty=False)
        self._fill(state)
        frame = state.get("hudFrame")
        window = self.window()
        layer = getattr(window, "gestures", None)
        show = getattr(layer, "show_frame", None)
        if callable(show) and isinstance(frame, dict):
            show(frame)

    def _fill(self, state: dict[str, Any]) -> None:
        self._filling = True
        try:
            rules = state.get("commandRules")
            if isinstance(rules, dict) and rules != self._rules:
                self._rules = rules
                for combo in self._command_combos:
                    self._fill_commands(combo)
            self._enabled.setChecked(bool(state.get("enabled")))
            self._armed.setChecked(bool(state.get("armed")))
            self._mirror.setChecked(bool(state.get("mirror")))
            hand = self._hand.findData(state.get("hand") or "follow")
            if hand >= 0:
                self._hand.setCurrentIndex(hand)
            legacy = str(state.get("evdevDevice") or "")
            requested = bool(state.get("evdevRequested"))
            self._legacy.setText(
                tr("Old single-device setting (read-only): {device}").format(device=legacy or "—") + ("" if requested else " " + tr("(off)"))
            )
            self._legacy.setVisible(requested or bool(legacy))
            self._fill_devices()
            raw_thresholds = state.get("thresholds")
            thresholds: dict[str, Any] = raw_thresholds if isinstance(raw_thresholds, dict) else {}
            for key, spin in self._spins.items():
                value = thresholds.get(key)
                if isinstance(value, int) and not isinstance(value, bool):
                    spin.setValue(value)
            raw_hud = state.get("hud")
            hud: dict[str, Any] = raw_hud if isinstance(raw_hud, dict) else {}
            for key, box in self._hud_boxes.items():
                box.setChecked(bool(hud.get(key, True if key != "reduced" and key != "contrast" else False)))
            self._templates.clear()
            for template in state.get("templates") or []:
                if isinstance(template, dict):
                    self._templates.addItem(f"{template.get('id')} ({len(template.get('points') or [])})")
            self._maps.clear()
            seen: set[tuple[str, str]] = set()
            for mapping in state.get("mappings") or []:
                if isinstance(mapping, dict):
                    ident = str(mapping.get("id") or "")
                    context = str(mapping.get("context") or "global")
                    seen.add((ident, context))
                    self._maps.addItem(f"{ident} → {mapping.get('command')} [{context}]")
            for device in (state.get("evdevPath") or {}).get("devices") or []:
                if not isinstance(device, dict):
                    continue
                for mapping in device.get("profileBindings") or []:
                    if isinstance(mapping, dict):
                        context = str(mapping.get("context") or "global")
                        self._maps.addItem(f"{mapping.get('id')} → {mapping.get('command')} @{device.get('device')} [{context}]")
            for profile in state.get("profiles") or []:
                if not isinstance(profile, dict):
                    continue
                context = str(profile.get("context") or "")
                for mapping in profile.get("mappings") or []:
                    if not isinstance(mapping, dict) or mapping.get("source") != "builtin":
                        continue
                    ident = str(mapping.get("id") or "")
                    if (ident, context) in seen:
                        continue
                    self._maps.addItem(f"{ident} → {mapping.get('command')} [{context}]")
            self._combo_list.clear()
            for combo in state.get("combinations") or []:
                if isinstance(combo, dict):
                    context = str(combo.get("context") or "global")
                    target = combo.get("command") or tr("selection")
                    self._combo_list.addItem(f"{combo.get('key')} → {target}{_combo_suffix(combo)} [{context}]")
            warnings = [row for row in state.get("comboWarnings") or [] if isinstance(row, dict)]
            self._combo_warnings.setText("\n".join(f"{row.get('key')} [{row.get('context')}]: {warning_text(str(row.get('warning')))}" for row in warnings))
            self._button_list.clear()
            buttons = [row for row in state.get("buttons") or [] if isinstance(row, dict)]
            for button in buttons:
                shown = button_label(str(button.get("label") or button.get("role") or "button"))
                self._button_list.addItem(f"{shown}  {button.get('code')}  {button.get('path')}")
            self._empty.setVisible(not buttons)
            status = str(state.get("status") or "idle")
            words = {"idle": tr("Idle"), "learning": tr("Learning"), "press": tr("Press"), "release": gesture_word("state", "Release"), "cancelled": tr("Cancelled"), "test": tr("Test")}
            self._test_status.setText(words.get(status, status))
            mark = state.get("evdevButton")
            self._test_evdev.setText(_evdev_mark_text(mark) if isinstance(mark, dict) else "")
            warning = state.get("warning")
            self._status.setText(warning_text(str(warning)) if warning else "")
        finally:
            self._filling = False

    def _remember(self, state: dict[str, Any], dirty: bool) -> None:
        values = getattr(self._dialog, "values", None)
        if not isinstance(values, dict):
            return
        root = values.get("controlSurfaces")
        if not isinstance(root, dict) or "devices" not in root:
            return
        devices = [dict(row) for row in root.get("devices") or [] if isinstance(row, dict) and row.get("device") != POINTER]
        devices.append(_pointer_device(state))
        root["devices"] = devices
        if not dirty:
            saved = getattr(self._dialog, "saved", None)
            if isinstance(saved, dict) and isinstance(saved.get("controlSurfaces"), dict):
                saved["controlSurfaces"]["devices"] = copy.deepcopy(devices)

    def _revert(self) -> None:
        if self._snapshot is not None:
            self._ask("surface.gesture.restore", {"state": self._snapshot}, lambda _r, _b: None)

    def _configure(self, body: dict[str, Any]) -> None:
        if self._filling:
            return
        self._ask("surface.gesture.configure", body, self._edited)

    def _edited(self, state: Any, binary: Any) -> None:
        self._filled(state, binary)
        if isinstance(state, dict):
            self._remember(state, dirty=True)

    def _toggle_enabled(self, on: bool) -> None:
        self._configure({"enabled": bool(on)})

    def _toggle_armed(self, on: bool) -> None:
        self._configure({"armed": bool(on)})

    def _toggle_mirror(self, on: bool) -> None:
        self._configure({"mirror": bool(on)})

    def _hud_changed(self, _key: str) -> None:
        if self._filling:
            return
        self._configure({"hud": {key: box.isChecked() for key, box in self._hud_boxes.items()}})

    def _thresholds_changed(self) -> None:
        if self._filling:
            return
        self._configure({"thresholds": {key: spin.value() for key, spin in self._spins.items()}})

    def _learn(self, mode: str, phase: str) -> None:
        self._ask("surface.gesture.learn", {"mode": mode, "phase": phase}, self._edited)

    def _save_gesture(self) -> None:
        name = self._learn_name.text().strip() or "gesture"
        self._ask("surface.gesture.learn", {"mode": "gesture", "phase": "save", "id": name, "spatial": self._spatial.isChecked()}, self._edited)

    def _name_button(self) -> None:
        row = self._button_list.currentRow()
        buttons = [item for item in self._state.get("buttons") or [] if isinstance(item, dict)]
        if row < 0 or row >= len(buttons):
            return
        code = buttons[row].get("code")
        if isinstance(code, int):
            self._configure({"buttonCode": code, "buttonName": self._button_name.text().strip()})

    def _remove_template(self) -> None:
        text = self._templates.currentItem().text() if self._templates.currentItem() is not None else ""
        ident = text.split(" ", 1)[0]
        if ident:
            self._ask("surface.gesture.template", {"op": "remove", "id": ident}, self._edited)

    def _add_map(self) -> None:
        body: dict[str, Any] = {
            "op": "set",
            "id": self._map_id.text().strip(),
            "command": str(self._map_command.currentData() or ""),
            "context": self._map_context.text().strip() or "global",
        }
        device = str(self._map_device.currentData() or "")
        if device:
            body["device"] = device
        self._ask("surface.gesture.map", body, self._edited)

    def _remove_map(self) -> None:
        text = self._maps.currentItem().text() if self._maps.currentItem() is not None else ""
        ident = text.split(" ", 1)[0]
        context = "global"
        if "[" in text and text.endswith("]"):
            context = text[text.rfind("[") + 1 : -1] or "global"
        body: dict[str, Any] = {"op": "remove", "id": ident, "context": context}
        if " @" in text:
            body["device"] = text.split(" @", 1)[1].split(" ", 1)[0]
        if ident:
            self._ask("surface.gesture.map", body, self._edited)

    def _add_combo(self) -> None:
        roles: list[int] = []
        for part in self._combo_roles.text().replace(" ", "").split(","):
            if part.isdigit():
                roles.append(int(part))
        kind = str(self._combo_trigger.currentData() or "chord")
        trigger = "hold" if kind == "chord" and self._combo_hold.isChecked() else kind
        context = self._map_context.text().strip() or "global"
        modifiers = sum(bit for bit, check in self._combo_modifiers.items() if check.isChecked())
        body: dict[str, Any] = {
            "op": "set",
            "roles": roles,
            "modifiers": modifiers,
            "command": str(self._combo_command.currentData() or ""),
            "context": context,
            "trigger": trigger,
        }
        gesture = self._combo_gesture.text().strip()
        if trigger in ("wheel", "rocker", "gesture") and gesture:
            body["gesture"] = gesture
        if trigger in ("wheel", "rocker") and self._combo_timeout.value() > 0:
            body["timeoutMs"] = self._combo_timeout.value()
        if trigger == "wheel":
            body["wheel"] = str(self._combo_wheel.currentData() or "up")
        if trigger == "rocker":
            body["activation"] = "release" if self._combo_release.isChecked() else "press"
        if trigger == "area":
            body["area"] = str(self._combo_area.currentData() or "select")
            del body["command"]
        self._ask("surface.gesture.combo", body, self._edited)

    def _remove_combo(self) -> None:
        row = self._combo_list.currentRow()
        rows = [item for item in self._state.get("combinations") or [] if isinstance(item, dict)]
        if 0 <= row < len(rows) and isinstance(rows[row].get("trigger"), str):
            combo = rows[row]
            body = {"op": "remove", "roles": combo.get("roles") or [], "modifiers": combo.get("modifiers") or 0, "context": combo.get("context") or "global"}
            for key in ("trigger", "wheel", "gesture", "area"):
                if combo.get(key):
                    body[key] = combo[key]
            self._ask("surface.gesture.combo", body, self._edited)
            return
        text = self._combo_list.currentItem().text() if self._combo_list.currentItem() is not None else ""
        key = text.split(" ", 1)[0]
        roles: list[int] = []
        modifiers = 0
        trigger = "hold" if f"· {gesture_word('combo', 'hold')}" in text or "· hold" in text else "chord"
        context = "global"
        if "[" in text and text.endswith("]"):
            context = text[text.rfind("[") + 1 : -1] or "global"
        if "+" in key:
            left, right = key.split("+", 1)
            roles = [int(part) for part in left.split(",") if part.isdigit()]
            if right.isdigit():
                modifiers = int(right)
        if (trigger == "hold" and len(roles) == 1) or len(roles) >= 2:
            self._ask(
                "surface.gesture.combo",
                {"op": "remove", "roles": roles, "modifiers": modifiers, "context": context, "trigger": trigger},
                self._edited,
            )

    def _profile(self, op: str) -> None:
        self._ask("surface.gesture.profile", {"op": op}, self._edited)

    def _load(self) -> None:
        self._ask("surface.gesture.profile", {"op": "load"}, self._edited)

    def _export(self) -> None:
        self._ask("surface.gesture.profile", {"op": "export"}, self._exported)

    def _exported(self, state: Any, _binary: Any) -> None:
        document = state.get("document") if isinstance(state, dict) else None
        self._export_document = document if isinstance(document, dict) else {}
        self._status.setText(tr("Export…"))

    def _import(self) -> None:
        document = getattr(self, "_export_document", None)
        if not isinstance(document, dict) or not document:
            self._status.setText(tr("Import…"))
            return
        self._ask("surface.gesture.profile", {"op": "import", "document": document}, self._edited)

    def _ask(self, command: str, params: dict[str, Any], reply: Any) -> None:
        engine = getattr(self._dialog, "engine", None)
        if engine is None:
            return
        engine.execute(command, params, on_reply=reply, on_error=self._failed)

    def _failed(self, message: str) -> None:
        self._status.setText(engine_error_text(message))

    def _commands(self, parent: QWidget, name: str) -> QComboBox:
        combo = QComboBox(parent)
        combo.setObjectName(name)
        self._command_combos.append(combo)
        self._fill_commands(combo)
        return combo

    def _fill_commands(self, combo: QComboBox) -> None:
        """The commands a gesture may run (MG0 decision 6, V-19 amendment); the choice is kept."""
        current = combo.currentData()
        source = getattr(self._dialog, "commands", None)
        rows = source() if callable(source) else []
        allowed = [row for row in rows if isinstance(row, tuple) and len(row) >= 2 and _rule_allows(self._rules, str(row[0]))]
        if not allowed:
            allowed = [(command, command) for command in _COMMANDS]
        combo.blockSignals(True)
        combo.clear()
        for command, label, *_rest in allowed:
            combo.addItem(str(label), str(command))
        index = combo.findData(current)
        if index >= 0:
            combo.setCurrentIndex(index)
        combo.blockSignals(False)

    def _check(self, parent: QWidget, name: str, label: str, slot: Any) -> QCheckBox:
        box = QCheckBox(label, parent)
        box.setObjectName(name)
        if slot is not None:
            box.toggled.connect(slot)
        return box

    def _button(self, parent: QWidget, name: str, label: str, slot: Any) -> QPushButton:
        button = QPushButton(label, parent)
        button.setObjectName(name)
        button.clicked.connect(lambda _checked=False: slot())
        return button

    def _note(self, parent: QWidget, text: str) -> QLabel:
        label = QLabel(text, parent)
        label.setWordWrap(True)
        return label


def _wheel_label(direction: object) -> str:
    labels = {"up": tr("Wheel up"), "down": tr("Wheel down"), "left": tr("Wheel left"), "right": tr("Wheel right")}
    return labels.get(str(direction), str(direction))


def _area_label(area: object) -> str:
    labels = {"select": tr("Select"), "add": tr("Add to selection"), "deselect": tr("Deselect")}
    return labels.get(str(area), str(area))


def _combo_suffix(combo: dict[str, Any]) -> str:
    trigger = combo.get("trigger")
    if trigger == "hold":
        return f" · {gesture_word('combo', 'hold')}"
    if trigger == "wheel":
        after = f" {fmt('after {gesture}', gesture=combo.get('gesture'))}" if combo.get("gesture") else ""
        return f" · {_wheel_label(combo.get('wheel'))}{after}"
    if trigger == "rocker":
        drawn = f" {combo.get('gesture')}" if combo.get("gesture") else ""
        return f" · {tr('rocker')}{drawn} ({gesture_word('activation', str(combo.get('activation') or 'press'))})"
    if trigger == "gesture":
        return f" · {tr('gesture')} {combo.get('gesture')}"
    if trigger == "area":
        return f" · {tr('area')} {_area_label(combo.get('area'))}"
    return ""


def _access_text(state: str) -> str:
    """MG7 E7 (plan 9.1, decision 6/17): the guidance for an access state."""
    if state == "flatpakNoInput":
        return tr("Flatpak has no access to input devices: flatpak override --user --device=input io.github.ubuntuokos.cfa4 (Flatpak 1.15.6 or newer).")
    if state == "noSysfs":
        return tr("The device list is not available.")
    if state == "noPermission":
        return tr("No permission to read this device: install CFA4's udev rule (uaccess) and plug it in again.")
    return ""


def _pair_warning(devices: list[dict[str, Any]]) -> str:
    """MG7 E7 (plan 9.4 M3): two connected, switched-on mice that pair the same Qt button."""
    owners: dict[int, int] = {}
    for device in devices:
        if not device.get("connected") or not device.get("enabled"):
            continue
        codes: set[int] = set()
        for pair in device.get("pairs") or []:
            if isinstance(pair, dict):
                qt = pair.get("qt")
                if isinstance(qt, int):
                    codes.add(qt)
        for qt in codes:
            owners[qt] = owners.get(qt, 0) + 1
    shared = sorted(code for code, count in owners.items() if count > 1)
    return tr("Two connected mice pair the same Qt button {code}; in one window its Qt copy cannot be told apart.").format(code=", ".join(str(c) for c in shared)) if shared else ""


def _evdev_mark_text(mark: dict[str, Any]) -> str:
    """MG7 E7 (decision 6/9, V-30): the Button Test line of an evdev-related button."""
    role = gesture_word("role", str(mark.get("logicalRole")))
    source = gesture_word("hand", str(mark.get("handSource")))
    text = f"evdev {mark.get('evdevName')} → Qt {mark.get('pairedQt') if mark.get('pairedQt') is not None else '—'} · {role} · {source}"
    if mark.get("duplicate") == "absorbed":
        text += f" · Δ {mark.get('deltaMs')} ms"
    if mark.get("handConflict"):
        text += " · " + tr("The two paths would give different roles.")
    return text


def _rule_allows(rules: dict[str, Any], command: str) -> bool:
    """Whether a gesture may run ``command``: the namespaces of MG0 decision 6 and the exact ids of
    its V-19 amendment (option C, 2026-11-29). Before the engine answers, only the namespaces."""
    namespaces = rules.get("namespaces") if isinstance(rules.get("namespaces"), list) else ["playback", "playhead", "window"]
    exact = [*(rules.get("targeted") or []), *(rules.get("free") or [])]
    if command in exact:
        return True
    head, _dot, rest = command.partition(".")
    return bool(rest) and head in (namespaces or [])


def _pointer_device(state: dict[str, Any]) -> dict[str, Any]:
    bindings = []
    for mapping in state.get("mappings") or []:
        if not isinstance(mapping, dict):
            continue
        bindings.append({
            "control": {"gesture": {"id": mapping.get("id")}},
            "command": mapping.get("command") or "",
            "context": "" if mapping.get("context") in (None, "global") else mapping.get("context"),
            "params": mapping.get("params") if isinstance(mapping.get("params"), dict) else None,
        })
    return {
        "device": POINTER,
        "enabled": bool(state.get("enabled")),
        "profile": "",
        "bindings": bindings,
        "gestures": [row for row in state.get("templates") or [] if isinstance(row, dict)],
        "mirrorErgonomic": bool(state.get("mirror")),
    }


def gesture_page(dialog: Any, parent: QWidget) -> GesturePage:
    return GesturePage(dialog, parent)
