"""Offline, synthetic artifact tests. Not a substitute for real package builds."""
from __future__ import annotations

import hashlib
import json
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
from io import BytesIO
from pathlib import Path
from unittest.mock import patch

RELEASE_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(RELEASE_DIR))
import verify_cfa4_packages as audit

VERSION = "0.10.0"
ROOT_NAME = f"cfa4-{VERSION}-linux-x86_64"
DOC = "share/doc/cfa4"
HAVE_SQUASHFS = bool(shutil.which("mksquashfs") and shutil.which("unsquashfs"))
# the packaged credits entry as package.sh writes it (C25c translations; C25d checks hu/en/es)
CREDITS_DESKTOP = ("[Desktop Entry]\nName=CFA4 Credits\nName[es]=CFA4 Créditos\nName[hu]=CFA4 stáblista\n"
                   f"Exec=cfa4-qt --credits %f\nIcon={audit.APP_ID}.credits\nMimeType=application/x-cfa4-credits;application/x-cfa4-credits-template;\n").encode()


def elf_runtime() -> bytes:
    """A 64-byte x86_64 ELF header whose (empty) section header table ends at byte 64."""
    elf = bytearray(64)
    elf[:6] = b"\x7fELF\x02\x01"
    elf[18:20] = (62).to_bytes(2, "little")
    elf[40:48] = (64).to_bytes(8, "little")
    elf[58:60] = (64).to_bytes(2, "little")
    return bytes(elf)


def doc_entries(base: str) -> dict[str, bytes]:
    return {f"{base}/{name}": b"licence text" for name in audit.package_docs()}


def catalog_entries(python_dir: str, size=b"tsv") -> dict:
    """Every translation catalog of the checkout under `<python_dir>/cfa4_qt/i18n`."""
    return {f"{python_dir}/cfa4_qt/i18n/{name}": size for name in audit.repo_catalogs()}


def profile_entries(base: str, sizes: bool = False) -> dict:
    """The built-in control-surface profiles of the checkout under `<base>` (their real bytes, or sizes)."""
    return {f"{base}/{name}": (len(data) if sizes else data) for name, data in audit.repo_profiles().items()}


def dcpomatic_entries() -> dict[str, int]:
    """The .deb's DCP-o-matic folder (D9), one file for each required entry."""
    files = {}
    for entry in audit.DCPOMATIC_REQUIRED:
        name = f"{audit.DCPOMATIC_DIR}/{entry}"
        if name.endswith("."):
            name += "0"
        elif name.endswith("/"):
            name += "COPYING" if "/doc/" in name else "en"
        files[name] = 9
    return files


class FourFormatArtifactTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="cfa4-four-formats-")
        self.addCleanup(self.tmp.cleanup)
        self.dist = Path(self.tmp.name)
        self.names = audit.expected_names(VERSION)
        for name in self.names:
            path = self.dist / name
            if name.endswith(".AppImage"):
                elf = bytearray(64)
                elf[:6] = b"\x7fELF\x02\x01"
                elf[18:20] = (62).to_bytes(2, "little")
                path.write_bytes(elf)
            elif name.endswith(".deb"):
                path.write_bytes(b"!<arch>\nfixture")
            elif name.endswith(".flatpak"):
                path.write_bytes(b"Flatpak fixture not a real bundle")
            else:
                self.make_tar(path)
        # CFA4-DCPOMATIC-002 K5 (N6): the .deb's DCP-o-matic source is released and checksummed with it
        self.source = audit.dcpomatic_source_name(VERSION)
        self.make_source(self.dist / self.source)
        self.write_sums()

    def make_source(self, path, *, drop=(), commit=None, script=None):
        """A stage-dcpomatic.sh --source-out tarball for the pins of this checkout."""
        top = f"dcpomatic-{audit.dcpomatic_version()}-cfa4-source"
        pins = audit.dcpomatic_pins()
        info = "component  commit  source\n" + "".join(
            f"{name}  {commit if commit and name == 'libdcp' else sha}  {url}\n" for name, (sha, url) in sorted(pins.items()))
        entries = {f"{name}/README": b"source" for name in pins if name not in drop}
        entries["BUILDINFO"] = info.encode()
        entries["build-dcpomatic.sh"] = script or (audit.ROOT / audit.DCPOMATIC_BUILD_SCRIPT).read_bytes()
        entries["stage-dcpomatic.sh"] = (audit.ROOT / "packaging/linux/stage-dcpomatic.sh").read_bytes()
        with tarfile.open(path, "w:gz") as archive:
            for name, content in entries.items():
                member = tarfile.TarInfo(f"{top}/{name}")
                member.size = len(content)
                archive.addfile(member, BytesIO(content))

    def make_tar(self, path, *, remove=(), wrong_version=False, unsafe=False, extra=(), egui=False):
        entries = {
            "install.sh": b"#!/bin/sh\n",
            # Q4.3: `cfa4` is a copy of the Qt GUI's launcher, unless the test plants the egui editor
            "bin/cfa4": b"\x7fELF native egui editor" if egui else b"#!/usr/bin/python3\nqt launcher\n",
            "bin/cfa4-cli": b"native cli",
            "bin/cfa4-qt": b"#!/usr/bin/python3\nqt launcher\n",
            f"share/applications/{audit.APP_ID}.desktop":
                f"[Desktop Entry]\nName=CFA4\nIcon={audit.APP_ID}\n".encode(),
            audit.CREDITS_ENTRY: CREDITS_DESKTOP,
            audit.CREDITS_ICON: b"<svg/>",
            f"share/mime/packages/{audit.APP_ID}.xml": b"<mime-info/>",
            f"share/metainfo/{audit.APP_ID}.metainfo.xml":
                (f"<component><id>{audit.APP_ID}</id><releases><release "
                 f"version=\"{'0.9.9' if wrong_version else VERSION}\"/></releases>"
                 f"</component>").encode(),
            f"share/icons/hicolor/scalable/apps/{audit.APP_ID}.svg": b"<svg/>",
            f"{audit.FFMPEG_DIR}/lib/libavcodec.so.62": b"\x7fELF fixture",
            f"{audit.FFMPEG_DIR}/lib/libavformat.so.62": b"\x7fELF fixture",
            f"{audit.FFMPEG_DIR}/lib/libavutil.so.60": b"\x7fELF fixture",
            f"{audit.FFMPEG_DIR}/lib/libdav1d.so.7": b"\x7fELF fixture",
            f"{audit.FFMPEG_DIR}/share/doc/ffmpeg/BUILDINFO": f"FFmpeg {audit.FFMPEG_VERSION}".encode(),
            f"{audit.FFMPEG_DIR}/share/doc/ffmpeg/COPYING.GPLv3": b"GPL",
            f"{audit.FFMPEG_DIR}/share/doc/ffmpeg/LICENSE.md": b"licence",
            f"{audit.FFMPEG_DIR}/share/doc/ffmpeg/AMF-LICENSE.txt": b"MIT",
            **doc_entries(DOC),
            **catalog_entries("lib/cfa4/python"),
            **profile_entries("share/cfa4/control-surfaces"),
            **{name: b"fixture" for name in extra},
        }
        with tarfile.open(path, "w:gz") as archive:
            for filename, content in entries.items():
                if filename in remove:
                    continue
                info = tarfile.TarInfo(f"{ROOT_NAME}/{filename}")
                info.mode = 0o755 if filename in ("install.sh", "bin/cfa4", "bin/cfa4-cli", "bin/cfa4-qt") else 0o644
                info.size = len(content)
                archive.addfile(info, BytesIO(content))
            if unsafe:
                data = b"unsafe"
                bad = tarfile.TarInfo(f"{ROOT_NAME}/../evil")
                bad.size = len(data)
                archive.addfile(bad, BytesIO(data))

    def write_sums(self):
        lines = []
        for name in (*self.names, self.source):
            sha = hashlib.sha256((self.dist / name).read_bytes()).hexdigest()
            lines.append(f"{sha}  {name}")
        (self.dist / "SHA256SUMS").write_text("\n".join(lines) + "\n")

    def make_appimage(self, path, *, remove=(), extra=(), egui=False):
        """A real squashfs behind an ELF runtime header, laid out as package.sh builds it."""
        tree = Path(self.tmp.name) / "AppDir"
        shutil.rmtree(tree, ignore_errors=True)
        ffmpeg = f"usr/{audit.FFMPEG_DIR}"
        entries = {
            "AppRun": b"#!/bin/sh\n",
            f"{audit.APP_ID}.desktop": b"[Desktop Entry]\n",
            f"{audit.APP_ID}.png": b"PNG",
            "usr/bin/cfa4": b"\x7fELF native egui editor" if egui else b"qt", "usr/bin/cfa4-cli": b"cli",
            "usr/bin/cfa4-qt": b"qt",
            "usr/lib/cfa4/python/cfa4_qt/__main__.py": b"main()",
            f"{audit.PYSIDE6_DIR}/PySide6/__init__.py": b"#",
            f"usr/share/metainfo/{audit.APP_ID}.metainfo.xml": b"<component/>",
            f"usr/{audit.CREDITS_ENTRY}": CREDITS_DESKTOP,
            f"usr/{audit.CREDITS_ICON}": b"<svg/>",
            f"usr/share/mime/packages/{audit.APP_ID}.xml": b"<mime-info/>",
            f"{ffmpeg}/lib/libavcodec.so.62": b"ELF", f"{ffmpeg}/lib/libavformat.so.62": b"ELF",
            f"{ffmpeg}/lib/libavutil.so.60": b"ELF",
            **{f"{ffmpeg}/{doc}": b"text" for doc in audit.FFMPEG_DOCS},
            **doc_entries(f"usr/{DOC}"),
            **{f"usr/{DOC}/pyside6/{doc}": b"LGPL" for doc in audit.PYSIDE6_DOCS},
            **catalog_entries("usr/lib/cfa4/python"),
            **profile_entries("usr/share/cfa4/control-surfaces"),
            **{name: b"fixture" for name in extra},
        }
        for name, content in entries.items():
            if name in remove:
                continue
            target = tree / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(content)
        (tree / ".DirIcon").symlink_to(f"{audit.APP_ID}.png")
        image = Path(self.tmp.name) / "image.squashfs"
        subprocess.run(["mksquashfs", str(tree), str(image), "-noappend", "-quiet",
                        "-all-root"], check=True, capture_output=True)
        path.write_bytes(elf_runtime() + image.read_bytes())

    def test_four_format_structure_is_checked_without_install(self):
        with patch.object(audit, "verify_deb") as fake_deb, \
                patch.object(audit, "verify_appimage") as fake_appimage:
            report = audit.verify_package_set(self.dist, VERSION)
        self.assertEqual(report["status"], "PASS_PACKAGE_STRUCTURE_NOT_RUNTIME")
        self.assertEqual(len(report["files"]), 4)
        self.assertEqual([f["name"] for f in report["sources"]], [self.source])
        fake_deb.assert_called_once()
        fake_appimage.assert_called_once()

    def test_package_docs_match_the_shell_check(self):
        script = (RELEASE_DIR.parents[1] / "scripts/ci/check-package-docs.sh").read_text()
        for name in audit.package_docs():
            if not name.startswith("OFL-"):
                self.assertIn(name, script)

    def test_reject_tarball_without_licence_file(self):
        path = self.dist / self.names[3]
        self.make_tar(path, remove={f"{DOC}/THIRD-PARTY-LICENSES.txt"})
        with self.assertRaisesRegex(audit.AuditError, "THIRD-PARTY-LICENSES.txt"):
            audit.verify_tarball(path, VERSION)

    def test_deb_listing_needs_licence_files(self):
        def listing(skip=(), cfa4_size=9):
            files = {
                "usr/bin/cfa4": cfa4_size, "usr/bin/cfa4-cli": 9, "usr/bin/cfa4-qt": 9,
                "usr/lib/udev/rules.d/70-cfa4-surfaces.rules": 9,
                "usr/lib/udev/rules.d/71-cfa4-deck-adapters.rules": 9,
                "usr/lib/cfa4/python/cfa4_qt/__main__.py": 9,
                f"usr/share/applications/{audit.APP_ID}.desktop": 9,
                f"usr/{audit.CREDITS_ENTRY}": 9,
                f"usr/{audit.CREDITS_ICON}": 9,
                f"usr/share/mime/packages/{audit.APP_ID}.xml": 9,
                f"usr/share/metainfo/{audit.APP_ID}.metainfo.xml": 9,
                f"usr/share/icons/hicolor/scalable/apps/{audit.APP_ID}.svg": 9,
                f"{audit.FFMPEG_DEB_DIR}/lib/libavcodec.so.62": 9,
                f"{audit.FFMPEG_DEB_DIR}/lib/libavformat.so.62": 9,
                f"{audit.FFMPEG_DEB_DIR}/lib/libavutil.so.60": 9,
                **{f"{audit.FFMPEG_DEB_DIR}/{doc}": 9 for doc in audit.FFMPEG_DOCS},
                **{f"usr/{DOC}/{doc}": 9 for doc in audit.package_docs()},
                **catalog_entries("usr/lib/cfa4/python", 9),
                **profile_entries("usr/share/cfa4/control-surfaces", sizes=True),
                **dcpomatic_entries(),
            }
            lines = ["drwxr-xr-x root/root 0 2026-11-10 12:00 ./usr/"]
            lines += [f"-rw-r--r-- root/root {size} 2026-11-10 12:00 ./{name}"
                      for name, size in files.items() if name not in skip]
            lines.append(f"lrwxrwxrwx root/root 0 2026-11-10 12:00 ./{audit.FFMPEG_DEB_DIR}"
                         "/lib/libavcodec.so -> libavcodec.so.62")
            return "\n".join(lines)

        def fake_dpkg(contents):
            def run(args, **_):
                if args[1] == "--contents":
                    return contents
                return {"Package": "cfa4", "Architecture": "amd64", "Version": f"{VERSION}-1",
                        "Depends": "libgstreamer1.0-0"}[args[3]]
            return run

        deb = self.dist / self.names[0]
        with patch.object(audit.subprocess, "check_output", side_effect=fake_dpkg(listing())):
            audit.verify_deb(deb, VERSION)
        with (
            patch.object(audit.subprocess, "check_output", side_effect=fake_dpkg(listing({f"usr/{DOC}/copyright"}))),
            self.assertRaisesRegex(audit.AuditError, "licence/attribution.*copyright"),
        ):
            audit.verify_deb(deb, VERSION)
        with (
            patch.object(audit.subprocess, "check_output", side_effect=fake_dpkg(listing({"usr/bin/cfa4-qt"}))),
            self.assertRaisesRegex(audit.AuditError, "missing ./usr/bin/cfa4-qt"),
        ):
            audit.verify_deb(deb, VERSION)
        # Q4.3: a `cfa4` that is not the Qt launcher (the egui editor, megabytes) is refused
        with (
            patch.object(audit.subprocess, "check_output", side_effect=fake_dpkg(listing(cfa4_size=48_000_000))),
            self.assertRaisesRegex(audit.AuditError, "not the Qt GUI launcher"),
        ):
            audit.verify_deb(deb, VERSION)

    def test_dcpomatic_only_in_its_private_folder(self):
        names = set(dcpomatic_entries())
        audit.verify_dcpomatic(names, ".deb")
        with self.assertRaisesRegex(audit.AuditError, "lacks DCP-o-matic .*dcpomatic2_openssl"):
            audit.verify_dcpomatic(names - {f"{audit.DCPOMATIC_DIR}/bin/dcpomatic2_openssl"}, ".deb")
        with self.assertRaisesRegex(audit.AuditError, "lacks DCP-o-matic .*share/libdcp/tags"):
            audit.verify_dcpomatic({n for n in names if "/tags/" not in n}, ".deb")
        for exposed in ("usr/bin/dcpomatic2_cli", "usr/share/applications/dcpomatic2.desktop",
                        "usr/share/man/man1/dcpomatic2_cli.1.gz", "usr/share/icons/hicolor/scalable/apps/dcpomatic2.svg"):
            with self.assertRaisesRegex(audit.AuditError, "exposes DCP-o-matic"):
                audit.verify_dcpomatic(names | {exposed}, ".deb")
        # the Qt GUI's own dcpomatic_* modules are CFA4 code, not DCP-o-matic
        audit.verify_dcpomatic(names | {"usr/lib/cfa4/python/cfa4_qt/dcpomatic_menu.py"}, ".deb")

    def test_the_dcpomatic_source_is_released_with_its_pins(self):
        """CFA4-DCPOMATIC-002 K5 (N6): no source tarball, a missing component, another commit or another
        build script is refused; the release comes from build-dcpomatic.sh."""
        self.assertEqual(self.source, f"cfa4-{VERSION}-dcpomatic-{audit.dcpomatic_version()}-source.tar.gz")
        self.assertRegex(audit.dcpomatic_version(), r"^2\.18\.\d+$")
        self.assertIn("openssl", audit.dcpomatic_pins())
        path = self.dist / self.source
        audit.verify_dcpomatic_source(path)
        self.make_source(path, drop={"libdcp"})
        with self.assertRaisesRegex(audit.AuditError, "lacks the pinned components .*libdcp"):
            audit.verify_dcpomatic_source(path)
        self.make_source(path, commit="0" * 40)
        with self.assertRaisesRegex(audit.AuditError, "BUILDINFO commits differ"):
            audit.verify_dcpomatic_source(path)
        self.make_source(path, script=b"#!/bin/sh\n")
        with self.assertRaisesRegex(audit.AuditError, "build-dcpomatic.sh is not this checkout's"):
            audit.verify_dcpomatic_source(path)
        path.unlink()
        self.write_sums_without_source()
        with patch.object(audit, "verify_deb"), patch.object(audit, "verify_appimage"), \
                self.assertRaisesRegex(audit.AuditError, "wrong artifact names in SHA256SUMS"):
            audit.verify_package_set(self.dist, VERSION)

    def write_sums_without_source(self):
        lines = [f"{hashlib.sha256((self.dist / n).read_bytes()).hexdigest()}  {n}" for n in self.names]
        (self.dist / "SHA256SUMS").write_text("\n".join(lines) + "\n")

    def test_listing_rejects_entries_outside_the_package(self):
        with self.assertRaisesRegex(audit.AuditError, "unexpected package entry"):
            audit.parse_listing("-rw-r--r-- root/root 1 2026-11-10 12:00 /etc/passwd", "./")
        with self.assertRaisesRegex(audit.AuditError, "unsafe"):
            audit.parse_listing("-rw-r--r-- root/root 1 2026-11-10 12:00 ./usr/../../x", "./")

    @unittest.skipUnless(HAVE_SQUASHFS, "squashfs-tools (mksquashfs, unsquashfs) not installed")
    def test_appimage_contents_are_listed_without_running_it(self):
        path = self.dist / self.names[1]
        self.make_appimage(path)
        audit.verify_appimage(path)
        for missing, message in (
            (f"usr/{DOC}/LICENSE", "licence/attribution.*'LICENSE'"),
            (f"usr/{DOC}/pyside6/LICENSE.LGPL-3.0", "PySide6 / Qt licences"),
            (f"usr/{audit.FFMPEG_DIR}/lib/libavutil.so.60", f"lacks FFmpeg {audit.FFMPEG_VERSION} lib/libavutil"),
            ("usr/bin/cfa4-qt", "AppImage missing usr/bin/cfa4-qt"),
        ):
            with self.subTest(missing=missing):
                self.make_appimage(path, remove={missing})
                with self.assertRaisesRegex(audit.AuditError, message):
                    audit.verify_appimage(path)
        self.make_appimage(path, extra={f"usr/{audit.FFMPEG_DIR}/lib/libx265.so.215"})
        with self.assertRaisesRegex(audit.AuditError, "patent-restricted"):
            audit.verify_appimage(path)
        self.make_appimage(path, egui=True)  # Q4.3: no egui editor in the AppImage
        with self.assertRaisesRegex(audit.AuditError, "not the Qt GUI launcher"):
            audit.verify_appimage(path)

    def test_every_format_needs_the_catalogs_and_the_cli_for_the_controllers_page(self):
        """AC-12 (13.8.1): a missing translation catalog or `cfa4-cli` stops the package check."""
        hu_tar = "lib/cfa4/python/cfa4_qt/i18n/hu.tsv"
        path = self.dist / self.names[2]
        self.make_tar(path)
        audit.verify_tarball(path, VERSION)
        for missing, message in ((hu_tar, "translation catalogs.*hu.tsv"), ("bin/cfa4-cli", "cfa4-cli")):
            with self.subTest(format="tarball", missing=missing):
                self.make_tar(path, remove={missing})
                with self.assertRaisesRegex(audit.AuditError, message):
                    audit.verify_tarball(path, VERSION)
        # the .deb and the shared check: a listing without one catalog
        sizes = {"usr/bin/cfa4-cli": 9, **catalog_entries("usr/lib/cfa4/python", 9)}
        audit.verify_surface_runtime(sizes, "usr/bin", "usr/lib/cfa4/python", ".deb")
        sizes.pop("usr/lib/cfa4/python/cfa4_qt/i18n/hu.tsv")
        with self.assertRaisesRegex(audit.AuditError, ".deb lacks translation catalogs"):
            audit.verify_surface_runtime(sizes, "usr/bin", "usr/lib/cfa4/python", ".deb")
        with self.assertRaisesRegex(audit.AuditError, "lacks usr/bin/cfa4-cli"):
            audit.verify_surface_runtime({}, "usr/bin", "usr/lib/cfa4/python", ".deb")

    def test_builtin_surface_profiles_must_match_the_checkout_exactly(self):
        """CFA4-CONTROL-SURFACE-001 F2-B2: no profile file missing, extra, resized or changed."""
        base = "usr/share/cfa4/control-surfaces"
        good = profile_entries(base, sizes=True)
        self.assertGreaterEqual(len(good), 2)
        audit.verify_surface_profiles(good, base, ".deb")
        name = sorted(good)[0]
        with self.assertRaisesRegex(audit.AuditError, "missing"):
            audit.verify_surface_profiles({k: v for k, v in good.items() if k != name}, base, ".deb")
        with self.assertRaisesRegex(audit.AuditError, "unexpected"):
            audit.verify_surface_profiles({**good, f"{base}/extra.json": 5}, base, ".deb")
        with self.assertRaisesRegex(audit.AuditError, "size"):
            audit.verify_surface_profiles({**good, name: good[name] + 1}, base, ".deb")
        # the same size with other bytes: only the SHA-256 reads it
        data = profile_entries(base)
        data[name] = bytes(len(data[name]))
        with self.assertRaisesRegex(audit.AuditError, "SHA-256"):
            audit.verify_surface_profiles(good, base, "tarball", read=data.__getitem__)
        audit.verify_surface_profiles(good, base, "tarball", read=profile_entries(base).__getitem__)

    def test_tarball_without_a_builtin_profile_is_refused(self):
        path = self.dist / self.names[3]
        victim = sorted(profile_entries("share/cfa4/control-surfaces"))[0]
        self.make_tar(path, remove={victim})
        with self.assertRaisesRegex(audit.AuditError, "control-surfaces: missing"):
            audit.verify_tarball(path, VERSION)

    @unittest.skipUnless(HAVE_SQUASHFS, "squashfs-tools (mksquashfs, unsquashfs) not installed")
    def test_appimage_without_a_catalog_is_refused(self):
        app = self.dist / self.names[1]
        self.make_appimage(app, remove={"usr/lib/cfa4/python/cfa4_qt/i18n/hu.tsv"})
        with self.assertRaisesRegex(audit.AuditError, "translation catalogs.*hu.tsv"):
            audit.verify_appimage(app)

    def test_every_format_carries_the_credits_entry(self):
        """CFA4-TITLE-CREDITS-001 1.1 §18 C25d (L-15, L-18): the credits entry is in every format;
        the tarball's opens the credits types in cfa4-qt and has its hu and es names."""
        path = self.dist / self.names[2]
        self.make_tar(path, remove={audit.CREDITS_ENTRY})
        with self.assertRaisesRegex(audit.AuditError, "credits.desktop"):
            audit.verify_tarball(path, VERSION)
        audit.verify_credits_entry(CREDITS_DESKTOP.decode(), "tarball")
        no_spanish = CREDITS_DESKTOP.decode().replace("Name[es]=CFA4 Créditos\n", "")
        with self.assertRaisesRegex(audit.AuditError, r"lacks its name in: \['es'\]"):
            audit.verify_credits_entry(no_spanish, "tarball")
        with self.assertRaisesRegex(audit.AuditError, "does not open the credits types"):
            audit.verify_credits_entry(CREDITS_DESKTOP.decode().replace("cfa4-qt", "cfa4"), "tarball")

    def test_the_credits_entry_is_in_the_menus_with_its_own_icon(self):
        """CFA4-TITLE-CREDITS-001 1.1 §19.4 C23a: every format carries the icon, the entry is not
        hidden and starts the Credits workspace."""
        path = self.dist / self.names[2]
        self.make_tar(path, remove={audit.CREDITS_ICON})
        with self.assertRaisesRegex(audit.AuditError, "credits.svg"):
            audit.verify_tarball(path, VERSION)
        entry = CREDITS_DESKTOP.decode()
        for broken in (entry + "NoDisplay=true\n", entry.replace(f"{audit.APP_ID}.credits", audit.APP_ID)):
            with self.assertRaisesRegex(audit.AuditError, "hidden from the menus or lacks its own icon"):
                audit.verify_credits_entry(broken, "tarball")
        with self.assertRaisesRegex(audit.AuditError, "does not open the credits types"):
            audit.verify_credits_entry(entry.replace(" --credits", ""), "tarball")
        if HAVE_SQUASHFS:
            app = self.dist / self.names[1]
            self.make_appimage(app, remove={f"usr/{audit.CREDITS_ENTRY}"})
            with self.assertRaisesRegex(audit.AuditError, "AppImage missing usr/share/applications"):
                audit.verify_appimage(app)

    def test_flatpak_manifests_still_bring_the_cli_and_the_catalogs(self):
        audit.verify_flatpak_manifests()
        root = Path(self.tmp.name) / "repo"
        target = root / "packaging/linux/flatpak"
        target.mkdir(parents=True)
        for name, lines in audit.FLATPAK_MANIFEST_LINES.items():
            (target / name).write_text("\n".join(lines), encoding="utf-8")
        audit.verify_flatpak_manifests(root)
        (target / "io.github.ubuntuokos.cfa4.yml").write_text("nothing", encoding="utf-8")
        with self.assertRaisesRegex(audit.AuditError, "no longer has"):
            audit.verify_flatpak_manifests(root)

    def test_the_real_packaging_sources_claim_no_mlt_project_type(self):
        """CS-3, CS-4: the repository's own MIME, desktop and nfpm files pass; a planted claim fails."""
        audit.verify_shotcut_scope_sources()
        root = Path(self.tmp.name) / "scope-repo"
        for rel in audit.SHOTCUT_SCOPE_SOURCES:
            target = root / rel
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text("# a comment may name melt\n<glob pattern=\"*.fcproj\"/>\n", encoding="utf-8")
        audit.verify_shotcut_scope_sources(root)
        for planted in ('<glob pattern="*.mlt"/>', "MimeType=application/x-kdenlive;", "  - melt (>= 7)"):
            (root / audit.SHOTCUT_SCOPE_SOURCES[0]).write_text(planted, encoding="utf-8")
            with self.assertRaisesRegex(audit.AuditError, "foreign project format"):
                audit.verify_shotcut_scope_sources(root)
        (root / audit.SHOTCUT_SCOPE_SOURCES[0]).unlink()
        with self.assertRaisesRegex(audit.AuditError, "unreadable"):
            audit.verify_shotcut_scope_sources(root)

    def test_a_package_without_melt_or_shotcut_fixtures_passes_and_others_fail(self):
        """CS-4, CS-6 in every format's name list (13.5 item 3)."""
        audit.verify_shotcut_scope({"usr/bin/cfa4", "usr/lib/cfa4/python/cfa4_qt/__main__.py"}, ".deb")
        for stray in ("usr/bin/melt", "usr/lib/libmlt-7.so.7", "share/cfa4/tests/data/shotcut/a.mlt",
                      "usr/share/cfa4/sc5-make-fixtures.sh"):
            with self.assertRaisesRegex(audit.AuditError, "test or oracle files"):
                audit.verify_shotcut_scope({"usr/bin/cfa4", stray}, "tarball")

    def test_reject_tarball_carrying_melt(self):
        path = self.dist / self.names[2]
        self.make_tar(path, extra={"bin/melt"})
        with self.assertRaisesRegex(audit.AuditError, "test or oracle files"):
            audit.verify_tarball(path, VERSION)

    def test_reject_appimage_without_squashfs(self):
        path = self.dist / self.names[1]
        path.write_bytes(elf_runtime() + b"not a filesystem")
        with self.assertRaisesRegex(audit.AuditError, "no squashfs"):
            audit.verify_appimage(path)

    def test_reject_modified_bytes(self):
        (self.dist / self.names[2]).write_bytes(b"changed")
        with self.assertRaisesRegex(audit.AuditError, "SHA256 mismatch"):
            audit.verify_checksums(self.dist, (*self.names, self.source))

    def test_reject_wrong_artifact_name(self):
        old = self.names[0]
        (self.dist / "SHA256SUMS").write_text(
            (self.dist / "SHA256SUMS").read_text().replace(old, "../fake.deb")
        )
        with self.assertRaisesRegex(audit.AuditError, "invalid SHA256SUMS entry"):
            audit.verify_checksums(self.dist, (*self.names, self.source))

    def test_reject_missing_tarball_component(self):
        path = self.dist / self.names[3]
        self.make_tar(path, remove={"bin/cfa4-cli"})
        with self.assertRaisesRegex(audit.AuditError, "missing required entries"):
            audit.verify_tarball(path, VERSION)

    def test_reject_tarball_carrying_the_egui_editor(self):
        """Q4.3 (owner 2026-11-12, 2026-11-14): bin/cfa4 must be the Qt GUI's launcher."""
        path = self.dist / self.names[3]
        self.make_tar(path, egui=True)
        with self.assertRaisesRegex(audit.AuditError, "not the Qt GUI launcher"):
            audit.verify_tarball(path, VERSION)
        self.make_tar(path, remove={"bin/cfa4-qt"})
        with self.assertRaisesRegex(audit.AuditError, "missing required entries.*cfa4-qt"):
            audit.verify_tarball(path, VERSION)

    def test_reject_tarball_version_drift(self):
        path = self.dist / self.names[3]
        self.make_tar(path, wrong_version=True)
        with self.assertRaisesRegex(audit.AuditError, "AppStream version"):
            audit.verify_tarball(path, VERSION)

    def test_reject_path_traversal_in_tarball(self):
        path = self.dist / self.names[3]
        self.make_tar(path, unsafe=True)
        with self.assertRaisesRegex(audit.AuditError, "unsafe"):
            audit.verify_tarball(path, VERSION)

    def test_reject_tarball_without_ffmpeg(self):
        path = self.dist / self.names[3]
        self.make_tar(path, remove={f"{audit.FFMPEG_DIR}/lib/libavcodec.so.62"})
        with self.assertRaisesRegex(audit.AuditError, f"lacks FFmpeg {re.escape(audit.FFMPEG_VERSION)} lib/libavcodec"):
            audit.verify_tarball(path, VERSION)

    def test_reject_tarball_without_ffmpeg_licence(self):
        path = self.dist / self.names[3]
        self.make_tar(path, remove={f"{audit.FFMPEG_DIR}/share/doc/ffmpeg/BUILDINFO"})
        with self.assertRaisesRegex(audit.AuditError, "licence/source file"):
            audit.verify_tarball(path, VERSION)

    def test_reject_patent_restricted_codec_in_base_tarball(self):
        path = self.dist / self.names[3]
        self.make_tar(path, extra={f"{audit.FFMPEG_DIR}/lib/libx264.so.164"})
        with self.assertRaisesRegex(audit.AuditError, "patent-restricted"):
            audit.verify_tarball(path, VERSION)

    def test_vvc_components_are_forbidden_in_every_base_package(self):
        """VVC-TEST-019: libvvdec, libvvenc, the helper and /opt/cfa4/vvc fail the base tarball, .deb and AppImage."""
        for bad in (f"{audit.FFMPEG_DIR}/lib/libvvdec.so.3", f"{audit.FFMPEG_DIR}/lib/libvvenc.so.1.13",
                    "bin/cfa4-vvc-decode", "opt/cfa4/vvc/lib/x"):
            with self.subTest(bad=bad):
                path = self.dist / self.names[3]
                self.make_tar(path, extra={bad})
                with self.assertRaisesRegex(audit.AuditError, "patent-restricted"):
                    audit.verify_tarball(path, VERSION)
        names = {f"{audit.FFMPEG_DEB_DIR}/{n}" for n in (
            "lib/libavcodec.so.62", "lib/libavformat.so.62", "lib/libavutil.so.60", *audit.FFMPEG_DOCS)}
        for bad in ("usr/lib/libvvdec.so.3", "usr/lib/libvvenc.so.1", "opt/cfa4/vvc/bin/cfa4-vvc-decode"):
            with self.subTest(deb=bad), self.assertRaisesRegex(audit.AuditError, "patent-restricted"):
                audit.verify_ffmpeg(names | {bad}, audit.FFMPEG_DEB_DIR, ".deb")
        if HAVE_SQUASHFS:
            path = self.dist / self.names[1]
            self.make_appimage(path, extra={"usr/lib/libvvdec.so.3"})
            with self.assertRaisesRegex(audit.AuditError, "patent-restricted"):
                audit.verify_appimage(path)

    def test_flatpak_manifest_with_vvc_component_fails(self):
        root = Path(self.tmp.name) / "repo-vvc"
        target = root / "packaging/linux/flatpak"
        target.mkdir(parents=True)
        for name, lines in audit.FLATPAK_MANIFEST_LINES.items():
            (target / name).write_text("\n".join(lines) + "\n- /opt/cfa4/vvc/bin/cfa4-vvc-decode", encoding="utf-8")
        with self.assertRaisesRegex(audit.AuditError, "VVC components"):
            audit.verify_flatpak_manifests(root)

    def test_ffmpeg_check_accepts_deb_layout(self):
        names = {f"{audit.FFMPEG_DEB_DIR}/{n}" for n in (
            "lib/libavcodec.so.62", "lib/libavformat.so.62", "lib/libavutil.so.60", *audit.FFMPEG_DOCS)}
        audit.verify_ffmpeg(names, audit.FFMPEG_DEB_DIR, ".deb")
        with self.assertRaisesRegex(audit.AuditError, "patent-restricted"):
            audit.verify_ffmpeg(names | {f"{audit.FFMPEG_DEB_DIR}-restricted/lib/libavcodec.so.62"},
                                audit.FFMPEG_DEB_DIR, ".deb")

    def test_reject_other_cpu_architecture_in_appimage(self):
        path = self.dist / self.names[1]
        elf = bytearray(path.read_bytes())
        elf[18:20] = (183).to_bytes(2, "little")
        path.write_bytes(elf)
        with self.assertRaisesRegex(audit.AuditError, "not x86_64"):
            audit.verify_appimage(path)

    def test_reject_non_deb_magic(self):
        (self.dist / self.names[0]).write_bytes(b"WRONG")
        with self.assertRaisesRegex(audit.AuditError, "invalid .deb"):
            audit.verify_deb(self.dist / self.names[0], VERSION)


