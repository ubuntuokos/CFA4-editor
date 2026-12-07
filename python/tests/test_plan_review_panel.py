"""Plan Review panel (PLR-F1): the block model is drawn without HTML, hostile input is bounded."""

from __future__ import annotations

import os
import time

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")
from cfa4_qt.panels.plan_review import PlanReviewPanel, context_text  # noqa: E402
from cfa4_qt.panels.plan_review_view import render  # noqa: E402
from PySide6.QtGui import QTextDocument  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

SECTIONS = [
    {"key": "", "level": 0, "title": "", "blocks": [{"kind": "paragraph", "text": "intro"}]},
    {
        "key": "plan",
        "level": 1,
        "title": "Plan",
        "blocks": [
            {"kind": "list_item", "depth": 0, "checked": False, "text": "one"},
            {"kind": "list_item", "depth": 1, "checked": True, "text": "two"},
            {"kind": "code", "lang": "rust", "text": "fn x() {}"},
            {"kind": "table", "text": "a\tb\n1\t2"},
            {"kind": "alert", "label": "warning", "text": "careful"},
            {"kind": "html_source", "text": "<img src=x onerror=alert(1)>"},
        ],
    },
]


@pytest.fixture(scope="module")
def app() -> QApplication:
    return QApplication.instance() or QApplication([])  # type: ignore[return-value]


class FakeEngine:
    running = True

    def __init__(self) -> None:
        self.calls: list[tuple[str, dict]] = []  # type: ignore[type-arg]

    def call(self, method, params=None, on_reply=None, on_error=None):  # type: ignore[no-untyped-def]
        self.calls.append((method, params or {}))
        return 1


def test_blocks_are_drawn_as_text_and_html_stays_source(app: QApplication) -> None:
    doc = QTextDocument()
    anchors = render(doc, SECTIONS)
    text = doc.toPlainText()
    assert "☐ one" in text and "☑ two" in text
    assert "<img src=x onerror=alert(1)>" in text  # shown as text
    assert "a │ b" in text
    assert anchors["plan"] > anchors[""]
    assert "<img" not in doc.toHtml().replace("&lt;img", "")  # no real image element


def test_hostile_model_is_bounded(app: QApplication) -> None:
    doc = QTextDocument()
    render(doc, "not a list")
    render(doc, [None, 3, {"blocks": "x", "level": "x"}, {"key": 1, "blocks": [None, {"kind": 5}]}])
    big = [{"key": f"s{i}", "level": 1, "title": "t", "blocks": [{"kind": "paragraph", "text": "x" * 50}] * 20} for i in range(500)]
    t0 = time.perf_counter()
    render(doc, big)
    assert time.perf_counter() - t0 < 10


def test_panel_is_read_only_and_asks_the_engine(app: QApplication) -> None:
    engine = FakeEngine()
    panel = PlanReviewPanel(engine)
    panel.refresh()
    assert engine.calls == [("plan.list", {})]
    panel.set_plans({"plans": [{"title": "My plan", "state": "in_review", "versionId": "v1"}]})
    panel.plans.setCurrentRow(0)
    assert [c[0] for c in engine.calls[1:]] == ["plan.get", "plan.outline"]
    panel.set_outline({"sections": SECTIONS})
    assert panel.outline.topLevelItemCount() == 2
    panel.set_version({"contentSha256": "ab", "meta": {"goal": "ship"}})
    ctx = panel.context.toPlainText()
    assert "ship" in ctx and "Not Provided" in ctx
    assert panel.context.isReadOnly()
    assert not hasattr(panel, "approve")


def test_context_text_never_invents_values() -> None:
    assert context_text({}).count("Not Provided") == 10
