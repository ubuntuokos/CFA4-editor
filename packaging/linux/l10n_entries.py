#!/usr/bin/env python3
"""Write a desktop entry, a shared-mime-info file, AppStream metadata or a polkit policy with its translations from i18n/*.tsv.

CFA4-TITLE-CREDITS-001 1.1 §18 (C25c, R5.8, L-9): the translations of a packaged desktop entry
and MIME file live in the shared catalogs, not in the files. The source files hold the English
text only; packaging (package.sh) runs this script, which adds
one localized line after each English one for every catalog that translates it (plain entries,
as the Quick Clip entry's, unless --context names one):

    l10n_entries.py desktop --i18n i18n SRC DEST
    l10n_entries.py mime --i18n i18n SRC DEST
    l10n_entries.py metainfo --i18n i18n SRC DEST
    l10n_entries.py policy --i18n i18n SRC DEST

desktop: `Name=`, `GenericName=`, `Comment=` and `Keywords=` get `Key[locale]=` lines.
mime: each `<comment>` without `xml:lang` gets `<comment xml:lang="locale">` lines.
metainfo: `<summary>`, each `<p>` of the `<description>` and the `<keywords>` list get the same
elements with `xml:lang` (CFA4-FFMPEG-9.1-001 R15, P7).
policy: `<description>` and `<message>` get `xml:lang` elements.
A text no catalog translates stays English only, except with --strict (and always for metainfo and
policy), where it is an error; the product names ("CFA4", "(development)") need no translation.
A keyword list is one catalog entry (`a;b;c;`); its translation must end in `;` and have no empty element.
Standard library only (any python3).
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path
from xml.sax.saxutils import escape

# catalog code -> freedesktop locale (lang_COUNTRY@MODIFIER), as in the Quick Clip entry
LOCALE = {
    "pt-br": "pt_BR",
    "zh-cn": "zh_CN",
    "zh-hant": "zh_TW",
    "sr-latn": "sr@latin",
    "en-gb": "en_GB",
    "en-au": "en_AU",
}
# further locales that read the same catalog (a freedesktop locale falls back to its language only)
ALIASES = {"zh-cn": ("zh_SG",), "zh-hant": ("zh_HK", "zh_MO")}
DESKTOP_KEYS = ("Name", "GenericName", "Comment", "Keywords")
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
            found.extend((alias, entries) for alias in ALIASES.get(path.stem, ()))
    return sorted(found, key=lambda item: item[0])


def _one_line(text: str) -> str:
    return text.replace("\n", " ").replace("\t", " ").strip()


NAMES_ONLY = re.compile(r"^(?:CFA4|\(development\)|\s)*$")


def _check(text: str, tables: list[tuple[str, dict[str, str]]], strict: bool) -> None:
    """In strict mode a text some catalog does not translate is an error (names need none)."""
    if strict and not NAMES_ONLY.match(text) and not any(text in entries for _, entries in tables):
        raise ValueError(f"no catalog translates {text!r}")


def _keywords(source: str, translated: str) -> str:
    """A translated keyword list: one line, ending in `;`, no empty element."""
    text = _one_line(translated)
    if not text.endswith(";"):
        text += ";"
    if any(not part.strip() for part in text[:-1].split(";")):
        raise ValueError(f"an empty keyword in the translation of {source!r}: {translated!r}")
    return text


def localize_desktop(source: str, tables: list[tuple[str, dict[str, str]]], strict: bool = False) -> str:
    out: list[str] = []
    for line in source.splitlines():
        key, sep, value = line.partition("=")
        if sep and "[" in key and key.split("[", 1)[0] in DESKTOP_KEYS:
            continue  # a stale inline translation: the catalogs are the only source
        out.append(line)
        if sep and key in DESKTOP_KEYS:
            _check(value, tables, strict)
            for locale, entries in tables:
                translated = entries.get(value)
                if translated:
                    text = _keywords(value, translated) if key == "Keywords" else _one_line(translated)
                    out.append(f"{key}[{locale}]={text}")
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


def _xml_text(text: str) -> str:
    return text.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")


LANG = re.compile(r"""\sxml:lang=""")
SIMPLE = re.compile(r"^(\s*)<(%s)>(.*)</\2>\s*$")


def _localized_lines(indent: str, tag: str, english: str, tables: list[tuple[str, dict[str, str]]]) -> list[str]:
    _check(english, tables, True)
    return [
        f'{indent}<{tag} xml:lang="{locale}">{escape(_one_line(entries[english]))}</{tag}>'
        for locale, entries in tables
        if entries.get(english)
    ]


def localize_policy(source: str, tables: list[tuple[str, dict[str, str]]]) -> str:
    simple = re.compile(SIMPLE.pattern % "description|message")
    out: list[str] = []
    for line in source.splitlines():
        if LANG.search(line):
            continue  # a stale inline translation: the catalogs are the only source
        out.append(line)
        match = simple.match(line)
        if match:
            indent, tag, text = match.groups()
            out.extend(_localized_lines(indent, tag, _xml_text(text), tables))
    return "\n".join(out) + "\n"


def localize_metainfo(source: str, tables: list[tuple[str, dict[str, str]]]) -> str:
    summary = re.compile(SIMPLE.pattern % "summary")
    keyword = re.compile(SIMPLE.pattern % "keyword")
    out: list[str] = []
    paragraph: list[str] | None = None
    keywords: list[str] = []
    in_keywords = False
    indent_keyword = ""
    for line in source.splitlines():
        if LANG.search(line):
            continue  # a stale inline translation
        stripped = line.strip()
        if stripped == "</keywords>":
            english = ";".join(keywords) + ";"
            _check(english, tables, True)
            for locale, entries in tables:
                translated = entries.get(english)
                if translated:
                    for word in _keywords(english, translated)[:-1].split(";"):
                        out.append(f'{indent_keyword}<keyword xml:lang="{locale}">{escape(word.strip())}</keyword>')
            in_keywords = False
        if in_keywords:
            match = keyword.match(line)
            if match:
                indent_keyword = match.group(1)
                keywords.append(_xml_text(match.group(3)))
        if stripped == "<keywords>":
            in_keywords, keywords = True, []
        if stripped == "<p>" and paragraph is None:
            paragraph = []
            out.append(line)
            continue
        if paragraph is not None:
            out.append(line)
            if stripped == "</p>":
                english = " ".join(paragraph)
                indent = line[: len(line) - len(line.lstrip())]
                _check(english, tables, True)
                for locale, entries in tables:
                    translated = entries.get(english)
                    if translated:
                        out.append(f'{indent}<p xml:lang="{locale}">')
                        out.append(f"{indent}  {escape(_one_line(translated))}")
                        out.append(f"{indent}</p>")
                paragraph = None
            else:
                paragraph.append(_xml_text(stripped))
            continue
        out.append(line)
        match = summary.match(line)
        if match:
            indent, tag, text = match.groups()
            out.extend(_localized_lines(indent, tag, _xml_text(text), tables))
    return "\n".join(out) + "\n"


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0] if __doc__ else None)
    parser.add_argument("kind", choices=("desktop", "mime", "metainfo", "policy"))
    parser.add_argument("--strict", action="store_true", help="desktop: a text no catalog translates is an error")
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
    try:
        if args.kind == "desktop":
            result = localize_desktop(text, tables, args.strict)
        elif args.kind == "mime":
            result = localize_mime(text, tables)
        elif args.kind == "metainfo":
            result = localize_metainfo(text, tables)
        else:
            result = localize_policy(text, tables)
    except ValueError as error:
        print(f"l10n_entries: {error}", file=sys.stderr)
        return 1
    args.dest.parent.mkdir(parents=True, exist_ok=True)
    args.dest.write_text(result, encoding="utf-8")
    args.dest.chmod(0o644)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
