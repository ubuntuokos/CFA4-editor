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


# ----- PLR-F2: annotations and compare ---------------------------------------------------------------
from cfa4_qt.panels.plan_review_changes import render_diff  # noqa: E402
from cfa4_qt.panels.plan_review_map import Seg, range_to_doc, selection_to_range  # noqa: E402

F2_SECTIONS = [
    {
        "key": "goal",
        "level": 1,
        "title": "Goal",
        "blocks": [
            {"kind": "paragraph", "text": "A😀B café"},
            {"kind": "list_item", "depth": 0, "checked": None, "text": "second item"},
            {"kind": "table", "text": "c1\tc2\nd1\td2"},
            {"kind": "quote", "text": "q1\nq2"},
        ],
    },
    {"key": "other", "level": 1, "title": "Other", "blocks": [{"kind": "paragraph", "text": "elsewhere"}]},
]


def _canon(section: dict) -> str:  # type: ignore[type-arg]
    return "\n".join(b["text"] for b in section["blocks"])


def _doc_range(segs: list[Seg], text: str, key: str = "goal") -> tuple[int, int]:
    """Document positions of the first verbatim occurrence of ``text`` in one segment."""
    for s in segs:
        if s.key == key and text in s.text:
            from cfa4_qt.panels.plan_review_map import u16_len

            a = s.doc_start + u16_len(s.text[: s.text.index(text)])
            return a, a + u16_len(text)
    raise AssertionError(text)


def test_selection_maps_to_scalar_offsets_and_back(app: QApplication) -> None:
    doc = QTextDocument()
    segs: list[Seg] = []
    render(doc, F2_SECTIONS, segs)
    canon = _canon(F2_SECTIONS[0])
    # a selection that starts after an emoji (2 UTF-16 units, 1 scalar)
    a, b = _doc_range(segs, "B café")
    key, s, e = selection_to_range(segs, a, b)  # type: ignore[misc]
    assert key == "goal" and canon[s:e] == "B café" and s == 2
    # the list item, past its "• " mark, and a table cell and a quote line
    for word in ("second item", "d2", "q2"):
        a, b = _doc_range(segs, word)
        key, s, e = selection_to_range(segs, a, b)  # type: ignore[misc]
        assert canon[s:e] == word, word
    # and back: the canonical range lands on the same document text
    spans = range_to_doc(segs, "goal", 2, 8)
    from PySide6.QtGui import QTextCursor

    cur = QTextCursor(doc)  # document positions are UTF-16 units, so read through a cursor
    cur.setPosition(spans[0][0])
    cur.setPosition(spans[0][1], QTextCursor.MoveMode.KeepAnchor)
    assert cur.selectedText() == "B café"


def test_selection_over_two_sections_or_nothing_is_refused(app: QApplication) -> None:
    doc = QTextDocument()
    segs: list[Seg] = []
    render(doc, F2_SECTIONS, segs)
    a, _ = _doc_range(segs, "A😀B")
    _, b = _doc_range(segs, "elsewhere", "other")
    assert selection_to_range(segs, a, b) is None
    assert selection_to_range(segs, 3, 3) is None
    assert selection_to_range([], 0, 5) is None


class RecEngine(FakeEngine):
    def __init__(self) -> None:
        super().__init__()
        self.replies: dict[str, object] = {}

    def call(self, method, params=None, on_reply=None, on_error=None):  # type: ignore[no-untyped-def]
        self.calls.append((method, params or {}))
        return 1


def test_annotating_a_selection_sends_scalar_offsets(app: QApplication) -> None:
    engine = RecEngine()
    panel = PlanReviewPanel(engine)
    panel.version_id = "v1"
    panel.set_outline({"sections": F2_SECTIONS})
    engine.calls.clear()
    a, b = _doc_range(panel.segs, "B café")
    cur = panel.document.textCursor()
    cur.setPosition(a)
    cur.setPosition(b, cur.MoveMode.KeepAnchor)
    panel.document.setTextCursor(cur)
    assert panel.add_annotation("a note")
    method, params = engine.calls[-1]
    assert method == "plan.annotation.create"
    assert (params["sectionKey"], params["start"], params["end"], params["body"]) == ("goal", 2, 8, "a note")
    # no selection: nothing is sent, the user is told why
    cur.clearSelection()
    panel.document.setTextCursor(cur)
    n = len(engine.calls)
    assert not panel.add_annotation("x")
    assert len(engine.calls) == n and "Select" in panel.status.text()


