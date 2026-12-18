#!/usr/bin/env python3
"""stage-vvc.sh with a synthetic VVC decoder prefix (a small shared library and a helper built with cc).

Nothing is built from VVdeC: the library only carries the SONAME the helper needs, and the helper
is a program that links it with RUNPATH `$ORIGIN/../lib` like the real one.
"""

import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
STAGE = HERE / "stage-vvc.sh"


@unittest.skipUnless(shutil.which("cc") and shutil.which("readelf"), "needs cc and readelf")
class StageVvc(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)

    def fake_build(self, runpath: str = "$ORIGIN/../lib", licence: bool = True) -> Path:
        build = self.root / "build"
        (build / "bin").mkdir(parents=True)
        (build / "lib").mkdir()
        (self.root / "lib.c").write_text("int vvdec_fake(void) { return 1; }\n", encoding="utf-8")
        (self.root / "main.c").write_text("int vvdec_fake(void);\nint main(void) { return vvdec_fake() - 1; }\n", encoding="utf-8")
        real = build / "lib/libvvdec.so.3.2.1"
        subprocess.run(["cc", "-shared", "-fPIC", "-o", str(real), str(self.root / "lib.c"), "-Wl,-soname,libvvdec.so.3"], check=True)
        (build / "lib/libvvdec.so.3").symlink_to(real.name)
        (build / "lib/libvvdec.so").symlink_to("libvvdec.so.3")
        subprocess.run(
            ["cc", "-o", str(build / "bin/cfa4-vvc-decode"), str(self.root / "main.c"), f"-L{build / 'lib'}", "-lvvdec", f"-Wl,-rpath,{runpath}", "-Wl,--enable-new-dtags"],
            check=True,
        )
        if licence:
            (build / "work/src").mkdir(parents=True)
            (build / "work/src/LICENSE.txt").write_text("BSD-3-Clause-Clear fixture\n", encoding="utf-8")
        (build / "VVDEC_COMMIT").write_text("0123456789abcdef\n", encoding="utf-8")
        return build

    def stage(self, build: Path) -> subprocess.CompletedProcess[str]:
        return subprocess.run(["bash", str(STAGE), "--build", str(build), "--dest", str(self.root / "dest")], capture_output=True, text=True)

    def test_stages_a_helper_that_runs_from_its_new_place(self) -> None:
        done = self.stage(self.fake_build())
        self.assertEqual(done.returncode, 0, done.stderr)
        dest = self.root / "dest"
        helper = dest / "opt/cfa4/vvc/bin/cfa4-vvc-decode"
        self.assertTrue(helper.is_file())
        # the library is found through the relocated RUNPATH, not through the build tree
        ran = subprocess.run([str(helper)], capture_output=True, text=True, env={"PATH": "/usr/bin:/bin"})
        self.assertEqual(ran.returncode, 0, ran.stderr)
        lib = dest / "opt/cfa4/vvc/lib"
        self.assertTrue((lib / "libvvdec.so.3").is_symlink())
        self.assertTrue((lib / "libvvdec.so.3.2.1").is_file())
        self.assertFalse((lib / "libvvdec.so").exists(), "the development link stays out of the package")
        doc = dest / "usr/share/doc/cfa4-restricted-extras/vvdec"
        self.assertIn("BSD-3-Clause-Clear", (doc / "LICENSE.txt").read_text(encoding="utf-8"))

    def test_refuses_a_helper_with_another_runpath(self) -> None:
        done = self.stage(self.fake_build(runpath=str(self.root / "elsewhere")))
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("RUNPATH", done.stderr)

    def test_refuses_a_build_without_the_licence_or_the_helper(self) -> None:
        done = self.stage(self.fake_build(licence=False))
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("licence", done.stderr)
        empty = self.root / "empty"
        empty.mkdir()
        done = self.stage(empty)
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("no helper", done.stderr)


if __name__ == "__main__":
    unittest.main()
