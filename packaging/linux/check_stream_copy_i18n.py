#!/usr/bin/env python3
"""Every Stream Copy panel text is translated in each finished language of the package (SCE-001 P7c.3).

Run by package.sh against the staged Qt GUI (``PYTHONPATH`` points at the staged ``cfa4_qt``) and by
``python/tests/test_stream_copy_packaging_i18n.py`` against the checkout. The texts are the string
literals the panel passes to ``tr`` / ``N_`` / ``fmt``; the catalogs are the ones ``cfa4_qt.i18n``
loads, so a staged package that dropped a catalog or a line fails here. Partial languages
(``en-gb``, ``en-au``) fall back to English by design (R5.8, ``i18n/README``).
"""

from __future__ import annotations

import ast
import sys
from pathlib import Path

PARTIAL = {"en", "en-gb", "en-au"}


def panel_texts(source: Path) -> set[str]:
    tree = ast.parse(source.read_text(encoding="utf-8"), filename=str(source))
    out: set[str] = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Call) and node.args:
            fn = node.func
            name = fn.id if isinstance(fn, ast.Name) else (fn.attr if isinstance(fn, ast.Attribute) else None)
            arg = node.args[0]
            if name in ("tr", "fmt", "N_") and isinstance(arg, ast.Constant) and isinstance(arg.value, str):
                out.add(arg.value)
    return out


def missing_texts() -> dict[str, list[str]]:
    import cfa4_qt.i18n as i18n

    # the panel imports Qt; read it as source from the package that `i18n` came from
    source = Path(i18n.__file__).parent / "stream_copy_dialog.py"
    texts = panel_texts(source)
    out: dict[str, list[str]] = {}
    for code in i18n.LANGUAGES:
        if code in PARTIAL:
            continue
        tr = i18n.Translator(code)
        gone = sorted(t for t in texts if not tr.has(t))
        if gone:
            out[code] = gone
    if not texts:
        out["*"] = ["no panel text found"]
    return out


if __name__ == "__main__":
    bad = missing_texts()
    for code, gone in sorted(bad.items()):
        print(f"{code}: {len(gone)} untranslated, e.g. {gone[0]!r}", file=sys.stderr)
    sys.exit(1 if bad else 0)
