"""Tools ▸ 3D Tools ▸ 3D Assets… (CFA4-OPENUSD-3D-001, U1-A6): the panel only calls ``scene3d.*``
engine commands. A fake engine checks the requests and the list, the route, the unsupported report,
the dependency flags and the relink consent; automation ids are checked by name."""

from __future__ import annotations

import os
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from PySide6 import QtCore, QtTest, QtWidgets  # noqa: E402

from cfa4_qt.panels.scene3d_panel import Scene3dPanel, open_scene3d  # noqa: E402
from cfa4_qt.panels.scene3d_validate import Scene3dValidateDialog  # noqa: E402
from cfa4_qt.panels.scene3d_view import TICKS_PER_SECOND, Scene3dViewDialog  # noqa: E402


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


class FakeEngine:
    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.assets: list[dict[str, Any]] = []
        self.differs = False
        self.check_status = "ok"
        self.clips: list[dict[str, Any]] = []

    def execute(
        self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None
    ) -> int:
        p = params or {}
        self.calls.append((command, p))
        reply: Any = {}
        if command == "scene3d.list":
            reply = {"assets": self.assets}
        elif command == "scene3d.import":
            self.assets.append(
                {
                    "id": 5,
                    "name": "ship",
                    "format": "gltf",
                    "route": "A",
                    "summary": {"triangles": 12, "cameras": 2, "animations": 1},
                    "unsupported": [{"code": "skin", "detail": "skinned meshes are not interpreted"}],
                    "dependencies": [{"uri": "ship.bin", "missing": False}, {"uri": "tex.png", "missing": True}],
                }
            )
        elif command == "scene3d.setRoute":
            self.assets[0]["route"] = p["route"]
        elif command == "scene3d.check":
            reply = {"results": [{"id": 5, "status": self.check_status}]}
        elif command == "scene3d.relink":
            if self.differs and not p.get("accept"):
                if on_error:
                    on_error("the file differs from the one imported (SHA-256)")
                return 0
        elif command == "scene3d.export":
            reply = {
                "written": bool(p.get("accept")),
                "loss": [{"code": "units", "detail": "no unit is stored"}],
                "files": ["/o/ship.stl"],
            }
        elif command == "scene3d.clipList":
            reply = {"clips": self.clips}
        elif command == "scene3d.clipAdd":
            self.clips.append({"id": 9, "name": "ship clip", "asset": p["asset"], "camera": p["camera"],
                               "animation": p["animation"], "duration": p["duration"], "loop": p["loop"]})
        elif command == "scene3d.clipSet":
            self.clips[0].update({k: p[k] for k in ("camera", "animation", "duration", "loop")})
        elif command == "scene3d.clipRemove":
            self.clips.clear()
        elif command == "scene3d.clipPlace":
            reply = {"id": p["id"], "clip": 31}
        elif command == "scene3d.clipRender":
            from PySide6.QtGui import QImage

            img = QImage(8, 6, QImage.Format.Format_RGB32)
            img.fill(0xFF336699)
            img.save(p["out"])
            reply = {"rendered": True, "engine": "builtin", "width": 8, "height": 6, "coveredPixels": 17}
        elif command == "scene3d.clipPreview":
            reply = {"inside": True, "animationSeconds": 1.5, "route": "A", "rendered": False}
        elif command == "scene3d.remove":
            self.assets.clear()
        if on_reply:
            on_reply(reply, None)
        return 0


class FakeWindow(QtWidgets.QMainWindow):
    def __init__(self) -> None:
        super().__init__()
        self.engine = FakeEngine()


@pytest.fixture
def win(app: Any) -> Any:
    w = FakeWindow()
    yield w
    w.close()
    w.deleteLater()
    app.sendPostedEvents(None, QtCore.QEvent.Type.DeferredDelete)


def test_empty_project_shows_a_hint_and_no_asset_controls(app: Any, win: FakeWindow) -> None:
    d = Scene3dPanel(win, win)
    assert not d.hint.isHidden()
    assert d.current_asset() is None
    assert not d.relink_button.isEnabled() and not d.remove_button.isEnabled() and not d.route.isEnabled()
    for name in ("scene3d.assets", "scene3d.import", "scene3d.route", "scene3d.unsupported", "scene3d.dependencies"):
        assert d.findChild(QtWidgets.QWidget, name) is not None, name


