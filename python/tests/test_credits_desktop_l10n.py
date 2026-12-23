"""The credits desktop entry and MIME types speak every finished language (CFA4-TITLE-CREDITS-001 1.1 §18, C25c).

The files in packaging/linux/ hold the English text only; their translations live in the shared
catalogs (`i18n/<code>.tsv`, R5.8, L-9) as plain entries (as the Quick Clip entry's: the egui
catalog tests allow no contextual entry in most catalogs), and packaging/linux/l10n_entries.py
writes them into the staged files. No Qt import.
"""

from __future__ import annotations

import importlib.util
import shutil
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path
from types import ModuleType

import pytest
from cfa4_qt.i18n import LANGUAGES, Translator

ROOT = Path(__file__).resolve().parents[2]
PACKAGE = ROOT / "packaging" / "linux"
APP = "io.github.ubuntuokos.cfa4"
DESKTOP = PACKAGE / f"{APP}.credits.desktop"
MIME = PACKAGE / f"{APP}.mime.xml"
NAME = "CFA4 Credits"
GENERIC = "Credits Editor"
COMMENT = "Open a CFA4 credits file or credits template in the CFA4 Qt editor's Credits workspace"
FILE = "CFA4 credits file"
TEMPLATE = "CFA4 credits template"
# English is the source; the British and Australian catalogs hold only the spellings that differ
FINISHED = sorted(set(LANGUAGES) - {"en", "en-gb", "en-au"})
# catalog code -> freedesktop locale (lang_COUNTRY@MODIFIER)
LOCALE = {"pt-br": "pt_BR", "zh-cn": "zh_CN", "zh-hant": "zh_TW", "sr-latn": "sr@latin"}
XML_LANG = "{http://www.w3.org/XML/1998/namespace}lang"
NS = "{http://www.freedesktop.org/standards/shared-mime-info}"


def _generator() -> ModuleType:
    spec = importlib.util.spec_from_file_location("l10n_entries", PACKAGE / "l10n_entries.py")
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def _stage(tmp_path: Path, kind: str, source: Path) -> Path:
    dest = tmp_path / "staged" / source.name
    result = subprocess.run(
        [sys.executable, "-I", str(PACKAGE / "l10n_entries.py"), kind, "--i18n", str(ROOT / "i18n"),
         str(source), str(dest)],
        capture_output=True, text=True, check=False,
    )
    assert result.returncode == 0, result.stderr
    return dest


def _entry(path: Path) -> dict[str, str]:
    keys: dict[str, str] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        key, sep, value = line.partition("=")
        if sep:
            assert key not in keys, f"duplicate key {key}"
            keys[key] = value
    return keys


def _comments(path: Path) -> dict[str, dict[str, str]]:
    """MIME type -> {xml:lang or "": comment}."""
    found: dict[str, dict[str, str]] = {}
    for mime in ET.parse(path).getroot().iter(f"{NS}mime-type"):
        texts = found.setdefault(mime.get("type", ""), {})
        for comment in mime.iter(f"{NS}comment"):
            lang = comment.get(XML_LANG, "")
            assert lang not in texts, (mime.get("type"), lang)
            texts[lang] = comment.text or ""
    return found


def test_the_source_files_hold_english_only() -> None:
    entry = _entry(DESKTOP)
    assert (entry["Name"], entry["GenericName"], entry["Comment"]) == (NAME, GENERIC, COMMENT)
    assert not [key for key in entry if "[" in key]
    comments = _comments(MIME)
    assert comments["application/x-cfa4-credits"] == {"": FILE}
    assert comments["application/x-cfa4-credits-template"] == {"": TEMPLATE}


@pytest.mark.parametrize("code", FINISHED)
def test_every_finished_catalog_translates_the_entry_and_the_types(code: str) -> None:
    tr = Translator(code)
    for text in (NAME, GENERIC, COMMENT, FILE, TEMPLATE):
        assert tr.has(text), (code, text)
        translated = tr.tr(text)
        assert translated and translated != text, (code, text)
        assert "\n" not in translated and "\t" not in translated, (code, text)


