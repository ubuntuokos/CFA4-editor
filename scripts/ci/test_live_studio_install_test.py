# SPDX-License-Identifier: GPL-3.0-or-later
"""Static checks of the live-studio install test and its wiring (CFA4-LIVE-STUDIO-001 S0p); the test itself needs docker."""

from __future__ import annotations

import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts/ci/live-studio-install-test.sh"
WORKFLOW = ROOT / ".github/workflows/cfa4-live-studio.yml"


class InstallTestWiring(unittest.TestCase):
    def test_the_script_is_valid_bash_and_executable(self) -> None:
        subprocess.run(["bash", "-n", str(SCRIPT)], check=True)
        self.assertTrue(SCRIPT.stat().st_mode & 0o111)

    def test_it_runs_in_a_clean_ubuntu_2604_container_and_checks_the_host(self) -> None:
        text = SCRIPT.read_text(encoding="utf-8")
        self.assertIn("ubuntu:26.04", text)
        self.assertIn('"backend":"libobs"', text)
        self.assertIn("JPEG XS", text)
        self.assertIn("DEPENDS.txt", text)

    def test_the_ring_the_host_is_given_exists_or_is_created(self) -> None:
        # the host only opens an existing ring (RingWriter::open); a missing one was the 12-23 failure of this test
        text = SCRIPT.read_text(encoding="utf-8")
        line = next(ln for ln in text.splitlines() if "--frames" in ln and "xvfb-run" in ln)
        self.assertIn("--test-create-ring", line)
        host = (ROOT / "apps/cfa4-studio-host/src/main.rs").read_text(encoding="utf-8")
        self.assertIn('"--test-create-ring"', host)

    def test_it_refuses_without_a_tarball(self) -> None:
        done = subprocess.run(["bash", str(SCRIPT)], capture_output=True, text=True, check=False)
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("usage", done.stderr)

    def test_the_inside_part_refuses_a_host_that_is_not_ubuntu_2604(self) -> None:
        os_release = Path("/etc/os-release").read_text(encoding="utf-8") if Path("/etc/os-release").exists() else ""
        if 'VERSION_ID="26.04"' in os_release:
            self.skipTest("this is an Ubuntu 26.04 host; the test would install packages")
        done = subprocess.run(["bash", str(SCRIPT), "--inside", "/nonexistent.tar.gz"], capture_output=True, text=True, check=False)
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("clean Ubuntu 26.04", done.stderr)

    def test_the_workflow_packages_and_installs_after_the_host_tests(self) -> None:
        text = WORKFLOW.read_text(encoding="utf-8")
        self.assertLess(text.index("cargo test --locked -p cfa4-obs"), text.index("package.sh --formats"))
        self.assertLess(text.index("package.sh --formats"), text.index("live-studio-install-test.sh"))
        self.assertIn('--formats "tar live-studio"', text)
        # no new permission, secret or external action: manual full validation only (coordination §2.9)
        self.assertEqual(text.count("permissions:"), 1)
        self.assertNotIn("secrets.", text)


if __name__ == "__main__":
    unittest.main()