def test_import_lists_report_and_dependencies(app: Any, win: FakeWindow) -> None:
    d = open_scene3d(win)
    assert open_scene3d(win) is d, "one panel per window"
    d.run_import("/x/ship.gltf")
    assert ("scene3d.import", {"path": "/x/ship.gltf"}) in win.engine.calls
    assert d.hint.isHidden()
    st = d.ui_state()
    assert st["current"] == 5
    assert st["unsupported"] == ["skinned meshes are not interpreted"]
    assert st["dependencies"][0] == "ship.bin" and "tex.png" in st["dependencies"][1]
    assert d.route.isEnabled()


def test_route_switch_and_check_status(app: Any, win: FakeWindow) -> None:
    d = open_scene3d(win)
    d.run_import("/x/ship.gltf")
    d.route.setCurrentIndex(d.route.findData("B"))
    d._route_chosen()
    assert ("scene3d.setRoute", {"id": 5, "route": "B"}) in win.engine.calls
    assert d.ui_state()["assets"][0]["route"] == "B"
    win.engine.check_status = "changed"
    d.run_check()
    assert d.ui_state()["assets"][0]["status"] == "changed"
    assert "Changed since import" in d.assets.item(0).text()


def test_relink_needs_consent_and_remove_clears(app: Any, win: FakeWindow) -> None:
    d = open_scene3d(win)
    d.run_import("/x/ship.gltf")
    win.engine.differs = True
    d.run_relink("/y/other.gltf", accept=False)
    assert "differs" in d.status.text()
    assert win.engine.calls[-1] == ("scene3d.relink", {"id": 5, "path": "/y/other.gltf"})
    d.run_remove()
    assert d.assets.count() == 0 and not d.hint.isHidden()


def test_export_needs_the_report_for_the_same_settings(app: Any, win: FakeWindow) -> None:
    d = open_scene3d(win)
    d.run_import("/x/ship.gltf")
    dlg = d.open_export()
    assert dlg is not None
    dlg.set_ui_state({"format": "stl", "folder": "/o", "overwrite": True})
    assert not dlg.export_button.isEnabled(), "no report shown yet"
    dlg.run_export()
    assert not [c for c in win.engine.calls if c[0] == "scene3d.export"], "nothing is sent without the report"
    dlg.show_report()
    assert win.engine.calls[-1] == (
        "scene3d.export",
        {"id": 5, "format": "stl", "dir": "/o", "name": "ship", "overwrite": True},
    )
    assert dlg.ui_state()["report"] == ["no unit is stored"] and dlg.export_button.isEnabled()
    dlg.set_ui_state({"format": "obj"})
    assert not dlg.export_button.isEnabled(), "other settings need their own report"
    dlg.set_ui_state({"format": "stl"})
    dlg.show_report()
    dlg.run_export()
    assert win.engine.calls[-1][1]["accept"] is True
    assert "/o/ship.stl" in dlg.status.text()


def test_clips_pick_camera_and_animation_through_engine_commands(app: Any, win: FakeWindow) -> None:
    d = open_scene3d(win)
    for name in ("scene3d.clips", "scene3d.clipCamera", "scene3d.clipAnimation", "scene3d.clipDuration", "scene3d.clipLoop",
                 "scene3d.clipAdd", "scene3d.clipApply", "scene3d.clipPreview", "scene3d.clipRender", "scene3d.previewEngine",
                 "scene3d.picture", "scene3d.clipPlace", "scene3d.clipRemove"):
        assert d.findChild(QtWidgets.QWidget, name) is not None, name
    assert not d.clip_add_button.isEnabled(), "no asset, no clip"
    d.run_import("/x/ship.gltf")
    assert d.clip_add_button.isEnabled() and not d.clip_apply_button.isEnabled()
    assert d.clip_camera.count() == 3 and d.clip_animation.count() == 2, "None plus the file's picks"
    d.clip_camera.setCurrentIndex(d.clip_camera.findData(1))
    d.clip_animation.setCurrentIndex(d.clip_animation.findData(0))
    d.clip_duration.setValue(2.0)
    d.run_clip_add()
    assert win.engine.calls[-3] == ("scene3d.clipAdd", {"asset": 5, "camera": 1, "animation": 0,
                                                        "duration": 2 * 254_016_000_000, "loop": False})
    assert d.clips.count() == 1 and d.clip_apply_button.isEnabled()
    d.clip_loop.setChecked(True)
    d.run_clip_apply()
    sent = [c for c in win.engine.calls if c[0] == "scene3d.clipSet"]
    assert sent and sent[-1][1]["loop"] is True
    d.run_clip_preview(0)
    assert "1.500" in d.status.text()
    assert d.ui_state()["clips"][0]["camera"] == 1
    assert d.clip_place_button.isEnabled() and d.clip_render_button.isEnabled()
    assert d.preview_engine.count() == 1 and d.preview_engine.currentData() == "builtin" and not d.preview_engine.isEnabled()
    d.run_clip_render(0)
    rendered = [c for c in win.engine.calls if c[0] == "scene3d.clipRender"]
    assert rendered and rendered[-1][1]["id"] == 9 and rendered[-1][1]["out"].endswith("cfa4-3d-clip-9.png")
    assert "17" in d.status.text(), "the engine's pixel count is shown"
    assert not d.picture.pixmap().isNull(), "the picture is shown"
    d.run_clip_place()
    placed = [c for c in win.engine.calls if c[0] == "scene3d.clipPlace"]
    assert placed == [("scene3d.clipPlace", {"id": 9})], "the clip goes on the timeline"
    d.run_clip_remove()
    assert d.clips.count() == 0 and not d.clip_remove_button.isEnabled()


