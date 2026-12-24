# SPDX-License-Identifier: GPL-3.0-or-later
"""l18_summary.py on a synthetic dist directory (CFA4-FEJLESZTESI-ELLENOR-001, ch. 5, point 23)."""

from __future__ import annotations

import hashlib
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import l18_summary as summary


def cell(text: str, label: str, column: int) -> str:
    for line in text.splitlines():
        if label in line:
            return [c.strip() for c in line.strip("|").split("|")][column]
    raise AssertionError(label)


class L18SummaryTests(unittest.TestCase):
    def dist(self, tmp: str, tamper: bool = False) -> Path:
        root = Path(tmp)
        data = b"x"
        (root / "cfa4-1.0.0-linux-x86_64.tar.gz").write_bytes(data)
        good = hashlib.sha256(data).hexdigest()
        line = ("0" * 64 if tamper else good) + "  cfa4-1.0.0-linux-x86_64.tar.gz\n"
        (root / "SHA256SUMS").write_text(line, encoding="utf-8")
        return root

    def test_a_matching_package_is_proven_and_the_rest_is_not(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            text = summary.table(self.dist(tmp), True, None)
        self.assertEqual(cell(text, "SHA-256 of the package", 2), "PROVEN")
        self.assertEqual(cell(text, "SHA-256 of the package", 1), "NOT PROVEN")
        self.assertEqual(cell(text, "Package built", 1), "NOT PROVEN")

    def test_a_wrong_checksum_is_not_proven(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            text = summary.table(self.dist(tmp, tamper=True), True, None)
        self.assertEqual(cell(text, "SHA-256 of the package", 2), "NOT PROVEN")

    def test_a_failed_audit_proves_nothing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            text = summary.table(self.dist(tmp), False, None)
        self.assertEqual(cell(text, "Audit passed", 2), "NOT PROVEN")

    def test_an_installed_package_check_is_never_claimed(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            text = summary.table(self.dist(tmp), True, None)
        for label in ("Language switch", "--smoke --screenshot", "No model"):
            self.assertEqual(cell(text, label, 2), "NOT PROVEN")


if __name__ == "__main__":
    unittest.main()
