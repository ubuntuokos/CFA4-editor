#!/usr/bin/env python3
"""Write a desktop entry or a shared-mime-info file with its translations from i18n/*.tsv.

CFA4-TITLE-CREDITS-001 1.1 §18 (C25c, R5.8, L-9): the translations of a packaged desktop entry
and MIME file live in the shared catalogs, not in the files. The source files hold the English
text only; packaging (package.sh, the from-source Flatpak manifest) runs this script, which adds
one localized line after each English one for every catalog that translates it (plain entries,
as the Quick Clip entry's, unless --context names one):

    l10n_entries.py desktop --i18n i18n SRC DEST
    l10n_entries.py mime --i18n i18n SRC DEST

desktop: `Name=`, `GenericName=` and `Comment=` get `Key[locale]=` lines.
mime: each `<comment>` without `xml:lang` gets `<comment xml:lang="locale">` lines.
A text no catalog translates stays English only. Standard library only (the Flatpak SDK's python3).
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path
from xml.sax.saxutils import escape

# catalog code -> freedesktop locale (lang_COUNTRY@MODIFIER), as in the Quick Clip entry
LOCALE = {"pt-br": "pt_BR", "zh-cn": "zh_CN", "zh-hant": "zh_TW", "sr-latn": "sr@latin"}
DESKTOP_KEYS = ("Name", "GenericName", "Comment")
COMMENT = re.compile(r"^(\s*)<comment>(.*)</comment>\s*$")


def _unescape(text: str) -> str:
    """The catalog escapes (\\n, \\t, \\\\), as cfa4_qt.i18n reads them."""
    out: list[str] = []
    chars = iter(text)
    for c in chars:
        if c != "\\":
            out.append(c)
            continue
        nxt = next(chars, None)
        if nxt == "n":
            out.append("\n")
        elif nxt == "t":
            out.append("\t")
        elif nxt == "\\" or nxt is None:
            out.append("\\")
        else:
            out.append("\\" + nxt)
    return "".join(out)


def catalogs(i18n: Path, context: str) -> list[tuple[str, dict[str, str]]]:
    """(locale, {English: translation}) of every catalog, in locale order, for one context
    (the empty one: plain entries)."""
    found: list[tuple[str, dict[str, str]]] = []
    for path in sorted(i18n.glob("*.tsv")):
        entries: dict[str, str] = {}
        for line in path.read_text(encoding="utf-8").splitlines():
            if not line.strip() or line.startswith("#"):
                continue
            cols = line.split("\t")
            if len(cols) != 3 or not cols[1] or not cols[2]:
                continue
            ctx, source, translation = (_unescape(c) for c in cols)
            if ctx == context:
                entries[source] = translation
        if entries:
            found.append((LOCALE.get(path.stem, path.stem), entries))
    return sorted(found, key=lambda item: item[0])


def _one_line(text: str) -> str:
    return text.replace("\n", " ").replace("\t", " ").strip()


def localize_desktop(source: str, tables: list[tuple[str, dict[str, str]]]) -> str:
    out: list[str] = []
    for line in source.splitlines():
        key, sep, value = line.partition("=")
        if sep and "[" in key and key.split("[", 1)[0] in DESKTOP_KEYS:
            continue  # a stale inline translation: the catalogs are the only source
        out.append(line)
        if sep and key in DESKTOP_KEYS:
            for locale, entries in tables:
                translated = entries.get(value)
                if translated:
                    out.append(f"{key}[{locale}]={_one_line(translated)}")
    return "\n".join(out) + "\n"


def localize_mime(source: str, tables: list[tuple[str, dict[str, str]]]) -> str:
    out: list[str] = []
    for line in source.splitlines():
        if "<comment xml:lang=" in line:
            continue  # a stale inline translation
        out.append(line)
        match = COMMENT.match(line)
        if not match:
            continue
        indent, text = match.groups()
        english = text.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
        for locale, entries in tables:
            translated = entries.get(english)
            if translated:
                out.append(f'{indent}<comment xml:lang="{locale}">{escape(_one_line(translated))}</comment>')
    return "\n".join(out) + "\n"


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0] if __doc__ else None)
    parser.add_argument("kind", choices=("desktop", "mime"))
    parser.add_argument("--i18n", type=Path, required=True, help="the i18n/ catalog directory")
    parser.add_argument("--context", default="", help="the catalog context of the file's texts (default: plain entries)")
    parser.add_argument("source", type=Path)
    parser.add_argument("dest", type=Path)
    args = parser.parse_args(argv)
    tables = catalogs(args.i18n, args.context)
    if not tables:
        print(f"l10n_entries: no catalog in {args.i18n} has entries in the context {args.context!r}", file=sys.stderr)
        return 1
    text = args.source.read_text(encoding="utf-8")
    result = localize_desktop(text, tables) if args.kind == "desktop" else localize_mime(text, tables)
    args.dest.parent.mkdir(parents=True, exist_ok=True)
    args.dest.write_text(result, encoding="utf-8")
    args.dest.chmod(0o644)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
