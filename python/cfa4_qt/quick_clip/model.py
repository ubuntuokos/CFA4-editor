"""The quick mode's data, without Qt (Quick Clip F1, CFA4-CFA3-CREATIVE-001 0.4 §2).

Everything shown in the quick-mode window comes from the engine's ``quickClip.state``; this module
turns that reply into plain values (a malformed or hostile reply gives an empty state, never an
exception) and works out the engine requests of the simplified timeline. The edits themselves
are the engine's existing timeline commands (``sequence.addEdit``, ``edit.rippleDelete``,
``timeline.move``), so undo, the control channel and agents see the same edits.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any

from ..i18n import N_

TICKS_PER_SECOND = 254_016_000_000
# the step list on the right, in order (the engine's quick_clip::STEPS); F2 and F4 enable the rest
STEP_LABELS: dict[str, str] = {
    "trim": N_("Trim"),
    "captions": N_("Captions"),
    "audio": N_("Audio"),
    "export": N_("Export"),
}
ASPECTS: tuple[str, ...] = ("9:16", "1:1", "4:5", "16:9")
DEFAULT_ZONE = "tiktok"
# files the window takes from a drop or the Open dialog; anything else is left to the engine,
# which says what it cannot read
PROJECT_SUFFIX = ".fcproj"


def _int(value: Any) -> int | None:
    return value if isinstance(value, int) and not isinstance(value, bool) else None


def _list(value: Any) -> list[Any]:
    return value if isinstance(value, list) else []


@dataclass(frozen=True)
class Clip:
    """One clip of the quick clip's first video track."""

    clip: int
    item: int
    name: str
    start: int
    duration: int

    @property
    def end(self) -> int:
        return self.start + self.duration


@dataclass(frozen=True)
class QuickState:
    """A ``quickClip.state`` reply."""

    mode: str = "editor"
    sequence: int | None = None
    name: str = ""
    width: int = 0
    height: int = 0
    aspect: str | None = None
    duration: int = 0
    clips: tuple[Clip, ...] = ()
    steps: tuple[tuple[str, bool], ...] = field(
        default_factory=lambda: tuple((s, s in ("trim", "export")) for s in STEP_LABELS)
    )

    def step_enabled(self, step: str) -> bool:
        return any(s == step and on for s, on in self.steps)


def parse_state(result: Any) -> QuickState:
    """The state of a ``quickClip.state`` (or ``quickClip.open``) reply; anything malformed is
    left out, and a reply that is not an object gives the empty state."""
    if not isinstance(result, dict):
        return QuickState()
    clips: list[Clip] = []
    for c in _list(result.get("clips")):
        if not isinstance(c, dict):
            continue
        clip, item, start, duration = (_int(c.get(k)) for k in ("clip", "item", "start", "duration"))
        if clip is None or item is None or start is None or duration is None or duration < 0:
            continue
        name = c.get("name")
        clips.append(Clip(clip, item, name if isinstance(name, str) else "", start, duration))
    clips.sort(key=lambda c: (c.start, c.clip))
    steps: list[tuple[str, bool]] = []
    for s in _list(result.get("steps")):
        if isinstance(s, dict) and s.get("id") in STEP_LABELS:
            steps.append((str(s["id"]), s.get("enabled") is True))
    aspect = result.get("aspect")
    name = result.get("name")
    mode = result.get("mode")
    return QuickState(
        mode=mode if mode in ("quickClip", "editor") else "editor",
        sequence=_int(result.get("sequence")),
        name=name if isinstance(name, str) else "",
        width=max(_int(result.get("width")) or 0, 0),
        height=max(_int(result.get("height")) or 0, 0),
        aspect=aspect if isinstance(aspect, str) and aspect in ASPECTS else None,
        duration=max(_int(result.get("duration")) or 0, 0),
        clips=tuple(clips),
        steps=tuple(steps) if steps else QuickState().steps,
    )


def seconds_label(ticks: int) -> str:
    """A length as seconds with one decimal (``12.5 s``)."""
    return f"{max(ticks, 0) / TICKS_PER_SECOND:.1f} s"


def clip_at(clips: tuple[Clip, ...], time: int) -> int | None:
    """The index of the clip under ``time`` (a clip's end belongs to the next one)."""
    return next((i for i, c in enumerate(clips) if c.start <= time < c.end), None)


def swap_moves(clips: tuple[Clip, ...], index: int, direction: int) -> list[dict[str, Any]] | None:
    """``timeline.move`` moves that swap clip ``index`` with its neighbour (``direction`` -1:
    earlier, +1: later), or None when there is no neighbour. The pair keeps its span: the later
    clip starts where the earlier one started, the earlier one ends where the later one ended, so
    a gap between them stays where it was in size."""
    other = index + direction
    if direction not in (-1, 1) or not (0 <= index < len(clips)) or not (0 <= other < len(clips)):
        return None
    first, second = sorted((clips[index], clips[other]), key=lambda c: c.start)
    return [
        {"clip": second.clip, "track": "V1", "time": first.start},
        {"clip": first.clip, "track": "V1", "time": second.end - first.duration},
    ]


def launch_request(files: list[str]) -> tuple[str, dict[str, Any]]:
    """The engine request that starts the quick mode for the files of ``--quick-clip``: with
    media, a new quick clip from them; without (or with only a project, which the engine opened
    at start), the project's quick clip or a new empty one."""
    media = [f for f in files if f and not f.lower().endswith(PROJECT_SUFFIX)]
    if media:
        return "quickClip.newFromMedia", {"paths": media}
    return "quickClip.open", {}
