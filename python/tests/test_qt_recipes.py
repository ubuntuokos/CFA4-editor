"""F5: the Recipe Browser panel: search, filters, details, parameter inspector, preview curves, the
source view and Apply, against a fake engine (the Rust side is tested in `crates/engine`)."""

from __future__ import annotations

import os
from collections.abc import Iterator
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtCore = pytest.importorskip("PySide6.QtCore")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.panels import recipes as rp  # noqa: E402

SEC = 254_016_000_000

RISE = {
    "id": "soft-title-rise",
    "name": "Soft title rise",
    "category": "typography",
    "summary": "A title rises into place.",
    "tags": ["title"],
    "duration": 2 * SEC,
    "parameters": [
        {"name": "distance", "label": "Rise distance", "kind": {"type": "number", "min": 0.0, "max": 500.0, "default": 80.0}},
        {"name": "hold", "label": "Hold", "kind": {"type": "duration", "min": 0, "max": 2 * SEC, "default": SEC}},
        {"name": "fade", "label": "Fade", "kind": {"type": "toggle", "default": True}},
        {"name": "style", "label": "Look", "kind": {"type": "choice", "options": ["soft", "snappy"], "default": "soft"}},
    ],
    "license": {"spdx": "LicenseRef-CFA4-Own", "source": "x"},
    "provenance": {"origin": "own", "author": "CFA4 contributors"},
}
LIST = {
    "recipes": [
        {"id": "blur-in", "name": "Blur in", "category": "effects", "summary": "", "tags": ["blur"]},
        {"id": "soft-title-rise", "name": "Soft title rise", "category": "typography", "summary": "A title rises into place.", "tags": ["title"]},
    ],
    "categories": {"effects": 1, "typography": 1},
    "tags": {"blur": 1, "title": 1},
    "origins": {"own": 1, "user_made": 1},
    "motions": {"position": 1, "blur": 1},
    "total": 2,
}


def curves(y0: float = 80.0) -> dict[str, Any]:
    return {
        "id": "soft-title-rise",
        "duration": 2 * SEC,
        "ticksPerSecond": SEC,
        "tracks": [
            {"slot": "title", "property": "position_y", "unit": "px", "keys": [[0, y0], [SEC, 0.0]], "points": [[0, y0], [SEC, 0.0], [2 * SEC, 0.0]]},
            {"slot": "title", "property": "opacity", "unit": "%", "keys": [[0, 0.0], [SEC, 100.0]], "points": [[0, 0.0], [SEC, 100.0], [2 * SEC, 100.0]]},
        ],
    }


class FakeEngine:
    running = True

    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.fail: dict[str, str] = {}
        self.slots: list[str] = ["title"]

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        params = params or {}
        self.calls.append((command, params))
        if command in self.fail:
            if on_error:
                on_error(self.fail[command])
            return 0
        reply: Any = {}
        if command == "recipe.loadDir":
            reply = {"accepted": 2, "rejected": [{"file": "bad.json", "code": "RECIPE_SYNTAX", "message": "x"}], "recipes": 2}
        elif command == "style.loadDir":
            reply = {
                "accepted": [{"id": "quiet", "name": "Quiet documentary", "summary": "Slow cutting.", "hash": "ab" * 32, "license": "LicenseRef-CFA4-Own", "roles": ["documentary"]}],
                "rejected": [{"folder": "bad", "message": "no STYLE.md"}],
                "styles": 1,
            }
        elif command == "style.get":
            reply = {"id": "quiet", "tokens": {"soft-title-rise.distance": 40, "x": [1]}, "prose": "Cut slowly.\nHold shots.", "diagnostics": [{"line": 3, "message": "unknown field"}, 5]}
        elif command == "pack.extract":
            reply = {"dest": params.get("dest"), "files": ["a.json", "b.json"], "bytes": 10, "sha256": "0" * 64}
        elif command == "recipe.save":
            reply = {"id": "x", "file": "x.json", "outcome": "added", "status": "DRAFT", "contentHash": "0" * 64, "replaced": bool(params.get("replace"))}
        elif command == "recipe.search":
            reply = dict(LIST)
        elif command == "recipe.get":
            reply = {"recipe": RISE, "version": 1, "status": "DRAFT", "slots": self.slots, "contentHash": "0" * 64}
        elif command == "recipe.curves":
            reply = curves(float(params.get("params", {}).get("distance", 80.0)))
        if on_reply:
            on_reply(reply, None)
        return len(self.calls)

    def last(self, command: str) -> dict[str, Any]:
        return next(p for c, p in reversed(self.calls) if c == command)


