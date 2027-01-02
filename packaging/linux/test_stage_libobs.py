#!/usr/bin/env python3
"""stage-libobs.sh with a synthetic libobs prefix (small shared libraries built with cc).

Nothing is built from OBS Studio: the libraries only carry the file names, SONAMEs and checksums the
real build leaves behind (scripts/dev/build-libobs-33.0.1.sh).
"""

import hashlib
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
STAGE = HERE / "stage-libobs.sh"
MODULES = ("linux-pipewire", "linux-pulseaudio", "linux-v4l2", "obs-filters")


@unittest.skipUnless(shutil.which("cc") and shutil.which("readelf") and shutil.which("dpkg-query"), "needs cc, readelf and dpkg-query")
class StageLibobs(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)
        (self.root / "lib.c").write_text("int libobs_fake(void) { return 1; }\n", encoding="utf-8")

    def shared(self, path: Path, soname: str | None = None) -> None:
        cmd = ["cc", "-shared", "-fPIC", "-o", str(path), str(self.root / "lib.c")]
        if soname:
            cmd.append(f"-Wl,-soname,{soname}")
        subprocess.run(cmd, check=True)

    def fake_prefix(self, name: str = "libobs-33.0.1", modules: tuple[str, ...] = MODULES, checksums: bool = True) -> Path:
        prefix = self.root / name
        lib = prefix / "lib"
        (lib / "obs-modules/core").mkdir(parents=True)
        (prefix / "include/obs").mkdir(parents=True)
        (prefix / "include/obs/obs.h").write_text("/* header */\n", encoding="utf-8")
        (lib / "pkgconfig").mkdir()
        (lib / "pkgconfig/libobs.pc").write_text("Name: libobs\n", encoding="utf-8")
        self.shared(lib / "libobs.so.30.0.0", "libobs.so.30")
        (lib / "libobs.so.30").symlink_to("libobs.so.30.0.0")
        (lib / "libobs.so").symlink_to("libobs.so.30")
        self.shared(lib / "libobs-opengl.so.30.0.0", "libobs-opengl.so.30")
        (lib / "libobs-opengl.so.30").symlink_to("libobs-opengl.so.30.0.0")
        for module in modules:
            self.shared(lib / f"obs-modules/core/{module}.so")
        doc = prefix / "share/doc/libobs"
        doc.mkdir(parents=True)
        (doc / "COPYING").write_text("GPL-2.0-or-later fixture\n", encoding="utf-8")
        (doc / "BUILDINFO").write_text("libobs 33.0.1 fixture\n", encoding="utf-8")
        sums = "".join(
            f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.relative_to(prefix)}\n"
            for p in sorted(lib.glob("*.so*")) if p.is_file() and not p.is_symlink()
        )
        (doc / "SHA256SUMS").write_text(sums if checksums else sums.replace("0", "1", 1), encoding="utf-8")
        return prefix

    def stage(self, prefix: Path, *extra: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            ["bash", str(STAGE), "--build", str(prefix), "--dest", str(self.root / "dest"), *extra],
            capture_output=True, text=True,
        )

    def test_stages_the_libraries_modules_and_licence_without_development_files(self) -> None:
        depends = self.root / "depends.txt"
        done = self.stage(self.fake_prefix(), "--depends-out", str(depends))
        self.assertEqual(done.returncode, 0, done.stderr)
        dest = self.root / "dest"
        base = dest / "opt/cfa4/libobs-33.0.1"
        self.assertTrue((base / "lib/libobs.so.30").is_symlink())
        self.assertTrue((base / "lib/libobs-opengl.so.30").exists())
        for module in MODULES:
            self.assertTrue((base / f"lib/obs-modules/core/{module}.so").is_file(), module)
        self.assertFalse((base / "include").exists())
        self.assertFalse((base / "lib/pkgconfig").exists())
        doc = dest / "usr/share/doc/cfa4-live-studio/libobs"
        self.assertEqual((doc / "COPYING").read_text(encoding="utf-8"), "GPL-2.0-or-later fixture\n")
        self.assertTrue((doc / "BUILDINFO").is_file() and (doc / "SHA256SUMS").is_file())
        self.assertEqual(depends.read_text(encoding="utf-8"), "", "the fixture needs only glibc")

    @unittest.skipUnless(shutil.which("patchelf"), "needs patchelf")
    def test_bundle_layout_is_relocatable(self) -> None:
        done = self.stage(self.fake_prefix(), "--bundle", "--ffmpeg-name", "ffmpeg-8.1.1")
        self.assertEqual(done.returncode, 0, done.stderr)
        dest = self.root / "dest"
        base = dest / "usr/lib/cfa4/libobs-33.0.1"
        self.assertFalse((dest / "opt").exists())
        self.assertTrue((base / "lib/libobs.so.30").exists())

        def runpath(lib: Path) -> str:
            return subprocess.run(["patchelf", "--print-rpath", str(lib)], capture_output=True, text=True, check=True).stdout.strip()

        self.assertEqual(runpath(base / "lib/libobs.so.30.0.0"), "$ORIGIN/../lib:$ORIGIN/../../ffmpeg-8.1.1/lib")
        self.assertEqual(
            runpath(base / "lib/obs-modules/core/linux-v4l2.so"),
            "$ORIGIN/../../../lib:$ORIGIN/../../../../ffmpeg-8.1.1/lib",
        )
        doc = dest / "usr/share/doc/cfa4-live-studio/libobs"
        self.assertTrue((doc / "COPYING").is_file() and (doc / "RELOCATED").is_file())
        self.assertFalse((base / "share/doc/libobs").exists(), "no absolute link in a relocatable bundle")

    def test_bundle_needs_the_ffmpeg_name(self) -> None:
        done = self.stage(self.fake_prefix(), "--bundle")
        self.assertEqual(done.returncode, 2)
        self.assertIn("--ffmpeg-name", done.stderr)

    def test_refuses_another_set_of_modules(self) -> None:
        done = self.stage(self.fake_prefix(modules=MODULES[:2]))
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("OBS modules", done.stderr)

    def test_refuses_a_library_that_differs_from_the_recorded_checksums(self) -> None:
        done = self.stage(self.fake_prefix(checksums=False))
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("SHA256SUMS", done.stderr)

    def test_refuses_a_jpegxs_library(self) -> None:
        prefix = self.fake_prefix()
        self.shared(prefix / "lib/libSvtJpegxs.so.0", "libSvtJpegxs.so.0")
        done = self.stage(prefix)
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("JPEG XS", done.stderr)

    def test_refuses_a_prefix_not_named_libobs_version(self) -> None:
        done = self.stage(self.fake_prefix(name="obs"))
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("libobs-VERSION", done.stderr)

    def test_refuses_a_build_without_the_licence_files(self) -> None:
        prefix = self.fake_prefix()
        (prefix / "share/doc/libobs/COPYING").unlink()
        done = self.stage(prefix)
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("COPYING", done.stderr)


if __name__ == "__main__":
    unittest.main()