def test_annotation_list_highlights_only_placed_notes_and_confirms_candidates(app: QApplication) -> None:
    engine = RecEngine()
    panel = PlanReviewPanel(engine)
    panel.version_id = "v2"
    panel.set_outline({"sections": F2_SECTIONS})
    rows = [
        {"annotationId": "a1", "kind": "risk", "state": "opened", "body": "placed", "outcome": "carried", "sectionKey": "goal", "start": 2, "end": 8},
        {
            "annotationId": "a2",
            "kind": "comment",
            "state": "opened",
            "body": "lost",
            "outcome": "needs_reanchor",
            "sectionKey": "goal",
            "candidates": [{"section_key": "other", "start": 0, "end": 4}],
        },
        {"annotationId": "a3", "kind": "comment", "state": "opened", "body": "gone", "outcome": "orphaned"},
    ]
    panel.set_annotations({"annotations": rows})
    assert panel.annotations.count() == 3
    assert len(panel.document.extraSelections()) == 1  # only the placed one is marked
    assert "needs a new place" in panel.annotations.item(1).text()
    engine.calls.clear()
    panel.annotations.setCurrentRow(2)
    panel.confirm_first_candidate()
    assert engine.calls == []  # orphaned: no candidate
    panel.annotations.setCurrentRow(1)
    panel.confirm_first_candidate()
    assert engine.calls[-1][0] == "plan.annotation.reanchor"
    assert engine.calls[-1][1]["start"] == 0 and engine.calls[-1][1]["sectionKey"] == "other"
    # resolve / delete send user events only
    panel.annotations.setCurrentRow(0)
    panel._event("deleted")
    assert engine.calls[-1][1]["event"] == "deleted" and engine.calls[-1][1]["actorKind"] == "user"
    assert not hasattr(panel, "approve")


def test_compare_draws_words_blocks_fields_and_scope(app: QApplication) -> None:
    old = [{"key": "goal", "blocks": [{"text": "Build the fast engine"}, {"text": "gone block"}]}]
    new = [{"key": "goal", "blocks": [{"text": "Build the stable engine"}, {"text": "fresh block"}]}, {"key": "n", "blocks": [{"text": "x"}]}]
    diff = {
        "sections": [
            {
                "key": "goal",
                "old_key": "goal",
                "title": "Goal",
                "status": "changed",
                "moved": False,
                "renamed": False,
                "word_diff_skipped": False,
                "blocks": [
                    {
                        "kind": "changed",
                        "old_index": 0,
                        "new_index": 0,
                        "words": [{"op": "equal", "text": "Build the "}, {"op": "delete", "text": "fast"}, {"op": "insert", "text": "stable"}, {"op": "equal", "text": " engine"}],
                    },
                    {"kind": "removed", "old_index": 1, "new_index": None, "words": None},
                    {"kind": "added", "old_index": None, "new_index": 1, "words": None},
                ],
            }
        ],
        "fields": [{"name": "goal", "kind": "added", "old": None, "new": "ship"}, {"name": "risks", "kind": "unchanged", "old": None, "new": None}],
        "scope": {"changed": True, "changed_fields": ["goal"]},
    }
    doc = QTextDocument()
    render_diff(doc, diff, old, new)
    text = doc.toPlainText()
    assert "fast" in text and "stable" in text and "- gone block" in text and "+ fresh block" in text
    assert "Not Provided → ship" in text  # a Not Provided switch is shown as such
    assert "scope changed" in text
    render_diff(doc, "not a dict", None, None)  # hostile input does not raise
    render_diff(doc, {"sections": [None, 3], "fields": "x", "scope": []}, 5, "x")
