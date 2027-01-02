"""F3.4 (SUBTITLE-STUDIO-PLAN-001, AC-16): the GUI side of caption conflicts.

The engine owns the revision rules (``crates/engine/src/caption_revision.rs``); these tests cover
what the Qt GUI adds: the revision it sends, the conflict parsing, and the Discard / Overwrite choice.
"""

from __future__ import annotations

from typing import Any

import pytest

pytest.importorskip("PySide6")

import os  # noqa: E402

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from cfa4_qt import caption_conflict as cc  # noqa: E402
from PySide6.QtCore import QEvent  # noqa: E402
from PySide6.QtWidgets import QApplication, QDialog  # noqa: E402

TRACKS = [
    {"id": 7, "revision": 4, "captions": [{"id": 11}, {"id": 12}]},
    {"id": 9, "revision": 2, "captions": [{"id": 21}]},
]
MESSAGE = (
    "CONFLICT_STALE_REVISION: caption track 7 is at revision 6, the command expected 4; nothing was changed. "
    "Changed since 4: cue u1 changed (text)"
)


@pytest.fixture(scope="module")
def app() -> QApplication:
    return QApplication.instance() or QApplication([])  # type: ignore[return-value]


def shown() -> cc.CaptionRevisions:
    r = cc.CaptionRevisions()
    r.set_tracks(TRACKS)
    return r


def test_parse_conflict() -> None:
    assert cc.parse_conflict(MESSAGE) == {"track": 7, "current": 6, "expected": 4}
    assert cc.parse_conflict("captions.setText: no such caption") is None
    assert cc.parse_conflict("") is None


def test_guard_sends_the_shown_revision_of_the_cues_track() -> None:
    r = shown()
    assert r.guard("captions.setText", {"caption": 21, "text": "x"})["expectedRevision"] == 2
    assert r.guard("captions.delete", {"captions": [12, 11]})["expectedRevision"] == 4
    # a read, an unknown cue with several tracks, and a caller's own revision stay as they are
    assert "expectedRevision" not in r.guard("captions.list", {})
    assert "expectedRevision" not in r.guard("captions.setText", {"caption": 99, "text": "x"})
    assert r.guard("captions.setText", {"caption": 21, "expectedRevision": "any"})["expectedRevision"] == "any"
    # the track param names the track when no cue does
    assert r.guard("captions.setTrack", {"track": 9, "name": "n"})["expectedRevision"] == 2


def test_guard_without_shown_tracks_changes_nothing() -> None:
    r = cc.CaptionRevisions()
    assert r.guard("captions.setText", {"caption": 1, "text": "x"}) == {"caption": 1, "text": "x"}


def test_reply_moves_the_base_so_the_next_own_edit_is_not_a_conflict() -> None:
    r = shown()
    sent = r.guard("captions.setText", {"caption": 11, "text": "a"})
    r.note_reply("captions.setText", sent, {"trackRevision": 5})
    assert r.guard("captions.setText", {"caption": 11, "text": "b"})["expectedRevision"] == 5
    # a new cue belongs to its track from then on
    r.note_reply("captions.add", {"track": 9}, {"caption": 30, "trackRevision": 3})
    assert r.guard("captions.setText", {"caption": 30, "text": "c"})["expectedRevision"] == 3


def test_change_lines_from_captions_changes() -> None:
    reply = {
        "entries": [
            {"trackChanged": True, "changes": [{"caption": 11, "cueUuid": "u1", "kind": "changed", "fields": ["text", "start"]}]},
            {"changes": [{"caption": 12, "cueUuid": "", "kind": "removed", "fields": []}]},
            {"changes": [{"caption": 11, "cueUuid": "u1", "kind": "changed", "fields": ["text", "start"]}]},
        ]
    }
    assert cc.change_lines(reply) == ["track settings", "cue u1: changed (text, start)", "cue 12: removed"]
    assert cc.change_lines(None) == []


class FakeEngine:
    def __init__(self, fail: bool = False) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.fail = fail

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        self.calls.append((command, params))
        if self.fail:
            on_error("down")
        else:
            on_reply({"entries": [{"changes": [{"caption": 11, "cueUuid": "u1", "kind": "changed", "fields": ["text"]}]}]}, None)


def run_dialog(choice: str, fail: bool = False) -> tuple[FakeEngine, list[Any], list[str], cc.CaptionRevisions]:
    r = shown()
    engine = FakeEngine(fail)
    resent: list[Any] = []
    reloaded: list[str] = []
    params = {"caption": 11, "text": "mine", "expectedRevision": 4}
    handled = cc.resolve(
        None, engine, r, "captions.setText", params, MESSAGE,
        resend=lambda c, p: resent.append((c, p)), reload=lambda: reloaded.append("reload"),
    )  # fmt: skip
    assert handled
    # a dialog of an earlier test may still wait for its deferred delete: the newest one is ours
    dialog = [w for w in QApplication.topLevelWidgets() if w.objectName() == "captions.conflict" and w.isVisible()][-1]
    assert isinstance(dialog, cc.ConflictDialog)
    assert dialog.changes.count() == (0 if fail else 1)
    assert dialog.discard.objectName() == "captions.conflict.discard" and dialog.overwrite.objectName() == "captions.conflict.overwrite"
    assert dialog.discard.isDefault(), "Enter must not overwrite"
    (dialog.overwrite if choice == "overwrite" else dialog.discard).click()
    QApplication.sendPostedEvents(None, QEvent.Type.DeferredDelete)
    return engine, resent, reloaded, r


def test_overwrite_resends_with_the_current_revision(app: QApplication) -> None:
    engine, resent, reloaded, r = run_dialog("overwrite")
    assert engine.calls == [("captions.changes", {"track": 7, "sinceRevision": 4})]
    assert resent == [("captions.setText", {"caption": 11, "text": "mine", "expectedRevision": 6})]
    assert reloaded == []
    assert r.guard("captions.setText", {"caption": 11})["expectedRevision"] == 6


def test_discard_reloads_and_resends_nothing(app: QApplication) -> None:
    _engine, resent, reloaded, _r = run_dialog("discard")
    assert resent == [] and reloaded == ["reload"]


def test_dialog_still_opens_when_the_change_list_fails(app: QApplication) -> None:
    _engine, resent, reloaded, _r = run_dialog("discard", fail=True)
    assert resent == [] and reloaded == ["reload"]


def test_a_message_that_is_not_a_conflict_is_not_handled(app: QApplication) -> None:
    handled = cc.resolve(None, FakeEngine(), shown(), "captions.setText", {}, "some other error", resend=lambda *_: None, reload=lambda: None)
    assert handled is False
    assert QDialog is not None