def test_validate_shows_skeleton_and_findings_and_saves_the_report_unchanged(app: Any, tmp_path: Any) -> None:
    text = '{\n  "profile": "technical"\n}\n'

    class Engine(FakeEngine):
        def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
            self.calls.append((command, params or {}))
            rules = [
                {"id": "skin.weight-sum", "status": "FAIL", "findings": [{"element": "Body, vertex 0", "reason": "bad"}]},
                {"id": "animation.time", "status": "NOT_VERIFIABLE", "findings": []},
            ]
            joints = [{"node": 1, "name": "hip", "parent": None}, {"node": 2, "name": "knee", "parent": 1}]
            on_reply({"report": {"rules": rules}, "reportText": text, "joints": joints, "changed": False}, None)
            return 1

    engine = Engine()
    dlg = Scene3dValidateDialog(engine, 5)
    dlg.run()
    assert engine.calls == [("scene3d.validate", {"id": 5})]
    state = dlg.ui_state()
    assert state["skeleton"] == [["hip"]]
    assert [r[0] for r in state["rules"]] == ["skin.weight-sum", "animation.time"]
    target = tmp_path / "report.json"
    dlg.save(str(target))
    assert target.read_bytes() == text.encode()
    dlg.close()


def test_humanoid_profile_assigns_roles_and_stores_them_before_checking_again(app: Any) -> None:
    class Engine(FakeEngine):
        def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
            self.calls.append((command, params or {}))
            data = {"report": {"rules": []}, "reportText": "{}", "nodes": ["hips", "neck"], "bones": ["hips", "head"]}
            data["humanoid"] = {"roles": {"head": 1}, "bend_degrees": 20.0}
            on_reply(data, None)
            return 1

    engine = Engine()
    dlg = Scene3dValidateDialog(engine, 5)
    dlg.profile.setCurrentIndex(1)
    assert engine.calls == [("scene3d.validate", {"id": 5, "profile": "humanoid"})]
    state = dlg.ui_state()
    assert state["roles"] == {"hips": None, "head": 1} and state["bendDegrees"] == 20.0
    dlg.apply_button.click()
    command, params = engine.calls[1]
    assert command == "scene3d.setHumanoid"
    assert params["roles"] == {"hips": None, "head": 1} and params["forward"] == [0.0, 0.0, 1.0]
    assert engine.calls[2][0] == "scene3d.validate"
    dlg.close()


