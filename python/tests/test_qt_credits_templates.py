"""Credits template browser (F10-C17, CFA4-TITLE-CREDITS-001 3.2; Q7, Q16, Q17): it only calls
engine commands. A fake engine checks the requests and the filters; a real engine (when built)
the whole path: kinds, genres, a picture, save under a new name, export and import."""

from __future__ import annotations

import os
from pathlib import Path
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from PySide6 import QtCore, QtWidgets  # noqa: E402

from cfa4_qt.engine import EngineClient, locate_engine  # noqa: E402
from cfa4_qt.panels.credits_templates import (  # noqa: E402
    GENRES,
    KINDS,
    GenreDialog,
    TemplateBrowser,
    genre_name,
    matches,
    template_name,
)

REAL = locate_engine()

CREDITS: list[dict[str, Any]] = [
    {"id": "cfa4-genre-horror", "name": "Horror", "category": "builtin", "kinds": ["opening", "roll"], "genres": ["horror"], "license": "MIT OR Apache-2.0"},
    {"id": "cfa4-news-crawl", "name": "News Crawl", "category": "builtin", "kinds": ["broadcast"], "genres": ["news"]},
    {"id": "noir", "name": "Noir", "category": "user", "kinds": ["roll"], "genres": ["user-noir"], "genreNames": [{"id": "user-noir", "name": "Noir"}]},
]
GRAPHICS: list[dict[str, Any]] = [{"id": "builtin:lower-third-slab", "name": "Lower Third – Slab", "category": "Lower Thirds", "source": "builtin"}]


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


class FakeEngine:
    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.genres = [{"id": g, "name": n, "builtin": True, "hidden": False} for g, n in GENRES.items()]

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        params = params or {}
        self.calls.append((command, params))
        result: Any = {}
        if command == "graphics.credits.templates":
            result = {"templates": CREDITS}
        elif command == "graphics.template.list":
            result = GRAPHICS
        elif command == "graphics.credits.genres":
            result = {"genres": self.genres}
        elif command == "graphics.credits.template.get":
            result = {"sampleCsv": "Head,Body\n,THE TITLE\n"}
        elif command == "graphics.credits.genre.add":
            self.genres.append({"id": "user-noir", "name": params["name"], "builtin": False, "hidden": False})
            result = {"id": "user-noir"}
        elif command == "graphics.credits.genre.remove":
            for g in self.genres:
                if g["id"] == params["id"] and g["builtin"]:
                    g["hidden"] = not params.get("show", False)
        elif command == "graphics.credits.template.save":
            result = {"id": "my-horror"}
        if on_reply is not None:
            on_reply(result, None)
        return len(self.calls)


def test_filters_by_kind_genre_source_and_text() -> None:
    horror, news, noir = CREDITS
    graphic = dict(GRAPHICS[0], graphics=True, builtin=True)
    assert matches(horror, "opening", "horror", "builtin", "")
    assert not matches(horror, "broadcast", None, None, "")
    assert not matches(news, None, "horror", None, "")
    assert matches(noir, None, "user-noir", "user", "no")
    assert not matches(noir, None, None, "builtin", "")
    assert matches(news, None, None, None, "CRAWL")
    # graphics templates: no genre, their kind follows their category
    assert matches(graphic, "lowerThird", None, None, "")
    assert not matches(graphic, "roll", None, None, "")
    assert not matches(graphic, None, "horror", None, "")
    assert not matches(graphic, None, None, "user", "")
    assert len(KINDS) == 10 and len(GENRES) == 21
    assert genre_name({"id": "drama", "name": "Drama", "builtin": True}) == "Drama"
    assert genre_name({"id": "user-noir", "name": "Noir", "builtin": False}) == "Noir"
    assert template_name(noir) == "Noir"


