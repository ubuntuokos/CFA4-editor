"""Command search ranking (CFA4-BUI-ADAPTATION-001 S): accent and case insensitive fuzzy
matching, no dependency. Pure: no Qt."""

from __future__ import annotations

import unicodedata
from collections.abc import Sequence
from dataclasses import dataclass, field


def fold(text: str) -> str:
    """Without case and accents: ``Görbe`` -> ``gorbe``."""
    plain = unicodedata.normalize("NFKD", text)
    return "".join(c for c in plain if not unicodedata.combining(c)).casefold()


@dataclass
class Entry:
    """Something the search can show: a command, an effect, a preset or a panel."""

    key: str  # "command:<id>", "effect:<id>", "panel:<name>", …: stable, not translated
    title: str
    path: str = ""  # where it is in the menus
    shortcut: str = ""
    enabled: bool = True
    runnable: bool = True  # False: shown, never run from the search (human_only)
    destructive: bool = False
    terms: Sequence[str] = ()  # further words it is found by (English label, id)
    focused: bool = False  # belongs to the panel with the keyboard focus
    _folded: tuple[str, str] = field(init=False, repr=False)

    def __post_init__(self) -> None:
        self._folded = (fold(self.title), fold(" ".join((self.path, *self.terms))))


def _score_word(word: str, text: str) -> int | None:
    """``word`` in ``text``: whole at a word start > whole inside > letters in order."""
    at = text.find(word)
    if at >= 0:
        start = at == 0 or not text[at - 1].isalnum()
        return (1000 if start else 700) - min(at, 100)
    pos = 0
    gaps = 0
    for c in word:
        found = text.find(c, pos)
        if found < 0:
            return None
        gaps += found - pos
        pos = found + 1
    return max(1, 400 - gaps)


def score(entry: Entry, words: Sequence[str]) -> int | None:
    """How well ``entry`` matches the folded query ``words`` (every one must), or None."""
    title, rest = entry._folded
    total = 0
    for word in words:
        in_title = _score_word(word, title)
        if in_title is not None and in_title > 400:
            total += 2 * in_title
            continue
        in_rest = _score_word(word, rest)
        # letters scattered over the menu path or id are too weak to count
        best = max(2 * in_title if in_title is not None else -1, in_rest if in_rest is not None and in_rest > 400 else -1)
        if best < 0:
            return None
        total += best
    return total - min(len(title), 200)


def rank(entries: Sequence[Entry], query: str, favourites: Sequence[str] = (), recents: Sequence[str] = ()) -> list[Entry]:
    """The entries matching ``query``, best first. Without a query: favourites, recents, the
    focused panel's, then the rest by name. A favourite, a recent one and the focused panel's
    come first among equals."""
    words = fold(query).split()
    fav = set(favourites)
    recent = {key: len(recents) - i for i, key in enumerate(recents)}
    scored: list[tuple[int, int, int, str, str, Entry]] = []
    for e in entries:
        s = 0 if not words else score(e, words)
        if s is None:
            continue
        boost = (300 if e.key in fav else 0) + (100 if e.focused else 0) + 10 * min(10, recent.get(e.key, 0))
        if words:
            scored.append((0, -(s + boost), 0 if e.enabled else 1, e._folded[0], e.key, e))
        else:
            group = 0 if e.key in fav else 1 if e.key in recent else 2 if e.focused else 3
            scored.append((group, -recent.get(e.key, 0) if group == 1 else 0, 0 if e.enabled else 1, e._folded[0], e.key, e))
    scored.sort(key=lambda t: t[:5])
    return [t[5] for t in scored]
