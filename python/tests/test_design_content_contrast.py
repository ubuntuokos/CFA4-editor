"""DS7(b) (CFA4-DESIGN-SYSTEM-001 1.5, D-DS11, D-DS15): contrast of the content colours (warning and error colours).

The content colours (``design/content.py``, ``design/content_panels.py``) do not change with the theme (D-DS11 (a)).
Each is held to 3:1 on the ``panel_bg`` of the four themes; the pairs below are the known weak ones (measured at DS7,
Premiere-parity values, D-DS2 / D-DS3), listed by name. A new weak pair fails the test; a repaired one must leave the
list (the lists only shrink). A warning is never shown by its colour alone (icon or text goes with it, D-DS15).
"""

from __future__ import annotations

import pytest

from cfa4_qt.design import content, content_panels
from cfa4_qt.design.contrast import ratio
from cfa4_qt.design.tokens import BY_KIND

MIN_RATIO = 3.0
# (module, constant): the warning and error colours of the panels
WARNING_AND_ERROR_COLOURS: tuple[tuple[object, str], ...] = tuple(
    (content, n)
    for n in ("MARK_WARN", "SWITCH_WARN", "VOICEOVER_RED", "MIXER_RED", "METER_TP_OVER", "METER_RED", "OFFLINE_RED")
) + tuple(
    (content_panels, n)
    for n in (
        "KEY_WARN", "EVENT_WARNING", "EVENT_ERROR", "QC_WARN", "QC_FAIL", "ERROR_SALMON", "ERROR_SOFT_RED",
        "ERROR_RED_CLIP", "ERROR_RED_PROFILE", "ERROR_RED_TIMECODE", "ERROR_TEMPLATE", "WARN_AMBER_MEMORY",
        "WARN_AMBER_ENCRYPTION", "EXPORT_ERROR_RED",
    )
)
KNOWN_WEAK: dict[str, set[str]] = {
    "darkest": set(),
    "dark": {"QC_FAIL", "EXPORT_ERROR_RED"},
    "light": {
        "MARK_WARN", "SWITCH_WARN", "OFFLINE_RED", "KEY_WARN", "EVENT_WARNING", "QC_WARN", "ERROR_SALMON",
        "ERROR_SOFT_RED", "ERROR_RED_CLIP", "ERROR_RED_PROFILE", "ERROR_TEMPLATE", "WARN_AMBER_MEMORY",
        "WARN_AMBER_ENCRYPTION",
    },
    "cfa4": set(),
    "charcoal": set(),  # DS8a
    "classic": {"QC_FAIL", "EXPORT_ERROR_RED"},  # as Dark: a lighter dark panel; content colours stay theme-independent (D-DS11)
}


def _weak(kind: str) -> set[str]:
    bg = BY_KIND[kind].panel_bg
    return {name for mod, name in WARNING_AND_ERROR_COLOURS if ratio(getattr(mod, name), bg) < MIN_RATIO}


@pytest.mark.parametrize("kind", sorted(BY_KIND))
def test_content_colours_have_only_the_documented_weak_pairs(kind: str) -> None:
    assert _weak(kind) == KNOWN_WEAK[kind]


def test_every_listed_colour_exists_and_the_weak_names_are_listed() -> None:
    names = {name for _mod, name in WARNING_AND_ERROR_COLOURS}
    assert len(names) == len(WARNING_AND_ERROR_COLOURS)
    for _mod, name in WARNING_AND_ERROR_COLOURS:
        value = getattr(_mod, name)
        assert isinstance(value, str) and value.startswith("#")
    for weak in KNOWN_WEAK.values():
        assert weak <= names
