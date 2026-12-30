"""Parameter search and favourite parameters (CFA4-BUI-ADAPTATION-001 P).

A favourite is kept as ``effect id:parameter id``, never as a label, so a language change keeps it."""

from __future__ import annotations

from typing import Any

from .search import fold

KEY = "params/favourites"


def matches(query: str, *texts: str) -> bool:
    """Every word of ``query`` is somewhere in the texts (case and accents dropped)."""
    hay = fold(" ".join(texts))
    return all(w in hay for w in fold(query).split())


def key(effect: str, param: str) -> str:
    return f"{effect}:{param}"


def load(settings: Any) -> list[str]:
    raw = settings.value(KEY, []) if settings is not None else []
    raw = raw if isinstance(raw, list) else [raw]
    return [v for v in raw if isinstance(v, str) and v.count(":") == 1 and all(v.split(":"))]


def toggle(favourites: list[str], entry: str, settings: Any) -> list[str]:
    out = [f for f in favourites if f != entry] if entry in favourites else [*favourites, entry]
    if settings is not None:
        settings.setValue(KEY, out)
    return out