class RestrictedSbomTests(unittest.TestCase):
    """SECURITY-001 C6: the SBOM of cfa4-restricted-extras is checked against the pinned FFmpeg
    and against the content of the packaged files."""

    FILE = "opt/cfa4/vvc/bin/h"
    DOC = f"opt/cfa4/ffmpeg-{audit.FFMPEG_VERSION}-restricted/share/doc/ffmpeg/BUILDINFO"
    ACTUAL = {FILE: "0" * 64, DOC: "1" * 64}

    def sbom(self, drop: str | None = None, hashes: dict | None = None) -> str:
        env = {k.strip(): v.strip() for k, _, v in
               (line.partition("=") for line in (audit.ROOT / "packaging/ffmpeg-version.env").read_text().splitlines())}
        components = [
            {"bom-ref": f"pkg:generic/ffmpeg@{audit.FFMPEG_VERSION}", "name": "ffmpeg",
             "hashes": [{"alg": "SHA-256", "content": env["CFA4_FFMPEG_SOURCE_SHA256"]}]},
            {"bom-ref": "pkg:deb/ubuntu/libx264-165", "name": "x264"},
            {"bom-ref": "pkg:deb/ubuntu/libx265-209", "name": "x265"},
            {"bom-ref": "pkg:generic/vvdec@0", "name": "vvdec"},
        ]
        for path, digest in (hashes or self.ACTUAL).items():
            components.append({"bom-ref": f"file:/{path}", "type": "file", "name": f"/{path}",
                               "hashes": digest if isinstance(digest, list) else [{"alg": "SHA-256", "content": digest}]})
        components = [c for c in components if c["name"] != drop]
        return json.dumps({"bomFormat": "CycloneDX", "components": components})

    def test_complete_sbom_passes(self):
        audit.check_restricted_sbom(self.sbom(), self.ACTUAL)

    def test_missing_component_fails(self):
        for name in ("ffmpeg", "x264", "x265", "vvdec"):
            with self.subTest(name), self.assertRaisesRegex(audit.AuditError, "lacks"):
                audit.check_restricted_sbom(self.sbom(drop=name), {})

    def test_unhashed_shipped_file_fails(self):
        with self.assertRaisesRegex(audit.AuditError, "no SHA-256"):
            audit.check_restricted_sbom(self.sbom(), {**self.ACTUAL, "opt/cfa4/vvc/lib/libvvdec.so.3": "2" * 64})

    def test_ffmpeg_documents_are_covered(self):
        only_lib = {self.FILE: "0" * 64}
        with self.assertRaisesRegex(audit.AuditError, "no SHA-256"):
            audit.check_restricted_sbom(self.sbom(hashes=only_lib), self.ACTUAL)

    def test_wrong_hash_fails(self):
        with self.assertRaisesRegex(audit.AuditError, "differs from the packaged file"):
            audit.check_restricted_sbom(self.sbom(), {**self.ACTUAL, self.FILE: "3" * 64})

    def test_only_a_real_sha256_counts(self):
        sha1 = [{"alg": "SHA-1", "content": "a" * 40}]
        bad = [{"alg": "SHA-256", "content": "xyz"}]
        for name, entry in (("sha1", sha1), ("malformed", bad)):
            with self.subTest(name), self.assertRaisesRegex(audit.AuditError, "no SHA-256"):
                audit.check_restricted_sbom(self.sbom(hashes={**self.ACTUAL, self.FILE: entry}), self.ACTUAL)

    def test_not_cyclonedx_fails(self):
        with self.assertRaisesRegex(audit.AuditError, "not a valid CycloneDX"):
            audit.check_restricted_sbom("{}", {})


