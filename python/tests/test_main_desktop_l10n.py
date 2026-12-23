"""The main menu entry, the credits entry and the AppStream metainfo speak Hungarian and Spanish
(CFA4-FINAL-PLAN 18.2 L-21; AGENTS.md R5.8: the texts come from the shared catalogs `i18n/<code>.tsv`).

L-2 makes `hu` and `es` the required languages; the other catalogs may follow later. No Qt import.
"""

from __future__ import annotations

import xml.etree.ElementTree as ET
from pathlib import Path

import pytest
from cfa4_qt.i18n import Translator

ROOT = Path(__file__).resolve().parents[2]
PACKAGE = ROOT / "packaging" / "linux"
APP = "io.github.ubuntuokos.cfa4"
XML_LANG = "{http://www.w3.org/XML/1998/namespace}lang"
REQUIRED = ("hu", "es")


def _entry(name: str) -> dict[str, str]:
    keys: dict[str, str] = {}
    for line in (PACKAGE / name).read_text(encoding="utf-8").splitlines():
        key, sep, value = line.partition("=")
        if sep:
            assert key not in keys, f"duplicate key {key}"
            keys[key] = value
    return keys


@pytest.mark.parametrize("code", REQUIRED)
@pytest.mark.parametrize("name", [f"{APP}.desktop", f"{APP}.credits.desktop"])
def test_desktop_entry_texts_come_from_the_catalog(name: str, code: str) -> None:
    entry = _entry(name)
    tr = Translator(code)
    for key in ("GenericName", "Comment"):
        source = entry[key]
        assert tr.has(source), (code, source)
        assert entry[f"{key}[{code}]"] == tr.tr(source), (name, key, code)


@pytest.mark.parametrize("code", REQUIRED)
def test_credits_entry_has_a_localized_name(code: str) -> None:
    assert _entry(f"{APP}.credits.desktop")[f"Name[{code}]"].startswith("CFA4 ")


@pytest.mark.parametrize("code", REQUIRED)
def test_metainfo_texts_come_from_the_catalog(code: str) -> None:
    root = ET.parse(PACKAGE / f"{APP}.metainfo.xml.in").getroot()
    tr = Translator(code)

    def localized(tag: str, parent: ET.Element) -> dict[str, str]:
        return {e.get(XML_LANG, "en"): " ".join((e.text or "").split()) for e in parent.findall(tag)}

    for tag in ("name", "summary"):
        found = localized(tag, root)
        assert tr.has(found["en"]) and found[code] == tr.tr(found["en"]), (tag, code)
    description = root.find("description")
    assert description is not None
    found = localized("p", description)
    assert tr.has(found["en"]) and found[code] == tr.tr(found["en"]), code


def test_no_metainfo_language_outside_the_required_set() -> None:
    root = ET.parse(PACKAGE / f"{APP}.metainfo.xml.in").getroot()
    langs = {e.get(XML_LANG) for e in root.iter() if e.get(XML_LANG)}
    assert langs == set(REQUIRED), langs
