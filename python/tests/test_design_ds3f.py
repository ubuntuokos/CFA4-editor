"""DS3f (CFA4-DESIGN-SYSTEM-001 1.4): the panels the DS3a-e batches left name no colour of their own; the values are in
``cfa4_qt/design/content_panels.py`` (the same as the literals they replaced)."""

from __future__ import annotations

import re
from pathlib import Path

import pytest

from cfa4_qt.design import content_panels as CP

PKG = Path(CP.__file__).resolve().parents[1]
MIGRATED = (
    "panels/export.py", "panels/smart_export.py", "panels/credits.py", "panels/credits_templates.py",
    "panels/recipes.py", "panels/plan_review.py", "panels/plan_review_compare.py", "panels/plan_review_view.py",
    "panels/spectrogram.py",
)
LITERAL_COLOUR = re.compile(
    r"""["']\#[0-9a-fA-F]{3,8}["']"""
    r"|(?<![\w(&])\#[0-9a-fA-F]{3,8}\b(?=[;\"'\s])"
    r"|QColor\(\s*(?:0[xX][0-9a-fA-F]+|\d+)\s*,"
    r"|QColor\(\s*[\"'][A-Za-z#]"
)


@pytest.mark.parametrize("panel", MIGRATED)
def test_no_literal_colours(panel: str) -> None:
    src = (PKG / panel).read_text(encoding="utf-8")
    hits = [(n, line.strip()) for n, line in enumerate(src.splitlines(), 1)
            if not line.lstrip().startswith("#") and LITERAL_COLOUR.search(line)]
    assert not hits, f"{panel}: {hits[:5]}"


def test_values_unchanged() -> None:
    assert CP.EXPORT_ERROR_RED == "#d04040"
    assert CP.CURVE_PALETTE == ("#4aa3ff", "#ff8a4a", "#58c47a", "#d86ad8", "#e0c341", "#4ad8d0", "#e05a6a")
    assert CP.PLAN_MARK_YELLOW == (255, 220, 0, 90)
    assert (CP.DIFF_ADDED_TEXT, CP.DIFF_ADDED_BG) == ((0, 128, 0), (0, 160, 0, 40))
    assert (CP.DIFF_REMOVED_TEXT, CP.DIFF_REMOVED_BG, CP.DIFF_DIM_TEXT) == ((176, 0, 0), (200, 0, 0, 40), (128, 128, 128))
    assert CP.PLAN_MONO_BG == (128, 128, 128, 40)
    assert (CP.SPECTROGRAM_BG, CP.SPECTROGRAM_TEXT) == ((12, 14, 18), (180, 180, 180))
    # the QSS shorthands "#000", "#888", "#111" are the same colours as the long forms
    assert (CP.CREDITS_PICTURE_BG, CP.CREDITS_PICTURE_TEXT, CP.CREDITS_PREVIEW_BG) == ("#000000", "#888888", "#111111")
