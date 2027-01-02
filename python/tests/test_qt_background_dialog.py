"""Clip ▸ Background ▸ Blur Background… / Replace Background…: the dialog builds the parameters of
the two ``ai.matting.background.*`` commands, shows an engine refusal, and every new menu text has a
row in the catalogs (matting plan 1.1, BG-1)."""

from __future__ import annotations

import os
from pathlib import Path
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

pytest.importorskip("PySide6")

from PySide6.QtWidgets import QApplication, QWidget  # noqa: E402

from cfa4_qt.panels.background import BLUR, REPLACE, BackgroundDialog  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]


class FakeEngine:
    def __init__(self, reply: Any = None, error: str | None = None) -> None:
        self.reply = reply if reply is not None else {"applied": [{"clip": 1, "index": 0}]}
        self.error = error
        self.calls: list[tuple[str, dict[str, Any]]] = []

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        self.calls.append((command, params))
        if self.error is not None:
            on_error(self.error)
        else:
            on_reply(self.reply, None)


@pytest.fixture(scope="module")
def app() -> QApplication:
    found = QApplication.instance()
    return found if isinstance(found, QApplication) else QApplication([])


PARENTS: list[QWidget] = []  # the parent owns the dialog's children: keep it alive for the test


def dialog(app: QApplication, command: str, engine: FakeEngine, done: list[str]) -> BackgroundDialog:
    parent = QWidget()
    PARENTS.append(parent)
    return BackgroundDialog(parent, engine, command, done.append)  # type: ignore[arg-type]


def test_blur_sends_its_parameters(app: QApplication) -> None:
    engine, done = FakeEngine(), list[str]()
    d = dialog(app, BLUR, engine, done)
    d.matte_layer.setValue(3)
    d.source.setCurrentIndex(1)
    d.max_blur.setValue(42.0)
    d.feather.setValue(7.0)
    d.invert.setChecked(True)
    d.apply()
    assert engine.calls == [
        (BLUR, {"matteLayer": 3, "source": "luminance", "feather": 7.0, "stretch": True, "invert": True, "max": 42.0}),
    ]
    assert len(done) == 1 and not d.isVisible()


def test_replace_sends_the_replacement_track_and_no_blur(app: QApplication) -> None:
    engine, done = FakeEngine(), list[str]()
    d = dialog(app, REPLACE, engine, done)
    d.replacement.setValue(5)
    d.apply()
    command, params = engine.calls[0]
    assert command == REPLACE and params["replacement"] == 5 and "max" not in params and params["source"] == "alpha"


def test_an_engine_refusal_stays_in_the_dialog(app: QApplication) -> None:
    engine, done = FakeEngine(error="select clips first"), list[str]()
    d = dialog(app, BLUR, engine, done)
    d.apply()
    assert d.error.text() == "select clips first" and not d.error.isHidden() and done == []


def test_other_commands_are_refused(app: QApplication) -> None:
    with pytest.raises(ValueError):
        dialog(app, "clip.delete", FakeEngine(), [])


def test_the_new_menu_texts_have_rows_in_every_catalog() -> None:
    for path in sorted((ROOT / "i18n").glob("*.tsv")):
        if path.stem in ("en-au", "en-gb"):
            continue
        text = path.read_text(encoding="utf-8")
        for key in ("Blur Background…", "Replace Background…"):
            assert f"\t{key}\t" in text, f"{path.name}: {key}"
