"""AC-16 of CFA4-MAGNITUDE-RUNTIME-ADOPTION-001: every user-visible Magnitude string is translated.

The files below hold the Local AI runtime UI. Every ``tr("…")``/``N_("…")``/``fmt("…")`` literal in
them must have an entry in all 35 catalogs (``en`` is the source; ``en-gb`` and ``en-au`` hold only
their spelling differences, so they are not required to repeat a string). A file added to the
runtime UI is added to MAGNITUDE_FILES in the same change. No Qt import: plain Python CI job.
"""

from __future__ import annotations

import ast
from pathlib import Path

from cfa4_qt.i18n import LANGUAGES, Translator

ROOT = Path(__file__).resolve().parents[2]

# the Magnitude runtime UI files (extend when the Magnitude parts of the Model Manager, resource
# warnings or diagnostics export get their own UI code)
MAGNITUDE_FILES = ["python/cfa4_qt/panels/settings_runtime.py", "python/cfa4_qt/ai_runtime_errors.py", "python/cfa4_qt/local_api.py"]
CALLS = {"tr", "N_", "fmt"}
SPELLING_ONLY = {"en", "en-gb", "en-au"}


def literals(path: Path) -> set[str]:
    tree = ast.parse(path.read_text(encoding="utf-8"))
    found: set[str] = set()
    for node in ast.walk(tree):
        if (
            isinstance(node, ast.Call)
            and isinstance(node.func, ast.Name)
            and node.func.id in CALLS
            and node.args
            and isinstance(node.args[0], ast.Constant)
            and isinstance(node.args[0].value, str)
        ):
            found.add(node.args[0].value)
    return found


def test_the_magnitude_files_exist_and_have_strings() -> None:
    for rel in MAGNITUDE_FILES:
        assert (ROOT / rel).is_file(), rel
        assert literals(ROOT / rel), f"{rel} has no translatable strings (list is stale?)"


def test_every_magnitude_string_is_translated_in_every_language() -> None:
    missing: dict[str, list[str]] = {}
    for rel in MAGNITUDE_FILES:
        strings = literals(ROOT / rel)
        for code in LANGUAGES:
            if code in SPELLING_ONLY:
                continue
            catalog = Translator(code)
            gone = sorted(s for s in strings if not catalog.has(s))
            if gone:
                missing.setdefault(code, []).extend(gone)
    assert not missing, {code: [s[:60] for s in strings] for code, strings in missing.items()}
