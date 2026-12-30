"""CFA4-UPSTREAM-SYNC-001 U1, D ports: the Qt6 side of upstream user-interface changes, against the
real Rust engine (when it is built)."""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest
from test_qt_gui import REAL, app, free_top_level_widgets, no_modal_dialogs, wait_until  # noqa: F401

QtCore = pytest.importorskip("PySide6.QtCore")
QtTest = pytest.importorskip("PySide6.QtTest")
QtGui = pytest.importorskip("PySide6.QtGui")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.engine import EngineClient



@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_u1d_effect_controls_and_saving(app: Any, tmp_path: Path) -> None:  # noqa: F811
    from cfa4_qt.main_window import MainWindow, result_status

    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    assert REAL is not None
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    win = MainWindow(engine, settings)
    win.resize(1440, 900)
    win.show()
    engine.start()
    ec = win.effect_controls
    def shown_effects() -> list[dict[str, Any]]:
        return list((ec.clip or {}).get("effects") or [])

    try:
        assert wait_until(app, lambda: win.sequence is not None and len(win.registry.commands) > 100, 60_000)
        assert win.sequence is not None
        clip = win.sequence["video"][0]["items"][1]
        win.execute("timeline.select", {"clips": [clip["clip"]]})
        assert wait_until(app, lambda: ec.clip_id == clip["clip"] and (0, "scale") in ec.rows, 30_000)
        motion = next(e["index"] for e in shown_effects() if e["effect"] == "motion")

        def param(pid: str) -> dict[str, Any]:
            e = next(e for e in shown_effects() if e["effect"] == "motion")
            return next(p for p in e["params"] if p["id"] == pid)

        # Scale Width is greyed out while Uniform Scale is on (upstream #4381)
        width = ec.rows[(motion, "scale_width")]
        assert not width.isEnabled()
        uniform = ec.rows[(motion, "uniform_scale")].editor
        assert isinstance(uniform, QtWidgets.QCheckBox)
        uniform.setChecked(False)
        assert wait_until(app, lambda: width.isEnabled(), 30_000)

        # double-clicking a property's name resets it (upstream #3735)
        win.execute("effects.setParam", {"clip": clip["clip"], "effect": motion, "param": "scale", "value": 50.0})
        assert wait_until(app, lambda: param("scale")["value"] == 50.0, 30_000)
        scale = ec.rows[(motion, "scale")]
        QtTest.QTest.mouseDClick(scale, QtCore.Qt.MouseButton.LeftButton, pos=scale.label.geometry().center())
        assert wait_until(app, lambda: param("scale")["value"] == 100.0, 30_000)

        # Clear with an effect selected removes the effect, never the clip (upstream #1400)
        win.execute("effects.apply", {"effect": "gaussian_blur"})
        assert wait_until(app, lambda: any(e["effect"] == "gaussian_blur" for e in shown_effects()), 30_000)
        blur = next(e for e in shown_effects() if e["effect"] == "gaussian_blur")
        win.execute("effects.select", {"clip": clip["clip"], "effect": blur["index"]})
        assert wait_until(app, lambda: any(e.get("selected") and e["effect"] == "gaussian_blur"
                                           for e in shown_effects()), 30_000)
        win.activateWindow()
        win.docks["Effect Controls"].raise_()
        ec.setFocus()
        assert wait_until(app, ec.has_focus, 10_000)
        assert ec.clear_selected("edit.clear")
        assert wait_until(app, lambda: not any(e["effect"] == "gaussian_blur" for e in shown_effects()), 30_000)
        assert len((win.sequence or {})["video"][0]["items"]) >= 2
        # only fixed effects left: the key is consumed and nothing is removed
        assert ec.clear_selected("edit.rippleDelete")

        # a double-click on the value graph adds a keyframe at the pointer (upstream #1311)
        win.execute("effects.toggleAnimation", {"clip": clip["clip"], "effect": motion, "param": "rotation"})
        assert wait_until(app, lambda: ec.rows[(motion, "rotation")].animated, 30_000)
        ec.toggle_graph(ec.rows[(motion, "rotation")])
        rotation = ec.rows[(motion, "rotation")]
        assert rotation.graph is not None
        graph = rotation.graph
        assert wait_until(app, lambda: bool(graph.values) and ec.lane.graph_areas(graph) is not None
                          and graph.isVisibleTo(ec), 30_000)
        before = len(rotation.keyframes)
        areas = ec.lane.graph_areas(graph)
        assert areas is not None
        area = areas[0]
        at = QtCore.QPointF(area.left() + area.width() * 0.75, area.top() + 4)
        QtTest.QTest.mouseDClick(ec.lane, QtCore.Qt.MouseButton.LeftButton, pos=at.toPoint())
        assert wait_until(app, lambda: len(ec.rows[(motion, "rotation")].keyframes) == before + 1, 30_000)

        # saving says where the project went (upstream #3744)
        saved = tmp_path / "p.cfa4proj"
        text = result_status("file.saveAs", {"path": str(saved)})
        assert text is not None and str(saved) in text
    finally:
        win._quit_confirmed = True
        win.close()
        engine.stop()