@unittest.skipUnless(shutil.which("dpkg-deb"), "dpkg-deb is not installed")
class RestrictedDebTests(unittest.TestCase):
    """verify_restricted_deb on a real (synthetic) .deb: fields, files and the SBOM against the content."""

    def build(self, *, tamper: bool = False, version: str = VERSION, arch: str = "amd64", drop_vvc: str = "") -> Path:
        work = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, work, True)
        root = work / "pkg"
        restricted = root / f"opt/cfa4/ffmpeg-{audit.FFMPEG_VERSION}-restricted"
        files = {f"lib/{name}": name.encode() for name in ("libavcodec.so.62", "libavformat.so.62", "libavutil.so.60")}
        files["share/doc/ffmpeg/BUILDINFO"] = b"buildinfo"
        for name, data in files.items():
            (restricted / name).parent.mkdir(parents=True, exist_ok=True)
            (restricted / name).write_bytes(data)
        digests = {f"opt/cfa4/ffmpeg-{audit.FFMPEG_VERSION}-restricted/{n}": hashlib.sha256(d).hexdigest()
                   for n, d in files.items()}
        # the VVdeC helper, library and licence (stage-vvc.sh layout); `drop_vvc` leaves one of them out
        for name in (*audit.VVC_EXTRAS_FILES, f"{audit.VVC_EXTRAS_LIB}3"):
            if name == drop_vvc:
                continue
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(name.encode())
            if name.startswith("opt/cfa4/"):
                digests[name] = hashlib.sha256(name.encode()).hexdigest()
        env = {k.strip(): v.strip() for k, _, v in
               (line.partition("=") for line in (audit.ROOT / "packaging/ffmpeg-version.env").read_text().splitlines())}
        components = [
            {"bom-ref": f"pkg:generic/ffmpeg@{audit.FFMPEG_VERSION}", "name": "ffmpeg",
             "hashes": [{"alg": "SHA-256", "content": env["CFA4_FFMPEG_SOURCE_SHA256"]}]},
            {"bom-ref": "x264", "name": "x264"}, {"bom-ref": "x265", "name": "x265"}, {"bom-ref": "vvdec", "name": "vvdec"},
        ] + [{"bom-ref": f"file:/{n}", "type": "file", "name": f"/{n}",
              "hashes": [{"alg": "SHA-256", "content": "0" * 64 if tamper else d}]} for n, d in digests.items()]
        sbom = root / audit.RESTRICTED_SBOM
        sbom.parent.mkdir(parents=True, exist_ok=True)
        sbom.write_text(json.dumps({"bomFormat": "CycloneDX", "components": components}), encoding="utf-8")
        (root / "DEBIAN").mkdir()
        (root / "DEBIAN/control").write_text(
            f"Package: cfa4-restricted-extras\nVersion: {version}-1\nArchitecture: {arch}\n"
            "Maintainer: t <t@example.org>\nDescription: test\n", encoding="utf-8")
        deb = work / "extras.deb"
        subprocess.run(["dpkg-deb", "--root-owner-group", "-b", str(root), str(deb)], check=True, capture_output=True)
        return deb

    def test_matching_package_passes(self):
        audit.verify_restricted_deb(self.build(), VERSION)

    def test_tampered_file_hash_fails(self):
        with self.assertRaisesRegex(audit.AuditError, "differs from the packaged file"):
            audit.verify_restricted_deb(self.build(tamper=True), VERSION)

    def test_vvc_decoder_is_required_in_the_extras(self):
        """VVC-TEST-020 (positive check): each missing VVdeC file fails the extras .deb."""
        for name in (*audit.VVC_EXTRAS_FILES, f"{audit.VVC_EXTRAS_LIB}3"):
            with self.subTest(name=name), self.assertRaisesRegex(audit.AuditError, "H.266/VVC decoder files"):
                audit.verify_restricted_deb(self.build(drop_vvc=name), VERSION)

    def test_wrong_version_or_architecture_fails(self):
        with self.assertRaisesRegex(audit.AuditError, "Version"):
            audit.verify_restricted_deb(self.build(version="9.9.9"), VERSION)
        with self.assertRaisesRegex(audit.AuditError, "Architecture"):
            audit.verify_restricted_deb(self.build(arch="arm64"), VERSION)


if __name__ == "__main__":
    unittest.main()