def test_browser_lists_shows_and_saves_under_a_new_name(app: Any) -> None:
    eng = FakeEngine()
    dlg = TemplateBrowser(eng)
    # credits and graphics templates in one list
    assert dlg.list.count() == 4
    dlg.genre.setCurrentIndex(dlg.genre.findData("horror"))
    assert dlg.list.count() == 1 and (dlg.current() or {}).get("id") == "cfa4-genre-horror"
    # a picture of its sample was asked for, with the template
    thumb = [p for c, p in eng.calls if c == "graphics.credits.thumbnail"]
    assert thumb and thumb[-1]["template"] == "cfa4-genre-horror" and "THE TITLE" in thumb[-1]["csv"]
    assert "Horror" in dlg.details.text() and not dlg.delete_button.isEnabled()
    dlg.save_as("My Horror", "project", ["opening"], ["horror"])
    save = [p for c, p in eng.calls if c == "graphics.credits.template.save"][-1]
    assert save == {"name": "My Horror", "where": "project", "basedOn": "cfa4-genre-horror", "kinds": ["opening"], "genres": ["horror"]}
    dlg.export_to("/tmp/x.cfa4credtpl")
    assert ("graphics.credits.template.export", {"id": "cfa4-genre-horror", "to": "/tmp/x.cfa4credtpl"}) in eng.calls
    # the kind filter, and the graphics templates
    dlg.genre.setCurrentIndex(0)
    dlg.kind.setCurrentIndex(dlg.kind.findData("lowerThird"))
    assert [dlg.entries[i]["id"] for i in range(dlg.list.count())] == ["builtin:lower-third-slab"]
    assert not dlg.export_button.isEnabled()
    dlg.show_graphics.setChecked(False)
    assert dlg.list.count() == 0
    # a chosen credits template goes to the Credits window
    dlg.kind.setCurrentIndex(0)
    chosen: list[str] = []
    dlg.template_chosen.connect(chosen.append)
    dlg.list.setCurrentRow(0)
    dlg.use()
    assert chosen == ["cfa4-genre-horror"]
    dlg.import_file("/tmp/a.fcgt")
    dlg.import_file("/tmp/b.cfa4credtpl", "project")
    assert ("graphics.template.install", {"path": "/tmp/a.fcgt"}) in eng.calls
    assert ("graphics.credits.template.import", {"path": "/tmp/b.cfa4credtpl", "where": "project"}) in eng.calls


def test_genre_dialog_adds_and_hides(app: Any) -> None:
    eng = FakeEngine()
    dlg = GenreDialog(eng)
    assert dlg.list.count() == 21
    dlg.add("Noir")
    assert dlg.list.count() == 22 and dlg.current_id() == "user-noir" and dlg.rename_button.isEnabled()
    dlg.list.setCurrentRow(0)
    assert not dlg.rename_button.isEnabled()
    dlg.remove("drama")
    assert dlg.current_id() == "drama" and dlg.show_button.isEnabled() and not dlg.remove_button.isEnabled()
    dlg.show_genre("drama")
    assert not dlg.show_button.isEnabled()


def wait_until(app: Any, cond: Any, ms: int) -> bool:
    timer = QtCore.QElapsedTimer()
    timer.start()
    while timer.elapsed() < ms:
        app.processEvents(QtCore.QEventLoop.ProcessEventsFlag.AllEvents, 50)
        if cond():
            return True
    return bool(cond())


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_template_browser(app: Any, tmp_path: Path) -> None:
    assert REAL is not None
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    engine.start()
    try:
        dlg = TemplateBrowser(engine)
        assert wait_until(app, lambda: dlg.genre.count() > 21 and len(dlg.credits) > 20, 60_000), dlg.status.text()
        dlg.genre.setCurrentIndex(dlg.genre.findData("western"))
        assert wait_until(app, lambda: (dlg.current() or {}).get("id") == "cfa4-genre-western", 10_000)
        assert wait_until(app, lambda: dlg.preview.pixmap() is not None and not dlg.preview.pixmap().isNull(), 60_000), dlg.status.text()
        dlg.save_as("Saját western", "user", ["opening", "roll"], ["western"])
        assert wait_until(app, lambda: any(t["id"] == "saját-western" for t in dlg.credits), 30_000), dlg.status.text()
        out = tmp_path / "w.cfa4credtpl"
        dlg.export_to(str(out))
        assert wait_until(app, out.is_file, 30_000), dlg.status.text()
    finally:
        engine.stop()
