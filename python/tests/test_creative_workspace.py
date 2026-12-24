"""Creative Workspace P0 panels: parsers, model card, and complementary schema mapping."""

from __future__ import annotations

import os
from collections.abc import Iterator
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_backlothub.creative.mapping import BACKLOT_TABLES_NOT_DUPLICATED, STORY_TABLES, production_link  # noqa: E402
from cfa4_qt.i18n import TR, tr  # noqa: E402
from cfa4_qt.panels.creative_canvas import object_rows  # noqa: E402
from cfa4_qt.panels.creative_model_card import NOTICE, ModelRecommendCard  # noqa: E402
from cfa4_qt.panels.creative_projects import step_rows  # noqa: E402
from cfa4_qt.panels.creative_skills import skill_rows  # noqa: E402


@pytest.fixture(scope="module")
def app() -> Iterator[Any]:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


class FakeEngine:
    running = True

    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.calls.append((command, params or {}))
        if on_reply is not None:
            if command == "creative.model.recommend":
                on_reply(
                    {
                        "function": "storyboard",
                        "distributesModels": False,
                        "recommendations": [
                            {
                                "function": "storyboard",
                                "hardware": "8 GiB VRAM",
                                "source": "user-chosen",
                                "license": "model terms",
                            }
                        ],
                    },
                    None,
                )
            else:
                on_reply({}, None)
        return 1


def test_step_rows_read_manual_mode() -> None:
    rows = step_rows({"execution": {"steps": [{"id": "cut", "label": "Cut", "mode": "MANUAL", "state": "READY"}]}})
    assert rows == [("cut", "Cut", "MANUAL", "READY")]


def test_object_rows_keep_versions() -> None:
    rows = object_rows({"objects": [{"id": "frame-1", "kind": "STORYBOARD_FRAME", "current": 2, "versions": [{"version": 1}, {"version": 2}]}]})
    assert rows == [("frame-1", "STORYBOARD_FRAME", 2, [1, 2])]


def test_skill_rows_mark_untrusted_blocked() -> None:
    rows = skill_rows({"skills": [{"id": "sk", "version": 1, "name": "Ext", "state": "QUARANTINED", "blocked": True}]})
    assert rows[0][4] is True


def test_story_schema_does_not_duplicate_backlot_tables() -> None:
    assert set(STORY_TABLES).isdisjoint(BACKLOT_TABLES_NOT_DUPLICATED)
    assert production_link("prod-1") == "prod-1"
    with pytest.raises(ValueError):
        production_link("x" * 65)


def test_model_card_states_cfa4_does_not_distribute_models(app: Any) -> None:
    previous = TR.language
    TR.set_language("en")
    try:
        engine = FakeEngine()
        card = ModelRecommendCard(engine)
        card.refresh()
        assert "does not distribute models" in NOTICE
        assert tr(NOTICE) in card.body.text()
        assert "does not distribute models" in card.body.text()
        assert "storyboard" in card.detail.text()
        assert engine.calls[0][0] == "creative.model.recommend"
    finally:
        TR.set_language(previous)
