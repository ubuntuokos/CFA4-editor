"""DCP-34: scripts/dev/dcp-parity-run.sh (plan CFA4-DCP-VALIDATION-001, chapter 21).

Runs in any environment: `--check` must work off Ubuntu 26.04 too, and the protocol assembly is
tested on a fake report.md. The real engine run itself (`--run`) is the reference machine's job.
"""

import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts/dev/dcp-parity-run.sh"


def run(*args, env=None):
    e = dict(os.environ)
    e.update(env or {})
    return subprocess.run(["bash", str(SCRIPT), *args], capture_output=True, text=True, env=e, check=False)


class ParityRunTests(unittest.TestCase):
    def test_check_reports_and_exits_zero(self):
        r = run("--check")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertRegex(r.stdout, r"(?m)^(READY|NOT READY)$")
        self.assertIn("OS:", r.stdout)

    def test_unknown_mode_is_refused(self):
        self.assertEqual(run("--nope").returncode, 2)

    def test_protocol_from_fake_report(self):
        with tempfile.TemporaryDirectory() as d:
            report = Path(d) / "report.md"
            report.write_text("# DCP parity\n| Case | Native |\n", encoding="utf-8")
            log = Path(d) / "run.log"
            log.write_text("raw log\n", encoding="utf-8")
            r = run("--protocol", str(report), str(log), env={"CFA4_PARITY_OUT": d})
            self.assertEqual(r.returncode, 0, r.stderr)
            proto = Path(r.stdout.strip())
            self.assertTrue(proto.is_file())
            text = proto.read_text(encoding="utf-8")
            for needle in (
                "Időpont",
                "OS:",
                "CFA4 commit:",
                "dcp_inspect commit: 99d0fd86",
                "asdcp-info:",
                "# DCP parity",
            ):
                self.assertIn(needle, text)
            import hashlib

            self.assertIn(hashlib.sha256(report.read_bytes()).hexdigest(), text)
            self.assertIn(hashlib.sha256(log.read_bytes()).hexdigest(), text)
            self.assertRegex(text, r"CFA4 commit: [0-9a-f]{40}|CFA4 commit: unknown")

    def test_protocol_without_report_fails(self):
        self.assertEqual(run("--protocol", "/nonexistent/report.md").returncode, 2)

    def test_pinned_commit_matches_setup_script(self):
        setup = (ROOT / "scripts/dev/setup-dcp-inspect.sh").read_text(encoding="utf-8")
        commit = re.search(r'^COMMIT="([0-9a-f]{40})"', setup, re.M).group(1)
        with tempfile.TemporaryDirectory() as d:
            report = Path(d) / "report.md"
            report.write_text("x\n", encoding="utf-8")
            r = run("--protocol", str(report), env={"CFA4_PARITY_OUT": d})
            self.assertIn(commit, Path(r.stdout.strip()).read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
