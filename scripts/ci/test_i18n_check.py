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
        rc, _ = run(
            {
                "i18n/hu.tsv": HEADER + "\tSave {name}\tMentés {name}\n",
                "i18n/hu.tsv.attribution": "asset: hu.tsv\n",
                "i18n/es.tsv": HEADER,
                "i18n/es.tsv.attribution": "asset: es.tsv\n",
            }
        )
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

    def test_a_catalog_without_sidecar_or_attribution_row_blocks(self) -> None:
        rc, out = run({"i18n/hu.tsv": HEADER})
        self.assertEqual(rc, 1)
        self.assertIn("neither a .tsv.attribution sidecar nor an ATTRIBUTION.md row", out)

    def test_an_attribution_row_is_enough(self) -> None:
        rc, _ = run({"i18n/hu.tsv": HEADER, "ATTRIBUTION.md": "| `i18n/hu.tsv` | CFA4 | original | GPL |\n"})
        self.assertEqual(rc, 0)


if __name__ == "__main__":
    unittest.main()
