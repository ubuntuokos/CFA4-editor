# SPDX-License-Identifier: GPL-3.0-or-later
"""packaging_static.py on throw-away git trees (CFA4-FEJLESZTESI-ELLENOR-001, ch. 5, point 21)."""

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("packaging_static.py")
PKG = "packaging/linux/package.sh"
FP = "packaging/linux/flatpak/io.github.ubuntuokos.cfa4.yml"
GOOD = {
    PKG: 'cp "$ROOT"/i18n/*.tsv "$QT_PY/cfa4_qt/i18n/"\n',
    FP: "finish-args:\n  - --filesystem=home\n  - --filesystem=/mnt\n  - cp i18n/*.tsv /app/x\n",
}


def git(tmp: str, *args: str) -> None:
    subprocess.run(
        ["git", "-C", tmp, "-c", "user.name=t", "-c", "user.email=t@t", *args], check=True, capture_output=True
    )


def run(files: dict[str, str], extra: dict[str, str] | None = None) -> tuple[int, str]:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        git(tmp, "init", "-q", "-b", "main")
        for rel, text in files.items():
            (root / rel).parent.mkdir(parents=True, exist_ok=True)
            (root / rel).write_text(text, encoding="utf-8")
        git(tmp, "add", "-A")
        git(tmp, "commit", "-q", "-m", "base")
        args: list[str] = []
        if extra is not None:
            git(tmp, "checkout", "-q", "-b", "pr")
            for rel, text in extra.items():
                (root / rel).write_text(text, encoding="utf-8")
            git(tmp, "commit", "-q", "-am", "change")
            args = ["--base", "main"]
        done = subprocess.run(
            [sys.executable, "-I", str(SCRIPT), *args, tmp], capture_output=True, text=True, check=False
        )
        return done.returncode, done.stdout


class PackagingStaticTests(unittest.TestCase):
    def test_a_good_tree_passes_with_a_review_note(self) -> None:
        rc, out = run(GOOD)
        self.assertEqual(rc, 0)
        self.assertIn("FINDINGS", out)

    def test_a_package_without_the_catalogs_blocks(self) -> None:
        rc, out = run({**GOOD, PKG: "echo nothing\n"})
        self.assertEqual(rc, 1)
        self.assertIn("does not copy i18n/*.tsv", out)

    def test_a_wide_filesystem_grant_blocks(self) -> None:
        rc, out = run({**GOOD, FP: GOOD[FP] + "  - --filesystem=host\n"})
        self.assertEqual(rc, 1)
        self.assertIn("--filesystem=host", out)

    def test_a_new_aarch64_line_blocks(self) -> None:
        rc, out = run(GOOD, {PKG: GOOD[PKG] + "ARCH=aarch64\n"})
        self.assertEqual(rc, 1)
        self.assertIn("non-x86_64", out)

    def test_an_unchanged_history_does_not_block(self) -> None:
        rc, _ = run(
            {**GOOD, PKG: GOOD[PKG] + "# old aarch64 note\n"}, {PKG: GOOD[PKG] + "# old aarch64 note\n# more\n"}
        )
        self.assertEqual(rc, 0)


if __name__ == "__main__":
    unittest.main()
