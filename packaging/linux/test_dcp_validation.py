#!/usr/bin/env python3
"""The Linux packages and DCP validation (plan DCP-18, docs/plans/DCP-VALIDATION-2026-10-27.md §7.3).

Static checks of the packaging sources: every package method ships the engine that serves the
`dcp.*` commands, none bundles Ruby or the optional dcp_inspect reference engine, none installs
gems globally, and the Flatpak sandbox can reach the folders a DCP is exported to or validated in.

Installed-tree mode (plan DCP-30, docs/development/dcp-validation.md "Installed-tree test"): with
`CFA4_INSTALLED_ROOT=/path/to/tree` (the root of an installed or unpacked package) the second test
class runs the installed `cfa4-cli` and, where PySide6 is importable, the installed Qt window. Without
it that class is skipped, and the skip says so on stderr.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
APP_ID = "io.github.ubuntuokos.cfa4"
SOURCES = ("package.sh", "nfpm.yaml", "install.sh", "AppRun", "postinst.sh")


def sources():
    for name in SOURCES:
        yield name, (HERE / name).read_text()
    for path in sorted((HERE / "flatpak").glob("*.yml")):
        yield f"flatpak/{path.name}", path.read_text()


class DcpValidationPackagingTests(unittest.TestCase):
    def test_engine_with_dcp_commands_is_in_every_package(self):
        self.assertIn('install -Dm755 "$BIN/cfa4-cli" "$STAGE/usr/bin/cfa4-cli"', (HERE / "package.sh").read_text())
        self.assertIn("dst: /usr/bin/cfa4-cli", (HERE / "nfpm.yaml").read_text())
        # the AppImage is assembled from the same stage as the .deb (package.sh)
        self.assertIn("-p cfa4-cli", (HERE / "flatpak" / f"{APP_ID}.yml").read_text())
        bundle = (HERE / "flatpak" / f"{APP_ID}.bundle.yml").read_text()
        self.assertIn("install -Dm755 bin/cfa4-cli /app/bin/cfa4-cli", bundle)

    def test_no_package_bundles_ruby_or_the_reference_engine(self):
        for name, text in sources():
            self.assertNotRegex(text, r"(?i)\bruby\b|\bgem install\b|nokogiri|dcp_inspect|dcp-inspect", name)

    def test_no_package_writes_global_gems(self):
        for name, text in sources():
            self.assertNotRegex(text, r"(?i)\bgem\s+(install|update)\b|GEM_HOME|GEM_PATH", name)

    def test_flatpak_reaches_dcp_folders(self):
        manifest = (HERE / "flatpak" / f"{APP_ID}.yml").read_text()
        grants = set(re.findall(r"(?m)^\s*- --filesystem=(\S+)", manifest))
        # exports and imported packages live in the home directory or on external drives
        self.assertTrue({"home", "/media", "/run/media", "/mnt"} <= grants, grants)
        args = re.findall(r"(?m)^\s*- (--\S+)", manifest.split("finish-args:", 1)[1].split("build-options:", 1)[0])
        # Network is granted for the opt-in sandboxed cfa4-fetch downloader (owner decision 2026-12-21).
        self.assertIn("--share=network", args)
        self.assertFalse([a for a in args if re.fullmatch(r"--filesystem=(host|host-os|host-etc)(:\w+)?", a)], args)


INSTALLED_ROOT = os.environ.get("CFA4_INSTALLED_ROOT")
ENGINE_DIRS = ("usr/bin", "bin", "app/bin")
# what must not be in an installed tree (decision D3): the reference engine and its Ruby runtime
FORBIDDEN_NAME = re.compile(r"(?i)^(dcp_inspect.*|dcp-inspect.*|ruby\d*(\.\d+)*|.*\.gem|asdcp-.*|libasdcp.*)$")
FORBIDDEN_TEXT = re.compile(r"(?i)\bruby\b|\bgem\b|nokogiri|dcp_inspect|dcp-inspect|asdcplib")
QT_CHILD = r"""
import sys
from pathlib import Path
try:
    from PySide6.QtWidgets import QApplication
except Exception as e:
    print("no PySide6:", e)
    sys.exit(77)
from cfa4_qt import i18n
from cfa4_qt.panels.dcp_validation import DcpValidationDialog

class Engine:
    running = True
    def execute(self, command, params=None, on_reply=None, on_error=None):
        return 0

