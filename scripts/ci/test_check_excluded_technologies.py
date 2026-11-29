# SPDX-License-Identifier: GPL-3.0-or-later
"""check_excluded_technologies.py on throw-away registers (CFA4-EXCLUSION-REGISTER-001, R2-R5)."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import check_excluded_technologies as check

HEAD = "| id | Technológia | Ok | Kapu | Hatókör | Forrás | Állapot |\n|---|---|---|---|---|---|---|\n"
GOOD = "| EX-001 | Valami | INTEG | igen | termék | `docs/a.md` | kizárva |\n"


class CheckExcludedTechnologiesTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        (self.root / "docs").mkdir()
        (self.root / "docs/a.md").write_text("x\n", encoding="utf-8")

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def errors(self, rows: str, head: str = HEAD) -> list[str]:
        (self.root / "docs/excluded-technologies.md").write_text("# R\n\n" + head + rows + "\nvége\n", encoding="utf-8")
        return check.check(self.root)

    def test_a_valid_register_passes(self) -> None:
        self.assertEqual(self.errors(GOOD), [])

    def test_a_lifted_entry_with_date_and_reference_passes(self) -> None:
        row = "| EX-002 | X | LIC | nem | termék | `docs/a.md` | feloldva (2026-11-22, AGENTS.md) |\n"
        self.assertEqual(self.errors(GOOD + row), [])

    def test_a_missing_register_fails(self) -> None:
        self.assertTrue(check.check(self.root))

    def test_a_missing_header_fails(self) -> None:
        self.assertIn("header not found", self.errors(GOOD, head="| a | b |\n|---|---|\n")[0])

    def test_r4_a_duplicate_id_fails(self) -> None:
        errors = self.errors(GOOD + GOOD)
        self.assertTrue(any("already used" in e for e in errors), errors)

    def test_r4_a_malformed_id_fails(self) -> None:
        errors = self.errors(GOOD.replace("EX-001", "EX-1"))
        self.assertTrue(any("not EX-NNN" in e for e in errors), errors)

    def test_r2_an_unknown_category_fails(self) -> None:
        errors = self.errors(GOOD.replace("INTEG", "KEDV"))
        self.assertTrue(any("unknown reason category" in e for e in errors), errors)

    def test_r2_a_missing_category_fails(self) -> None:
        errors = self.errors(GOOD.replace("| INTEG |", "|  |"))
        self.assertTrue(any("no reason category" in e for e in errors), errors)

    def test_r2_an_invalid_gate_value_fails(self) -> None:
        errors = self.errors(GOOD.replace("| igen |", "| talán |"))
        self.assertTrue(any("gate" in e for e in errors), errors)

    def test_r2_a_licence_reason_cannot_open_the_gate(self) -> None:
        errors = self.errors(GOOD.replace("INTEG", "INTEG, LIC"))
        self.assertTrue(any("keeps it out of the gate" in e for e in errors), errors)

    def test_r3_a_missing_source_file_fails(self) -> None:
        errors = self.errors(GOOD.replace("docs/a.md", "docs/nincs.md"))
        self.assertTrue(any("not a file" in e for e in errors), errors)

    def test_r3_a_source_outside_the_repository_fails(self) -> None:
        errors = self.errors(GOOD.replace("docs/a.md", "../a.md"))
        self.assertTrue(any("not a file" in e for e in errors), errors)

    def test_r3_a_row_without_a_source_fails(self) -> None:
        errors = self.errors(GOOD.replace("`docs/a.md`", "docs/a.md"))
        self.assertTrue(any("no source path" in e for e in errors), errors)

    def test_r5_a_lifted_entry_without_date_fails(self) -> None:
        errors = self.errors(GOOD.replace("kizárva", "feloldva"))
        self.assertTrue(any("state" in e for e in errors), errors)

    def test_a_row_with_too_few_cells_fails(self) -> None:
        errors = self.errors("| EX-001 | X | INTEG |\n")
        self.assertTrue(any("cells" in e for e in errors), errors)


if __name__ == "__main__":
    unittest.main()