def test_time_bar_moves_the_range_only_when_both_marks_are_set(app: Any) -> None:  # noqa: F811
    from cfa4_qt.panels.time_bar import ScrubBar

    bar = ScrubBar("source")
    bar.resize(600, 40)
    bar.start, bar.end, bar.frame = 0, 1000, 10
    bar.mark_in, bar.mark_out = 200, None
    xs = range(0, 600, 3)
    assert not any(bar.range_part(x, 10) == "move" for x in xs)
    bar.mark_out = 800
    assert any(bar.range_part(x, 10) == "move" for x in xs)


def test_caption_export_offers_the_track_when_there_are_several(app: Any) -> None:  # noqa: F811
    from cfa4_qt.dialogs import CaptionExportDialog

    one = CaptionExportDialog(None, "srt", [{"id": 5, "label": "C1"}])
    assert one.track is None and one.chosen_track() is None
    two = CaptionExportDialog(None, "srt", [{"id": 5, "label": "C1"}, {"id": 6, "label": "C2"}], "C2")
    assert two.chosen_track() == 6


def test_gradient_colour_button_keeps_the_stops_opacity(app: Any) -> None:  # noqa: F811
    from cfa4_qt.panels.essential_graphics import ColorButton

    stop = ColorButton("graphics.prop.gradient_start", alpha=True)
    stop.set_color("#ff000080")
    assert (stop.color, stop.opacity) == ("#ff0000", 128)
    half = QtGui.QColor(255, 0, 0, 128)
    assert stop.value_of(half) == "#ff000080"
    assert ColorButton("graphics.prop.fill_color").value_of(half) == "#ff0000"


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_u1d_new_item_lands_in_the_shown_bin(app: Any, tmp_path: Path) -> None:  # noqa: F811
    from cfa4_qt.main_window import MainWindow

    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    assert REAL is not None
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    win = MainWindow(engine, settings)
    win.show()
    engine.start()
    try:
        assert wait_until(app, lambda: win.sequence is not None and len(win.registry.commands) > 100, 60_000)
        replies: list[Any] = []
        engine.execute("file.newBin", {"name": "Shots"}, on_reply=lambda r, _b: replies.append(r))
        assert wait_until(app, lambda: bool(replies), 30_000)
        bin_id = replies[0]["bin"]
        view = win.project_panel.main
        view.navigate(bin_id)
        assert wait_until(app, lambda: win.project_panel.shown_bin() == bin_id, 30_000)
        assert win.in_open_bin("file.newBarsAndTone", {}) == {"bin": bin_id}
        assert win.in_open_bin("file.newBarsAndTone", {"bin": None}) == {"bin": None}
        assert win.in_open_bin("file.save", {}) == {}
    finally:
        win._quit_confirmed = True
        win.close()
        engine.stop()


