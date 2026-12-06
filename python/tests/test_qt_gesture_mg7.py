"""Qt6 evdev device settings (CFA4-CONTROL-SURFACE-GESTURE-001, MG7 E7).

A stub stands in for the engine: the test checks that the per-device list comes from
``surface.devices`` ▸ ``pointers`` and the engine's ``evdevPath``, that every control sends
``surface.gesture.evdevDevice`` or ``surface.gesture.map`` with ``device``, that the old
single-device fields are only shown (owner decision t149u), that Button Test shows the evdev
fields (decision 6/9), and that the windows send ``activate``/``focus`` (decision 6/6). The
engine side is covered by the Rust tests.
"""

from __future__ import annotations

import copy
import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtCore, QtWidgets
else:
    QtCore = pytest.importorskip("PySide6.QtCore", exc_type=ImportError)
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.gesture_hud import GestureLayer  # noqa: E402
from cfa4_qt.panels.gesture_settings import _access_text, _evdev_mark_text, _pair_warning  # noqa: E402

from test_qt_control_surfaces import DEVICES, find  # noqa: E402
from test_qt_gesture_ui import GestureEngine, _dialog, _state  # noqa: E402

MOUSE = "evdev:0003:046d:c077:p:0000:00:14.0-3:i0:mouse"
OLD = "evdev:0003:046d:c077:p:0000:00:14.0-1:i0:mouse"
KEYBOARD = "evdev:0003:1532:008f:s:SN1:i2:keyboard"
GONE = "evdev:0003:1532:0084:s:XYZ:i0:mouse"


def _surfaces(access: str = "ok") -> dict[str, Any]:
    surfaces = copy.deepcopy(DEVICES)
    surfaces["pointerAccess"] = access
    surfaces["pointers"] = [
        {
            "device": MOUSE,
            "name": "Logitech USB Optical Mouse",
            "event": "event7",
            "kind": "mouse",
            "duplicate": False,
            "buttons": 5,
            "vendor": "046d",
            "product": "c077",
            "access": "ok",
            "enabled": False,
            "offer": OLD,
        },
        {
            "device": KEYBOARD,
            "name": "Razer Naga Pro Keyboard",
            "event": "event9",
            "kind": "keyboardInterface",
            "duplicate": False,
            "buttons": 120,
            "vendor": "1532",
            "product": "008f",
            "access": "noPermission",
            "enabled": True,
            "offer": None,
        },
    ]
    return surfaces


def _engine_device(device: str, **over: Any) -> dict[str, Any]:
    row: dict[str, Any] = {
        "device": device,
        "enabled": True,
        "connected": True,
        "keyboardLike": False,
        "learned": [275],
        "pairs": [{"evdevCode": 275, "qt": 8}],
        "hand": {
            "swap": None,
            "source": "unknown",
            "manual": None,
            "calibrated": None,
            "desktop": None,
            "conflict": False,
        },
        "middleEmulation": {"active": False},
        "ownProfile": False,
        "profileBindings": [],
        "driver": "evdev-pointer",
    }
    row.update(over)
    return row


class EvdevEngine(GestureEngine):
    def __init__(self, access: str = "ok") -> None:
        super().__init__()
        self.devices = _surfaces(access)
        self.gesture = _state(evdevPath={"devices": [_engine_device(KEYBOARD), _engine_device(GONE, connected=False)]})

    def _apply(self, command: str, params: dict[str, Any]) -> None:
        super()._apply(command, params)
        if command == "surface.gesture.evdevDevice":
            rows = self.gesture["evdevPath"]["devices"]
            row = next((r for r in rows if r["device"] == params["device"]), None)
            if row is None:
                row = _engine_device(params["device"], enabled=False)
                rows.append(row)
            if "enabled" in params:
                row["enabled"] = params["enabled"]
            if "swap" in params:
                row["hand"]["manual"] = {"auto": None, "swaps": True, "keeps": False}[params["swap"]]


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def _row(dialog: Any, device: str) -> int:
    rows = find(dialog, QtWidgets.QListWidget, "settings.controlSurfaces.gesture.input.evdev")
    for i in range(rows.count()):
        if rows.item(i).data(QtCore.Qt.ItemDataRole.UserRole) == device:
            return i
    raise AssertionError(device)


def test_the_device_list_merges_the_scan_and_the_stored_devices(app: Any) -> None:
    engine = EvdevEngine()
    dialog = _dialog(engine)
    rows = find(dialog, QtWidgets.QListWidget, "settings.controlSurfaces.gesture.input.evdev")
    assert rows.count() == 3, "two listed nodes and one stored, unplugged device (9.2 R6)"
    assert rows.item(_row(dialog, MOUSE)).checkState() == QtCore.Qt.CheckState.Unchecked
    assert rows.item(_row(dialog, KEYBOARD)).checkState() == QtCore.Qt.CheckState.Checked
    assert "event7" in rows.item(_row(dialog, MOUSE)).text()
    gone = rows.item(_row(dialog, GONE))
    assert gone.checkState() == QtCore.Qt.CheckState.Checked
    assert "unplugged" in gone.text()
    dialog.close()


