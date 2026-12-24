"""All 35 language codes work end to end (CFA4-QT6-FINISH-001 Q6, plan 1.5).

No Qt import: the language table, the catalogs, their attribution and the locale choice.
The View > Language menu and the packages are covered by the Qt and packaging tests.
"""

from __future__ import annotations

import re
from pathlib import Path

import pytest
from cfa4_qt.i18n import LANGUAGES, Translator, system_language

ROOT = Path(__file__).resolve().parents[2]
CATALOGS = ROOT / "i18n"
CODES = sorted(LANGUAGES)


def test_there_are_35_language_codes() -> None:
    assert len(LANGUAGES) == 35


def test_languages_are_exactly_the_catalogs_plus_the_source_language() -> None:
    files = {p.stem for p in CATALOGS.glob("*.tsv")}
    assert set(LANGUAGES) == files | {"en"}


@pytest.mark.parametrize("code", sorted(set(LANGUAGES) - {"en"}))
def test_every_catalog_has_a_sidecar_and_an_attribution_row(code: str) -> None:
    sidecar = CATALOGS / f"{code}.tsv.attribution"
    assert sidecar.is_file(), f"{code}.tsv has no .attribution sidecar (R4.2)"
    text = sidecar.read_text(encoding="utf-8")
    assert re.search(rf"^asset:\s+{re.escape(code)}\.tsv$", text, re.M)
    assert re.search(r"^license:\s+\S", text, re.M)
    rows = (ROOT / "ATTRIBUTION.md").read_text(encoding="utf-8")
    assert f"`i18n/{code}.tsv`" in rows, f"{code}.tsv is not in ATTRIBUTION.md (R4.2)"


@pytest.mark.parametrize("code", CODES)
def test_switching_to_every_language_and_back(code: str) -> None:
    translator = Translator("en")
    translator.set_language(code)
    assert translator.language == code
    translator.set_language("en")
    assert translator.language == "en"


def test_an_unknown_language_falls_back_to_english() -> None:
    translator = Translator("xx")
    assert translator.language == "en"


@pytest.mark.parametrize("code", CODES)
def test_the_locale_picks_each_catalog(code: str, monkeypatch: pytest.MonkeyPatch) -> None:
    for var in ("LC_ALL", "LC_MESSAGES", "LANG"):
        monkeypatch.delenv(var, raising=False)
    monkeypatch.setenv("CFA4_LANG", code)
    assert system_language() == code


@pytest.mark.parametrize(
    ("locale_name", "expected"),
    [
        ("sr_RS", "sr"),
        ("sr_RS@latin", "sr-latn"),
        ("zh_CN.UTF-8", "zh-cn"),
        ("zh_TW.UTF-8", "zh-hant"),
        ("pt_PT", "pt-br"),
    ],
)
def test_script_variants_do_not_mix(
    locale_name: str, expected: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    for var in ("CFA4_LANG", "LC_ALL", "LC_MESSAGES"):
        monkeypatch.delenv(var, raising=False)
    monkeypatch.setenv("LANG", locale_name)
    assert system_language() == expected
