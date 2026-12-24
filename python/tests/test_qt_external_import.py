"""File ▸ Import External File… (CFA4-VIDEO-EXTERNAL-SOURCES-001 F4, DP-11/DP-12/DP-13):
FakeEngine unit tests plus real cfa4-cli serve offscreen Qt6 integration tests covering
external.import, external.list, Project panel external metadata (DP-11) and File menu
registration from the command registry (DP-13)."""

from __future__ import annotations

import os
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from PySide6 import QtCore, QtWidgets  # noqa: E402

from cfa4_qt.engine import EngineClient, locate_engine  # noqa: E402
from cfa4_qt.external_import_dialog import ExternalImportDialog, open_external_import  # noqa: E402
from cfa4_qt.panels.project import ITEM_ROLE, ProjectPanel  # noqa: E402


def _locate_real_engine() -> Path | None:
    found = locate_engine()
    if found is not None:
        return found
    target_dir = os.environ.get("CARGO_TARGET_DIR")
    if target_dir:
        base = Path(target_dir)
        for rel in ("release/cfa4-cli", "debug/cfa4-cli"):
            cand = locate_engine(base / rel)
            if cand is not None:
                return cand
    return None


REAL = _locate_real_engine()


def _wait_until(app: QtWidgets.QApplication, predicate: Callable[[], bool], timeout_ms: int = 15_000) -> bool:
    deadline = time.monotonic() + timeout_ms / 1000.0
    while time.monotonic() < deadline:
        app.processEvents()
        if predicate():
            return True
        time.sleep(0.02)
    app.processEvents()
    return predicate()


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


class FakeEngine:
    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.fail: str | None = None
        self.running = True

    def execute(
        self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None
    ) -> int:
        self.calls.append((command, params or {}))
        if self.fail and command == "external.import":
            if on_error:
                on_error(self.fail)
            return 0
        reply: Any = {}
        if command == "external.import":
            reply = {"provider": "file:srt", "item": 5, "revision": 1}
        elif command == "external.list":
            reply = {
                "items": [
                    {
                        "item": 5,
                        "name": "Seq",
                        "records": [
                            {"record": {"provider": "file:srt", "revision": 1, "retrieval": {"file_name": "a.srt"}}}
                        ],
                    },
                    "garbage",
                    {"item": "x"},
                ]
            }
        if on_reply:
            on_reply(reply, None)
        return 0

    def call(
        self, _method: str, _params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None
    ) -> int:
        if on_error:
            on_error("fallback")
        elif on_reply:
            on_reply({}, None)
        return 0


class FakeWindow(QtWidgets.QMainWindow):
    def __init__(self) -> None:
        super().__init__()
        self.engine = FakeEngine()
        self.refreshes = 0
        self.selected = 7

    def schedule_refresh(self) -> None:
        self.refreshes += 1

    def selected_item(self) -> int | None:
        return self.selected


@pytest.fixture
def win(app: Any) -> Any:
    w = FakeWindow()
    yield w
    w.deleteLater()


def test_text_files_need_no_item_and_json_needs_one(win: Any) -> None:
    d = ExternalImportDialog(win, win)
    assert not d.run.isEnabled()
    d.set_ui_state({"path": "/x/talk.srt"})
    assert d.run.isEnabled()
    d.set_ui_state({"path": "/x/t.json"})
    assert not d.run.isEnabled()
    d.set_ui_state({"item": 7})
    assert d.run.isEnabled()


def test_import_sends_the_engine_command_and_lists_origins(win: Any) -> None:
    d = open_external_import(win)
    assert d.item.value() == 7, "the selected item is proposed"
    d.set_ui_state({"path": "/x/talk.srt"})
    d.run_import()
    assert win.engine.calls[0] == ("external.import", {"path": "/x/talk.srt", "item": 7})
    assert win.engine.calls[1][0] == "external.list"
    assert win.refreshes == 1
    state = d.ui_state()
    assert len(state["records"]) == 1 and "file:srt" in state["records"][0] and "a.srt" in state["records"][0]
    assert open_external_import(win) is d, "one dialog per window"


