"""CFA4-DCPOMATIC-002 K4 (plan FINAL 1.2, ch. 9.5): every DCP-o-matic interface string is translated.

The literals of the DCP-o-matic Qt files and the labels of the three DCP-o-matic engine commands (shown
translated in the command list, FINAL-PLAN L-11) must be in all 32 full catalogs, with the same
placeholders (L-12); a translation may equal the English word. ``en-gb`` / ``en-au`` are spelling overlays and are not checked here. No Qt import.
"""

from __future__ import annotations

import re

from test_i18n_complete import FULL, QT, ROOT, key_problems, plain_catalog, qt_literals

QT_FILES = (
    "panels/dcpomatic_kdm.py",
    "panels/dcpomatic_publish.py",
    "panels/dcpomatic_rows.py",
    "panels/export_dcpomatic.py",
    "dcpomatic_menu.py",
)
ENGINE = ROOT / "crates" / "engine" / "src" / "dcpomatic.rs"
LABEL = re.compile(r'\blabel:\s*"((?:[^"\\]|\\.)*)"')


def dcpomatic_keys() -> list[str]:
    keys: set[str] = set()
    for name in QT_FILES:
        keys |= qt_literals((QT / name).read_text(encoding="utf-8"))
    return sorted(keys | set(LABEL.findall(ENGINE.read_text(encoding="utf-8"))))


def test_the_engine_command_labels_are_found() -> None:
    labels = set(LABEL.findall(ENGINE.read_text(encoding="utf-8")))
    assert {"DCP-o-matic Status", "Make DCP with DCP-o-matic…", "Make KDM with DCP-o-matic…"} <= labels


def test_every_dcpomatic_string_is_in_every_full_catalog() -> None:
    keys = dcpomatic_keys()
    assert len(keys) > 90, "the Qt files were not read"
    # a translation equal to the English word is fine here ("Trailer" in German, "2K"): only a missing
    # entry or a lost placeholder is a problem
    problems = [
        p
        for p in key_problems(keys, {code: plain_catalog(code) for code in FULL})
        if ": missing: " in p or ": placeholders differ: " in p
    ]
    assert not problems, "\n".join(problems)
