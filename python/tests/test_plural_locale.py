"""Plural forms and locale names of the interface languages (CFA4-FINAL-PLAN 18.2 L-20).

The plural rules are the CLDR cardinal rules for whole numbers. No Qt import except the one
test that needs PySide6 (skipped without it).
"""

from __future__ import annotations

import pytest
from cfa4_qt import i18n
from cfa4_qt.i18n import LANGUAGES, Translator, locale_tag
from cfa4_qt.plural import CATEGORIES, plural_category

CASES = {
    "en": {0: "other", 1: "one", 2: "other", 11: "other"},
    "hu": {0: "other", 1: "one", 2: "other"},
    "fr": {0: "one", 1: "one", 2: "other"},
    "pt-br": {0: "one", 1: "one", 2: "other"},
    "ru": {
        1: "one",
        2: "few",
        4: "few",
        5: "many",
        11: "many",
        12: "many",
        21: "one",
        22: "few",
        25: "many",
        111: "many",
    },
    "uk": {1: "one", 3: "few", 11: "many", 21: "one", 104: "few", 112: "many"},
    "pl": {1: "one", 2: "few", 5: "many", 12: "many", 22: "few", 0: "many"},
    "cs": {1: "one", 2: "few", 4: "few", 5: "other", 0: "other"},
    "hr": {1: "one", 2: "few", 5: "other", 11: "other", 21: "one"},
    "sl": {1: "one", 2: "two", 3: "few", 4: "few", 5: "other", 101: "one", 102: "two"},
    "lt": {1: "one", 2: "few", 9: "few", 10: "other", 11: "other", 21: "one", 12: "other"},
    "ja": {0: "other", 1: "other", 2: "other"},
    "zh-cn": {1: "other", 5: "other"},
}


@pytest.mark.parametrize(
    ("language", "n", "category"),
    [(lang, n, c) for lang, d in CASES.items() for n, c in d.items()],
)
def test_plural_category(language: str, n: int, category: str) -> None:
    assert plural_category(language, n) == category


def test_every_catalog_language_returns_a_known_category() -> None:
    for code in LANGUAGES:
        for n in (0, 1, 2, 3, 5, 11, 21, 100, 101, 102, 1000):
            assert plural_category(code, n) in CATEGORIES, (code, n)
    assert plural_category("xx", 5) == "other"
    assert plural_category("ru", -21) == "one"


def _translator(language: str, rows: dict[tuple[str, str], str], plain: dict[str, str] | None = None) -> Translator:
    tr = Translator("en")
    tr.language = language
    tr._contextual = dict(rows)
    tr._plain = dict(plain or {})
    return tr


def test_english_picks_the_matching_template() -> None:
    tr = Translator("en")
    assert tr.plural(1, "{n} clip", "{n} clips") == "1 clip"
    assert tr.plural(3, "{n} clip", "{n} clips") == "3 clips"
    assert Translator("en-gb").plural(0, "{n} clip", "{n} clips") == "0 clips"


def test_the_catalog_category_rows_win() -> None:
    rows = {
        ("plural:one", "{n} clips"): "{n} клип",
        ("plural:few", "{n} clips"): "{n} клипа",
        ("plural:many", "{n} clips"): "{n} клипов",
    }
    tr = _translator("ru", rows)
    assert [tr.plural(n, "{n} clip", "{n} clips") for n in (1, 3, 5, 21)] == [
        "1 клип",
        "3 клипа",
        "5 клипов",
        "21 клип",
    ]


def test_missing_rows_fall_back_without_breaking() -> None:
    other_only = _translator("hu", {("plural:other", "{n} clips"): "{n} klip"})
    assert other_only.plural(1, "{n} clip", "{n} clips") == "1 klip"
    plain_only = _translator("de", {}, {"{n} clips": "{n} Clips"})
    assert plain_only.plural(2, "{n} clip", "{n} clips") == "2 Clips"
    nothing = _translator("es", {})
    assert nothing.plural(1, "{n} clip", "{n} clips") == "1 clip"
    assert nothing.plural(2, "{n} clip", "{n} clips", extra="x") == "2 clips"


def test_extra_placeholders_are_filled() -> None:
    assert Translator("en").plural(2, "{n} file in {dir}", "{n} files in {dir}", dir="/a") == "2 files in /a"


def test_locale_names_cover_every_catalog_code() -> None:
    for code in LANGUAGES:
        tag = locale_tag(code)
        assert tag and " " not in tag and "-" not in tag, (code, tag)
    assert locale_tag("pt-br") == "pt_BR"
    assert locale_tag("zh-hant") == "zh_TW"
    assert locale_tag("sr-latn") == "sr_Latn"
    assert locale_tag("hu") == "hu"
    assert locale_tag("nonsense") == "en_US"


def test_qlocale_uses_the_locale_name() -> None:
    pytest.importorskip("PySide6.QtCore")
    assert i18n.qlocale("hu").decimalPoint() == ","
    assert i18n.qlocale("en").decimalPoint() == "."
