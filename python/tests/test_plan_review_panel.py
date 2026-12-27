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
    big = [
        {"key": f"s{i}", "level": 1, "title": "t", "blocks": [{"kind": "paragraph", "text": "x" * 50}] * 20}
        for i in range(500)
    ]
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


# ----- PLR-F2 WP6: annotations and Compare Versions -----
from cfa4_qt.panels.plan_review_compare import render_diff  # noqa: E402
from cfa4_qt.panels.plan_review_notes import SelectionError, range_to_doc, selection_to_range  # noqa: E402
from cfa4_qt.panels.plan_review_view import Segment  # noqa: E402
from PySide6.QtGui import QTextCursor  # noqa: E402

NOTE_SECTIONS = [
    {"key": "", "level": 0, "title": "", "blocks": []},
    {
        "key": "goal",
        "level": 2,
        "title": "Goal",
        "blocks": [
            {"kind": "paragraph", "text": "ship it"},
            {"kind": "table", "text": "a\tb"},
            {"kind": "list_item", "depth": 0, "checked": None, "text": "e\u0301 😀 end"},
            {"kind": "code", "lang": "rs", "text": "let x = 1;"},
        ],
    },
    {"key": "next", "level": 2, "title": "Next", "blocks": [{"kind": "paragraph", "text": "later"}]},
]


def _drawn() -> tuple[QTextDocument, list[Segment]]:
    doc = QTextDocument()
    segments: list[Segment] = []
    render(doc, NOTE_SECTIONS, segments)
    return doc, segments


def _where(doc: QTextDocument, needle: str) -> int:
    """The document position of ``needle`` (document positions count UTF-16 units)."""
    text = doc.toPlainText()
    return len(text[: text.index(needle)].encode("utf-16-le")) // 2


def test_selection_becomes_scalar_offsets_in_the_canonical_text(app: QApplication) -> None:
    doc, segments = _drawn()
    start = _where(doc, "ship")
    got = selection_to_range(segments, start, start + 4)
    assert (got.section_key, got.start, got.end) == ("goal", 0, 4)
    # the second block starts after "ship it" and a newline, and the table text counts in the offsets
    list_text = [s for s in segments if s.text.startswith("e\u0301")][0]
    assert list_text.canon_start == len("ship it") + 1 + len("a\tb") + 1
    # an emoji is one scalar; a cut inside its surrogate pair is moved out to the scalar boundary
    start = _where(doc, "😀")
    got = selection_to_range(segments, start, start + 2)
    assert (got.end - got.start) == 1
    got = selection_to_range(segments, start + 1, start + 2)
    assert (got.end - got.start) == 1
    # the accent pair "é" (e + combining) is two scalars; the letter alone is one (no grapheme alignment, G-5)
    start = _where(doc, "e\u0301")
    got = selection_to_range(segments, start, start + 1)
    assert (got.end - got.start) == 1
    got = selection_to_range(segments, start, start + 2)
    assert (got.end - got.start) == 2
    # the same range comes back as the same document range
    assert range_to_doc(segments, "goal", got.start, got.end) == (start, start + 2)


def test_selection_that_can_not_be_annotated_is_refused(app: QApplication) -> None:
    doc, segments = _drawn()
    pos = _where(doc, "ship")
    for a, b, code in [
        (pos, pos, "empty"),
        (_where(doc, "a │ b"), _where(doc, "a │ b") + 3, "outside"),  # table text is drawn changed
        (pos, _where(doc, "later") + 2, "sections"),
    ]:
        with pytest.raises(SelectionError) as err:
            selection_to_range(segments, a, b)
        assert err.value.code == code
    big = [Segment("s", 0, 5000, "x" * 5000, 0, True)]
    with pytest.raises(SelectionError) as err:
        selection_to_range(big, 0, 4001)
    assert err.value.code == "too_long"
    assert range_to_doc(segments, "goal", 3, 3) is None
    assert range_to_doc(segments, "goal", 0, 9999) is None


