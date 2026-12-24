"""Unit tests of check_design_tokens.py (CFA4-DESIGN-SYSTEM-001, DS4). No Qt, no network."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_design_tokens as g  # noqa: E402


def kinds(src: str) -> list[str]:
    return [what for _line, what in g.findings_in(src)]


class Findings(unittest.TestCase):
    def test_flags_literal_colours(self) -> None:
        for src in (
            'x.setStyleSheet("color: #d04040")',
            'c = "#4aa3ff"',
            'x.setStyleSheet("background: #111;")',
            'x.setStyleSheet("color: rgba(0, 0, 0, 180)")',
            "c = QColor(255, 220, 0, 90)",
            'c = QColor("white")',
            "p.fillRect(r, Qt.GlobalColor.red)",
            "c = Qt.white",
            'x.setStyleSheet("color: white")',
            'x.setStyleSheet(f"color: #aabbcc; margin: {m}px")',
        ):
            self.assertTrue(kinds(src), src)

    def test_leaves_tokens_comments_docstrings_and_issue_numbers(self) -> None:
        for src in (
            'x.setStyleSheet(f"color: {CP.ERROR_SALMON}")',
            "c = QColor(CP.WHITE)",
            "c = QColor(*CP.SHADE)",
            "pm.fill(Qt.GlobalColor.transparent)",
            "# the colour #579f51 in a comment\nx = 1",
            'def f():\n    """green gradient (#579f51 → #70dc5d)"""\n    return 1',
            'm = "see (#1029) and #323 here"',
            "c = QColor(r, g, b)",
        ):
            self.assertEqual(kinds(src), [], src)

    def test_the_package_is_clean_or_listed(self) -> None:
        found = g.scan()
        self.assertEqual({p: h for p, h in found.items() if p not in g.allowed()}, {})
        self.assertEqual(sorted(g.allowed() - set(found)), [], "the allowlist only shrinks")


if __name__ == "__main__":
    unittest.main()
