"""DS7(a) (CFA4-DESIGN-SYSTEM-001 1.5 §11.4, D-DS14): no font size is written into the Qt6 code as a number.

A font size comes from ``scale.font_px(n)`` (pixels) or from the application font by a ratio; the smallest label is
10 px at the default size and nothing goes below ``scale.MIN_PT`` at any size. Literal ``setPixelSize(<number>)``,
``font-size: <number>px`` and a ``max(<number below 7>, ...)`` floor under a point size fail this test, unless the
place is on the exception list (it only shrinks; it is empty now).
"""

from __future__ import annotations

import re
from pathlib import Path

from cfa4_qt.design import scale

SRC = Path(__file__).resolve().parents[1] / "cfa4_qt"
PATTERNS = (
    re.compile(r"setPixelSize\(\s*\d+(\.\d+)?\s*\)"),
    re.compile(r"font-size:\s*\d+(\.\d+)?px"),
    re.compile(r"setPointSizeF\(\s*max\(\s*[0-6](\.\d+)?\s*,"),
)
# "relative/path.py:line-text": a reason (drawn geometry, the user's own stored size); only shrinks
EXCEPTIONS: dict[str, str] = {}


def _hits() -> list[str]:
    out: list[str] = []
    for path in sorted(SRC.rglob("*.py")):
        rel = path.relative_to(SRC).as_posix()
        if rel.startswith("design/"):
            continue
        for n, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            if line.lstrip().startswith("#"):
                continue
            if any(p.search(line) for p in PATTERNS) and f"{rel}:{line.strip()}" not in EXCEPTIONS:
                out.append(f"{rel}:{n}: {line.strip()}")
    return out


def test_no_font_size_is_a_bare_number() -> None:
    assert _hits() == []


def test_font_px_never_goes_below_the_floor_and_raises_small_labels() -> None:
    for pt in range(scale.MIN_PT, scale.MAX_PT + 1):
        for n in (7, 8, 9, 10, 13, 16):
            assert scale.font_px(n, pt) >= scale.MIN_PT
    assert scale.font_px(7, scale.BASE_PT) == scale.font_px(9, scale.BASE_PT) == scale.MIN_LABEL_PX
    assert scale.font_px(13, scale.BASE_PT) == 13
