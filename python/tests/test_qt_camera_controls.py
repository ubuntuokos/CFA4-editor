"""The camera controls panel (CFA4-PRO-CAMERA-SYSTEM-001 P3) against a fake engine: the widgets
follow the control list, a change is one ``devices.camera.control.set``, profiles are saved,
applied and removed, and the restorer reports what was not applied.
"""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.panels.camera_controls import CameraControlsPanel, CameraRestorer, CameraSurfaceFeed, sandbox_without_cameras, snap  # noqa: E402

CONTROLS: list[dict[str, Any]] = [
    {"id": 1, "name": "Brightness", "kind": "integer", "min": 0, "max": 100, "step": 10, "value": 50},
    {"id": 2, "name": "Auto Exposure", "kind": "boolean", "value": 1},
    {"id": 3, "name": "Exposure", "kind": "integer", "min": 1, "max": 5000, "step": 1, "value": 200, "inactive": True},
    {"id": 4, "name": "Power Line", "kind": "menu", "value": 1, "menu": [{"index": 0, "label": "Off"}, {"index": 1, "label": "50 Hz"}]},
    {"id": 5, "name": "Reset Pan", "kind": "button"},
]


class Engine:
    running = True

    def __init__(self) -> None:
        self.sent: list[tuple[str, dict[str, Any]]] = []
        self.profiles: list[dict[str, Any]] = []
        self.fail: set[str] = set()

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        p = params or {}
        self.sent.append((command, p))
        if command in self.fail:
            on_error("the camera is busy")
            return len(self.sent)
        if command == "devices.camera.profile.save":
            self.profiles.append({"name": p["name"], "restoreOnReconnect": False})
        if command == "devices.camera.profile.remove":
            self.profiles = [x for x in self.profiles if x["name"] != p["name"]]
        answers: dict[str, Any] = {
            "devices.camera.list": {"cameras": [{"id": "a", "name": "Cam A"}, {"id": "b", "name": "Cam B", "node": "/dev/video2"}]},
            "devices.camera.controls": {"controls": CONTROLS},
            "devices.camera.profile.list": {"profiles": list(self.profiles)},
            "devices.camera.profile.apply": {"complete": False, "results": [{"name": "Exposure", "status": "unavailable", "message": "set automatically"},
                                                                          {"name": "Brightness", "status": "applied"}]},
            "devices.camera.profile.restore": {"restored": [{"profile": "stage", "complete": False, "message": "gone"}]},
        }
        on_reply(answers.get(command, {}), None)
        return len(self.sent)

    def last(self, command: str) -> dict[str, Any]:
        return next(p for c, p in reversed(self.sent) if c == command)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def find(w: Any, kind: Any, name: str) -> Any:
    found = w.findChild(kind, name)
    assert found is not None, name
    return found


def control(panel: CameraControlsPanel, kind: Any, n: int) -> Any:
    return find(panel, kind, f"camera.controls.control.{n}")


def test_snap() -> None:
    assert (snap(34, 0, 100, 10), snap(36, 0, 100, 10), snap(200, 0, 95, 10), snap(-5, 1, 9, 2)) == (30, 40, 90, 1)


def test_the_widgets_follow_the_control_list(app: Any) -> None:
    engine = Engine()
    panel = CameraControlsPanel(None, engine, ("/dev/video2",))
    panel.load()
    assert panel.camera_id() == "b"
    assert control(panel, QtWidgets.QCheckBox, 2).isChecked()
    assert not control(panel, QtWidgets.QWidget, 3).isEnabled(), "set automatically"
    spin = control(panel, QtWidgets.QWidget, 1).findChild(QtWidgets.QSpinBox)
    spin.setValue(73)
    assert engine.last("devices.camera.control.set") == {"device": "b", "control": 1, "value": 70}
    control(panel, QtWidgets.QCheckBox, 2).click()
    assert engine.last("devices.camera.control.set")["value"] == 0
    combo = control(panel, QtWidgets.QComboBox, 4)
    combo.activated.emit(0)
    assert engine.last("devices.camera.control.set") == {"device": "b", "control": 4, "value": 0}
    control(panel, QtWidgets.QPushButton, 5).click()
    assert engine.last("devices.camera.control.set")["control"] == 5


