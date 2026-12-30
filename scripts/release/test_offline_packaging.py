"""Validate CFA4 offline packaging policy, never install dependencies."""
import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PREFLIGHT = ROOT / "scripts/release/check-cfa4-package-prereqs.sh"
BUILDER = ROOT / "scripts/release/build-cfa4-four-formats.sh"
HOSTED = ROOT / ".github/workflows/cfa4-four-formats-hosted.yml"
CANDIDATE = ROOT / ".github/workflows/cfa4-release-candidate.yml"
DCPOMATIC = ROOT / ".github/workflows/dcpomatic.yml"
DCPOMATIC_BUILD = ROOT / "scripts/dev/build-dcpomatic.sh"


class OfflinePackagingTests(unittest.TestCase):
    def test_scripts_have_valid_bash_syntax(self):
        for path in (PREFLIGHT, BUILDER):
            with self.subTest(path=path):
                subprocess.run(["bash", "-n", str(path)], check=True,
                               capture_output=True, text=True)

    def test_reject_unsupported_rpm_without_touching_host(self):
        result = subprocess.run(
            ["bash", str(PREFLIGHT), "--formats", "rpm"],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(result.returncode, 2)
        self.assertIn("unsupported CFA4 package format: rpm", result.stderr)

    def test_no_appimage_or_flatpak_tool_is_preflighted(self):
        content = PREFLIGHT.read_text()
        for fragment in ("APPIMAGETOOL", "appimagetool", "flatpak", "CFA4_PYSIDE6_WHEELS"):
            self.assertNotIn(fragment, content)
        for forbidden in ("apt-get", "curl ", "wget "):
            self.assertNotIn(forbidden, content)

    def test_preflight_occurs_before_builder(self):
        content = BUILDER.read_text()
        self.assertLess(content.index('check-cfa4-package-prereqs.sh'),
                        content.index('packaging/linux/package.sh'))


    def test_hosted_build_makes_dcpomatic_before_the_preflight(self):
        # the .deb carries DCP-o-matic (CFA4-DCPOMATIC-001 D9) and the preflight demands its build:
        # without this step every run stopped there (CFA4-DCPOMATIC-002 H2)
        hosted = HOSTED.read_text()
        build = "DCPOM_DIR=/opt/cfa4/dcpomatic-build DCPOM_RUNTIME_DIR=/usr/lib/cfa4/dcpomatic bash scripts/dev/build-dcpomatic.sh"
        self.assertIn("CFA4_DCPOMATIC_BUILD:-/opt/cfa4/dcpomatic-build", PREFLIGHT.read_text())
        self.assertLess(hosted.index("run: bash scripts/dev/fetch-ffmpeg.sh"), hosted.index(build))
        self.assertLess(hosted.index(build), hosted.index("run: bash scripts/release/check-cfa4-package-prereqs.sh"))
        # one build, one cache: dcpomatic.yml tests what the package carries
        self.assertIn(build, DCPOMATIC.read_text())
        keys = [{line.strip() for line in path.read_text().splitlines()
                 if "key: cfa4-dcpomatic-package-" in line} for path in (HOSTED, DCPOMATIC)]
        self.assertEqual(len(keys[0]), 2)
        self.assertEqual(*keys)

    def test_dcpomatic_ci_failure_is_visible(self):
        # CFA4-DCPOMATIC-002 E2: a failed build must not leave the job green
        jobs = DCPOMATIC.read_text().split("\njobs:", 1)[1]
        self.assertNotIn("continue-on-error", jobs)

    def test_dcpomatic_build_step_ends_before_the_job(self):
        # a job that times out is cancelled and its cache is not saved; a step that does is not
        for path, steps in ((HOSTED, ["package_build"]), (DCPOMATIC, ["dev_build", "package_build"])):
            text = path.read_text()
            job = int(re.search(r"^    timeout-minutes: (\d+)$", text, re.M).group(1))
            limits = []
            for step in steps:
                body = text.split(f"        id: {step}\n", 1)[1].split("      - name:", 1)[0]
                limits.append(int(re.search(r"^        timeout-minutes: (\d+)$", body, re.M).group(1)))
            self.assertLessEqual(sum(limits), job - 45, path.name)

    def test_dcpomatic_copies_get_their_name_last(self):
        # the cache keeps unfinished builds too: a half copy must not pass for a finished one
        script = DCPOMATIC_BUILD.read_text()
        for final in ("$P/bin/dcpomatic2_openssl", "$P/include/fast_float"):
            copies = [line for line in script.splitlines() if line.strip().startswith("cp ") and final in line]
            self.assertEqual(len(copies), 1, final)
            self.assertTrue(copies[0].endswith(f'"{final}.part"'), copies[0])
            self.assertIn(f'mv "{final}.part" "{final}"', script)

    def _fetch_with_failing_git(self, tmp, failures, tries):
        """Run the build script against a `git` whose first `failures` clones fail."""
        bin_dir = tmp / "bin"
        bin_dir.mkdir()
        log = tmp / "clones"
        git = bin_dir / "git"
        git.write_text(
            "#!/bin/bash\n"
            'for last; do :; done\n'
            'if [[ " $* " == *" clone "* ]]; then\n'
            f'  echo x >>"{log}"; mkdir -p "$last/.git"\n'
            f'  (( $(wc -l <"{log}") > {failures} )) || exit 128\n'
            "  exit 0\n"
            "fi\n"
            "exit 7\n")  # the checkout after the first good clone: stop there
        git.chmod(0o755)
        env = {**os.environ, "PATH": f"{bin_dir}:{os.environ['PATH']}", "DCPOM_DIR": str(tmp / "d"),
               "DCPOM_SKIP_APT": "1", "DCPOM_FETCH_TRIES": str(tries), "DCPOM_FETCH_WAIT": "0"}
        env.pop("DCPOM_RUNTIME_DIR", None)
        result = subprocess.run(["bash", str(DCPOMATIC_BUILD)], env=env, capture_output=True, text=True, check=False)
        return result, len(log.read_text().splitlines())

    def test_dcpomatic_clone_is_retried_and_bounded(self):
        with tempfile.TemporaryDirectory() as tmp:
            result, clones = self._fetch_with_failing_git(Path(tmp), failures=2, tries=3)
            self.assertEqual((result.returncode, clones), (7, 3), result.stderr)
            self.assertTrue((Path(tmp) / "d/asdcplib/.git").is_dir())
        with tempfile.TemporaryDirectory() as tmp:
            result, clones = self._fetch_with_failing_git(Path(tmp), failures=9, tries=3)
            self.assertEqual((result.returncode, clones), (1, 3))
            self.assertIn("could not be cloned in 3 tries", result.stderr)
            # an interrupted clone is never taken for a complete one
            self.assertFalse((Path(tmp) / "d/asdcplib").exists())


if __name__ == "__main__":
    unittest.main()
