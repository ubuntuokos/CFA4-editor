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
                    "summary": {"triangles": 12},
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
