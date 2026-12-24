"""Tools ▸ 3D Tools ▸ 3D Assets… (CFA4-OPENUSD-3D-001, U1-A6): the panel only calls ``scene3d.*``
engine commands. A fake engine checks the requests and the list, the route, the unsupported report,
the dependency flags and the relink consent; automation ids are checked by name."""

from __future__ import annotations

import os
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from PySide6 import QtCore, QtWidgets  # noqa: E402

from cfa4_qt.panels.scene3d_panel import Scene3dPanel, open_scene3d  # noqa: E402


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