def test_an_engine_error_is_shown_and_nothing_else_runs(win: Any) -> None:
    win.engine.fail = "bad file"
    d = ExternalImportDialog(win, win)
    d.set_ui_state({"path": "/x/talk.srt"})
    d.run_import()
    assert d.ui_state()["status"] == "bad file"
    assert [c[0] for c in win.engine.calls] == ["external.import"]
    assert d.run.isEnabled(), "the user can try again"


def test_project_panel_displays_external_list_metadata(app: Any) -> None:
    eng = FakeEngine()
    panel = ProjectPanel(eng)
    try:
        panel.set_project(
            {
                "name": "Demo",
                "activeSequence": 5,
                "root": {"id": 1, "name": "Root", "children": [{"item": 5, "name": "Seq", "type": "Sequence"}]},
            }
        )
        assert any(c[0] == "external.list" for c in eng.calls)
        meta = panel.main.external_meta
        assert not meta.isHidden()
        assert "file:srt" in meta.text() and "a.srt" in meta.text() and "1" in meta.text()
        top = panel.tree.topLevelItem(0)
        assert top is not None and top.data(0, ITEM_ROLE) == 5
        assert "file:srt" in top.toolTip(0) and "a.srt" in top.toolTip(0)
    finally:
        panel.deleteLater()


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_external_import_list_menu_and_project_panel(app: Any, tmp_path: Path) -> None:
    from cfa4_qt.main_window import MainWindow

    assert REAL is not None
    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    win = MainWindow(engine, settings)
    win.resize(1280, 800)
    win.show()
    engine.start()
    try:
        assert _wait_until(app, lambda: win.timeline.canvas.sequence is not None, 60_000)
        assert _wait_until(app, lambda: len(win.registry.commands) > 100, 30_000)

        # DP-13: external.import has File menu path from the engine registry and appears once in File menu
        cmd = win.registry.commands.get("external.import")
        assert cmd is not None
        assert list(cmd.menu) == ["File"]
        file_menu_action = next(
            (a for a in win.menuBar().actions() if a.menu() and a.menu().objectName() == "menu.File"),
            None,
        )
        assert file_menu_action is not None
        file_menu = file_menu_action.menu()
        assert isinstance(file_menu, QtWidgets.QMenu)
        ext_actions = [a for a in file_menu.actions() if a.objectName() == "command.external.import"]
        assert len(ext_actions) == 1, "external.import must appear exactly once in File menu"

        # Triggering the registered File menu action opens ExternalImportDialog
        ext_actions[0].trigger()
        assert _wait_until(app, lambda: getattr(win, "external_import", None) is not None, 5_000)
        dlg = getattr(win, "external_import", None)
        assert isinstance(dlg, ExternalImportDialog)
        assert dlg.isVisible()

        # DP-12: real external.import + external.list for SRT captions
        srt = tmp_path / "talk.srt"
        srt.write_text("1\n00:00:00,500 --> 00:00:02,000\nHello from real engine\n", encoding="utf-8")
        dlg.set_ui_state({"path": str(srt), "item": 0})
        dlg.run_import()
        assert _wait_until(
            app,
            lambda: any("file:srt" in r and "talk.srt" in r for r in dlg.ui_state()["records"]),
            15_000,
        ), dlg.ui_state()

        # DP-11: Project panel displays external.list metadata for the imported SRT
        meta = win.project_panel.main.external_meta
        assert _wait_until(
            app,
            lambda: not meta.isHidden() and "file:srt" in meta.text() and "talk.srt" in meta.text(),
            15_000,
        ), f"hidden={meta.isHidden()} text={meta.text()!r}"

        # DP-12 + DP-11: expand first bin so a media item row is visible, import oEmbed JSON onto it,
        # and verify selection-scoped Project panel external metadata display + tooltip
        rows = win.project_panel.main.data.get("rows") or []
        first_bin = next((int(r["bin"]) for r in rows if isinstance(r, dict) and isinstance(r.get("bin"), int)), None)
        if first_bin is not None:
            win.project_panel.main.bin = first_bin
            win.project_panel.main.refresh()
            assert _wait_until(
                app,
                lambda: any(
                    isinstance(r, dict) and isinstance(r.get("item"), int) and r.get("type") != "Sequence"
                    for r in (win.project_panel.main.data.get("rows") or [])
                ),
                15_000,
            ), win.project_panel.main.data.get("rows")
        rows = win.project_panel.main.data.get("rows") or []
        media_row = next(
            (r for r in rows if isinstance(r, dict) and isinstance(r.get("item"), int) and r.get("type") != "Sequence"),
            None,
        )
        assert media_row is not None, f"no media row found in {rows[:5]}"
        media_id = int(media_row["item"])
        oembed = tmp_path / "clip_meta.json"
        oembed.write_text(
            '{"version":"1.0","type":"video","title":"Real Clip","author_name":"Editor"}',
            encoding="utf-8",
        )
        dlg.set_ui_state({"path": str(oembed), "item": media_id})
        dlg.run_import()
        assert _wait_until(
            app,
            lambda: any("file:oembed-json" in r and "clip_meta.json" in r for r in dlg.ui_state()["records"]),
            15_000,
        ), dlg.ui_state()

        # Select that media item in the Project panel (icon or list view) and verify its external source metadata
        if win.project_panel.main.mode == "icon":
            icons = win.project_panel.main.icons

            def _find_icon() -> QtWidgets.QListWidgetItem | None:
                for i in range(icons.count()):
                    lit = icons.item(i)
                    if lit is not None and lit.data(ITEM_ROLE) == media_id:
                        return lit
                return None

            assert _wait_until(app, lambda: _find_icon() is not None, 15_000)
            target_icon = _find_icon()
            assert target_icon is not None
            icons.clearSelection()
            target_icon.setSelected(True)
            assert _wait_until(
                app,
                lambda: not meta.isHidden() and "file:oembed-json" in meta.text() and "clip_meta.json" in meta.text(),
                15_000,
            ), f"hidden={meta.isHidden()} text={meta.text()!r}"
            assert _wait_until(
                app,
                lambda: (it := _find_icon()) is not None
                and "file:oembed-json" in it.toolTip()
                and "clip_meta.json" in it.toolTip(),
                5_000,
            )
        else:
            tree = win.project_panel.tree

            def _find(it: QtWidgets.QTreeWidgetItem) -> QtWidgets.QTreeWidgetItem | None:
                if it.data(0, ITEM_ROLE) == media_id:
                    return it
                for idx in range(it.childCount()):
                    ch = it.child(idx)
                    if ch is not None:
                        found = _find(ch)
                        if found is not None:
                            return found
                return None

            def _find_in_tree() -> QtWidgets.QTreeWidgetItem | None:
                for i in range(tree.topLevelItemCount()):
                    top = tree.topLevelItem(i)
                    if top is not None:
                        found = _find(top)
                        if found is not None:
                            return found
                return None

            assert _wait_until(app, lambda: _find_in_tree() is not None, 15_000)
            target_it = _find_in_tree()
            assert target_it is not None
            tree.clearSelection()
            target_it.setSelected(True)
            assert _wait_until(
                app,
                lambda: not meta.isHidden() and "file:oembed-json" in meta.text() and "clip_meta.json" in meta.text(),
                15_000,
            ), f"hidden={meta.isHidden()} text={meta.text()!r}"
            assert _wait_until(
                app,
                lambda: (it := _find_in_tree()) is not None
                and "file:oembed-json" in it.toolTip(0)
                and "clip_meta.json" in it.toolTip(0),
                5_000,
            )
    finally:
        win._quit_confirmed = True
        win.close()
