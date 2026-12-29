"""Musical time of a score document as ``score.get`` returns it: ticks from the sequence start
against quarter notes, through the tempo map. Edit values stay whole ticks."""

from __future__ import annotations

from typing import Any

# 254 016 000 000 ticks per second: one quarter note lasts 254 016 x (microseconds per quarter)
TICKS_PER_MICROSECOND = 254_016
TICKS_PER_SECOND = TICKS_PER_MICROSECOND * 1_000_000
DEFAULT_US = 500_000


def tempo_segments(score: dict[str, Any]) -> list[tuple[int, float, int]]:
    """(start tick, start quarter, ticks per quarter), in order, the first one at tick 0."""
    tempo_map = score.get("tempo_map") or {}
    events = sorted(
        (int(e.get("at") or 0), int(e.get("microseconds_per_quarter") or DEFAULT_US))
        for e in tempo_map.get("tempos") or []
    )
    if not events or events[0][0] > 0:
        events.insert(0, (0, DEFAULT_US))
    out: list[tuple[int, float, int]] = []
    quarter = 0.0
    for at, us in events:
        if out:
            start, first, size = out[-1]
            quarter = first + (at - start) / size
        out.append((at, quarter, TICKS_PER_MICROSECOND * max(us, 1)))
    return out


def quarters(segments: list[tuple[int, float, int]], tick: int) -> float:
    start, first, size = next((s for s in reversed(segments) if s[0] <= tick), segments[0])
    return first + (tick - start) / size


def ticks(segments: list[tuple[int, float, int]], quarter: float) -> int:
    start, first, size = next((s for s in reversed(segments) if s[1] <= quarter), segments[0])
    return max(0, start + round((quarter - first) * size))


def bar_quarters(score: dict[str, Any], end: float) -> list[float]:
    """The quarter position of every bar line up to ``end``."""
    segments = tempo_segments(score)
    changes = sorted(
        (
            quarters(segments, int(e.get("at") or 0)),
            int((e.get("signature") or {}).get("numerator") or 4),
            int((e.get("signature") or {}).get("denominator") or 4),
        )
        for e in (score.get("tempo_map") or {}).get("time_signatures") or []
    )
    out, at = [0.0], 0.0
    while at < end and len(out) < 20_000:
        num, den = next(((n, d) for q, n, d in reversed(changes) if q <= at + 1e-6), (4, 4))
        at += max(num, 1) * 4 / max(den, 1)
        out.append(at)
    return out


def length_quarters(score: dict[str, Any]) -> float:
    """Where the last note ends."""
    end = max(
        (int(n["start"]) + int(n["duration"]) for t in score.get("tracks") or [] for n in t.get("notes") or []),
        default=0,
    )
    return quarters(tempo_segments(score), end)
