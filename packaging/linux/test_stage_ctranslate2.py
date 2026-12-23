#!/usr/bin/env python3
"""stage-ctranslate2.sh with a synthetic library prefix (a small shared library built with cc).

Nothing is built from CTranslate2: the library only carries the SONAME, and the MKL refusal is checked
by giving it a NEEDED entry or a string that names Intel MKL.
"""

import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
STAGE = HERE / "stage-ctranslate2.sh"
PINS = HERE.parent / "ctranslate2-version.env"


@unittest.skipUnless(shutil.which("cc") and shutil.which("readelf"), "needs cc and readelf")
class StageCtranslate2(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)

    def fake_build(self, source: str = "int ct2_fake(void) { return 1; }\n", extra: list[str] | None = None, licence: bool = True) -> Path:
        build = self.root / "build"
        (build / "lib").mkdir(parents=True)
        (self.root / "lib.c").write_text(source, encoding="utf-8")
        real = build / "lib/libctranslate2.so.4.9.2"
        subprocess.run(["cc", "-shared", "-fPIC", "-o", str(real), str(self.root / "lib.c"), "-Wl,-soname,libctranslate2.so.4", *(extra or [])], check=True)
        (build / "lib/libctranslate2.so.4").symlink_to(real.name)
        (build / "lib/libctranslate2.so").symlink_to("libctranslate2.so.4")
        if licence:
            (build / "work/LICENSES").mkdir(parents=True)
            (build / "work/LICENSES/CTranslate2.LICENSE").write_text("MIT License\n", encoding="utf-8")
            (build / "work/LICENSES/ruy.LICENSE").write_text("Apache License\n", encoding="utf-8")
        return build

    def stage(self, build: Path) -> tuple[subprocess.CompletedProcess[str], Path]:
        dest = self.root / "pkg"
        done = subprocess.run(["bash", str(STAGE), "--build", str(build), "--dest", str(dest)], capture_output=True, text=True, check=False)
        return done, dest

    def test_stages_library_licences_and_pins(self) -> None:
        done, dest = self.stage(self.fake_build())
        self.assertEqual(done.returncode, 0, done.stderr)
        lib = dest / "opt/cfa4/ctranslate2/lib"
        self.assertTrue((lib / "libctranslate2.so.4.9.2").is_file())
        self.assertEqual((lib / "libctranslate2.so.4").readlink(), Path("libctranslate2.so.4.9.2"))
        self.assertFalse((lib / "libctranslate2.so").exists(), "the development link stays out")
        doc = dest / "usr/share/doc/cfa4/ctranslate2"
        self.assertTrue((doc / "CTranslate2.LICENSE").is_file())
        self.assertTrue((doc / "ruy.LICENSE").is_file())
        self.assertTrue((doc / "SOURCE-PINS.env").is_file())

    def test_refuses_a_library_that_needs_mkl(self) -> None:
        (self.root / "mkl.c").write_text("int mkl_fake(void) { return 1; }\n", encoding="utf-8")
        mkl = self.root / "libmkl_rt.so"
        subprocess.run(["cc", "-shared", "-fPIC", "-o", str(mkl), str(self.root / "mkl.c"), "-Wl,-soname,libmkl_rt.so"], check=True)
        build = self.fake_build("int mkl_fake(void);\nint ct2_fake(void) { return mkl_fake(); }\n", extra=[str(mkl)])
        done, dest = self.stage(build)
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("MKL", done.stderr)
        self.assertFalse(dest.exists() and any(dest.rglob("libctranslate2*")), "nothing is staged")

    def test_refuses_a_library_that_mentions_mkl(self) -> None:
        build = self.fake_build('const char *backend(void) { return "mkl_blas loaded"; }\n')
        done, _ = self.stage(build)
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("MKL", done.stderr)

    def test_refuses_a_build_without_licences_or_library(self) -> None:
        done, _ = self.stage(self.fake_build(licence=False))
        self.assertNotEqual(done.returncode, 0)
        done, _ = self.stage(self.root / "empty")
        self.assertNotEqual(done.returncode, 0)

    def test_pins_are_complete_and_well_formed(self) -> None:
        pins = dict(line.split("=", 1) for line in PINS.read_text(encoding="utf-8").splitlines() if line and not line.startswith("#"))
        for name in ("CT2", "CT2_CPU_FEATURES", "CT2_RUY", "CT2_CPUINFO", "CT2_SPDLOG"):
            prefix = f"CFA4_{name}_"
            self.assertTrue(pins[prefix + "URL"].startswith("https://"), name)
            self.assertRegex(pins[prefix + "COMMIT"], r"^[0-9a-f]{40}$", name)
            self.assertRegex(pins[prefix + "ARCHIVE_SHA256"], r"^[0-9a-f]{64}$", name)
            self.assertRegex(pins[prefix + "LICENSE_SHA256"], r"^[0-9a-f]{64}$", name)
        self.assertNotIn("latest", PINS.read_text(encoding="utf-8").replace("# ", "").split("CFA4_CT2_VERSION")[1])


if __name__ == "__main__":
    unittest.main()