def test_a_click_into_a_value_field_selects_the_whole_value(app: Any) -> None:  # noqa: F811
    from PySide6 import QtCore, QtTest

    from cfa4_qt.hot_number import select_all_on_focus

    host = QtWidgets.QWidget()
    other, line = QtWidgets.QLineEdit(host), QtWidgets.QLineEdit("hello", host)
    other.setGeometry(0, 0, 100, 24)
    line.setGeometry(0, 30, 100, 24)
    select_all_on_focus(line)
    host.show()
    other.setFocus()
    app.processEvents()
    QtTest.QTest.mouseClick(line, QtCore.Qt.MouseButton.LeftButton, pos=QtCore.QPoint(10, 12))
    app.processEvents()
    assert line.selectedText() == "hello"
    host.close()


def test_a_point_between_two_clips_is_a_gap_however_narrow(app: Any) -> None:  # noqa: F811
    from types import SimpleNamespace

    from cfa4_qt.panels import timeline

    canvas: Any = next(c for c in vars(timeline).values() if isinstance(c, type) and "in_gap" in vars(c))
    row = SimpleNamespace(track={"items": [{"start": 0, "end": 10}, {"start": 11, "end": 20}]})
    view = SimpleNamespace(time_at=lambda x: x)
    assert canvas.in_gap(view, row, 10)
    assert not canvas.in_gap(view, row, 9) and not canvas.in_gap(view, row, 11)
    assert not canvas.in_gap(view, row, 25)  # past the last clip there is no gap to close


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_u1d_lumetri_exports_a_cube(app: Any, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:  # noqa: F811
    from cfa4_qt.main_window import MainWindow, result_status

    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    assert REAL is not None
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    win = MainWindow(engine, settings)
    win.show()
    engine.start()
    try:
        assert wait_until(app, lambda: win.sequence is not None and len(win.registry.commands) > 100, 60_000)
        assert win.sequence is not None
        clip = win.sequence["video"][0]["items"][1]["clip"]
        win.execute("timeline.select", {"clips": [clip]})
        win.execute("effects.apply", {"effect": "lumetri"})
        win.resize(1440, 900)
        dock = win.docks["Lumetri Color"]
        dock.show()
        dock.raise_()

        def shown() -> bool:
            win.update_lumetri()
            return win.lumetri.clip_id == clip and win.lumetri.effect is not None

        assert wait_until(app, shown, 30_000), (win.lumetri.data, win.lumetri.isVisible())
        out = tmp_path / "grade.cube"
        monkeypatch.setattr(QtWidgets.QFileDialog, "getSaveFileName", lambda *_a, **_k: (str(out), ""))
        win.lumetri.export_cube()
        assert wait_until(app, lambda: out.exists() and "LUT_3D_SIZE 33" in out.read_text(), 30_000)
        text = result_status("lumetri.exportCube", {"path": "a.cube", "leftOut": ["Vignette"]})
        assert text is not None and "a.cube" in text and "Vignette" in text
    finally:
        win._quit_confirmed = True
        win.close()
        engine.stop()


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_u1d_select_all_and_track_select_take_captions(app: Any, tmp_path: Path) -> None:  # noqa: F811
    from cfa4_qt.main_window import MainWindow

    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    assert REAL is not None
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    win = MainWindow(engine, settings)
    win.show()
    engine.start()
    tl = win.timeline.canvas
    try:
        assert wait_until(app, lambda: win.sequence is not None and len(win.registry.commands) > 100, 60_000)
        win.execute("captions.add", {"text": "Late", "seconds": 600, "durationSeconds": 2})
        assert wait_until(app, lambda: bool(tl.caption_tracks()) and bool(tl.caption_tracks()[0].get("captions")), 30_000)
        cid = tl.caption_tracks()[0]["captions"][0]["id"]

        win.execute("edit.selectAll", {})
        assert wait_until(app, lambda: cid in tl.caption_selection, 30_000)

        assert cid in tl.track_select_captions(0, True)
        assert cid not in tl.track_select_captions(0, False)
    finally:
        win.close()
        engine.stop()


def test_a_dragged_transition_snaps_like_a_clip(app: Any) -> None:  # noqa: F811
    from cfa4_qt.panels.timeline import TimelineCanvas
    from cfa4_qt.timecode import TICKS_PER_SECOND

    canvas = TimelineCanvas.__new__(TimelineCanvas)
    canvas.playhead, canvas.rows, canvas.pps = 10 * TICKS_PER_SECOND, [], 10.0
    canvas.sequence = None
    second = TICKS_PER_SECOND
    near = second // 2  # 5 px from the playhead
    # the Out end lands on the playhead; the In end too when it is the dragged one
    assert canvas.snap_transition(5 * second, second, "out", 4 * second - near) == 4 * second
    assert canvas.snap_transition(5 * second, second, "in", 5 * second - near) == 5 * second
    # a move snaps with whichever end is near; far from any target it moves as dragged
    assert canvas.snap_transition(5 * second, second, "", 4 * second - near) == 4 * second
    assert canvas.snap_transition(5 * second, second, "", 2 * second) == 2 * second


def test_display_formats_show_feet_and_frames() -> None:
    from cfa4_qt.timecode import TICKS_PER_SECOND, format_time, time_display

    frame = TICKS_PER_SECOND // 24
    assert format_time(40 * frame, frame, display="Feet35") == "2+08"
    assert format_time(40 * frame, frame, display="Feet16") == "1+00"
    assert format_time(40 * frame, frame, display="Frames") == "40"
    assert format_time(40 * frame, frame) == "00:00:01:16"
    assert time_display({"display": "Feet16"}) == "Feet16"
    assert time_display({"display": "bogus"}) == time_display(None) == "Timecode"


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_u1d_monitors_follow_the_display_format(app: Any, tmp_path: Path) -> None:  # noqa: F811
    from cfa4_qt.main_window import MainWindow

    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    assert REAL is not None
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    win = MainWindow(engine, settings)
    win.show()
    engine.start()
    try:
        assert wait_until(app, lambda: win.sequence is not None and len(win.registry.commands) > 100, 60_000)
        win.execute("sequence.settings", {"videoDisplay": "frames"})
        assert wait_until(app, lambda: win.monitor.display == "Frames", 30_000)
        assert win.monitor.timecode.text().isdigit()
        assert win.timeline.canvas.show_time(0, 1) == "0"
    finally:
        win.close()
        engine.stop()


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_u1d_slip_monitor(app: Any, tmp_path: Path) -> None:  # noqa: F811
    from cfa4_qt.main_window import MainWindow

    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    assert REAL is not None
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    win = MainWindow(engine, settings)
    win.resize(1440, 900)
    win.show()
    engine.start()
    try:
        assert wait_until(app, lambda: win.sequence is not None and len(win.registry.commands) > 100, 60_000)
        assert win.sequence is not None
        clip = win.sequence["video"][0]["items"][1]
        canvas, slip = win.timeline.canvas, win.monitor.slip
        canvas.slip_dragged.emit((clip["clip"], canvas.frame_ticks() * 2))
        assert wait_until(app, slip.isVisible, 30_000)
        assert slip.shown["slipMonitor.offset"].startswith("Slip: ")
        assert slip.shown["slipMonitor.in"].count(":") == 3
        assert not slip.grab().isNull()
        canvas.slip_dragged.emit(None)
        assert not slip.isVisible() and not slip.shown
    finally:
        win._quit_confirmed = True
        win.close()
        engine.stop()


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_u1d_cinema_mode(app: Any, tmp_path: Path) -> None:  # noqa: F811
    from cfa4_qt.main_window import MainWindow

    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    assert REAL is not None
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    win = MainWindow(engine, settings)
    win.resize(1440, 900)
    win.show()
    engine.start()
    try:
        assert wait_until(app, lambda: win.sequence is not None and len(win.registry.commands) > 100, 60_000)
        monitor, cinema = win.monitor, win.cinema
        monitor.set_view(safe_margins=True)
        view = monitor.view
        cinema.toggle()
        assert cinema.isVisible() and view.parentWidget() is cinema and not monitor.mv.safe_margins
        assert wait_until(app, lambda: cinema.size() == win.size(), 10_000)
        assert not cinema.toggle()
        assert not cinema.isVisible() and view.parentWidget() is monitor and monitor.mv.safe_margins
    finally:
        win._quit_confirmed = True
        win.close()
        engine.stop()


def test_history_steps_show_the_icon_of_their_command(app: Any) -> None:  # noqa: F811
    from cfa4_qt.panels.side import HistoryPanel, history_icon

    panel = HistoryPanel()
    panel.set_history({"undo": ["Razor", "Edit"], "redo": ["Slip"], "undoCommands": ["timeline.razor", None],
                       "redoCommands": ["timeline.slip"]})
    items = [panel.list.item(i) for i in range(panel.list.count())]
    assert items[0].icon().isNull()  # Open
    assert [not it.icon().isNull() for it in items[1:]] == [True, True, True]
    color = QtGui.QColor("white")

    def image(cid: str | None) -> Any:
        return history_icon(cid, color).pixmap(32, 32).toImage()

    assert image("timeline.razor") != image("something.else")
    assert image(None) == image("something.else")
    # a reply without the command lists (or with short ones) still fills the list
    panel.set_history({"undo": ["A", "B"], "redo": [], "undoCommands": ["timeline.razor"]})
    assert panel.list.count() == 3


def test_about_credits_table_fits_without_side_scrolling(app: Any) -> None:  # noqa: F811
    from cfa4_qt.panels import about

    d = about.AboutDialog("engine", "1")
    d.show()
    try:
        d.show_tab("contributors")
        d.set_view(table=True)
        room = d.screen().availableGeometry().width()
        bar = d.credits_scroll.horizontalScrollBar()
        assert wait_until(app, lambda: bar.maximum() == 0 or d.width() >= room - 100, 5_000)
    finally:
        d.close()


def test_export_preview_transport_plays_and_scrubs_the_range(app: Any) -> None:  # noqa: F811
    from cfa4_qt.panels.export_preview import PreviewTransport

    t = PreviewTransport()
    seen: list[int] = []
    t.moved.connect(seen.append)
    assert t.position() is None and not t.isEnabled()
    frame = 254_016_000_000 // 25
    t.set_range(frame * 10, frame * 5, frame, False, frame * 12)
    assert t.position() == frame * 12 and seen[-1] == frame * 12  # the playhead, inside the range
    t.slider.setValue(4)
    assert seen[-1] == frame * 14  # the range's last frame
    t.play.setChecked(True)  # at the end: from the start again
    assert t.slider.value() == 0
    assert wait_until(app, lambda: not t.play.isChecked(), 5_000)
    assert t.position() == frame * 14
    t.set_range(0, frame * 5, frame, False, 0)  # the old position is outside: the playhead
    assert t.position() == 0
    t.set_range(0, 0, frame, False, 0)
    assert t.position() is None and not t.isEnabled()


def test_marker_dialog_reports_only_what_changed(app: Any) -> None:  # noqa: F811
    from cfa4_qt.panels.marker_dialog import MarkerDialog, color_of, commands_for, web_url

    second = 254_016_000_000
    sequence = {"settings": {"frame_rate": {"num": 25, "den": 1}}, "customColors": [{"color": "#112233", "name": "Deep"}]}
    marker = {"id": 7, "name": "A", "comment": "", "kind": "Comment", "color": "#ABCDEF", "duration": second, "author": "", "url": ""}
    d = MarkerDialog(marker, sequence)
    try:
        assert commands_for(d, 1) == []
        assert d.color.currentData() == "#ABCDEF" and d.color.findData("#112233") >= 0
        d.name.setText("B")
        d.url.setText(" https://example.org/x ")
        d.set_color("#112233")
        d.save_color.setChecked(True)
        owner = {"target": "program", "marker": 7}
        assert commands_for(d, 1) == [
            ("markers.edit", {**owner, "name": "B", "url": "https://example.org/x", "color": "#112233"}),
            ("colors.addCustom", {"color": "#112233"}),
        ]
        assert commands_for(d, 0) == [] and commands_for(d, MarkerDialog.DELETE) == [("markers.delete", owner)]
    finally:
        d.close()
    for bad in ("", "file:///etc/passwd", "javascript:alert(1)", "https://u:p@example.org", "http://", "https://a b", "https://[x"):
        assert web_url(bad) is None, bad
    assert color_of("#010203").name() == "#010203" and color_of("Teal").name() != color_of("Rose").name()


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_custom_marker_and_clip_colors(app: Any, tmp_path: Path) -> None:  # noqa: F811
    from cfa4_qt.main_window import MainWindow

    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    assert REAL is not None
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    win = MainWindow(engine, settings)
    win.show()
    engine.start()

    def seq() -> dict[str, Any]:
        return win.sequence or {}

    try:
        assert wait_until(app, lambda: win.sequence is not None and len(win.registry.commands) > 100, 60_000)
        win.execute("markers.add", {"target": "program", "name": "Mine", "color": "#336699", "author": "Ann"})
        assert wait_until(app, lambda: any(m.get("color") == "#336699" for m in seq().get("markers") or []), 30_000)
        marker = next(m for m in seq()["markers"] if m["color"] == "#336699")
        # a chip for the exact colour, which hides that marker only
        assert wait_until(app, lambda: "#336699" in win.markers.extra, 10_000)
        win.markers.extra["#336699"].click()
        assert wait_until(app, lambda: all(m["id"] != marker["id"] for m in win.markers.list.markers), 30_000)
        assert "#336699" in win.markers.extra
        clip = seq()["video"][0]["items"][0]["clip"]
        win.execute("edit.label", {"label": "#AA1100", "clips": [clip], "saveColor": True})
        assert wait_until(app, lambda: seq()["video"][0]["items"][0].get("customLabelColor") == "#AA1100", 30_000)
        assert seq()["customColors"] == [{"color": "#AA1100", "name": ""}]
        win.execute("colors.removeCustom", {"color": "#AA1100"})
        assert wait_until(app, lambda: seq()["customColors"] == [], 30_000)
        assert seq()["video"][0]["items"][0]["customLabelColor"] == "#AA1100"  # the clip keeps its colour
    finally:
        win._quit_confirmed = True
        win.close()
        engine.stop()


@pytest.mark.usefixtures("app")
def test_presets_folder_menu_and_library_presets(monkeypatch: pytest.MonkeyPatch) -> None:
    from PySide6.QtWidgets import QMenu

    from cfa4_qt.panels import effects

    panel = effects.EffectsPanel(None)
    panel.presets = [{"name": "Mine", "builtin": False}, {"name": "Filed", "builtin": False, "source": "pack.prfpset"}]
    panel._rebuild()
    seen: list[list[str]] = []

    class Recorded(QMenu):
        def exec(self, *_a: Any) -> None:  # type: ignore[override]  # record instead of opening
            seen.append([a.text() for a in self.actions()])

    monkeypatch.setattr(effects, "QMenu", Recorded)
    folder = panel.tree.topLevelItem(0)
    assert folder is not None
    folder.setExpanded(True)
    mine, filed = folder.child(0), folder.child(1)
    assert mine is not None and filed is not None
    for row in (folder, mine, filed):
        panel._menu(panel.tree.visualItemRect(row).center())
    assert seen[0] == ["Import Presets…", "Scan Presets Folder", "Open Presets Folder"]
    assert "Delete Preset" in seen[1]
    assert "Delete Preset" not in seen[2]
    panel.deleteLater()
