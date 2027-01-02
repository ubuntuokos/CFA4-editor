"""KDN-64: fill missing interface translations from the Kdenlive ``.po`` files.

Only rows that are missing in ``i18n/<language>.tsv`` are added; an existing translation is never
replaced. A single-word source is never taken: without the Kdenlive context ("min" = minimum or minute,
"Archive" = verb or noun) its translation can mean something else in CFA4. A row is taken only when the English source text of the Kdenlive message equals a source
text the CFA4 catalogs already use, the translation is not a copy of the source, and the
``{placeholders}`` of source and translation agree. Fuzzy, plural and context messages are skipped.

Licence (checked 2027-01-01, ``po/**`` in the Kdenlive ``REUSE.toml``): GPL-3.0-only OR
LicenseRef-KDE-Accepted-GPL, so the rows stay under GPL-3.0 inside the GPL-3.0-or-later catalogs. The
translators named in each ``.po`` header are recorded in the catalog's ``.attribution`` sidecar.

Development tool, never part of the media path (R5.4a). Usage::

    .venv/bin/python -m cfa4_devtools.po2tsv --po-dir /path/to/kdenlive/po [--apply]
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
I18N = ROOT / "i18n"
PLACEHOLDER = re.compile(r"\{\w+\}")
# CFA4 language code -> Kdenlive po directory (the others share the code)
PO_DIR = {"pt-br": "pt_BR", "zh-cn": "zh_CN", "zh-hant": "zh_TW", "en-gb": "en_GB"}
HEADER = re.compile(r"^# SPDX-FileCopyrightText: (?:[\d\-, ]+ )?(.+)$", re.M)
MAX_FILE = 16 * 1024 * 1024


def _unquote(block: str) -> str:
    return "".join(re.findall(r'"((?:[^"\\]|\\.)*)"', block)).replace('\\"', '"').replace("\\\\", "\\")


def parse_po(text: str) -> dict[str, str]:
    """Usable messages of a ``.po`` file as ``{msgid: msgstr}`` (no fuzzy, plural or context)."""
    out: dict[str, str] = {}
    for block in text.split("\n\n"):
        if "#, fuzzy" in block or "msgctxt" in block or "msgid_plural" in block:
            continue
        msgid = re.search(r"^msgid ((?:\".*\"\n?)+)", block, re.M)
        msgstr = re.search(r"^msgstr ((?:\".*\"\n?)+)", block, re.M)
        if not msgid or not msgstr:
            continue
        key, value = _unquote(msgid.group(1)), _unquote(msgstr.group(1))
        if key and value and "\n" not in key and "\t" not in key and "\t" not in value:
            out[key] = value
    return out


def translators(text: str) -> list[str]:
    seen: list[str] = []
    for name in HEADER.findall(text.split("msgid", 1)[0]):
        name = re.sub(r"\s*<[^>]*>", "", name).strip()
        if name and name not in seen:
            seen.append(name)
    return seen


def read_catalog(path: Path) -> tuple[set[str], set[str]]:
    """(sources that have a row with an empty context, every source of the catalog)."""
    plain: set[str] = set()
    every: set[str] = set()
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("#") or not line.strip():
            continue
        parts = line.split("\t")
        if len(parts) >= 3:
            every.add(parts[1])
            if parts[0] == "":
                plain.add(parts[1])
    return plain, every


def plan(po_dir: Path, i18n: Path = I18N) -> dict[str, tuple[list[tuple[str, str]], list[str]]]:
    """Per language: the rows to add and the translators to credit."""
    sources: set[str] = set()
    for path in i18n.glob("*.tsv"):
        sources |= read_catalog(path)[1]
    result: dict[str, tuple[list[tuple[str, str]], list[str]]] = {}
    for path in sorted(i18n.glob("*.tsv")):
        code = path.stem
        po = po_dir / PO_DIR.get(code, code) / "kdenlive.po"
        if not po.is_file() or po.stat().st_size > MAX_FILE:
            continue
        text = po.read_text(encoding="utf-8")
        have, _ = read_catalog(path)
        rows: list[tuple[str, str]] = []
        for source, translation in parse_po(text).items():
            if source in have or source not in sources or translation == source:
                continue
            if len(source.split()) < 2:
                continue
            if sorted(PLACEHOLDER.findall(source)) != sorted(PLACEHOLDER.findall(translation)):
                continue
            rows.append((source, translation))
        if rows:
            result[code] = (sorted(rows), translators(text))
    return result


def apply(result: dict[str, tuple[list[tuple[str, str]], list[str]]], i18n: Path = I18N) -> None:
    for code, (rows, people) in result.items():
        path = i18n / f"{code}.tsv"
        body = path.read_text(encoding="utf-8")
        if not body.endswith("\n"):
            body += "\n"
        body += "# KDN-64: from the Kdenlive translations (GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL)\n"
        body += "".join(f"\t{source}\t{translation}\n" for source, translation in rows)
        path.write_text(body, encoding="utf-8")
        side = i18n / f"{code}.tsv.attribution"
        note = (
            f"\nsource-2:     {len(rows)} entries taken from the Kdenlive translations (KDE l10n, po/{PO_DIR.get(code, code)}/kdenlive.po)\n"
            f"license-2:    GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL (Kdenlive REUSE.toml, po/**)\n"
            f"authors-2:    {', '.join(people) if people else 'Kdenlive translators (see the po file)'}\n"
        )
        text = side.read_text(encoding="utf-8")
        if "source-2:" not in text:
            side.write_text(text.rstrip("\n") + note, encoding="utf-8")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    ap.add_argument("--po-dir", type=Path, required=True)
    ap.add_argument("--apply", action="store_true")
    args = ap.parse_args(argv)
    result = plan(args.po_dir)
    total = 0
    for code, (rows, _) in result.items():
        total += len(rows)
        print(f"{code}: +{len(rows)}")
    print(f"total +{total}")
    if args.apply:
        apply(result)
    return 0


if __name__ == "__main__":
    sys.exit(main())