def test_switching_a_device_sends_the_per_device_command(app: Any) -> None:
    engine = EvdevEngine()
    dialog = _dialog(engine)
    rows = find(dialog, QtWidgets.QListWidget, "settings.controlSurfaces.gesture.input.evdev")
    rows.item(_row(dialog, MOUSE)).setCheckState(QtCore.Qt.CheckState.Checked)
    assert ("surface.gesture.evdevDevice", {"device": MOUSE, "enabled": True}) in engine.sent
    rows.item(_row(dialog, KEYBOARD)).setCheckState(QtCore.Qt.CheckState.Unchecked)
    assert ("surface.gesture.evdevDevice", {"device": KEYBOARD, "enabled": False}) in engine.sent
    assert not any(
        name == "surface.gesture.configure" and ("evdevRequested" in p or "evdevDevice" in p) for name, p in engine.sent
    )
    dialog.close()


def test_swap_calibration_and_the_r3_take_over(app: Any) -> None:
    engine = EvdevEngine()
    dialog = _dialog(engine)
    rows = find(dialog, QtWidgets.QListWidget, "settings.controlSurfaces.gesture.input.evdev")
    rows.setCurrentRow(_row(dialog, MOUSE))
    offer = find(dialog, QtWidgets.QLabel, "settings.controlSurfaces.gesture.input.offer")
    assert not offer.isHidden() and OLD in offer.text()
    find(dialog, QtWidgets.QPushButton, "settings.controlSurfaces.gesture.input.takeOver").click()
    assert ("surface.gesture.evdevDevice", {"device": MOUSE, "takeOver": OLD}) in engine.sent
    rows.setCurrentRow(_row(dialog, KEYBOARD))
    swap = find(dialog, QtWidgets.QComboBox, "settings.controlSurfaces.gesture.input.swap")
    swap.setCurrentIndex(swap.findData("swaps"))
    swap.activated.emit(swap.currentIndex())
    assert ("surface.gesture.evdevDevice", {"device": KEYBOARD, "swap": "swaps"}) in engine.sent
    assert swap.currentData() == "swaps", "the engine's manual swap is shown back"
    find(dialog, QtWidgets.QPushButton, "settings.controlSurfaces.gesture.input.calibrate").click()
    assert ("surface.gesture.learn", {"mode": "button", "phase": "begin"}) in engine.sent
    dialog.close()


def test_a_keyboard_interface_shows_the_warning_the_rule_and_the_permission_guidance(app: Any) -> None:
    engine = EvdevEngine()
    dialog = _dialog(engine)
    rows = find(dialog, QtWidgets.QListWidget, "settings.controlSurfaces.gesture.input.evdev")
    rows.setCurrentRow(_row(dialog, KEYBOARD))
    assert not find(dialog, QtWidgets.QLabel, "settings.controlSurfaces.gesture.input.keyboardWarning").isHidden()
    rule = find(dialog, QtWidgets.QLineEdit, "settings.controlSurfaces.gesture.input.rule")
    assert rule.isReadOnly()
    assert (
        'ATTRS{idVendor}=="1532", ATTRS{idProduct}=="008f", ENV{ID_INPUT_KEYBOARD}=="1", TAG+="uaccess"' in rule.text()
    )
    access = find(dialog, QtWidgets.QLabel, "settings.controlSurfaces.gesture.input.access")
    assert "udev" in access.text() and not access.isHidden()
    rows.setCurrentRow(_row(dialog, MOUSE))
    assert find(dialog, QtWidgets.QLabel, "settings.controlSurfaces.gesture.input.keyboardWarning").isHidden()
    assert rule.isHidden()
    dialog.close()


def test_the_global_access_states_have_guidance(app: Any) -> None:
    engine = EvdevEngine("flatpakNoInput")
    dialog = _dialog(engine)
    access = find(dialog, QtWidgets.QLabel, "settings.controlSurfaces.gesture.input.access")
    assert "--device=input" in access.text() and not access.isHidden()
    dialog.close()
    assert _access_text("ok") == ""
    assert _access_text("noSysfs")


def test_the_old_single_device_fields_are_shown_read_only(app: Any) -> None:
    engine = EvdevEngine()
    engine.gesture.update(evdevRequested=True, evdevDevice="event5")
    dialog = _dialog(engine)
    legacy = find(dialog, QtWidgets.QLabel, "settings.controlSurfaces.gesture.input.legacy")
    assert "event5" in legacy.text() and not legacy.isHidden()
    plain = EvdevEngine()
    other = _dialog(plain)
    assert find(other, QtWidgets.QLabel, "settings.controlSurfaces.gesture.input.legacy").isHidden()
    other.close()
    dialog.close()


