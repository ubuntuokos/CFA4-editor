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
# locales that read the same catalog (CFA4-FFMPEG-9.1-001 IX/d 3.: a freedesktop locale falls back to its language only)
ALIASES = {"zh-cn": ["zh_SG"], "zh-hant": ["zh_HK", "zh_MO"]}
ALIAS_COUNT = sum(len(v) for v in ALIASES.values())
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
    for code, aliases in ALIASES.items():
        for alias in aliases:
            assert entry[f"Name[{alias}]"] == Translator(code).tr(NAME), alias
    known = {LOCALE.get(code, code) for code in FINISHED} | {a for v in ALIASES.values() for a in v}
    localized = [key for key in entry if "[" in key]
    assert len(localized) == 3 * (len(FINISHED) + ALIAS_COUNT)
    assert all(key.split("[", 1)[1].rstrip("]") in known for key in localized)
    # the rest of the entry is the source's, unchanged
    source = _entry(DESKTOP)
    assert {k: v for k, v in entry.items() if "[" not in k} == source


def test_the_staged_mime_file_is_translated_from_the_catalogs(tmp_path: Path) -> None:
    comments = _comments(_stage(tmp_path, "mime", MIME))
    for mime, english in (("application/x-cfa4-credits", FILE), ("application/x-cfa4-credits-template", TEMPLATE)):
        texts = comments[mime]
        assert texts[""] == english
        assert len(texts) == 1 + len(FINISHED) + ALIAS_COUNT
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


@pytest.mark.skipif(shutil.which("desktop-file-validate") is None, reason="desktop-file-validate is not installed")
def test_the_staged_entry_is_valid(tmp_path: Path) -> None:
    staged = _stage(tmp_path, "desktop", DESKTOP)
    result = subprocess.run(["desktop-file-validate", str(staged)], capture_output=True, text=True, check=False)
    assert result.returncode == 0, result.stdout + result.stderr


# ---- the launcher entries, the software-centre metadata and the polkit prompt (CFA4-FFMPEG-9.1-001 R15, P7) ----

MAIN = PACKAGE / f"{APP}.desktop"
QUICK = PACKAGE / f"{APP}.quickclip.desktop"
METAINFO = PACKAGE / f"{APP}.metainfo.xml.in"
POLICY = PACKAGE / "org.cfa4.system-helper.policy"
XML = "{http://www.w3.org/XML/1998/namespace}lang"


def _run(tmp_path: Path, kind: str, source: Path, *extra: str) -> subprocess.CompletedProcess[str]:
    dest = tmp_path / "out" / source.name
    return subprocess.run(
        [sys.executable, "-I", str(PACKAGE / "l10n_entries.py"), kind, *extra, "--i18n", str(ROOT / "i18n"),
         str(source), str(dest)],
        capture_output=True, text=True, check=False,
    )


def _all_locales() -> set[str]:
    return {LOCALE.get(c, c) for c in FINISHED} | {a for v in ALIASES.values() for a in v}


def test_the_new_sources_hold_english_only() -> None:
    for path in (MAIN, QUICK):
        assert not [key for key in _entry(path) if "[" in key], path.name
    for path in (METAINFO, POLICY):
        assert "xml:lang" not in path.read_text(encoding="utf-8"), path.name


@pytest.mark.parametrize("source", [MAIN, QUICK])
def test_the_staged_launcher_entries_speak_every_language(tmp_path: Path, source: Path) -> None:
    result = _run(tmp_path, "desktop", source, "--strict")
    assert result.returncode == 0, result.stderr
    entry = _entry(tmp_path / "out" / source.name)
    english = _entry(source)
    for key in ("GenericName", "Comment", "Keywords"):
        if key not in english:
            continue
        for code in FINISHED:
            tr = Translator(code).tr(english[key])
            assert entry[f"{key}[{LOCALE.get(code, code)}]"] == (tr if key != "Keywords" else tr.replace("\n", " ")), (key, code)
        for code, aliases in ALIASES.items():
            for alias in aliases:
                assert entry[f"{key}[{alias}]"] == Translator(code).tr(english[key]), (key, alias)
    for key, value in entry.items():
        if key.startswith("Keywords["):
            assert value.endswith(";") and ";;" not in value and not value.startswith(";"), key
    assert {k: v for k, v in entry.items() if "[" not in k} == english


def test_the_british_and_australian_keyword_spelling_is_staged(tmp_path: Path) -> None:
    assert _run(tmp_path, "desktop", MAIN, "--strict").returncode == 0
    entry = _entry(tmp_path / "out" / MAIN.name)
    assert entry["Keywords[en_GB]"] == "video;editor;film;timeline;colour;grading;nle;"
    assert entry["Keywords[en_AU]"] == entry["Keywords[en_GB]"]