@pytest.fixture(scope="module")
def app() -> Iterator[Any]:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def panel(engine: FakeEngine) -> rp.RecipeBrowserPanel:
    p = rp.RecipeBrowserPanel(engine)
    p.show()
    return p


def test_loading_a_folder_fills_the_list_and_the_filters(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    p.load_folder("/lib")
    assert e.last("recipe.loadDir") == {"path": "/lib"}
    assert p.list.count() == 2
    assert p.count.text() == "2 of 2 recipes"
    assert "2 recipes loaded." in p.note.text() and "bad.json" in p.note.text()
    assert [p.category.itemText(i) for i in range(p.category.count())] == ["All categories", "Effects (1)", "Typography (1)"]
    assert p.folder_label.text() == "/lib"
    assert {part[0] for part in p.automation_parts()} == {"recipes.item.blur-in", "recipes.item.soft-title-rise"}


def test_a_pack_is_unpacked_into_the_library_and_the_library_reloads(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    p.pick_archive = lambda _t, _s: "/downloads/cinema-pack.zip"
    p.import_pack()
    assert not any(c == "pack.extract" for c, _ in e.calls)
    assert "Open a recipe folder first" in p.note.text()
    p.load_folder("/lib")
    p.import_pack()
    assert e.last("pack.extract") == {"archive": "/downloads/cinema-pack.zip", "dest": "/lib/cinema-pack"}
    names = [c for c, _ in e.calls]
    assert names[names.index("pack.extract") + 1] == "recipe.loadDir", names
    assert "2 files unpacked into /lib/cinema-pack." in p.note.text()
    # an engine refusal is shown, nothing reloads
    e.fail["pack.extract"] = "PACK_PATH: bad name"
    n = len(e.calls)
    p.import_pack()
    assert "PACK_PATH" in p.note.text() and [c for c, _ in e.calls[n:]] == ["pack.extract"]
    # cancelling the dialog does nothing
    p.pick_archive = lambda _t, _s: ""
    n = len(e.calls)
    p.import_pack()
    assert len(e.calls) == n


def test_search_and_filters_go_to_the_engine(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    p.load_folder("/lib")
    p.search.setText("title")
    assert e.last("recipe.search") == {"query": "title"}
    p.category.setCurrentIndex(p.category.findData("typography"))
    assert e.last("recipe.search")["category"] == "typography"
    p.tag.setCurrentIndex(p.tag.findData("title"))
    assert e.last("recipe.search")["tag"] == "title"
    p.category.setCurrentIndex(0)
    assert "category" not in e.last("recipe.search")


def test_choosing_a_recipe_shows_details_parameters_and_the_preview(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    p.load_folder("/lib")
    p.select("soft-title-rise")
    assert p.name.text() == "Soft title rise"
    assert "Draft" in p.meta.text() and "v1" in p.meta.text() and "CFA4 contributors" in p.meta.text()
    assert p.slots.text() == ""
    assert set(p.editors) == {"distance", "hold", "fade", "style"}
    assert p.params == {"distance": 80.0, "hold": SEC, "fade": True, "style": "soft"}
    assert len(p.tracks) == 2 and p.preview.tracks == p.tracks
    assert p.apply_button.isEnabled()
    current = p.list.currentItem()
    assert current is not None and current.data(QtCore.Qt.ItemDataRole.UserRole) == "soft-title-rise"
    assert '"id": "soft-title-rise"' in p.source.toPlainText()


def test_a_parameter_change_asks_for_new_curves(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    p.load_folder("/lib")
    p.select("soft-title-rise")
    p.set_parameter("distance", 200)
    req = e.last("recipe.curves")
    assert req["recipe"] == "soft-title-rise" and req["params"]["distance"] == 200.0
    assert p.tracks[0]["points"][0] == (0.0, 200.0)
    p.set_parameter("hold", SEC // 2)
    assert e.last("recipe.curves")["params"]["hold"] == SEC // 2
    p.set_parameter("fade", False)
    p.set_parameter("style", "snappy")
    assert e.last("recipe.curves")["params"]["fade"] is False and e.last("recipe.curves")["params"]["style"] == "snappy"


def test_the_scrub_slider_reads_the_curves(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    p.load_folder("/lib")
    p.select("soft-title-rise")
    p.scrub.setValue(250)  # a quarter of 2 s = 0.5 s: half way up the 1 s rise
    assert "0.50 s" in p.values.text()
    tip = p.values.toolTip()
    assert "title · Position Y: 40.0 px" in tip
    assert "title · Opacity: 50.0 %" in tip
    p.scrub.setValue(1000)
    assert "Position Y: 0.0 px" in p.values.toolTip()


def test_apply_sends_the_recipe_and_its_parameters(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    sent: list[tuple[str, dict[str, Any]]] = []
    p.command.connect(lambda c, params: sent.append((c, params)))
    p.apply()  # nothing chosen yet: nothing sent
    assert sent == []
    p.load_folder("/lib")
    p.select("soft-title-rise")
    p.set_parameter("distance", 120)
    p.apply_button.click()
    assert sent == [("recipe.apply", {"recipe": "soft-title-rise", "params": {"distance": 120.0, "hold": SEC, "fade": True, "style": "soft"}})]


def test_a_transition_recipe_is_applied_across_the_edit(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    sent: list[tuple[str, dict[str, Any]]] = []
    p.command.connect(lambda c, params: sent.append((c, params)))
    p.load_folder("/lib")
    p.select("blur-in")
    p.recipes = [{**r, "category": "transition"} if r["id"] == "blur-in" else r for r in p.recipes]
    p.apply()
    assert [c for c, _ in sent] == ["recipe.applyTransition"]


def test_the_source_view_previews_the_edited_text(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    p.load_folder("/lib")
    p.select("soft-title-rise")
    p.source.setPlainText('{"id": "x"}')
    p._preview_source()  # the debounce timer's slot
    req = e.last("recipe.curves")
    assert req["source"] == '{"id": "x"}'
    e.fail["recipe.curves"] = "recipe.curves: RECIPE_SCHEMA: missing field"
    before = list(p.tracks)
    p._preview_source()
    assert "RECIPE_SCHEMA" in p.note.text()
    assert p.tracks == before, "a bad text leaves the last good preview"


def test_engine_errors_are_shown_not_raised(app: Any) -> None:
    e = FakeEngine()
    e.fail["recipe.loadDir"] = "no such folder"
    p = panel(e)
    seen: list[str] = []
    p.message.connect(seen.append)
    p.load_folder("/missing")
    assert p.note.text() == "no such folder" and seen == ["no such folder"]
    e.running = False
    p.refresh()
    p.select("soft-title-rise")
    p.load_folder("/lib")
    assert p.note.text() == "The engine is not running."


def test_hostile_engine_answers_do_not_break_the_panel(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    p._searched({"recipes": [None, 5, {"id": 3}, {"id": "ok", "name": "Ok", "category": 7}], "categories": [], "tags": {"a": "x"}, "total": "n"})
    assert p.list.count() == 1
    p.current = "ok"
    p._got("ok", {"recipe": {"name": 1, "parameters": [None, {"name": "a", "kind": {"type": "number"}}, {"name": "b", "kind": {"type": "choice", "options": 5}}]}, "slots": "x"})
    assert p.editors == {}
    p._curves("ok", {"duration": "x", "ticksPerSecond": -1, "tracks": [{"points": [[0, float("nan")], [1, 2]]}, {"points": "x"}, 3]})
    assert p.tracks == []
    clean = rp.clean_tracks([{"slot": "s", "property": "opacity", "points": [[0, 0], [1, 1]], "keys": [[0, "x"]]}])
    assert len(clean) == 1 and clean[0]["keys"] == []
    assert len(rp.clean_tracks([{"points": [[0, 0], [1, 1]]}] * 500)) == rp.MAX_TRACKS


def test_the_panel_is_listed_in_the_window_menu(app: Any) -> None:
    from cfa4_qt.window_menu import PANELS

    assert "Recipes" in [x.title for x in PANELS]


class AskingPanel(rp.RecipeBrowserPanel):
    """The panel with the question answered ahead of time."""

    answer = False

    def __init__(self, engine: FakeEngine) -> None:
        super().__init__(engine)
        self.asked: list[str] = []

    def confirm_replace(self, message: str) -> bool:
        self.asked.append(message)
        return self.answer


def test_keyframes_in_the_way_are_confirmed_and_the_call_sent_again_with_replace(app: Any) -> None:
    p = AskingPanel(FakeEngine())
    sent: list[tuple[str, dict[str, Any]]] = []
    p.command.connect(lambda c, params: sent.append((c, params)))
    refusal = "recipe.apply: `position` already has 3 keyframe(s) inside the recipe's time range; give `replace: true` to overwrite them"
    call = {"recipe": "soft-title-rise", "params": {}}
    assert p.apply_refused("recipe.apply", call, refusal) is False
    assert sent == [] and p.asked == [refusal]
    assert "keeps its keyframes" in p.note.text()
    p.answer = True
    assert p.apply_refused("recipe.apply", call, refusal) is True
    assert sent == [("recipe.apply", {**call, "replace": True})]
    # other refusals, other commands and a call that already said replace are not asked again
    sent.clear()
    p.asked.clear()
    assert p.apply_refused("recipe.apply", call, "recipe.apply: unknown recipe") is False
    assert p.apply_refused("recipe.curves", call, refusal) is False
    assert p.apply_refused("recipe.apply", {**call, "replace": True}, refusal) is False
    assert sent == [] and p.asked == []


def test_origin_and_motion_filters_go_to_the_engine(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    p.load_folder("/lib")
    assert [p.origin.itemText(i) for i in range(p.origin.count())] == ["All origins", "Mine (1)", "Own (1)"]
    assert [p.motion.itemText(i) for i in range(p.motion.count())] == ["All motion", "Blur (1)", "Position (1)"]
    p.origin.setCurrentIndex(p.origin.findData("user_made"))
    assert e.last("recipe.search")["origin"] == "user_made"
    p.motion.setCurrentIndex(p.motion.findData("position"))
    assert e.last("recipe.search")["property"] == "position"
    p.origin.setCurrentIndex(0)
    p.motion.setCurrentIndex(0)
    last = e.last("recipe.search")
    assert "origin" not in last and "property" not in last


def test_favourites_are_kept_and_filter_the_list(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    p.load_folder("/lib")
    assert not p.favourite.isEnabled(), "nothing chosen yet"
    p.select("soft-title-rise")
    assert p.favourite.isEnabled() and p.favourite.text() == "Add to favourites"
    p.favourite.click()
    assert p.is_favourite("soft-title-rise") and p.favourite.isChecked() and p.favourite.text() == "Remove from favourites"
    p.show_set.setCurrentIndex(p.show_set.findData("favourites"))
    assert e.last("recipe.search")["ids"] == ["soft-title-rise"]
    p.favourite.click()  # off again; the list asks again
    assert not p.is_favourite("soft-title-rise")
    assert e.last("recipe.search")["ids"] == []
    p.show_set.setCurrentIndex(0)
    assert "ids" not in e.last("recipe.search")


def test_recently_used_follows_apply_and_stays_short(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    p.command.connect(lambda c, params: None)
    p.load_folder("/lib")
    p.select("soft-title-rise")
    p.apply()
    p.select("blur-in")
    p.apply()
    p.select("soft-title-rise")
    p.apply()
    p.show_set.setCurrentIndex(p.show_set.findData("recent"))
    assert e.last("recipe.search")["ids"] == ["soft-title-rise", "blur-in"], "the latest first, each once"
    for i in range(30):
        p.remember_used(f"r{i}")
    assert len(p._ids(rp.RECENT_KEY)) == rp.MAX_RECENT


def test_favourites_survive_in_the_settings(app: Any) -> None:
    from PySide6.QtCore import QSettings

    path = str(__import__("pathlib").Path(__import__("tempfile").mkdtemp()) / "s.ini")
    s = QSettings(path, QSettings.Format.IniFormat)
    p = panel(FakeEngine())
    p.attach_settings(s)
    p.load_folder("/lib")
    p.select("blur-in")
    p.favourite.click()
    s.sync()
    q = panel(FakeEngine())
    q.attach_settings(QSettings(path, QSettings.Format.IniFormat))
    assert q.is_favourite("blur-in")
    # a damaged value is not a list of ids: it reads as none, never raises
    s.setValue(rp.FAVOURITES_KEY, 7)
    assert q._ids(rp.FAVOURITES_KEY) == []


def test_a_chosen_style_goes_with_apply_and_none_sends_nothing(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    got: list[tuple[str, dict[str, Any]]] = []
    p.command.connect(lambda c, d: got.append((c, d)))
    p.load_folder("/lib")
    p.select("soft-title-rise")
    p.apply()
    assert "style" not in got[-1][1]
    p.load_styles("/styles")
    assert e.last("style.loadDir") == {"path": "/styles"}
    assert "1 styles loaded." in p.note.text() and "no STYLE.md" in p.note.text()
    assert [p.style_box.itemText(i) for i in range(p.style_box.count())] == ["No style", "Quiet documentary"]
    assert p.style_reference() == "", "loading a folder does not choose a style"
    p.style_box.setCurrentIndex(1)
    assert p.style_reference() == "quiet@" + "ab" * 32
    assert "Slow cutting." in p.style_note.text() and "documentary" in p.style_note.text()
    p.apply()
    assert got[-1][1]["style"] == "quiet@" + "ab" * 32
    p.style_box.setCurrentIndex(0)
    p.apply()
    assert "style" not in got[-1][1]


def test_the_person_chooses_which_selected_clip_goes_into_which_slot(app: Any) -> None:
    e = FakeEngine()
    e.slots = ["from", "to"]
    p = panel(e)
    sent: list[tuple[str, dict[str, Any]]] = []
    p.command.connect(lambda c, params: sent.append((c, params)))
    p.load_folder("/lib")
    p.set_selection([7])
    p.select("blur-in")
    assert not p.bind_host.isVisibleTo(p)  # one clip for two slots: no choice, the engine reports it
    p.set_selection([7, 9, 12, True, "x"])
    assert [n for n, _ in p.bind_boxes] == ["from", "to"]
    assert [b.currentData() for _, b in p.bind_boxes] == [7, 9]
    p.bind_boxes[0][1].setCurrentIndex(2)
    p.apply()
    assert sent[-1][0] == "recipe.apply" and sent[-1][1]["bind"] == {"from": 12, "to": 9}
    p.recipes = [{**r, "category": "transition"} if r["id"] == "blur-in" else r for r in p.recipes]
    p.apply()
    assert sent[-1][0] == "recipe.applyTransition" and (sent[-1][1]["from"], sent[-1][1]["to"]) == (12, 9)
    assert "bind" not in sent[-1][1]
    # a one-slot recipe sends no binding
    e.slots = ["title"]
    p.select("soft-title-rise")
    p.apply()
    assert "bind" not in sent[-1][1]


def test_a_chosen_style_shows_its_tokens_prose_and_diagnostics(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    p.load_folder("/lib")
    p.load_styles("/styles")
    assert not p.style_detail.isVisibleTo(p)
    p.style_box.setCurrentIndex(1)
    assert e.last("style.get") == {"style": "quiet@" + "ab" * 32}
    text = p.style_detail.toPlainText()
    assert p.style_detail.isVisibleTo(p) and p.style_detail.isReadOnly()
    assert "soft-title-rise.distance = 40" in text and "Cut slowly." in text and "3: unknown field" in text
    p.style_box.setCurrentIndex(0)
    assert p.style_detail.toPlainText() == "" and not p.style_detail.isVisibleTo(p)
    # an engine refusal is shown and leaves the panel standing
    e.fail["style.get"] = "STYLE_HASH: changed"
    p.style_box.setCurrentIndex(1)
    assert "STYLE_HASH" in p.note.text()


def test_the_source_text_is_saved_into_the_open_library_and_the_library_reloads(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    p.source.setEnabled(True)
    p.source.setPlainText('{"id": "x"}')
    p.save_source()
    assert not any(c == "recipe.save" for c, _ in e.calls)
    assert "Open a recipe folder first" in p.note.text()
    p.load_folder("/lib")
    p.source.setEnabled(True)
    p.source.setPlainText('{"id": "x"}')
    p.save_source()
    assert e.last("recipe.save") == {"source": '{"id": "x"}', "dir": "/lib"}
    names = [c for c, _ in e.calls]
    assert names[names.index("recipe.save") + 1] == "recipe.loadDir", names
    assert "x.json saved to the library as a draft" in p.note.text()
    # an engine refusal is shown and nothing reloads
    e.fail["recipe.save"] = "only a recipe with `provenance.origin` = `user_made` can be saved"
    n = len(e.calls)
    p.source.setPlainText('{"id": "x"}')
    p.save_source()
    assert "user_made" in p.note.text() and [c for c, _ in e.calls[n:]] == ["recipe.save"]


def test_saving_over_an_existing_file_asks_and_defaults_to_no(app: Any) -> None:
    e = FakeEngine()
    p = panel(e)
    p.load_folder("/lib")
    p.source.setEnabled(True)
    p.source.setPlainText("{}")
    e.fail["recipe.save"] = "`x.json` already exists in the folder; save with `replace: true` to overwrite it"
    p.confirm_overwrite = lambda _m: False  # type: ignore[method-assign,assignment]
    n = len(e.calls)
    p.save_source()
    assert [c for c, _ in e.calls[n:]] == ["recipe.save"] and "stays as it was" in p.note.text()
    p.confirm_overwrite = lambda _m: True  # type: ignore[method-assign,assignment]
    e.fail["recipe.save"] = "`x.json` already exists in the folder; save with `replace: true` to overwrite it"
    n = len(e.calls)
    p.save_source()
    saves = [p2 for c, p2 in e.calls[n:] if c == "recipe.save"]
    assert len(saves) == 2 and saves[1].get("replace") is True
