#!/usr/bin/env python3
"""stage-hte-worker.sh with a synthetic CTranslate2 prefix and a synthetic worker (small programs built with cc).

Nothing of CTranslate2 is built: the library only carries the SONAME; the MKL refusal is checked with a NEEDED entry.
"""

import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
STAGE = HERE / "stage-hte-worker.sh"


@unittest.skipUnless(shutil.which("cc") and shutil.which("readelf"), "needs cc and readelf")
class StageHteWorker(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)
        self.ct2 = self.root / "ct2"
        (self.ct2 / "lib").mkdir(parents=True)
        (self.root / "lib.c").write_text("int ct2_fake(void) { return 1; }\n", encoding="utf-8")
        real = self.ct2 / "lib/libctranslate2.so.4.9.2"
        subprocess.run(["cc", "-shared", "-fPIC", "-o", str(real), str(self.root / "lib.c"), "-Wl,-soname,libctranslate2.so.4"], check=True)
        (self.ct2 / "lib/libctranslate2.so.4").symlink_to(real.name)
        (self.ct2 / "lib/libctranslate2.so").symlink_to("libctranslate2.so.4")
        (self.ct2 / "work/LICENSES").mkdir(parents=True)
        (self.ct2 / "work/LICENSES/CTranslate2.LICENSE").write_text("MIT License\n", encoding="utf-8")

    def worker(self, runpath: str | None = "$ORIGIN/../lib", link_ct2: bool = True, extra: list[str] | None = None) -> Path:
        (self.root / "w.c").write_text("int ct2_fake(void);\nint main(void) { return ct2_fake() - 1; }\n", encoding="utf-8")
        out = self.root / "cfa4-hte-worker"
        cmd = ["cc", "-o", str(out), str(self.root / "w.c")]
        if link_ct2:
            cmd += [f"-L{self.ct2}/lib", "-l:libctranslate2.so.4"]
        if runpath:
            cmd += [f"-Wl,-rpath,{runpath}", "-Wl,--enable-new-dtags"]
        subprocess.run(cmd + (extra or []), check=True)
        return out

    def stage(self, worker: Path) -> tuple[subprocess.CompletedProcess[str], Path]:
        dest = self.root / "pkg"
        done = subprocess.run(
            ["bash", str(STAGE), "--ct2", str(self.ct2), "--worker", str(worker), "--dest", str(dest), "--depends-out", str(self.root / "deps.txt")],
            capture_output=True, text=True, check=False,
        )
        return done, dest

    def test_stages_worker_next_to_the_library(self) -> None:
        done, dest = self.stage(self.worker())
        self.assertEqual(done.returncode, 0, done.stderr)
        base = dest / "opt/cfa4/ctranslate2"
        self.assertTrue((base / "bin/cfa4-hte-worker").stat().st_mode & 0o111)
        self.assertTrue((base / "lib/libctranslate2.so.4.9.2").is_file())
        info = (dest / "usr/share/doc/cfa4/ctranslate2/BUILDINFO").read_text(encoding="utf-8")
        self.assertIn("libctranslate2.so.4", info)
        self.assertEqual((self.root / "deps.txt").read_text(encoding="utf-8").split(), ["libsentencepiece0", "libopenblas0", "libgomp1"])

    def test_refuses_a_worker_without_the_package_runpath(self) -> None:
        done, dest = self.stage(self.worker(runpath=None))
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("run-time path", done.stderr)
        self.assertFalse(dest.exists())

    def test_refuses_a_worker_that_needs_mkl(self) -> None:
        (self.root / "mkl.c").write_text("int mkl_fake(void) { return 1; }\n", encoding="utf-8")
        mkl = self.root / "libmkl_rt.so"
        subprocess.run(["cc", "-shared", "-fPIC", "-o", str(mkl), str(self.root / "mkl.c"), "-Wl,-soname,libmkl_rt.so"], check=True)
        done, dest = self.stage(self.worker(extra=["-Wl,--no-as-needed", str(mkl)]))
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("MKL", done.stderr)
        self.assertFalse(dest.exists())

    def test_refuses_a_worker_that_does_not_link_ctranslate2_or_is_missing(self) -> None:
        done, _ = self.stage(self.worker(link_ct2=False, extra=[str(self.root / "lib.c")]))
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("libctranslate2", done.stderr)
        done, _ = self.stage(self.root / "nothing")
        self.assertNotEqual(done.returncode, 0)


if __name__ == "__main__":
    unittest.main()
