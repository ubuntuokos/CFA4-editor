"""CFA4-SHADERS-001 K2: every effect, transition, audio effect, preset and text animator of the
shader project is reachable in the Qt 6 GUI, against the real Rust engine (when it is built).

The list is the plan's chapter 9, point 2. The folder each element is expected in comes from the
engine's catalogue (``EffectDef.category``), not from this file: the test checks that the Qt 6
Effects tree shows it in that folder, with the Hungarian catalogue too, and that one element of
every folder goes on the selected clip with a double click, as one undo step. Glitch Pop and
Scramble are in Graphics and Titles ▸ Text Animator, Bottomizer in the Presets folder."""

from __future__ import annotations

import os
from collections.abc import Callable, Iterator
from pathlib import Path
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtCore = pytest.importorskip("PySide6.QtCore")
QtGui = pytest.importorskip("PySide6.QtGui")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.engine import EngineClient, locate_engine
from cfa4_qt.i18n import TR

REAL = locate_engine()

# (top folder of the Effects panel, English name): the plan's chapter 9, point 2
ELEMENTS: list[tuple[str, str]] = [
    # 1. Cinema Shader Pack S1–S4
    ("Video Effects", "Swap Eyes"),
    ("Video Effects", "Stereo to 2D"),
    ("Video Effects", "Stereo Parallax"),
    ("Video Effects", "Six-Point Pin"),
    # 2. Glitch pack
    ("Video Effects", "Bit Crush"),
    ("Video Effects", "Block Glitch"),
    ("Video Effects", "Databend"),
    ("Video Effects", "VHS"),
    ("Video Effects", "Scan Line Jitter"),
    ("Video Effects", "Tile Jitter"),
    # 3. Datamosh
    ("Video Transitions", "Datamosh"),
    ("Video Effects", "Datamosh Bloom"),
    # 5. H1–H5, H7
    ("Video Effects", "Screen Jump"),
    ("Video Effects", "Wave Jitter"),
    ("Video Effects", "Line Block"),
    ("Video Effects", "Analog Noise"),
    ("Video Effects", "Digital Stripe"),
    ("Video Effects", "Vertical Sync Roll"),
    ("Video Effects", "TV Reception"),
    ("Video Effects", "Old TV"),
    ("Video Effects", "Starburst"),
    ("Video Effects", "Diffraction"),
    ("Video Effects", "Light Trails"),
    ("Video Effects", "Neon"),
    ("Video Effects", "Hue Drift"),
    ("Video Effects", "Quick Glitch"),
    ("Video Effects", "Kaleidoscope Mirror"),
    ("Video Effects", "Duotone"),
    ("Video Effects", "Gradient Map"),
    ("Video Effects", "Night Vision"),
    ("Audio Effects", "Bitcrusher"),
    ("Audio Effects", "Stutter"),
    # 6. SP1, SP2
    ("Video Effects", "Tone Map"),
    ("Video Effects", "Adaptive Sharpen"),
]
# 5. H6 and the earlier Scramble: text animators, commands of the Graphics and Titles menu
TEXT_ANIMATORS = {"graphics.textAnimator.glitchPop": "Glitch Pop", "graphics.textAnimator.scramble": "Scramble"}
TEXT_ANIMATOR_MENU = ("Graphics and Titles", "Text Animator")
# 5. H8: a built-in effect preset
PRESETS = ["Bottomizer"]


@pytest.fixture(scope="module")
def app() -> Iterator[Any]:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


@pytest.fixture(autouse=True)
def no_modal_dialogs(monkeypatch: pytest.MonkeyPatch) -> None:
    """A modal dialog would wait for a click forever: fail fast and name it instead."""

    def refuse(self: Any, *_args: object, **_kwargs: object) -> None:
        raise AssertionError(f"modal dialog opened: {type(self).__name__} {self.objectName()!r} {self.windowTitle()!r}")

    monkeypatch.setattr(QtWidgets.QDialog, "exec", refuse)
    monkeypatch.setattr(QtWidgets.QMessageBox, "exec", refuse)


@pytest.fixture(autouse=True)
def english_after_the_test() -> Iterator[None]:
    """The catalogue is process-wide: later tests read the GUI in English again."""
    yield
    TR.set_language("en")


