"""Units typed into number fields (CFA4-BUI-ADAPTATION-001 N3). A field knows its own unit; another
unit of the same kind is converted (s / ms / frames / timecode, Hz / kHz, kb/s / Mb/s, degrees /
radians). An unknown or unrelated unit is refused, never dropped: ``2s`` in a millisecond field is
2000, in a pixel field nothing. All of it gives ``None``, never an exception."""

from __future__ import annotations

import math
import re

from ..calc import MAX_LEN, evaluate
from ..timecode import TICKS_PER_SECOND, parse_timecode

# a unit: letters, % or °, possibly "per" something (kb/s)
TOKEN = re.compile(r"[^\d\s.+\-*/()×÷:;,]+(?:/[^\d\s.+\-*/()×÷:;,]+)?")
ALIASES = {
    "s": "s", "sec": "s", "ms": "ms", "f": "frame", "fr": "frame", "frame": "frame", "frames": "frame",
    "hz": "hz", "khz": "khz", "kbps": "kbps", "kb/s": "kbps", "kbit/s": "kbps",
    "mbps": "mbps", "mb/s": "mbps", "mbit/s": "mbps", "deg": "deg", "°": "deg", "rad": "rad",
    "px": "px", "%": "%", "db": "db", "fps": "fps", "x": "times",
}
# unit -> (kind, size in the kind's base unit); a frame's size is the sequence's
SCALES = {
    "s": ("time", 1.0), "ms": ("time", 0.001), "frame": ("time", 0.0),
    "hz": ("frequency", 1.0), "khz": ("frequency", 1000.0),
    "kbps": ("bitrate", 1.0), "mbps": ("bitrate", 1000.0),
    "deg": ("angle", 1.0), "rad": ("angle", 180.0 / math.pi),
}


def unit_of(suffix: str) -> str | None:
    """The unit a field's suffix names; ``None`` for no unit (or an axis label, ``X`` / ``Y``)."""
    text = suffix.strip()
    if text in ("X", "Y"):
        return None
    return "times" if text == "×" else ALIASES.get(text.casefold())


def _size(unit: str, frame: int | None) -> float | None:
    if unit == "frame":
        return frame / TICKS_PER_SECOND if frame and frame > 0 else None
    return SCALES[unit][1]


def _convert(value: float, given: str, want: str | None, frame: int | None) -> float | None:
    if given == want:
        return value
    if want is None or given not in SCALES or want not in SCALES or SCALES[given][0] != SCALES[want][0]:
        return None
    a, b = _size(given, frame), _size(want, frame)
    if a is None or b is None:
        return None
    v = value * a / b
    return v if math.isfinite(v) else None


def evaluate_in_unit(
    text: str,
    current: float,
    unit: str | None,
    own: str = "",
    frame: int | None = None,
    drop: bool = False,
) -> float | None:
    """What ``text`` means in a field that holds ``current`` in ``unit``. ``own`` is the field's
    suffix as shown (a translated word counts as its own unit), ``frame`` the sequence's frame
    length in ticks and ``drop`` its drop-frame counting, for frames and timecode."""
    if len(text) > MAX_LEN:
        return None
    text = text.strip()
    own = own.strip()
    if own and own not in ("X", "Y") and text.endswith(own):
        text = text[: -len(own)].rstrip()
    if ":" in text or ";" in text:
        if frame is None or unit not in ("s", "ms", "frame"):
            return None
        frames = parse_timecode(text, frame, drop)
        return None if frames is None else _convert(float(frames), "frame", unit, frame)
    if unit == "times":
        text = text.removesuffix("×").rstrip()
    tokens = {m.group().casefold() for m in TOKEN.finditer(text)} - {own.casefold()}
    given = {ALIASES.get(t) for t in tokens}
    if len(given) > 1 or None in given:
        return None
    bare = TOKEN.sub(lambda m: " " * len(m.group()), text)
    if not given:
        return evaluate(bare, current)
    one = next(iter(given))
    assert one is not None
    # "*2 ms" on a field in seconds would mix the two
    if one != unit and bare.lstrip()[:1] in ("*", "/", "×", "÷"):
        return None
    v = evaluate(bare, current)
    return None if v is None else _convert(v, one, unit, frame)