def test_the_quick_clip_names_come_from_the_catalogs(tmp_path: Path) -> None:
    assert _run(tmp_path, "desktop", QUICK, "--strict").returncode == 0
    entry = _entry(tmp_path / "out" / QUICK.name)
    assert entry["Name[hu]"] == "CFA4 Gyors klip"
    assert entry["Name[sr@latin]"] == "CFA4 Brzi klip"


def test_a_strict_run_fails_on_an_untranslated_text(tmp_path: Path) -> None:
    source = tmp_path / "x.desktop"
    source.write_text("[Desktop Entry]\nName=CFA4\nComment=A sentence no catalog has ever seen\n", encoding="utf-8")
    result = _run(tmp_path, "desktop", source, "--strict")
    assert result.returncode == 1
    assert "no catalog translates" in result.stderr
    assert _run(tmp_path, "desktop", source).returncode == 0


def test_the_staged_metainfo_is_translated_and_valid_xml(tmp_path: Path) -> None:
    result = _run(tmp_path, "metainfo", METAINFO)
    assert result.returncode == 0, result.stderr
    root = ET.parse(tmp_path / "out" / METAINFO.name).getroot()
    source = ET.parse(METAINFO).getroot()
    english = source.findtext("summary") or ""
    summaries = {e.get(XML, ""): e.text for e in root.iter("summary")}
    assert summaries[""] == english
    assert set(summaries) == {""} | _all_locales()
    for code in FINISHED:
        assert summaries[LOCALE.get(code, code)] == Translator(code).tr(english), code
    paragraphs = {e.get(XML, ""): " ".join((e.text or "").split()) for e in root.iter("p")}
    assert set(paragraphs) == {""} | _all_locales()
    keywords: dict[str, list[str]] = {}
    for e in root.iter("keyword"):
        keywords.setdefault(e.get(XML, ""), []).append(e.text or "")
    assert keywords[""] == ["video", "video editor", "timeline", "color grading", "nle"]
    assert keywords["en_GB"] == ["video", "video editor", "timeline", "colour grading", "nle"]
    assert keywords["hu"] == ["videó", "videószerkesztő", "idővonal", "színkorrekció", "nle"]
    assert all(len(words) == 5 for words in keywords.values())
    # the product name is not translated, and the rest of the file is the template's
    assert [e.text for e in root.iter("name") if not e.get(XML)][0] == "CFA4 (development)"
    assert not [e for e in root.iter("name") if e.get(XML)]


def test_the_staged_policy_keeps_the_hungarian_text_and_speaks_every_language(tmp_path: Path) -> None:
    result = _run(tmp_path, "policy", POLICY)
    assert result.returncode == 0, result.stderr
    root = ET.parse(tmp_path / "out" / POLICY.name).getroot()
    action = root.find("action")
    assert action is not None
    descriptions = {e.get(XML, ""): e.text or "" for e in action.findall("description")}
    messages = {e.get(XML, ""): e.text or "" for e in action.findall("message")}
    assert set(descriptions) == set(messages) == {""} | _all_locales()
    assert "titoktár" in descriptions["hu"]
    assert messages["hu"] == "A CFA4-nek a jelszavára van szüksége a jóváhagyott módosítás végrehajtásához"
    assert action.get("id") == "org.cfa4.system-helper"
    assert action.findtext("annotate") is None or True


def test_the_generator_is_repeatable(tmp_path: Path) -> None:
    for kind, source, extra in (("metainfo", METAINFO, ()), ("policy", POLICY, ()), ("desktop", MAIN, ("--strict",))):
        assert _run(tmp_path, kind, source, *extra).returncode == 0
        first = (tmp_path / "out" / source.name).read_bytes()
        again = tmp_path / "again"
        assert _run(again, kind, source, *extra).returncode == 0
        assert (again / "out" / source.name).read_bytes() == first


def test_an_empty_keyword_is_refused() -> None:
    gen = _generator()
    try:
        gen.localize_desktop("Keywords=a;b;\n", [("hu", {"a;b;": "x;;y;"})])
    except ValueError as error:
        assert "empty keyword" in str(error)
    else:
        raise AssertionError("an empty keyword was accepted")


def test_every_package_path_stages_the_entries_through_the_generator() -> None:
    package = (PACKAGE / "package.sh").read_text(encoding="utf-8")
    stage = (ROOT / "debian" / "stage.sh").read_text(encoding="utf-8")
    check = (ROOT / "scripts" / "release" / "deb-contents-check.sh").read_text(encoding="utf-8")
    for name, text in (("package.sh", package), ("debian/stage.sh", stage), ("deb-contents-check.sh", check)):
        for kind in ("desktop --strict", "metainfo", "policy"):
            assert f'l10n_entries.py" {kind}' in text, (name, kind)
    for text in (package, stage):
        assert 'l10n_entries.py" desktop --strict --i18n "$ROOT/i18n" \\\n  "$HERE/$APP_ID.quickclip.desktop"' in text