def test_a_refused_value_is_shown_and_the_list_read_again(app: Any) -> None:
    engine = Engine()
    panel = CameraControlsPanel(None, engine)
    panel.load()
    engine.fail.add("devices.camera.control.set")
    control(panel, QtWidgets.QCheckBox, 2).click()
    assert find(panel, QtWidgets.QLabel, "camera.controls.message").text() == "the camera is busy"
    assert engine.sent[-1][0] == "devices.camera.controls"


def test_profiles(app: Any) -> None:
    engine = Engine()
    panel = CameraControlsPanel(None, engine)
    panel.load()
    apply = find(panel, QtWidgets.QPushButton, "camera.controls.profile.apply")
    assert not apply.isEnabled()
    panel.save_profile("stage")
    assert engine.last("devices.camera.profile.save") == {"name": "stage", "device": "a"}
    assert apply.isEnabled()
    apply.click()
    assert engine.last("devices.camera.profile.apply") == {"name": "stage", "device": "a"}
    text = find(panel, QtWidgets.QLabel, "camera.controls.message").text()
    assert "Exposure: set automatically" in text and "Brightness" not in text
    find(panel, QtWidgets.QCheckBox, "camera.controls.profile.restore").click()
    assert engine.last("devices.camera.profile.set") == {"name": "stage", "restoreOnReconnect": True}
    panel.remove_profile("stage")
    assert not apply.isEnabled()


def test_the_restorer_reports_what_failed(app: Any) -> None:
    engine, said = Engine(), list[str]()
    CameraRestorer(None, engine, said.append).restore()
    assert said == ["stage: gone"]


def test_a_surface_keeps_one_write_under_way(app: Any) -> None:
    waiting: list[Any] = []
    sent: list[dict[str, Any]] = []

    class Slow:
        def execute(self, _c: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> int:
            sent.append(params)
            waiting.append(on_reply)
            return len(sent)

    feed = CameraSurfaceFeed(None, Slow(), lambda _t: None)
    for position in (0.1, 0.2, 0.3):
        feed.push({"control": 1, "position": position})
    for _ in range(3):
        feed.push({"control": 2, "delta": 0.01})
    while waiting:
        waiting.pop()({})
    assert [p.get("position") for p in sent] == [0.1, 0.3, None]
    assert round(sent[-1]["delta"], 6) == 0.03


def test_camera_targets_round_trip() -> None:
    from cfa4_qt.panels.settings import binding_key, value_params, value_targets

    key = "devices.camera.control.set|10094861"
    assert key in dict(value_targets())
    command, _, what = key.partition("|")
    assert binding_key({"command": command, "params": value_params(command, what)}) == key


def test_a_button_applies_a_profile_and_reports_what_failed(app: Any) -> None:
    from cfa4_qt.panels.settings import binding_key, profile_targets, value_params

    key = profile_targets(["stage"])[0][0]
    command, _, what = key.partition("|")
    params = value_params(command, what)
    assert params == {"name": "stage"}
    assert binding_key({"command": command, "params": params}) == key
    engine, said = Engine(), list[str]()
    CameraSurfaceFeed(app, engine, said.append).apply_profile(params)
    assert engine.last("devices.camera.profile.apply") == {"name": "stage"}
    assert said == ["Exposure: set automatically"]


def test_a_sandbox_without_video_nodes_is_named(tmp_path: Any) -> None:
    (tmp_path / "dev").mkdir()
    assert not sandbox_without_cameras(str(tmp_path))
    (tmp_path / ".flatpak-info").write_text("[Application]\n")
    assert sandbox_without_cameras(str(tmp_path))
    (tmp_path / "dev" / "video0").touch()
    assert not sandbox_without_cameras(str(tmp_path))


def test_a_camera_known_only_by_its_number_is_marked(app: Any) -> None:
    class Unstable(Engine):
        def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
            if command == "devices.camera.list":
                on_reply({"cameras": [{"id": "/dev/video0", "name": "Old", "stable": False}, {"id": "a", "name": "Cam A", "stable": True}]}, None)
                return 0
            return super().execute(command, params, on_reply, on_error)

    panel = CameraControlsPanel(None, Unstable())
    panel.load()
    note = find(panel, QtWidgets.QLabel, "camera.controls.unstable")
    assert not note.isHidden()
    find(panel, QtWidgets.QComboBox, "camera.controls.device").setCurrentIndex(1)
    assert note.isHidden()
