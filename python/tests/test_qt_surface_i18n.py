"""HU/EN completeness of the Controller Devices page, Qt side (CFA4-HW-CONTROL-SURFACES-001, plan 13.8, 8.2).

English is the source text; Hungarian lives in ``i18n/hu.tsv`` (R5.8). A new text of the page without a
Hungarian translation fails here, so it cannot go in untranslated. The page's new texts are also in all
32 full catalogs (``i18n/required/CFA4-HW-CONTROL-SURFACES.keys``, checked by ``test_i18n_complete.py``).
The engine-side texts (``ErrorCode::hint``) are checked in Rust (``every_error_hint_has_a_hungarian_translation``);
here the Qt copy of them is kept equal to the Rust source. No Qt import and no GPU.
"""

from __future__ import annotations

import ast
import re
from pathlib import Path

from cfa4_qt.i18n import parse_catalog

ROOT = Path(__file__).resolve().parents[2]
PANELS = ROOT / "python" / "cfa4_qt" / "panels"
PAGE_FILES = [PANELS / "settings_surfaces.py", PANELS / "settings_surfaces_access.py", ROOT / "python" / "cfa4_qt" / "surface_images.py"]
SYSTEM_DECK_KEYS = ("deck-udev-rule",)
SAME_IN_HUNGARIAN = {"Bluetooth", "USB", "MIDI", "Jog / shuttle", "Adapter: {adapter}"}  # names and loan words
NAMES_ONLY = re.compile(r"^[\W\d_]*$")


def hungarian() -> dict[str, str]:
    return parse_catalog((ROOT / "i18n" / "hu.tsv").read_text(encoding="utf-8"))[0]


def literals(path: Path) -> set[str]:
    """Every ``tr("…")``, ``fmt("…")`` and ``N_("…")`` source text of a module."""
    found: set[str] = set()
    for node in ast.walk(ast.parse(path.read_text(encoding="utf-8"), filename=str(path))):
        if isinstance(node, ast.Call) and node.args and isinstance(node.args[0], ast.Constant) and isinstance(node.args[0].value, str):
            fn = node.func
            name = fn.id if isinstance(fn, ast.Name) else (fn.attr if isinstance(fn, ast.Attribute) else "")
            if name in ("tr", "fmt", "N_"):
                found.add(node.args[0].value)
    return found


def deck_texts_of_the_system_page() -> set[str]:
    """The title and the text the system page's tables hold for the deck rule."""
    tree = ast.parse((PANELS / "settings_system.py").read_text(encoding="utf-8"))
    found: set[str] = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Dict):
            for k, v in zip(node.keys, node.values, strict=False):
                if isinstance(k, ast.Constant) and k.value in SYSTEM_DECK_KEYS and isinstance(v, ast.Call) and v.args and isinstance(v.args[0], ast.Constant):
                    found.add(str(v.args[0].value))
    return found


def test_every_text_of_the_page_has_a_hungarian_translation() -> None:
    hu = hungarian()
    texts = set().union(*(literals(p) for p in PAGE_FILES)) | deck_texts_of_the_system_page()
    assert len(texts) > 40, "the page's texts were not found"
    missing = sorted(t for t in texts if t not in hu)
    assert not missing, f"no Hungarian translation in i18n/hu.tsv for: {missing}"
    copied = sorted(t for t in texts if hu[t] == t and not NAMES_ONLY.match(re.sub(r"\{\w+\}", "", t)) and t not in SAME_IN_HUNGARIAN)
    assert not copied, f"the Hungarian text is the English source for: {copied}"


def test_placeholders_match_in_hungarian() -> None:
    hu = hungarian()
    ph = re.compile(r"\{\w+\}")
    for src in set().union(*(literals(p) for p in PAGE_FILES)):
        assert sorted(ph.findall(hu[src])) == sorted(ph.findall(src)), src


def test_the_deck_rule_texts_are_found() -> None:
    assert len(deck_texts_of_the_system_page()) == 2


def rust_hints() -> list[str]:
    text = (ROOT / "crates" / "surface-adapters" / "src" / "wire.rs").read_text(encoding="utf-8")
    start = text.index("pub fn hint(self)")
    body = text[start : text.index("\n    }\n", start)]
    return [s.replace('\\"', '"') for s in re.findall(r'"((?:[^"\\]|\\.)*)"', body)]


def qt_hints() -> list[str]:
    tree = ast.parse((PANELS / "settings_surfaces_access.py").read_text(encoding="utf-8"))
    for node in ast.walk(tree):
        if isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name) and node.target.id == "HINTS" and node.value is not None:
            table = ast.literal_eval(node.value)
            return [s for pair in table.values() for s in pair]
    raise AssertionError("HINTS not found")


def test_the_qt_copy_of_the_error_hints_equals_the_rust_source_and_is_translated() -> None:
    rust, qt = rust_hints(), qt_hints()
    assert len(qt) == 20 and rust == qt, "HINTS in settings_surfaces_access.py must list ErrorCode::hint, in the same order"
    hu = hungarian()
    missing = [s for s in qt if hu.get(s, s) == s]
    assert not missing, f"no Hungarian translation of: {missing}"
