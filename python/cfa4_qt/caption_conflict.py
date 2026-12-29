"""Caption conflicts in the Qt6 GUI (SUBTITLE-STUDIO-PLAN-001 F3.4, AC-16).

The GUI sends the revision of the caption track it last showed (``expectedRevision``). When the
engine refuses a change with ``CONFLICT_STALE_REVISION`` nothing was written; the user sees what
changed since (``captions.changes``) and chooses: **Discard** (drop my change, show the track as it
is now) or **Overwrite** (apply my change on top of the current revision).

No engine logic lives here: the revision rules, the change log and the refusal are the engine's
(``crates/engine/src/caption_revision.rs``); this module only remembers shown revisions and asks.
"""

from __future__ import annotations

import re
from collections.abc import Callable
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtWidgets import QDialog, QDialogButtonBox, QLabel, QListWidget, QVBoxLayout, QWidget

from .i18n import tr

# ``captions.*`` commands that change a track and so take ``expectedRevision`` (the engine's GUARDED list)
GUARDED = frozenset(
    {
        "captions.deleteTrack",
        "captions.setTrack",
        "captions.setStyle",
        "captions.add",
        "captions.split",
        "captions.merge",
        "captions.setText",
        "captions.setCue",
        "captions.setTimes",
        "captions.trim",
        "captions.move",
        "captions.duplicate",
        "captions.delete",
    }
)

_open: list[QDialog] = []
_CONFLICT = re.compile(r"CONFLICT_STALE_REVISION: caption track (\d+) is at revision (\d+), the command expected (\d+)")


def parse_conflict(message: str) -> dict[str, int] | None:
    """``{track, current, expected}`` of an engine ``CONFLICT_STALE_REVISION`` error, else None."""
    m = _CONFLICT.search(message or "")
    if m is None:
        return None
    return {"track": int(m.group(1)), "current": int(m.group(2)), "expected": int(m.group(3))}


def change_lines(changes: Any) -> list[str]:
    """One line per changed cue from a ``captions.changes`` reply (engine wording, not translated)."""
    lines: list[str] = []
    entries = changes.get("entries") if isinstance(changes, dict) else None
    for entry in entries if isinstance(entries, list) else []:
        if not isinstance(entry, dict):
            continue
        if entry.get("trackChanged"):
            lines.append("track settings")
        for c in entry.get("changes") or []:
            if not isinstance(c, dict):
                continue
            who = c.get("cueUuid") or c.get("caption")
            fields = ", ".join(str(f) for f in c.get("fields") or [])
            lines.append(f"cue {who}: {c.get('kind')}" + (f" ({fields})" if fields else ""))
    return list(dict.fromkeys(lines))


class CaptionRevisions:
    """The revision of each caption track as the GUI last showed or left it."""

    def __init__(self) -> None:
        self._rev: dict[int, int] = {}
        self._owner: dict[int, int] = {}  # caption id -> track id

    def clear(self) -> None:
        self._rev.clear()
        self._owner.clear()

    def set_tracks(self, tracks: list[dict[str, Any]]) -> None:
        """The ``captions.list`` tracks just shown."""
        self.clear()
        for t in tracks:
            tid, rev = t.get("id"), t.get("revision")
            if not isinstance(tid, int) or isinstance(tid, bool) or not isinstance(rev, int) or isinstance(rev, bool):
                continue
            self._rev[tid] = rev
            for c in t.get("captions") or []:
                if isinstance(c, dict) and isinstance(c.get("id"), int):
                    self._owner[c["id"]] = tid

    def track_of(self, params: dict[str, Any]) -> int | None:
        many = params.get("captions")
        ids: list[Any] = many if isinstance(many, list) else [params.get("caption")]
        for cid in ids:
            if isinstance(cid, int) and cid in self._owner:
                return self._owner[cid]
        track = params.get("track")
        if isinstance(track, int) and track in self._rev:
            return track
        return next(iter(self._rev), None) if len(self._rev) == 1 else None

    def guard(self, command: str, params: dict[str, Any]) -> dict[str, Any]:
        """``params`` plus the shown ``expectedRevision`` (untouched when the caller set one or the track is unknown)."""
        if command not in GUARDED or "expectedRevision" in params:
            return params
        tid = self.track_of(params)
        if tid is None or tid not in self._rev:
            return params
        return {**params, "expectedRevision": self._rev[tid]}

    def note_reply(self, command: str, params: dict[str, Any], reply: Any) -> None:
        """A guarded command succeeded: the engine says which revision it left the track at."""
        if command not in GUARDED or not isinstance(reply, dict):
            return
        rev = reply.get("trackRevision")
        tid = self.track_of(params)
        if tid is not None and isinstance(rev, int) and not isinstance(rev, bool):
            self._rev[tid] = rev
        if command == "captions.add" and tid is not None and isinstance(reply.get("caption"), int):
            self._owner[reply["caption"]] = tid

    def set_revision(self, track: int, revision: int) -> None:
        self._rev[track] = revision


