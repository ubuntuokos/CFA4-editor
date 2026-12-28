# SPDX-License-Identifier: GPL-3.0-or-later
"""check_no_jpegxs.py on throw-away trees and texts (CFA4-LIVE-STUDIO-001 D10, EX-060)."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import check_no_jpegxs as check


class CheckNoJpegXsTests(unittest.TestCase):
    def test_a_clean_tree_passes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "usr/lib/cfa4").mkdir(parents=True)
            (root / "usr/lib/cfa4/libavcodec.so.62").write_text("x", encoding="utf-8")
            self.assertEqual(check.scan_tree(root), [])

    def test_a_jpegxs_library_in_a_tree_is_found(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "usr/lib").mkdir(parents=True)
            for name in ("libSvtJpegxs.so.0", "libgstsvtjpegxs.so", "libjxs.so"):
                (root / "usr/lib" / name).write_text("x", encoding="utf-8")
            self.assertEqual(len(check.scan_tree(root)), 3)

    def test_a_missing_tree_is_reported(self) -> None:
        self.assertEqual(len(check.scan_tree(Path("/no/such/tree"))), 1)

    def test_ffmpeg_codec_list(self) -> None:
        clean = " DEV.LS h264  H.264\n DEV.L. av1  AV1\n"
        self.assertEqual(check.scan_codecs(clean, "x"), [])
        dirty = clean + " DEV.L. jpegxs  JPEG XS (ISO/IEC 21122)\n"
        self.assertEqual(len(check.scan_codecs(dirty, "x")), 1)

    def test_a_bare_descriptor_without_decoder_and_encoder_is_not_a_codec(self) -> None:
        self.assertEqual(check.scan_codecs(" ..VILS jpegxs               JPEG XS\n", "x"), [])
        self.assertEqual(len(check.scan_codecs(" D.VILS jpegxs               JPEG XS\n", "x")), 1)
        self.assertEqual(len(check.scan_codecs(" .EVILS jpegxs              JPEG XS\n", "x")), 1)

    def test_rtp_encoding_name_counts(self) -> None:
        self.assertEqual(len(check.scan_codecs("a=rtpmap:96 jxsv/90000", "x")), 1)

    def test_the_repository_sources_enable_no_jpegxs(self) -> None:
        self.assertEqual(check.scan_repo(Path(check.__file__).resolve().parents[2]), [])

    def test_repo_scan_finds_an_enabling_flag_and_ignores_comments(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "scripts/dev").mkdir(parents=True)
            (root / "scripts/dev/build-ffmpeg.sh").write_text(
                "# --enable-libsvtjpegxs would be forbidden\nflags+=(--enable-libsvtjpegxs)\n", encoding="utf-8"
            )
            found = check.scan_repo(root)
            self.assertEqual(len(found), 1)
            self.assertIn("build-ffmpeg.sh:2", found[0])

    def test_the_call_of_this_checker_is_not_a_finding(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "packaging/linux").mkdir(parents=True)
            (root / "packaging/linux/package.sh").write_text(
                'python3 -I "$ROOT/scripts/ci/check_no_jpegxs.py" --tree "$STAGE"\n', encoding="utf-8"
            )
            self.assertEqual(check.scan_repo(root), [])

    def test_main_exit_codes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(check.main(["--tree", tmp]), 0)
            (Path(tmp) / "jpegxs.so").write_text("x", encoding="utf-8")
            self.assertEqual(check.main(["--tree", tmp]), 1)


class PackageScriptWiringTests(unittest.TestCase):
    """package.sh runs the checker on every path that makes a package (XII.5), the live-studio one included."""

    SCRIPT = Path(__file__).resolve().parents[2] / "packaging/linux/package.sh"

    def calls(self) -> list[str]:
        return [ln.strip() for ln in self.SCRIPT.read_text(encoding="utf-8").splitlines() if "check_no_jpegxs.py" in ln]

    def test_the_live_studio_tree_and_every_deb_are_checked(self) -> None:
        calls = "\n".join(self.calls())
        self.assertIn('--tree "$LIVE"', calls)
        for deb in ('"$DIST/$BASENAME.deb"', 'cfa4-restricted-extras-$VERSION-linux-$ARCH.deb', 'cfa4-live-studio-$VERSION-linux-$ARCH.deb'):
            self.assertTrue(any("--deb" in c and deb in c for c in self.calls()), deb)

    def test_the_ffmpeg_codec_list_is_checked(self) -> None:
        self.assertTrue(any("--codecs -" in c for c in self.calls()))

    def test_the_live_tree_is_checked_before_it_is_packed(self) -> None:
        text = self.SCRIPT.read_text(encoding="utf-8")
        self.assertLess(text.index('--tree "$LIVE"'), text.index('"$HERE/nfpm-live-studio.yaml"'))


if __name__ == "__main__":
    unittest.main()
