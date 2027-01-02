"""CFA4-VFX-001 E2 (VFX-I18N-1): the translation gate of the VFX strings and error codes.

* every name, parameter and choice label of a VFX effect (``i18n/required/CFA4-VFX-001.strings``,
  kept equal to the registry by ``crates/project/tests/vfx_i18n.rs``) is in every full catalog,
  is not empty and keeps its placeholders; a US spelling has an ``en-gb`` entry. A translation equal
  to the English word is accepted here ("Zoom", "Matte" are correct in several languages);
* no translation carries another company's product name;
* every ``VFX-E<number>`` code of the sources has a header in ``cfa4_qt.vfx_errors`` that every full
  catalog translates, and no header is left without a code;
* an imported catalog section has its attribution.

Not here: the ``G-xx`` matrix check (11.3 point 5) — the matrix lives in CFA4-Plans and has no
``i18n_status`` column yet.
"""

from __future__ import annotations

import re
from collections.abc import Iterable, Mapping

from cfa4_qt import vfx_errors
from test_i18n_complete import CATALOGS, FULL, PLACEHOLDER, REQUIRED, ROOT, key_problems, plain_catalog, read_keys

CODE = re.compile(r"\bVFX-E\d+\b")
# names of other companies' products and features (R4.1, VISION §4)
FOREIGN = re.compile(
    r"(?i)\b(adobe|after effects|premiere|photoshop|davinci|resolve fx|mocha|keylight|roto brush|"
    r"content-aware|warp stabilizer|cineware)\b"
)


def string_problems(keys: Iterable[str], catalogs: Mapping[str, Mapping[str, str]]) -> list[str]:
    """Missing, empty or broken entries, and foreign product names."""
    keys = list(keys)
    # an entry equal to the English source is a legitimate translation of a single technical word
    problems = [p for p in key_problems(keys, catalogs) if "translation is the English source" not in p]
    for key in keys:
        for code, catalog in catalogs.items():
            tr = catalog.get(key)
            if tr is not None and not tr.strip():
                problems.append(f"{code}: empty: {key!r}")
            if FOREIGN.search(key) or (tr is not None and FOREIGN.search(tr)):
                problems.append(f"{code}: another company's product name: {key!r}")
    return problems


def code_problems(
    codes: Iterable[str], headers: Mapping[str, str], catalogs: Mapping[str, Mapping[str, str]]
) -> list[str]:
    codes = set(codes)
    problems = [f"{c}: no header key in cfa4_qt.vfx_errors" for c in sorted(codes - set(headers))]
    problems += [f"{c}: header without a code in the sources" for c in sorted(set(headers) - codes)]
    for code, text in headers.items():
        problems += [f"{code}: {p}" for p in string_problems([text], catalogs)]
        if PLACEHOLDER.search(text):
            problems.append(f"{code}: a header takes no placeholder")
    return problems


def source_codes() -> set[str]:
    paths = [*ROOT.glob("crates/**/*.rs"), *(ROOT / "python" / "cfa4_qt").rglob("*.py")]
    registry = ROOT / "python" / "cfa4_qt" / "vfx_errors.py"
    return {c for p in paths if p != registry for c in CODE.findall(p.read_text(encoding="utf-8"))}


def catalogs() -> dict[str, dict[str, str]]:
    return {code: plain_catalog(code) for code in [*FULL, "en-gb"]}


def test_every_vfx_string_is_translated() -> None:
    keys = read_keys([REQUIRED / "CFA4-VFX-001.strings"])
    assert len(keys) > 100
    problems = string_problems(keys, catalogs())
    assert not problems, "\n".join(problems[:60])


def test_every_vfx_error_code_has_a_translated_header() -> None:
    problems = code_problems(source_codes(), vfx_errors.HEADERS, catalogs())
    assert not problems, "\n".join(problems[:60])


def test_an_imported_catalog_section_is_attributed() -> None:
    ledger = (ROOT / "ATTRIBUTION.md").read_text(encoding="utf-8")
    for path in sorted(CATALOGS.glob("*.tsv")):
        if "# Imported from " in path.read_text(encoding="utf-8"):
            assert path.with_name(path.name + ".attribution").is_file(), path.name
            assert f"i18n/{path.name}" in ledger, path.name


# ---- the gate's own tests: each must fail (R2.6 spirit) ------------------------------------------


def test_the_gate_fails_on_a_removed_translation() -> None:
    assert string_problems(["Ripple"], {"de": {}, "hu": {"Ripple": "Hullámzás"}}) == ["de: missing: 'Ripple'"]


def test_the_gate_fails_on_a_broken_placeholder() -> None:
    assert string_problems(["{n} frames"], {"de": {"{n} frames": "{m} Bilder"}}) == [
        "de: placeholders differ: '{n} frames'"
    ]


def test_the_gate_fails_on_a_code_without_a_key_and_on_an_orphan_key() -> None:
    assert code_problems({"VFX-E1"}, {}, {}) == ["VFX-E1: no header key in cfa4_qt.vfx_errors"]
    assert code_problems(set(), {"VFX-E2": "Graph"}, {}) == ["VFX-E2: header without a code in the sources"]


def test_the_gate_fails_on_a_foreign_product_name() -> None:
    assert string_problems(["Glow"], {"de": {"Glow": "After Effects Glow"}})


def test_a_header_is_found_by_its_code(monkeypatch) -> None:  # type: ignore[no-untyped-def]
    monkeypatch.setitem(vfx_errors.HEADERS, "VFX-E1", "Graph")
    assert vfx_errors.header("VFX-E1: node 3") is not None
    assert vfx_errors.header("no code here") is None