def test_a_character_the_document_changes_is_not_annotatable(app: QApplication) -> None:
    doc = QTextDocument()
    segments: list[Segment] = []
    render(
        doc, [{"key": "k", "level": 1, "title": "K", "blocks": [{"kind": "paragraph", "text": "a\u2028b"}]}], segments
    )
    assert [s.ok for s in segments] in ([True], [False])  # either drawn as it is, or refused; never a wrong offset
    big = "x" * 1_000_001
    segments = []
    render(doc, [{"key": "k", "level": 1, "title": "K", "blocks": [{"kind": "paragraph", "text": big}]}], segments)
    assert [s.ok for s in segments] == [False]


class LiveEngine(FakeEngine):
    pass


def _panel() -> tuple[PlanReviewPanel, LiveEngine]:
    engine = LiveEngine()
    panel = PlanReviewPanel(engine)
    panel.version_id = "v2"
    panel.set_outline({"sections": NOTE_SECTIONS})
    return panel, engine


def test_inline_annotation_is_added_from_the_selection_and_found_again(app: QApplication) -> None:
    panel, engine = _panel()
    engine.calls.clear()
    doc = panel.document.document()
    start = _where(doc, "ship")
    cursor = QTextCursor(doc)
    cursor.setPosition(start)
    cursor.setPosition(start + 4, QTextCursor.MoveMode.KeepAnchor)
    panel.document.setTextCursor(cursor)
    assert panel.add_button.isEnabled()
    panel.note_body.setPlainText("why ship?")
    panel.add_note()
    method, params = engine.calls[-1]
    assert method == "plan.annotation.add"
    assert (params["versionId"], params["sectionKey"], params["start"], params["end"]) == ("v2", "goal", 0, 4)
    assert (params["body"], params["authorRef"], params["kind"]) == ("why ship?", "user", "comment")
    # after a reload the note is drawn in the same place (AC-03)
    note = {
        "annotationId": "a1", "madeInVersionId": "v2", "state": "opened", "body": "why ship?",
        "place": {"status": "own", "sectionKey": "goal", "start": 0, "end": 4},
    }  # fmt: skip
    panel.set_notes({"annotations": [note]})
    marks = panel.document.extraSelections()
    assert len(marks) == 1
    assert (marks[0].cursor.selectionStart(), marks[0].cursor.selectionEnd()) == (start, start + 4)
    assert panel.note_list.count() == 1
    # a note that lost its text is listed, not drawn
    lost = dict(note, annotationId="a2", place={"status": "orphaned"})
    panel.set_notes({"annotations": [note, lost]})
    assert len(panel.document.extraSelections()) == 1 and panel.note_list.count() == 2


def test_note_actions_send_the_user_events_only(app: QApplication) -> None:
    panel, engine = _panel()
    note = {
        "annotationId": "a1",
        "madeInVersionId": "v2",
        "state": "opened",
        "body": "x",
        "place": {"status": "own", "sectionKey": "goal", "start": 0, "end": 4},
    }
    panel.set_notes({"annotations": [note]})
    panel.note_list.setCurrentRow(0)
    engine.calls.clear()
    panel.note_body.setPlainText("changed")
    panel.save_note()
    panel.note_event("resolved")
    panel.note_event("deleted")
    assert [c[0] for c in engine.calls] == ["plan.annotation.edit", "plan.annotation.event", "plan.annotation.event"]
    assert engine.calls[1][1]["actorKind"] == "user" and engine.calls[1][1]["resolution"] == "accepted"
    assert engine.calls[2][1]["event"] == "deleted" and engine.calls[2][1]["resolution"] == "none"
    # an annotation of an older version that needs a place is placed on the selection in this one
    old = dict(note, annotationId="a3", madeInVersionId="v1", place={"status": "needs_reanchor"})
    panel.set_notes({"annotations": [old]})
    panel.note_list.setCurrentRow(0)
    assert not panel.save_button.isEnabled()  # a comment is edited in the version it was made in
    doc = panel.document.document()
    start = _where(doc, "later")
    cursor = QTextCursor(doc)
    cursor.setPosition(start)
    cursor.setPosition(start + 5, QTextCursor.MoveMode.KeepAnchor)
    panel.document.setTextCursor(cursor)
    assert panel.place_button.isEnabled()
    engine.calls.clear()
    panel.place_note()
    assert engine.calls[0][0] == "plan.annotation.reanchor"
    assert engine.calls[0][1]["toVersionId"] == "v2" and engine.calls[0][1]["sectionKey"] == "next"


