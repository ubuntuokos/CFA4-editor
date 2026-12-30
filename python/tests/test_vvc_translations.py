"""VVC-TEST-023: every VVC interface text has a hu, es and zh-cn line (plan CFA4-VVC-PLAN-001, chapter 13, VVC-FR-8).

Texts the engine reports in English and the Qt GUI translates (the restricted-component purposes of
``crates/ffmpeg/src/lib.rs`` and the format label of ``crates/export/src/lib.rs``) and every Qt
literal that mentions H.266, VVC, VVenC or VVdeC are checked. Pure Python, no Qt import.
"""

from __future__ import annotations

import re
from pathlib import Path

from cfa4_qt.i18n import parse_catalog
from test_i18n_complete import all_qt_literals

ROOT = Path(__file__).resolve().parents[2]
REQUIRED_LANGUAGES = ("hu", "es", "zh-cn")
VVC = re.compile(r"H\.266|VVC|VVenC|VVdeC")


def catalog(code: str) -> dict[str, str]:
    return parse_catalog((ROOT / "i18n" / f"{code}.tsv").read_text(encoding="utf-8"))[0]


def engine_texts() -> set[str]:
    """English texts of the engine that mention VVC and reach the GUI."""
    lib = (ROOT / "crates" / "ffmpeg" / "src" / "lib.rs").read_text(encoding="utf-8")
    texts = {m for m in re.findall(r'purpose: "([^"]+)"', lib) if VVC.search(m)}
    decoder = (ROOT / "crates" / "codecs" / "src" / "vvc.rs").read_text(encoding="utf-8")
    texts |= {m for m in re.findall(r'(?:purpose|role): "([^"]+)"', decoder) if VVC.search(m)}
    export = (ROOT / "crates" / "export" / "src" / "lib.rs").read_text(encoding="utf-8")
    texts |= {m for m in re.findall(r'Format::Vvc => "([^"]+)"', export) if VVC.search(m)}  # not the ids
    return texts


def vvc_texts() -> set[str]:
    return engine_texts() | {s for s in all_qt_literals() if VVC.search(s)}


def problems(texts: set[str], catalogs: dict[str, dict[str, str]]) -> list[str]:
    out: list[str] = []
    for text in sorted(texts):
        for code, cat in catalogs.items():
            tr = cat.get(text)
            if tr is None:
                out.append(f"{code}: missing: {text!r}")
            elif not tr.strip():
                out.append(f"{code}: empty: {text!r}")
    return out


def test_the_gate_fails_on_a_missing_vvc_line() -> None:
    assert problems({"VVC export"}, {"hu": {}, "es": {"VVC export": "x"}}) == ["hu: missing: 'VVC export'"]


def test_there_are_vvc_texts_to_check() -> None:
    texts = vvc_texts()
    assert "H.266/VVC software encoding (VVenC)" in texts
    assert "H.266 (VVC)" in texts
    assert "H.266/VVC decoding (VVdeC)" in texts, "the VVdeC row of the restricted codecs"


def test_every_vvc_text_has_hu_es_and_zh_cn_lines() -> None:
    catalogs = {code: catalog(code) for code in REQUIRED_LANGUAGES}
    found = problems(vvc_texts(), catalogs)
    assert not found, "\n".join(found)


def test_the_media_backends_panel_translates_the_vvenc_row() -> None:
    src = (ROOT / "python" / "cfa4_qt" / "media_backends.py").read_text(encoding="utf-8")
    assert '"libvvenc": N_("H.266/VVC software encoding (VVenC)")' in src
