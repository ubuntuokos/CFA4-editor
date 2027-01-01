# SPDX-License-Identifier: GPL-3.0-or-later
"""i18n_check.py on throw-away git trees (CFA4-FEJLESZTESI-ELLENOR-001, ch. 5, point 16)."""

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("i18n_check.py")
HEADER = "# clean-room\n"


def run(files: dict[str, str]) -> tuple[int, str]:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        subprocess.run(["git", "-C", tmp, "init", "-q"], check=True)
        for rel, text in files.items():
            path = root / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        subprocess.run(["git", "-C", tmp, "add", "-A"], check=True)
        done = subprocess.run([sys.executable, "-I", str(SCRIPT), tmp], capture_output=True, text=True, check=False)
        return done.returncode, done.stdout


class I18nCheckTests(unittest.TestCase):
    def test_a_clean_tree_passes(self) -> None:
        rc, _ = run({"i18n/hu.tsv": HEADER + "\tSave {name}\tMentés {name}\n", "i18n/es.tsv": HEADER})
        self.assertEqual(rc, 0)

    def test_a_dropped_placeholder_blocks(self) -> None:
        rc, out = run({"i18n/hu.tsv": HEADER + "\tSave {name}\tMentés\n"})
        self.assertEqual(rc, 1)
        self.assertIn("placeholders differ", out)

    def test_a_malformed_and_a_duplicate_line_block(self) -> None:
        rc, out = run({"i18n/hu.tsv": HEADER + "only\ttwo\n\ta\tb\n\ta\tc\n"})
        self.assertEqual(rc, 1)
        self.assertIn("2 columns", out)
        self.assertIn("duplicate", out)

    def test_a_translation_without_source_blocks(self) -> None:
        rc, out = run({"i18n/hu.tsv": HEADER + "\t\türes\n"})
        self.assertEqual(rc, 1)
        self.assertIn("without a source", out)

    def test_a_required_key_needs_hu_and_es(self) -> None:
        rc, out = run({"i18n/hu.tsv": HEADER + "tv.safe\tSafe\tBiztonságos\n", "i18n/es.tsv": HEADER})
        self.assertEqual(rc, 1)
        self.assertIn("no es translation", out)

    def test_a_translation_file_outside_i18n_blocks(self) -> None:
        rc, out = run({"i18n/hu.tsv": HEADER, "python/x.ts": "<TS/>"})
        self.assertEqual(rc, 1)
        self.assertIn("outside i18n/", out)

    def test_lupdate_in_a_script_blocks(self) -> None:
        rc, out = run({"i18n/hu.tsv": HEADER, "scripts/t.sh": "lupdate -ts x.ts\n"})
        self.assertEqual(rc, 1)
        self.assertIn("lupdate/lrelease", out)

    def test_a_missing_sidecar_only_asks_for_review(self) -> None:
        rc, out = run({"i18n/hu.tsv": HEADER})
        self.assertEqual(rc, 0)
        self.assertIn("FINDINGS", out)

    def test_a_machine_share_above_a_fifth_asks_for_review(self) -> None:
        rows = "".join(f"\tk{i}\tv{i}\n" for i in range(10))
        rc, out = run({"i18n/pl.tsv": HEADER + "# machine-translated-rows: 3\n" + rows})
        self.assertEqual(rc, 0)
        self.assertIn("30% machine-translated", out)

    def test_a_small_machine_share_with_a_deferred_row_is_quiet(self) -> None:
        rows = "".join(f"\tk{i}\tv{i}\n" for i in range(10))
        rc, out = run(
            {
                "i18n/pl.tsv": HEADER + "# machine-translated-rows: 2\n" + rows,
                "docs/development/deferred-physical-tests.md": "| i18n/pl.tsv review |\n",
            }
        )
        self.assertEqual(rc, 0)
        self.assertNotIn("machine-translated", out)
        self.assertNotIn("deferred-physical-tests", out)

    def test_a_machine_row_without_a_deferred_row_asks_for_review(self) -> None:
        rows = "".join(f"\tk{i}\tv{i}\n" for i in range(10))
        _, out = run({"i18n/pl.tsv": HEADER + "# machine-translated-rows: 2\n" + rows})
        self.assertIn("deferred-physical-tests.md", out)

    def test_machine_rows_in_hungarian_are_flagged(self) -> None:
        _, out = run({"i18n/hu.tsv": HEADER + "# machine-translated-rows: 1\n\ta\tb\n"})
        self.assertIn("hu and es are human-reviewed", out)


if __name__ == "__main__":
    unittest.main()