def test_the_staged_entry_is_translated_from_the_catalogs(tmp_path: Path) -> None:
    entry = _entry(_stage(tmp_path, "desktop", DESKTOP))
    for code in FINISHED:
        tr = Translator(code)
        loc = LOCALE.get(code, code)
        assert entry[f"Name[{loc}]"] == tr.tr(NAME), code
        assert entry[f"GenericName[{loc}]"] == tr.tr(GENERIC), code
        assert entry[f"Comment[{loc}]"] == tr.tr(COMMENT), code
    known = {LOCALE.get(code, code) for code in FINISHED}
    localized = [key for key in entry if "[" in key]
    assert len(localized) == 3 * len(FINISHED)
    assert all(key.split("[", 1)[1].rstrip("]") in known for key in localized)
    # the rest of the entry is the source's, unchanged
    source = _entry(DESKTOP)
    assert {k: v for k, v in entry.items() if "[" not in k} == source


def test_the_staged_mime_file_is_translated_from_the_catalogs(tmp_path: Path) -> None:
    comments = _comments(_stage(tmp_path, "mime", MIME))
    for mime, english in (("application/x-cfa4-credits", FILE), ("application/x-cfa4-credits-template", TEMPLATE)):
        texts = comments[mime]
        assert texts[""] == english
        assert len(texts) == 1 + len(FINISHED)
        for code in FINISHED:
            assert texts[LOCALE.get(code, code)] == Translator(code).tr(english), (mime, code)
    # the other types are not touched
    assert comments["application/x-cfa4"] == _comments(MIME)["application/x-cfa4"]


def test_a_stale_inline_translation_is_replaced_by_the_catalog() -> None:
    gen = _generator()
    tables = [("hu", {"CFA4 Credits": "CFA4 stáblista"})]
    out = gen.localize_desktop("[Desktop Entry]\nName=CFA4 Credits\nName[hu]=régi\nName[xx]=other\n", tables)
    assert out == "[Desktop Entry]\nName=CFA4 Credits\nName[hu]=CFA4 stáblista\n"
    mime = gen.localize_mime('  <comment>A &amp; B</comment>\n  <comment xml:lang="hu">régi</comment>\n', [("hu", {"A & B": "A <és> B"})])
    assert mime == '  <comment>A &amp; B</comment>\n  <comment xml:lang="hu">A &lt;és&gt; B</comment>\n'


def test_packaging_stages_both_files_through_the_generator() -> None:
    package = (PACKAGE / "package.sh").read_text(encoding="utf-8")
    assert 'python3 "$HERE/l10n_entries.py" desktop --i18n "$ROOT/i18n" \\\n  "$HERE/$APP_ID.credits.desktop"' in package
    assert 'python3 "$HERE/l10n_entries.py" mime --i18n "$ROOT/i18n" \\\n  "$HERE/$APP_ID.mime.xml"' in package
    flatpak = (PACKAGE / "flatpak" / f"{APP}.yml").read_text(encoding="utf-8")
    assert f"python3 packaging/linux/l10n_entries.py desktop --i18n i18n packaging/linux/{APP}.credits.desktop" in flatpak
    assert f"python3 packaging/linux/l10n_entries.py mime --i18n i18n packaging/linux/{APP}.mime.xml" in flatpak
    assert f"install -Dm644 packaging/linux/{APP}.mime.xml" not in flatpak


@pytest.mark.skipif(shutil.which("desktop-file-validate") is None, reason="desktop-file-validate is not installed")
def test_the_staged_entry_is_valid(tmp_path: Path) -> None:
    staged = _stage(tmp_path, "desktop", DESKTOP)
    result = subprocess.run(["desktop-file-validate", str(staged)], capture_output=True, text=True, check=False)
    assert result.returncode == 0, result.stdout + result.stderr
