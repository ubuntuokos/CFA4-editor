"""The Quick Clip menu entry speaks every finished language (CFA4-CFA3-CREATIVE-001 1.0 §8.2 L-1, L-2).

The desktop file's localized Name/GenericName/Comment come from the shared catalogs
(`i18n/<code>.tsv`, R5.8): Name is "CFA4 " + the catalog's "Quick Clip", the other two are
catalog entries. The source file is English only; packaging/linux/l10n_entries.py stages the
translations (CFA4-FFMPEG-9.1-001 P7), so the translation tests read the staged file. The AppStream metainfo lists the entry as a second launchable. No Qt import.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path

import pytest
from cfa4_qt.i18n import LANGUAGES, Translator

ROOT = Path(__file__).resolve().parents[2]
PACKAGE = ROOT / "packaging" / "linux"
APP = "io.github.ubuntuokos.cfa4"
DESKTOP = PACKAGE / f"{APP}.quickclip.desktop"
GENERIC = "Short Video Maker"
COMMENT = "Make a short vertical video in one window with the CFA4 Qt editor's quick mode"
# English is the source; the British and Australian catalogs hold only the spellings that differ
FINISHED = sorted(set(LANGUAGES) - {"en", "en-gb", "en-au"})
# catalog code -> desktop-entry locale (freedesktop: lang_COUNTRY@MODIFIER)
LOCALE = {"pt-br": "pt_BR", "zh-cn": "zh_CN", "zh-hant": "zh_TW", "sr-latn": "sr@latin"}


ALIASES = ("zh_SG", "zh_HK", "zh_MO")


def _staged() -> Path:
    out = Path(tempfile.mkdtemp()) / DESKTOP.name
    subprocess.run(
        [sys.executable, "-I", str(PACKAGE / "l10n_entries.py"), "desktop", "--strict", "--i18n", str(ROOT / "i18n"),
         str(DESKTOP), str(out)],
        check=True,
    )
    return out


def _entry(path: Path = DESKTOP) -> dict[str, str]:
    keys: dict[str, str] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        key, sep, value = line.partition("=")
        if sep:
            assert key not in keys, f"duplicate key {key}"
            keys[key] = value
    return keys


def test_the_source_strings_are_the_english_entry() -> None:
    entry = _entry()
    assert (entry["Name"], entry["GenericName"], entry["Comment"]) == ("CFA4 Quick Clip", GENERIC, COMMENT)


@pytest.mark.parametrize("code", FINISHED)
def test_the_menu_entry_is_translated_from_the_catalog(code: str) -> None:
    tr = Translator(code)
    assert tr.has("Quick Clip") and tr.has(GENERIC) and tr.has(COMMENT), code
    entry = _entry(_staged())
    loc = LOCALE.get(code, code)
    assert entry[f"Name[{loc}]"] == f"CFA4 {tr.tr('Quick Clip')}"
    assert entry[f"GenericName[{loc}]"] == tr.tr(GENERIC)
    assert entry[f"Comment[{loc}]"] == tr.tr(COMMENT)


def test_no_translation_without_a_catalog_language() -> None:
    known = {LOCALE.get(code, code) for code in FINISHED} | set(ALIASES)
    for key in _entry(_staged()):
        if "[" in key:
            assert key.split("[", 1)[1].rstrip("]") in known, key


def test_the_metainfo_launches_the_quick_mode_too() -> None:
    root = ET.parse(PACKAGE / f"{APP}.metainfo.xml.in").getroot()
    launchables = [el.text for el in root.findall("launchable")]
    assert launchables == [f"{APP}.desktop", f"{APP}.quickclip.desktop"]