def test_annotation_writing_is_not_reachable_by_automation(app: QApplication) -> None:
    panel, _engine = _panel()
    for w in (
        panel.add_button,
        panel.save_button,
        panel.place_button,
        panel.resolve_button,
        panel.withdraw_button,
        panel.delete_button,
        panel.note_body,
        panel.note_kind,
        panel.note_resolution,
    ):
        assert w.objectName() == ""
    assert panel.note_list.objectName() and panel.compare_view.objectName()


def test_history_shows_revisions_agent_answers_and_links(app: QApplication) -> None:
    panel, _engine = _panel()
    panel.set_history({"history": {
        "revisions": [{"revNo": 1, "body": "first"}, {"revNo": 2, "body": "second"}],
        "events": [{"event": "opened", "actorKind": "user"}, {"event": "addressed", "actorKind": "agent", "agentResponse": "done"}],
        "links": [{"outcome": "carried"}],
    }})  # fmt: skip
    text = panel.note_history.toPlainText()
    assert "first" in text and "second" in text and "done" in text and text.index("first") < text.index("second")


def test_compare_versions_draws_the_diff(app: QApplication) -> None:
    panel, engine = _panel()
    panel.set_versions(
        {
            "versions": [
                {"versionId": "v1", "versionNo": 1, "title": "P"},
                {"versionId": "v2", "versionNo": 2, "title": "P"},
            ]
        }
    )
    assert panel.compare_with.count() == 1  # not against itself
    engine.calls.clear()
    panel.compare()
    assert engine.calls == [("plan.diff", {"fromVersionId": "v1", "toVersionId": "v2"})]
    diff = {
        "content_changed": True,
        "scope": {"scope_changed": True, "old_scope_sha256": "a" * 64, "new_scope_sha256": "b" * 64, "changed_fields": ["goal"]},
        "fields": [
            {"name": "goal", "change": "changed", "old": "a", "new": "b"},
            {"name": "risks", "change": "added", "old": None, "new": "none"},
            {"name": "task_id", "change": "unchanged", "old": None, "new": None},
        ],
        "sections": [
            {"old_key": "g", "new_key": "g", "title": "Goal", "change": "modified", "moved": False, "limited": False, "blocks": [
                {"op": "equal", "old": "same", "new": "same", "words": None},
                {"op": "changed", "old": "ship it", "new": "ship now", "words": [{"op": "equal", "text": "ship "}, {"op": "removed", "text": "it"}, {"op": "added", "text": "now"}]},
            ]},
            {"old_key": None, "new_key": "n", "title": "New", "change": "added", "moved": False, "limited": False, "blocks": [{"op": "added", "old": None, "new": "fresh", "words": None}]},
            {"old_key": "u", "new_key": "u", "title": "Untouched", "change": "unchanged", "moved": False, "limited": False, "blocks": []},
        ],
    }  # fmt: skip
    panel.set_diff(diff)
    text = panel.compare_view.document().toPlainText()
    assert "The scope changed: goal" in text and "risks" in text and "Not Provided" in text
    assert "ship itnow" in text and "fresh" in text and "same" not in text and "Untouched" not in text
    counts = render_diff(QTextDocument(), diff)
    assert counts == {"sections": 2, "fields": 2, "blocks": 2}
    render_diff(QTextDocument(), "not a diff")
    render_diff(QTextDocument(), {"sections": [None, 3, {"blocks": "x"}], "fields": "x", "scope": 5})