def wait_until(app: Any, predicate: Callable[[], object], timeout_ms: int = 10_000) -> bool:
    timer = QtCore.QElapsedTimer()
    timer.start()
    while not predicate():
        if timer.elapsed() > timeout_ms:
            return False
        app.processEvents(QtCore.QEventLoop.ProcessEventsFlag.AllEvents, 20)
    return True


def engine_effect(effects: list[dict[str, Any]], top: str, name: str) -> dict[str, Any]:
    """The engine's catalogue row of ``name`` in the top folder ``top``: exactly one."""
    rows = [e for e in effects if e.get("name") == name and (e.get("category") or [None])[0] == top]
    assert len(rows) == 1, f"{top} ▸ {name}: {len(rows)} rows in the engine's catalogue"
    return rows[0]


def folder_key(effect: dict[str, Any]) -> str:
    """The Effects tree's key of the folder that shows ``effect``: ``<top>/<sub>`` or ``<top>``."""
    category = [str(c) for c in effect.get("category") or []]
    folder = effect.get("folder")
    return f"{category[0]}/{folder}" if folder else category[0]


def menu_path(effect: dict[str, Any]) -> str:
    return " ▸ ".join(str(c) for c in effect.get("category") or [])


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_shader_project_elements_are_reachable_in_the_qt_gui(app: Any, tmp_path: Path) -> None:
    from cfa4_qt.main_window import MainWindow
    from cfa4_qt.panels.effects import ROLE_ID, ROLE_KIND

    assert REAL is not None
    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    win = MainWindow(engine, settings)
    win.resize(1600, 1000)
    win.show()
    engine.start()
    fx = win.effects

    def history() -> list[str]:
        return [win.history.list.item(i).text() for i in range(win.history.list.count())]

    def find(eid: str) -> Any:
        it = QtWidgets.QTreeWidgetItemIterator(fx.tree)
        while it.value():
            if it.value().data(0, ROLE_ID) == eid:
                return it.value()
            it += 1
        return None

    def clips(kind: str) -> list[dict[str, Any]]:
        return [c for t in (win.sequence or {}).get(kind) or [] for c in t.get("items") or []]

    def clip_at_free_cut() -> int:
        """A video clip followed by another on its track, with no transition at that cut yet."""
        for t in (win.sequence or {}).get("video") or []:
            items = t.get("items") or []
            starts = {int(c["start"]) for c in items}
            for c in items:
                cut = int(c["end"])
                taken = any(
                    int(x["start"]) <= cut <= int(x["start"]) + int(x["duration"]) for x in t.get("transitions") or []
                )
                if cut in starts and not taken:
                    return int(c["clip"])
        raise AssertionError("the demo project has a cut without a transition")

    def select(clip: int) -> None:
        win.execute("timeline.select", {"clips": [clip]})
        assert wait_until(app, lambda: clip in ((win.sequence or {}).get("selection") or []), 10_000)

    def applied_once(what: str, run: Callable[[], None]) -> None:
        steps = len(history())
        run()
        assert wait_until(app, lambda: len(history()) == steps + 1, 10_000), f"{what}: {history()[-3:]}"
        app.processEvents(QtCore.QEventLoop.ProcessEventsFlag.AllEvents, 200)
        assert len(history()) == steps + 1, f"{what} is one undo step: {history()[-3:]}"

    def double_click(item: Any) -> Callable[[], None]:
        def run() -> None:
            fx.tree.itemDoubleClicked.emit(item, 0)

        return run

    def menu(path: tuple[str, ...]) -> Any:
        """The menu at ``path``, walked from the menu bar's own actions (a rebuilt bar keeps the
        old menus as children, so ``findChild`` could find one that is no longer shown)."""
        actions: list[Any] = list(win.menuBar().actions())
        found: Any = None
        for depth in range(1, len(path) + 1):
            name = "menu." + ".".join(path[:depth])
            found = next((a.menu() for a in actions if a.menu() is not None and a.menu().objectName() == name), None)
            if found is None:
                return None
            actions = found.actions()
        return found

    try:
        assert wait_until(app, lambda: win.sequence is not None and len(win.registry.commands) > 100, 60_000)
        assert wait_until(app, lambda: len(fx.effects) > 0 and len(fx.presets) > 0, 20_000)
        win.docks["Effects"].raise_()
        rows = {(top, name): engine_effect(fx.effects, top, name) for top, name in ELEMENTS}

        # every element is in the Effects tree, in the engine's folder
        for (top, name), e in rows.items():
            item = find(str(e["id"]))
            assert item is not None, f"{menu_path(e)} ▸ {name} is not in the Effects tree"
            assert item.text(0) == name
            parent = item.parent()
            assert parent is not None and parent.data(0, ROLE_ID) == folder_key(e), (
                f"{name}: in {parent.data(0, ROLE_ID) if parent else None}, the engine says {folder_key(e)}"
            )
            assert parent.data(0, ROLE_KIND) == "folder"
            top_item = parent if parent.parent() is None else parent.parent()
            assert top_item.data(0, ROLE_ID) == top
        for name in PRESETS:
            item = find(f"preset:{name}")
            assert item is not None and item.text(0) == name, f"Presets ▸ {name}"
            assert item.parent() is not None and item.parent().data(0, ROLE_ID) == "Presets"

        # the text animators: Graphics and Titles ▸ Text Animator
        animator_menu = menu(TEXT_ANIMATOR_MENU)
        assert animator_menu is not None, " ▸ ".join(TEXT_ANIMATOR_MENU)
        in_menu = {a.objectName(): a for a in animator_menu.actions()}
        for cid, label in TEXT_ANIMATORS.items():
            assert f"command.{cid}" in in_menu, f"{label} is not in {' ▸ '.join(TEXT_ANIMATOR_MENU)}"
            assert in_menu[f"command.{cid}"].text() == label

        # one element of each folder goes on the selected clip with a double click: one undo step
        video = clips("video")
        audio = clips("audio")
        assert video and audio, "the demo project has a video and an audio clip"
        first: dict[str, dict[str, Any]] = {}
        for e in rows.values():
            first.setdefault(folder_key(e), e)
        for key, e in first.items():
            if key.startswith("Video Transitions"):
                select(clip_at_free_cut())
            else:
                select(int((audio if key.startswith("Audio") else video)[0]["clip"]))
            item = find(str(e["id"]))
            applied_once(f"{key} ▸ {e['name']}", double_click(item))
        select(int(video[0]["clip"]))
        for name in PRESETS:
            applied_once(f"Presets ▸ {name}", double_click(find(f"preset:{name}")))
        # a text animator from its menu, on a title
        win.execute("graphics.newText", {"text": "K2"})
        action = in_menu["command.graphics.textAnimator.glitchPop"]
        assert wait_until(app, lambda: action.isEnabled(), 20_000), "Glitch Pop is enabled with a title selected"
        applied_once("Text Animator ▸ Glitch Pop", action.trigger)

        # the Hungarian GUI: translated names in the same folders
        win.set_language("hu")
        assert TR.language == "hu"
        fx.set_effects(list(fx.effects))  # the Effects panel reads its labels when it builds the tree
        for (_top, name), e in rows.items():
            item = find(str(e["id"]))
            assert item is not None and item.parent().data(0, ROLE_ID) == folder_key(e), name
            assert TR.has(name), f"{name} is not in i18n/hu.tsv"
            assert item.text(0) == TR.tr(name)
            folder = e.get("folder")
            if folder:
                assert TR.has(str(folder)), f"the folder {folder} is not in i18n/hu.tsv"
                assert item.parent().text(0) == TR.tr(str(folder))
        for name in PRESETS:
            assert TR.has(name), f"{name} is not in i18n/hu.tsv"
            assert find(f"preset:{name}").text(0) == TR.tr(name)
        animator_menu = menu(TEXT_ANIMATOR_MENU)
        assert animator_menu is not None and animator_menu.title() == TR.tr(TEXT_ANIMATOR_MENU[-1])
        in_menu = {a.objectName(): a for a in animator_menu.actions()}
        for cid, label in TEXT_ANIMATORS.items():
            assert TR.has(label), f"{label} is not in i18n/hu.tsv"
            assert in_menu[f"command.{cid}"].text() == TR.tr(label)
    finally:
        TR.set_language("en")
        win._quit_confirmed = True
        win.close()
