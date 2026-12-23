"""Plural categories of the interface languages (CFA4-FINAL-PLAN 18.2 L-20).

The rules are the CLDR cardinal plural rules for whole numbers, written out for the catalog codes
of ``i18n.LANGUAGES``; a language that is not listed has one form (``other``). No Qt import.
"""

from __future__ import annotations

from collections.abc import Callable

ONE, TWO, FEW, MANY, OTHER = "one", "two", "few", "many", "other"
CATEGORIES = (ONE, TWO, FEW, MANY, OTHER)


def _one_if_1(n: int) -> str:
    return ONE if n == 1 else OTHER


def _one_if_0_or_1(n: int) -> str:
    return ONE if n in (0, 1) else OTHER


def _east_slavic(n: int) -> str:  # ru, uk
    if n % 10 == 1 and n % 100 != 11:
        return ONE
    if 2 <= n % 10 <= 4 and not 12 <= n % 100 <= 14:
        return FEW
    return MANY


def _south_slavic(n: int) -> str:  # hr, sr, sr-latn
    if n % 10 == 1 and n % 100 != 11:
        return ONE
    if 2 <= n % 10 <= 4 and not 12 <= n % 100 <= 14:
        return FEW
    return OTHER


def _polish(n: int) -> str:
    if n == 1:
        return ONE
    if 2 <= n % 10 <= 4 and not 12 <= n % 100 <= 14:
        return FEW
    return MANY


def _czech(n: int) -> str:
    if n == 1:
        return ONE
    return FEW if 2 <= n <= 4 else OTHER


def _slovenian(n: int) -> str:
    rest = n % 100
    if rest == 1:
        return ONE
    if rest == 2:
        return TWO
    return FEW if rest in (3, 4) else OTHER


def _lithuanian(n: int) -> str:
    if n % 10 == 1 and not 11 <= n % 100 <= 19:
        return ONE
    if 2 <= n % 10 <= 9 and not 11 <= n % 100 <= 19:
        return FEW
    return OTHER


def _other(_n: int) -> str:
    return OTHER


_RULES: dict[str, Callable[[int], str]] = {
    **dict.fromkeys(
        (
            "en",
            "en-gb",
            "en-au",
            "hu",
            "de",
            "es",
            "it",
            "nl",
            "sv",
            "da",
            "fi",
            "et",
            "el",
            "tr",
            "bg",
            "ka",
            "kk",
            "te",
        ),
        _one_if_1,
    ),
    **dict.fromkeys(("fr", "pt-br"), _one_if_0_or_1),
    **dict.fromkeys(("ru", "uk"), _east_slavic),
    **dict.fromkeys(("hr", "sr", "sr-latn"), _south_slavic),
    "pl": _polish,
    "cs": _czech,
    "sl": _slovenian,
    "lt": _lithuanian,
    **dict.fromkeys(("ja", "ko", "zh-cn", "zh-hant", "vi", "id"), _other),
}


def plural_category(language: str, n: int) -> str:
    """The plural category (``one``, ``two``, ``few``, ``many`` or ``other``) of ``n`` in ``language``.

    A negative count uses its absolute value; an unknown language has the single form ``other``."""
    return _RULES.get(language, _other)(abs(n))
