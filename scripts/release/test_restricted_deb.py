#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""VVC-TEST-019 (CFA4-VVC-PLAN-001 v1.3, VVC-07e): the real cfa4-restricted-extras .deb, built by the
pinned nfpm from the real nfpm-restricted.yaml out of a synthetic staged tree (stand-in libraries;
the real FFmpeg, VVenC and VVdeC builds are not needed), installed into an isolated dpkg root,
then removed. Installing brings /opt/cfa4/vvc and the -restricted FFmpeg; removing takes both away
completely and leaves the base package's files and the user's data alone.

Needs the pinned nfpm (scripts/release/install-nfpm.sh; NFPM names it) and dpkg; skipped without them.
"""

from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PACKAGE = ROOT / "packaging" / "linux" / "nfpm-package.sh"
VERSION = "0.1.0"
DEB_VERSION = f"{VERSION}-1"


def ffmpeg_version() -> str:
    for line in (ROOT / "packaging" / "ffmpeg-version.env").read_text(encoding="utf-8").splitlines():
        name, sep, value = line.partition("=")
        if sep and name.strip() == "CFA4_FFMPEG_VERSION":
            return value.strip()
    raise KeyError("CFA4_FFMPEG_VERSION")


FFMPEG = ffmpeg_version()
RESTRICTED_DIR = f"opt/cfa4/ffmpeg-{FFMPEG}-restricted"


def nfpm_available() -> bool:
    if not (shutil.which("dpkg") and shutil.which("dpkg-deb")):
        return False
    check = subprocess.run(["bash", str(ROOT / "packaging/linux/check-nfpm.sh")], capture_output=True, text=True, check=False)
    return check.returncode == 0


def put(path: Path, text: str = "stand-in\n") -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


@unittest.skipUnless(nfpm_available(), "needs the pinned nfpm (NFPM / scripts/release/install-nfpm.sh) and dpkg")
class RestrictedDebTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.temp = tempfile.TemporaryDirectory(prefix="cfa4-restricted-deb-")
        work = Path(cls.temp.name)
        stage = work / "stage"
        lib = stage / RESTRICTED_DIR / "lib"
        put(lib / "libavcodec.so.62")
        put(lib / "libvvenc.so.1.14")
        put(stage / RESTRICTED_DIR / "share/doc/vvenc/LICENSE.txt")
        put(stage / RESTRICTED_DIR / "share/doc/vvenc/SOURCE-COMMIT", "0" * 40 + "\n")
        put(stage / "opt/cfa4/vvc/bin/cfa4-vvc-decode")
        put(stage / "opt/cfa4/vvc/lib/libvvdec.so.3.2")
        vdoc = stage / "usr/share/doc/cfa4-restricted-extras/vvdec"
        put(vdoc / "LICENSE.txt")
        put(vdoc / "SOURCE-COMMIT", "1" * 40 + "\n")
        put(stage / "usr/share/doc/cfa4-restricted-extras/cfa4-restricted-extras.cdx.json", "{}\n")
        depends = work / "depends.txt"
        depends.write_text("libzstd1\n", encoding="utf-8")
        cls.deb = work / "cfa4-restricted-extras.deb"
        env = dict(os.environ, VERSION=VERSION, CFA4_MAINTAINER="CFA4 contributors")
        done = subprocess.run(
            ["bash", str(PACKAGE), str(ROOT / "packaging/linux/nfpm-restricted.yaml"), str(depends), str(cls.deb),
             f"RESTRICTED={stage}", f"CFA4_DEB_VERSION={DEB_VERSION}"],
            capture_output=True, text=True, env=env, check=False,
        )
        if done.returncode != 0:
            raise RuntimeError(done.stderr)

    @classmethod
    def tearDownClass(cls) -> None:
        cls.temp.cleanup()

    def field(self, name: str) -> str:
        return subprocess.run(["dpkg-deb", "-f", str(self.deb), name], capture_output=True, text=True, check=True).stdout.strip()

    def test_package_depends_on_exactly_this_cfa4_and_names_the_vvc_decoder(self) -> None:
        self.assertIn(f"cfa4 (= {DEB_VERSION})", self.field("Depends"))
        self.assertEqual(self.field("Package"), "cfa4-restricted-extras")
        self.assertIn("VVdeC", self.field("Description"))

    def test_contents_hold_the_vvc_parts_only_in_the_extras_package(self) -> None:
        listing = subprocess.run(["dpkg-deb", "-c", str(self.deb)], capture_output=True, text=True, check=True).stdout
        for part in ("opt/cfa4/vvc/bin/cfa4-vvc-decode", f"{RESTRICTED_DIR}/lib/libvvenc.so.1.14",
                     f"{RESTRICTED_DIR}/share/doc/vvenc/LICENSE.txt", "cfa4-restricted-extras/vvdec/LICENSE.txt",
                     "cfa4-restricted-extras.cdx.json"):
            self.assertIn(part, listing)

    def test_install_then_remove_leaves_the_base_package_and_user_data(self) -> None:
        root = Path(self.temp.name) / "root"
        admin = root / "var/lib/dpkg"
        for name in ("info", "updates"):
            (admin / name).mkdir(parents=True)
        for name in ("status", "available"):
            (admin / name).write_text("", encoding="utf-8")
        base = root / f"opt/cfa4/ffmpeg-{FFMPEG}/lib/libavcodec.so.62"
        data = root / "home/user/.config/cfa4/project.fcproj"
        put(base, "base\n")
        put(data, "my project\n")
        common = ["dpkg", f"--admindir={admin}", f"--instdir={root}", "--force-not-root", "--force-depends", "--force-architecture"]
        install = subprocess.run([*common, "-i", str(self.deb)], capture_output=True, text=True, check=False)
        self.assertEqual(install.returncode, 0, install.stderr)
        self.assertTrue((root / "opt/cfa4/vvc/bin/cfa4-vvc-decode").is_file())
        self.assertTrue((root / RESTRICTED_DIR / "lib/libvvenc.so.1.14").is_file())
        remove = subprocess.run([*common, "-r", "cfa4-restricted-extras"], capture_output=True, text=True, check=False)
        self.assertEqual(remove.returncode, 0, remove.stderr)
        self.assertFalse((root / "opt/cfa4/vvc").exists(), "the VVC helper and its library are gone")
        self.assertFalse((root / RESTRICTED_DIR).exists(), "the -restricted FFmpeg (and libvvenc) are gone")
        self.assertFalse((root / "usr/share/doc/cfa4-restricted-extras").exists())
        self.assertEqual(base.read_text(encoding="utf-8"), "base\n", "the base package's FFmpeg is unchanged")
        self.assertEqual(data.read_text(encoding="utf-8"), "my project\n", "user data stays")


if __name__ == "__main__":
    unittest.main()