app = QApplication([])
i18n.TR.set_language("hu")
catalog = (i18n.CATALOG_DIR / "hu.tsv").read_text(encoding="utf-8")
dialog = DcpValidationDialog(Engine())
print(dialog.windowTitle())
print(catalog.count("\tDCP Validation\t"))
"""


def report_of(output):
    return json.loads(output)["report"]


class InstalledDcpValidationTests(unittest.TestCase):
    """The installed package validates a DCP (plan DCP-30, L-18 DCP rows)."""

    @classmethod
    def setUpClass(cls):
        if not INSTALLED_ROOT:
            note = "CFA4_INSTALLED_ROOT is not set: the installed-tree mode of the DCP packaging test did NOT run"
            print(f"SKIPPED: {note}", file=sys.stderr)
            raise unittest.SkipTest(note)
        cls.root = Path(INSTALLED_ROOT)
        found = [cls.root / d / "cfa4-cli" for d in ENGINE_DIRS if (cls.root / d / "cfa4-cli").is_file()]
        if not found:
            raise AssertionError(f"no cfa4-cli under {cls.root} ({', '.join(ENGINE_DIRS)})")
        cls.engine = found[0]
        cls.work = Path(tempfile.mkdtemp(prefix="cfa4-dcp-installed-"))
        cls.addClassCleanup(shutil.rmtree, cls.work, True)
        # a clean environment: no reference engine, no Ruby, no developer's tools on the path
        cls.env = {"PATH": "/usr/bin:/bin", "HOME": str(cls.work / "home"), "LANG": "C.UTF-8"}
        (cls.work / "home").mkdir()
        cls.package = cls.work / "synthetic.dcp"
        done = cls.run_engine("--demo", "export", str(cls.package), "--format", "dcp", "--start", "0", "--end", "0.5")
        if done.returncode != 0 or not (cls.package / "ASSETMAP.xml").is_file():
            raise AssertionError(f"the installed engine did not export a DCP: {done.stdout[-400:]} {done.stderr[-400:]}")

    @classmethod
    def run_engine(cls, *args):
        return subprocess.run([str(cls.engine), *args], capture_output=True, text=True, env=cls.env, timeout=300, check=False)

    def validate(self, root, profile="full-integrity"):
        done = self.run_engine("exec", "dcp.validate", f"root={root}", f"profile={profile}", "wait=true")
        self.assertEqual(done.returncode, 0, done.stderr[-400:])
        return report_of(done.stdout)

    def test_the_installed_engine_validates_a_synthetic_package(self):
        report = self.validate(self.package)
        self.assertEqual(report["schema"], "cfa4-dcp-report/1")
        self.assertNotEqual(report["verdict"], "FAIL", report["counts"])
        self.assertEqual(report["counts"]["fail"], 0)
        self.assertEqual(report["profile"]["id"], "full-integrity")

    def test_the_native_result_stands_without_a_reference_engine(self):
        # no dcp_inspect, no Ruby on this clean path: the native backend alone gives a complete report
        report = self.validate(self.package)
        self.assertEqual(report["backend"]["id"], "native")
        self.assertEqual(report["counts"]["unchecked"], 0)
        self.assertEqual(report["counts"]["interrupted"], 0)

    def test_a_damaged_package_is_a_failure_never_a_success(self):
        broken = self.work / "broken.dcp"
        shutil.copytree(self.package, broken)
        track = sorted(broken.glob("pcm_*.mxf"))[0]
        data = bytearray(track.read_bytes())
        data[len(data) // 2] ^= 0xFF
        track.write_bytes(bytes(data))
        report = self.validate(broken)
        self.assertEqual(report["verdict"], "FAIL")
        self.assertTrue([f for f in report["findings"] if f["status"] == "FAIL" and f["rule"] == "DCP.PKL.004"], report["counts"])
        # the original is untouched and still passes
        self.assertNotEqual(self.validate(self.package)["verdict"], "FAIL")

    def test_the_built_in_profiles_are_in_the_binary(self):
        done = self.run_engine("exec", "dcp.validate.profiles")
        self.assertEqual(done.returncode, 0, done.stderr[-400:])
        ids = {p["id"] for p in json.loads(done.stdout)["profiles"]}
        self.assertTrue(
            {"quick-scan", "full-integrity", "smpte-cinema", "interop-cinema", "subtitle-accessibility", "audio-quality", "security", "delivery-preflight", "rdd52-bv21"} <= ids,
            ids,
        )

    def test_the_tree_has_no_reference_engine_ruby_or_gems(self):
        names = []
        for here, dirs, files in os.walk(self.root):
            names += [str(Path(here, n).relative_to(self.root)) for n in (*dirs, *files) if FORBIDDEN_NAME.match(n)]
        self.assertEqual(names, [])

    def test_sbom_and_attribution_files_name_no_ruby_or_gem(self):
        files = [p for p in self.root.rglob("*") if p.is_file() and (p.name.endswith(".cdx.json") or p.name in ("copyright", "ATTRIBUTION.md") or p.name.endswith(".attribution"))]
        if not files:
            self.skipTest("the tree has no SBOM, copyright or attribution file to scan (the packaging project's gate builds them)")
        bad = [str(p.relative_to(self.root)) for p in files if FORBIDDEN_TEXT.search(p.read_text(errors="replace"))]
        self.assertEqual(bad, [])

    def test_the_installed_qt_window_opens_in_hungarian(self):
        python_dir = self.root / "usr/lib/cfa4/python"
        if not (python_dir / "cfa4_qt").is_dir():
            self.skipTest(f"no {python_dir}/cfa4_qt in the tree (a package without the Qt GUI)")
        paths = [str(python_dir)] + [str(p) for p in (self.root / "usr/lib/cfa4/pyside6",) if p.is_dir()]
        env = {**self.env, "PYTHONPATH": os.pathsep.join(paths), "QT_QPA_PLATFORM": "offscreen"}
        python = os.environ.get("CFA4_INSTALLED_PYTHON", sys.executable)
        done = subprocess.run([python, "-P", "-c", QT_CHILD], capture_output=True, text=True, env=env, timeout=120, check=False)
        if done.returncode == 77:
            self.skipTest(f"PySide6 is not importable from the tree or the host: {done.stdout.strip()}")
        self.assertEqual(done.returncode, 0, done.stderr[-600:])
        title, entries = done.stdout.strip().splitlines()[-2:]
        self.assertEqual(entries, "1", "the packaged hu catalogue must translate the window title once")
        self.assertNotEqual(title, "DCP Validation")


if __name__ == "__main__":
    unittest.main()