class ConflictDialog(QDialog):
    """Somebody changed the track after it was loaded: what changed, and Discard or Overwrite."""

    def __init__(self, parent: QWidget | None, conflict: dict[str, int], lines: list[str]) -> None:
        super().__init__(parent)
        self.setObjectName("captions.conflict")
        self.setWindowTitle(tr("Conflict"))
        self.conflict = conflict
        layout = QVBoxLayout(self)
        text = QLabel(tr("This caption track was changed by someone else after you loaded it. Your change was not applied."), self)
        text.setObjectName("captions.conflict.text")
        text.setWordWrap(True)
        layout.addWidget(text)
        layout.addWidget(QLabel(tr("Changed") + ":", self))
        self.changes = QListWidget(self)
        self.changes.setObjectName("captions.conflict.changes")
        self.changes.addItems(lines)
        layout.addWidget(self.changes)
        self.buttons = QDialogButtonBox(self)
        self.discard = self.buttons.addButton(tr("Discard"), QDialogButtonBox.ButtonRole.RejectRole)
        self.overwrite = self.buttons.addButton(tr("Overwrite"), QDialogButtonBox.ButtonRole.AcceptRole)
        self.discard.setObjectName("captions.conflict.discard")
        self.overwrite.setObjectName("captions.conflict.overwrite")
        self.discard.setDefault(True)  # the safe choice: nothing is overwritten by Enter
        self.buttons.accepted.connect(self.accept)
        self.buttons.rejected.connect(self.reject)
        layout.addWidget(self.buttons)


def resolve(
    parent: QWidget | None,
    engine: Any,
    revisions: CaptionRevisions,
    command: str,
    params: dict[str, Any],
    message: str,
    resend: Callable[[str, dict[str, Any]], None],
    reload: Callable[[], None],
) -> bool:
    """Show the conflict of a refused ``command``; False when ``message`` is not a conflict.

    Discard: the shown revision becomes the current one and ``reload`` refreshes the lists.
    Overwrite: ``resend`` runs the same command with the current revision.
    """
    conflict = parse_conflict(message)
    if conflict is None:
        return False
    # the engine's list is the source of the dialog; the dialog opens when it answers (or fails)

    def show(lines: list[str]) -> None:
        dialog = ConflictDialog(parent, conflict, lines)
        dialog.setAttribute(Qt.WidgetAttribute.WA_DeleteOnClose)
        _open.append(dialog)  # a dialog without a parent must not be collected while it is up

        def done(result: int) -> None:
            if dialog in _open:
                _open.remove(dialog)
            revisions.set_revision(conflict["track"], conflict["current"])
            if result == QDialog.DialogCode.Accepted:
                resend(command, {**params, "expectedRevision": conflict["current"]})
            else:
                reload()

        dialog.finished.connect(done)
        dialog.open()

    def got(reply: Any, _b: bytes | None) -> None:
        show(change_lines(reply))

    engine.execute(
        "captions.changes",
        {"track": conflict["track"], "sinceRevision": conflict["expected"]},
        on_reply=got,
        on_error=lambda _m: show([]),
    )
    return True