def test_the_3d_view_asks_for_frames_and_shows_them(app: Any) -> None:
    win = FakeWindow()
    frames: list[tuple[dict[str, Any], Any]] = []

    def call(method: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> int:
        assert method == "viewport3d.render"
        frames.append((params, on_reply))
        return 0

    win.engine.call = call  # type: ignore[attr-defined]
    panel = open_scene3d(win)
    panel.view_button.click()
    view = panel.view_dialog
    assert view is not None and view.objectName() == "dialog.scene3d.view"
    assert frames[0][0]["orbit"] == {"yaw": 0.0, "pitch": 0.0, "zoom": 1.0}

    # while a frame is on its way only the newest wish is sent afterwards
    view.turn(10.0, 500.0)
    view.zoom_by(2.0)
    view.time.setValue(1.5)
    assert len(frames) == 1
    reply = {"w": 16, "h": 16, "warnings": [{"asset": 1, "code": "static-pose"}, {"code": "unknown"}, "junk"]}
    frames[0][1](reply, bytes([200]) * (16 * 16 * 4))
    assert view.surface.pixmap().width() == 16
    assert view.warnings.text() == "Shown without animation"
    assert len(frames) == 2
    assert frames[1][0]["orbit"] == {"yaw": 10.0, "pitch": 85.0, "zoom": 2.0}
    assert frames[1][0]["time"] == round(1.5 * TICKS_PER_SECOND)

    frames[1][1]({"w": 4, "h": 4}, b"short")  # a wrong size draws nothing
    view.project_camera.setChecked(True)
    assert "orbit" not in frames[2][0]
    frames[2][1]({}, None)
    view.set_ui_state({"yaw": float("nan"), "zoom": 99, "projectCamera": False})
    assert view.ui_state()["yaw"] == 10.0 and view.ui_state()["zoom"] == 20.0
    for name in ("surface", "projectCamera", "time", "refresh", "close"):
        assert view.findChild(QtWidgets.QWidget, f"scene3d.view.{name}") is not None


def test_a_repeated_import_and_removed_references_are_told(app: Any) -> None:
    win = FakeWindow()
    replies = {"scene3d.import": {"id": 5, "existing": True}, "scene3d.check": {"results": [], "danglingNodes": ["n"]}}
    real = win.engine.execute

    def execute(command: str, params: Any = None, on_reply: Any = None, on_error: Any = None) -> int:
        if command in replies:
            on_reply(replies[command], None)
            return 0
        return real(command, params, on_reply, on_error)

    win.engine.execute = execute  # type: ignore[method-assign]
    panel = open_scene3d(win)
    panel.run_import("/a.glb")
    assert panel.status.text() == "This file is already in the project."
    panel.run_check()
    assert panel.status.text().endswith("Some scene objects refer to a removed asset.")


def test_the_3d_view_places_selects_and_moves_objects(app: Any) -> None:
    win = FakeWindow()
    calls: list[tuple[str, dict[str, Any]]] = []
    frames: list[dict[str, Any]] = []
    nodes: list[dict[str, Any]] = []

    def execute(command: str, params: Any = None, on_reply: Any = None, on_error: Any = None) -> int:
        calls.append((command, params))
        reply: Any = {}
        if command == "scene3d.snapshot":
            reply = {"scene": {"assets": [{"uuid": "a1", "name": "ship"}], "nodes": nodes}}
        elif command == "scene3d.addNode":
            nodes.append({"uuid": "n1", "name": params["name"], "transform": {"translation": [1, 2, 3]}})
            reply = {"uuid": "n1"}
        elif command == "scene3d.removeNode":
            nodes.clear()
        if on_reply:
            on_reply(reply, None)
        return 0

    def call(method: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> int:
        frames.append(params)
        on_reply({}, None)
        return 0

    win.engine.execute = execute  # type: ignore[method-assign]
    win.engine.call = call  # type: ignore[attr-defined]
    view = Scene3dViewDialog(win)
    view.reload()
    objects = view.objects
    assert not objects.remove_button.isEnabled() and objects.add_button.isEnabled()
    objects.add_button.click()
    assert ("scene3d.addNode", {"name": "ship", "assetUuid": "a1"}) in calls
    assert objects.selected_uuid() == "n1" and frames[-1]["selection"] == ["n1"]
    assert [b.value() for b in objects.fields["translation"]] == [1.0, 2.0, 3.0]
    assert [b.value() for b in objects.fields["scale"]] == [1.0, 1.0, 1.0]

    objects.fields["translation"][0].setValue(4.0)
    assert ("scene3d.setNode", {"uuid": "n1", "translation": [4.0, 2.0, 3.0]}) in calls
    objects.fields["rotation"][1].setValue(90.0)
    sent = [p for c, p in calls if c == "scene3d.setNode"][-1]["rotation"]
    assert sent == pytest.approx([0.0, 0.7071, 0.0, 0.7071], abs=1e-3)
    objects.visible.click()
    assert ("scene3d.setNode", {"uuid": "n1", "visible": False}) in calls
    objects.remove_button.click()
    assert objects.selected_uuid() is None and "selection" not in frames[-1]
    for name in ("list", "asset", "add", "visible", "remove", "translation.x"):
        assert view.findChild(QtWidgets.QWidget, f"scene3d.view.objects.{name}") is not None


def test_dragging_a_gizmo_handle_moves_the_object_once(app: Any) -> None:
    win = FakeWindow()
    calls: list[tuple[str, dict[str, Any]]] = []
    gizmo = {"origin": [320, 180], "tips": [[340, 180], [320, 160], None], "step": 2.0}

    def execute(command: str, params: Any = None, on_reply: Any = None, on_error: Any = None) -> int:
        calls.append((command, params))
        nodes = [{"uuid": "n1", "name": "ship", "transform": {"translation": [1, 2, 3]}}]
        if on_reply:
            on_reply({"scene": {"nodes": nodes}} if command == "scene3d.snapshot" else {}, None)
        return 0

    def call(method: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> int:
        on_reply({"w": 640, "h": 360, "gizmo": gizmo}, bytes(640 * 360 * 4))
        return 0

    win.engine.execute = execute  # type: ignore[method-assign]
    win.engine.call = call  # type: ignore[attr-defined]
    view = Scene3dViewDialog(win)
    view.reload()
    view.objects.list.setCurrentRow(0)
    surface = view.surface
    assert surface.gizmo is not None and surface.gizmo.vectors[2] is None
    view.show()
    app.processEvents()
    offset = surface.offset()

    def drag(start: tuple[float, float], end: tuple[float, float], cancel: bool = False) -> None:
        a = (offset + QtCore.QPointF(*start)).toPoint()
        b = (offset + QtCore.QPointF(*end)).toPoint()
        QtTest.QTest.mousePress(surface, QtCore.Qt.MouseButton.LeftButton, pos=a)
        QtTest.QTest.mouseMove(surface, b)
        if cancel:
            QtTest.QTest.keyClick(surface, QtCore.Qt.Key.Key_Escape)
        QtTest.QTest.mouseRelease(surface, QtCore.Qt.MouseButton.LeftButton, pos=b)

    def moves() -> list[dict[str, Any]]:
        return [p for c, p in calls if c == "scene3d.setNode"]

    drag((390, 180), (410, 190), cancel=True)
    assert moves() == [] and view.isVisible()
    drag((390, 180), (410, 190))  # the X handle, 20 px along an axis of 20 px per 2 units
    assert len(moves()) == 1 and moves()[0]["translation"] == pytest.approx([3.0, 2.0, 3.0])
    drag((320, 110), (320, 130))  # the Y handle, downwards
    assert moves()[-1]["translation"] == pytest.approx([1.0, 0.0, 3.0])
    drag((100, 100), (120, 100))  # empty space turns the view
    assert len(moves()) == 2 and view.yaw != 0.0
    view.close()


def test_the_3d_view_groups_objects(app: Any) -> None:
    win = FakeWindow()
    calls: list[tuple[str, dict[str, Any]]] = []
    nodes = [
        {"uuid": "c", "name": "wheel", "parent": "g"},
        {"uuid": "g", "name": "Group"},
        {"uuid": "o", "name": "other"},
    ]

    def execute(command: str, params: Any = None, on_reply: Any = None, on_error: Any = None) -> int:
        calls.append((command, params))
        if on_reply:
            on_reply({"scene": {"nodes": nodes}} if command == "scene3d.snapshot" else {}, None)
        return 0

    win.engine.execute = execute  # type: ignore[method-assign]
    win.engine.call = lambda *a, **k: 0  # type: ignore[attr-defined]
    view = Scene3dViewDialog(win)
    view.reload()
    objects = view.objects
    assert [objects.list.item(i).text() for i in range(3)] == ["Group", "    wheel", "other"]

    objects.list.setCurrentRow(0)  # a group cannot go under itself or its own parts
    assert [objects.parent_box.itemData(i) for i in range(objects.parent_box.count())] == ["", "o"]
    objects.list.setCurrentRow(1)
    assert objects.parent_box.currentData() == "g"
    objects.parent_box.setCurrentIndex(0)
    objects.parent_box.activated.emit(0)
    assert ("scene3d.setNode", {"uuid": "c", "parent": None}) in calls

    objects.asset.setCurrentIndex(objects.asset.findData(""))
    objects.add_button.click()
    assert [p for c, p in calls if c == "scene3d.addNode"] == [{"name": "Group"}]
