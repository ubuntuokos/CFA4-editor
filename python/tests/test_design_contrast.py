"""DS4 (CFA4-DESIGN-SYSTEM-001): contrast of every theme, and the catalogs of the design package's labels.

D-DS3 (a): the three parity themes keep their values, so their weak pairs are listed (KNOWN_WEAK, documented, fixed
only by a theme change that the owner approves); the accessible-contrast layer has none. No Qt import for the base
themes; the layer itself is built with ``theme.with_appearance`` (needs PySide6, skipped without it).
"""

from __future__ import annotations

import ast
from dataclasses import replace
from pathlib import Path

import pytest

from cfa4_qt.design import primitives as P
from cfa4_qt.design.contrast import ensure_contrast, ratio
from cfa4_qt.design.tokens import CFA4, CHARCOAL, CLASSIC, DARK, DARKEST, LIGHT, Tokens

ROOT = Path(__file__).resolve().parents[2]
# (foreground token, background token, minimum): text 4.5:1, icons 3:1
PAIRS: tuple[tuple[str, str, float], ...] = (
    ("text", "panel_bg", 4.5), ("text_dim", "panel_bg", 4.5), ("text_faint", "panel_bg", 4.5),
    ("tab_text", "tab_bg", 4.5), ("tab_text_active", "tab_bg", 4.5), ("hot_text", "panel_bg", 4.5),
    ("timecode", "panel_bg", 4.5), ("text", "field_bg", 4.5), ("text_dim", "field_bg", 4.5),
    ("text", "header_bg", 4.5), ("text", "row_selected", 4.5), ("text_on_accent", "accent", 4.5),
    ("icon", "panel_bg", 3.0),
)
# The weak pairs of the parity themes (measured at DS4; the values are Premiere-parity, D-DS2 / D-DS3 (a)).
KNOWN_WEAK: dict[str, set[tuple[str, str]]] = {
    "darkest": {("text_faint", "panel_bg")},
    "dark": {("text_faint", "panel_bg"), ("hot_text", "panel_bg"), ("timecode", "panel_bg")},
    "light": {("text_faint", "panel_bg"), ("hot_text", "panel_bg"), ("timecode", "panel_bg")},
    "cfa4": set(),  # DS5: the new theme is held to every pair
    "charcoal": set(),  # DS8a: the new themes are held to every pair
    "classic": set(),
}
THEMES = {"darkest": DARKEST, "dark": DARK, "light": LIGHT, "cfa4": CFA4, "charcoal": CHARCOAL, "classic": CLASSIC}


def weak(t: Tokens) -> set[tuple[str, str]]:
    return {(f, b) for f, b, m in PAIRS if ratio(getattr(t, f), getattr(t, b)) < m}


@pytest.mark.parametrize("name", THEMES)
def test_parity_themes_have_only_the_documented_weak_pairs(name: str) -> None:
    assert weak(THEMES[name]) == KNOWN_WEAK[name]


@pytest.mark.parametrize("name", THEMES)
def test_accessible_contrast_layer_has_no_weak_pair(name: str) -> None:
    pytest.importorskip("PySide6")
    from cfa4_qt import theme

    t = theme.with_appearance(THEMES[name], None, True)
    assert weak(t) == set()
    # the layer only improves: it never lowers a pair the parity theme already had
    for f, b, _m in PAIRS:
        assert ratio(getattr(t, f), getattr(t, b)) >= ratio(getattr(THEMES[name], f), getattr(THEMES[name], b)) - 1e-9, (f, b)


def test_accessible_layer_values_without_qt() -> None:
    """The layer's fixed greys and the contrast helper give 4.5:1 for the two tokens it adjusts."""
    for name, t in THEMES.items():
        for token in ("hot_text", "timecode"):
            assert ratio(ensure_contrast(getattr(t, token), t.panel_bg), t.panel_bg) >= 4.5, (name, token)
    assert ensure_contrast(DARKEST.text, DARKEST.panel_bg) == DARKEST.text  # already readable: unchanged
    base = replace(LIGHT, text_dim=P.GREY_157, text_faint=P.GREY_314)
    assert ratio(base.text_dim, base.panel_bg) >= 4.5 and ratio(base.text_faint, base.panel_bg) >= 4.5


def test_ratio_known_values() -> None:
    assert round(ratio("#000000", "#ffffff"), 2) == 21.0
    assert ratio("#777777", "#777777") == 1.0


def _n_literals(path: Path) -> set[str]:
    out: set[str] = set()
    for node in ast.walk(ast.parse(path.read_text(encoding="utf-8"))):
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and node.func.id in ("N_", "tr") and node.args:
            a = node.args[0]
            if isinstance(a, ast.Constant) and isinstance(a.value, str):
                out.add(a.value)
    return out


def _sources(catalog: str) -> set[str]:
    rows = (ROOT / "i18n" / f"{catalog}.tsv").read_text(encoding="utf-8").splitlines()
    return {r.split("\t")[1] for r in rows if r and not r.startswith("#") and r.count("\t") >= 2}


def test_design_labels_are_in_the_es_and_hu_catalogs() -> None:
    labels: set[str] = set()
    for path in [*(ROOT / "python/cfa4_qt/design").glob("*.py"), ROOT / "python/cfa4_qt/theme.py"]:
        labels |= _n_literals(path)
    assert {"Darkest", "Dark", "Light", "CFA4"} <= labels
    for catalog in ("es", "hu"):
        missing = sorted(labels - _sources(catalog))
        assert not missing, f"{catalog}.tsv lacks {missing}"