def test_a_mapping_can_go_to_one_evdev_mouse(app: Any) -> None:
    engine = EvdevEngine()
    engine.gesture["evdevPath"]["devices"][0]["profileBindings"] = [
        {"id": "direction.up", "context": "Timeline", "command": "playhead.start"}
    ]
    dialog = _dialog(engine)
    maps = find(dialog, QtWidgets.QListWidget, "settings.controlSurfaces.gesture.mappings")
    texts = [maps.item(i).text() for i in range(maps.count())]
    assert f"direction.up → playhead.start @{KEYBOARD} [Timeline]" in texts
    device = find(dialog, QtWidgets.QComboBox, "settings.controlSurfaces.gesture.mapDevice")
    device.setCurrentIndex(device.findData(MOUSE))
    find(dialog, QtWidgets.QLineEdit, "settings.controlSurfaces.gesture.mapGesture").setText("direction.right")
    find(dialog, QtWidgets.QPushButton, "settings.controlSurfaces.gesture.mapAdd").click()
    sent = [p for name, p in engine.sent if name == "surface.gesture.map"]
    assert sent[-1] == {
        "op": "set",
        "id": "direction.right",
        "command": "playback.toggle",
        "context": "global",
        "device": MOUSE,
    }
    texts = [maps.item(i).text() for i in range(maps.count())]
    maps.setCurrentRow(texts.index(f"direction.up → playhead.start @{KEYBOARD} [Timeline]"))
    find(dialog, QtWidgets.QPushButton, "settings.controlSurfaces.gesture.mapRemove").click()
    sent = [p for name, p in engine.sent if name == "surface.gesture.map"]
    assert sent[-1] == {"op": "remove", "id": "direction.up", "context": "Timeline", "device": KEYBOARD}
    dialog.close()


def test_button_test_shows_the_evdev_fields_and_two_mice_sharing_a_pair_warn(app: Any) -> None:
    engine = EvdevEngine()
    engine.gesture["evdevButton"] = {
        "path": "evdev",
        "device": KEYBOARD,
        "evdevCode": 275,
        "evdevName": "BTN_SIDE",
        "pairedQt": 8,
        "duplicate": "absorbed",
        "deltaMs": 3.0,
        "logicalRole": "learned",
        "handSource": "desktop",
        "handConflict": True,
    }
    engine.gesture["evdevPath"]["devices"].append(_engine_device(MOUSE))
    dialog = _dialog(engine)
    line = find(dialog, QtWidgets.QLabel, "settings.controlSurfaces.gesture.testEvdev").text()
    assert "BTN_SIDE" in line and "Qt 8" in line and "learned" in line and "desktop" in line and "3.0 ms" in line
    assert "different roles" in line
    warning = find(dialog, QtWidgets.QLabel, "settings.controlSurfaces.gesture.input.pairWarning").text()
    assert "8" in warning
    dialog.close()
    assert _pair_warning([_engine_device(MOUSE), _engine_device(KEYBOARD, connected=False)]) == ""
    assert "Qt —" in _evdev_mark_text(
        {"evdevName": "BTN_EXTRA", "pairedQt": None, "logicalRole": "learned", "handSource": "unknown"}
    )


def test_the_main_window_and_preferences_send_activate_and_focus(app: Any) -> None:
    engine = EvdevEngine()
    dialog = _dialog(engine)
    dialog.show()
    QtWidgets.QApplication.sendEvent(dialog, QtCore.QEvent(QtCore.QEvent.Type.WindowActivate))
    QtWidgets.QApplication.sendEvent(dialog, QtCore.QEvent(QtCore.QEvent.Type.WindowDeactivate))
    samples = [p.get("op") for name, p in engine.sent if name == "surface.gesture.sample"]
    assert samples[-2:] == ["activate", "focus"]
    dialog.close()

    window = QtWidgets.QMainWindow()
    window.resize(200, 100)
    layer_engine = EvdevEngine()
    GestureLayer(window, layer_engine)
    QtWidgets.QApplication.sendEvent(window, QtCore.QEvent(QtCore.QEvent.Type.WindowActivate))
    QtWidgets.QApplication.sendEvent(window, QtCore.QEvent(QtCore.QEvent.Type.WindowDeactivate))
    ops = [p.get("op") for name, p in layer_engine.sent if name == "surface.gesture.sample"]
    # the window and the application filter both see the event; a repeated signal is harmless
    assert "activate" in ops and ops[-1] == "focus", ("unarmed too: the evdev gate needs the signal", ops)
    assert max(i for i, op in enumerate(ops) if op == "activate") < ops.index("focus")
    window.close()
