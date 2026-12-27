"""The DCP Validation window speaks every interface language (CFA4-DCP-VALIDATION-001 section 19, DCP-28).

Every literal the window wraps in ``tr()`` / ``fmt()`` / ``N_()`` is translated in all 32 full catalogs
(no 98% slack, no two-language state), and so are the engine's rule titles and profile names, which
the window translates by their English text. The rule list itself is checked against
``i18n/required/CFA4-DCP-VALIDATION-001.keys`` by ``cargo test -p cfa4-dcp-validate``; the generic
completeness gate (``test_i18n_complete.py``) then demands every listed key in every catalog. No Qt import.
"""

from __future__ import annotations

import ast
from pathlib import Path

import pytest
from test_i18n_complete import FULL, key_problems, plain_catalog, read_keys

ROOT = Path(__file__).resolve().parents[2]
PANEL = ROOT / "python" / "cfa4_qt" / "panels" / "dcp_validation.py"
KEYS = ROOT / "i18n" / "required" / "CFA4-DCP-VALIDATION-001.keys"


def panel_literals() -> set[str]:
    found: set[str] = set()
    for node in ast.walk(ast.parse(PANEL.read_text(encoding="utf-8"))):
        if isinstance(node, ast.Call) and node.args and isinstance(node.args[0], ast.Constant):
            fn = node.func
            name = fn.id if isinstance(fn, ast.Name) else (fn.attr if isinstance(fn, ast.Attribute) else None)
            if name in ("tr", "fmt", "N_") and isinstance(node.args[0].value, str):
                found.add(node.args[0].value)
    return found


def test_the_panel_has_strings_to_check() -> None:
    assert len(panel_literals()) > 60


@pytest.mark.parametrize("code", FULL)
def test_every_panel_string_is_translated(code: str) -> None:
    catalog = plain_catalog(code)
    missing = sorted(s for s in panel_literals() if s not in catalog)
    assert not missing, f"{code}: {missing}"


def test_the_window_uses_the_translated_rule_title_and_profile_name() -> None:
    source = PANEL.read_text(encoding="utf-8")
    assert "_rule_title(" in source and "tr(str(p.get('title'" in source


def test_the_required_keys_cover_the_titles_names_and_the_note() -> None:
    keys = read_keys([KEYS])
    assert "The details of a finding are shown in English." in keys
    assert "Quick Scan" in keys and "Delivery Preflight" in keys
    assert len(keys) >= 49
    catalogs = {code: plain_catalog(code) for code in FULL}
    assert key_problems(keys, catalogs) == []
