#!/usr/bin/env python3
"""Validate CFA4 local candidate artifacts without publishing or installing packages.

This is a package-structure/checksum gate, not a clean-install or license gate. It lists the
real contents of the .deb (dpkg-deb) and of the AppImage (its squashfs, with unsquashfs, without
running it) and requires the licence and attribution files in each (#220).
The Flatpak bundle's internal ref and the AppImage runtime are tested in F5.
"""
from __future__ import annotations

import argparse
import hashlib
import io
import json
import re
import subprocess
import sys
import tarfile
import tomllib
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
APP_ID = "io.github.ubuntuokos.cfa4"
FORMATS = ("deb", "AppImage", "flatpak", "tar.gz")
def pinned_ffmpeg_version(root: Path = Path(__file__).resolve().parents[2]) -> str:
    """CFA4_FFMPEG_VERSION from packaging/ffmpeg-version.env, the one place it is set (CFA4-FFMPEG-9.1-001 R1)."""
    path = root / "packaging" / "ffmpeg-version.env"
    for line in path.read_text(encoding="utf-8").splitlines():
        name, sep, value = line.partition("=")
        if sep and name.strip() == "CFA4_FFMPEG_VERSION":
            return value.strip()
    raise KeyError(f"CFA4_FFMPEG_VERSION is not set in {path}")


# CFA4's FFmpeg (ADR 0005 step 4): in /opt/cfa4 in the .deb, beside the binaries elsewhere.
FFMPEG_VERSION = pinned_ffmpeg_version()
FFMPEG_DIR = f"lib/cfa4/ffmpeg-{FFMPEG_VERSION}"
FFMPEG_DEB_DIR = f"opt/cfa4/ffmpeg-{FFMPEG_VERSION}"
FFMPEG_REQUIRED = ("lib/libavcodec.so.", "lib/libavformat.so.", "lib/libavutil.so.")
# AMF-LICENSE.txt: the MIT licence of the AMD AMF SDK headers the build uses (CFA4-FFMPEG-9.1-001 D2).
FFMPEG_DOCS = ("share/doc/ffmpeg/BUILDINFO", "share/doc/ffmpeg/COPYING.GPLv3", "share/doc/ffmpeg/LICENSE.md",
               "share/doc/ffmpeg/AMF-LICENSE.txt")
# Patent-restricted libraries belong only in cfa4-restricted-extras (docs/licensing.md §7).
# VVC-07a (CFA4-VVC-PLAN-001 v1.3 §14.1): the H.266/VVC decoder and encoder components too (ADR 0013).
RESTRICTED = re.compile(r"(^|/)libx26[45]\.so|(^|/)libvv(dec|enc)\.so|(^|/)cfa4-vvc-decode$|(^|/)opt/cfa4/vvc(/|$)")
# What the cfa4-restricted-extras .deb must carry for VVC decoding (stage-vvc.sh, nfpm-restricted.yaml). libvvenc is
# not required yet: its packaging is VVC-07f (it arrives with VVC-03), and the base packages forbid it already.
VVC_EXTRAS_FILES = (
    "opt/cfa4/vvc/bin/cfa4-vvc-decode",
    "usr/share/doc/cfa4-restricted-extras/vvdec/LICENSE.txt",
)
VVC_EXTRAS_LIB = "opt/cfa4/vvc/lib/libvvdec.so."
# The AppImage's and the Flatpak's own PySide6 / Qt 6 (stage-pyside6.py) and its licences.
PYSIDE6_DIR = "usr/lib/cfa4/pyside6"
PYSIDE6_DOCS = ("LICENSE.LGPL-3.0", "LICENSE.LGPL-2.1", "PYSIDE6-QT-NOTICE.txt")
# CFA4's own DCP-o-matic (plan CFA4-DCPOMATIC-001 D9, packaging/linux/stage-dcpomatic.sh): only in the
# .deb, in a private folder off PATH, with no .desktop file, icon or man page of its own.
DCPOMATIC_DIR = "usr/lib/cfa4/dcpomatic"
DCPOMATIC_TOOLS = ("dcpomatic2_create", "dcpomatic2_cli", "dcpomatic2_kdm_cli", "dcpomatic2_openssl")
DCPOMATIC_REQUIRED = (
    *(f"bin/{tool}" for tool in DCPOMATIC_TOOLS),
    *DCPOMATIC_TOOLS,
    "lib/libdcp-1.0.so",
    "share/libdcp/tags/",
    "share/dcpomatic2/LiberationSans-Regular.ttf",
    "share/doc/BUILDINFO",
    "share/doc/dcpomatic/COPYING",
    "share/doc/libdcp/COPYING",
    "share/doc/asdcplib/COPYING",
    "share/doc/openssl/",
)


# The GPL source of that DCP-o-matic (stage-dcpomatic.sh --source-out), released and checksummed next
# to the packages (CFA4-DCPOMATIC-002 K5, N6). Its release and its pinned commits come from
# scripts/dev/build-dcpomatic.sh, the one place they are pinned.
DCPOMATIC_BUILD_SCRIPT = "scripts/dev/build-dcpomatic.sh"
DCPOMATIC_PIN = re.compile(r"^ *fetch ([a-z0-9_-]+) (\S+) ([0-9a-f]{40})\b", re.MULTILINE)
DCPOMATIC_SOURCE_SCRIPTS = ("build-dcpomatic.sh", "stage-dcpomatic.sh")
DCPOMATIC_BUILDINFO_MAX = 1 << 20


def dcpomatic_version(root: Path = ROOT) -> str:
    text = (root / DCPOMATIC_BUILD_SCRIPT).read_text(encoding="utf-8")
    match = re.search(r"^DCPOMATIC_VERSION=([0-9]+\.[0-9]+\.[0-9]+)$", text, re.MULTILINE)
    if match is None:
        raise AuditError(f"no DCPOMATIC_VERSION in {DCPOMATIC_BUILD_SCRIPT}")
    return match.group(1)


def dcpomatic_pins(root: Path = ROOT) -> dict[str, tuple[str, str]]:
    """component -> (commit, url), as build-dcpomatic.sh fetches them."""
    pins = {name: (commit, url) for name, url, commit in
            DCPOMATIC_PIN.findall((root / DCPOMATIC_BUILD_SCRIPT).read_text(encoding="utf-8"))}
    if "dcpomatic" not in pins or "libdcp" not in pins:
        raise AuditError(f"could not read the pinned DCP-o-matic sources from {DCPOMATIC_BUILD_SCRIPT}")
    return pins


def dcpomatic_source_name(version: str, root: Path = ROOT) -> str:
    return f"cfa4-{version}-dcpomatic-{dcpomatic_version(root)}-source.tar.gz"


def verify_dcpomatic_source(path: Path, root: Path = ROOT) -> None:
    """The source tarball holds every pinned component in its own folder, the two scripts that built
    and staged it (the ones of this checkout), and a BUILDINFO naming exactly the pinned commits."""
    release = dcpomatic_version(root)
    pins = dcpomatic_pins(root)
    top = f"dcpomatic-{release}-cfa4-source"
    with tarfile.open(path, "r:gz") as archive:
        files: dict[str, tarfile.TarInfo] = {}
        folders: set[str] = set()
        for member in archive.getmembers():
            parts = Path(member.name).parts
            if not parts or parts[0] != top or ".." in parts or member.name.startswith("/"):
                raise AuditError(f"unsafe or unrelated member in the DCP-o-matic source: {member.name}")
            if len(parts) > 1:
                folders.add(parts[1])
            if member.isfile():
                files["/".join(parts[1:])] = member

        def read(name: str) -> bytes:
            member = files.get(name)
            if member is None or member.size > DCPOMATIC_BUILDINFO_MAX:
                raise AuditError(f"the DCP-o-matic source lacks {name} (or it is too large)")
            stream = archive.extractfile(member)
            if stream is None:
                raise AuditError(f"cannot read {name} in the DCP-o-matic source")
            return stream.read(DCPOMATIC_BUILDINFO_MAX)

        missing = sorted(name for name in pins if name not in folders)
        if missing:
            raise AuditError(f"the DCP-o-matic source lacks the pinned components {missing}")
        here_scripts = (root / DCPOMATIC_BUILD_SCRIPT, root / "packaging/linux/stage-dcpomatic.sh")
        for script, here in zip(DCPOMATIC_SOURCE_SCRIPTS, here_scripts, strict=True):
            if read(script) != here.read_bytes():
                raise AuditError(f"the DCP-o-matic source's {script} is not this checkout's")
        listed: dict[str, str] = {}
        for line in read("BUILDINFO").decode("utf-8", "replace").splitlines():
            fields = line.split()
            if len(fields) == 3 and re.fullmatch(r"[0-9a-f]{40}", fields[1]):
                listed[fields[0]] = fields[1]
        wanted = {name: commit for name, (commit, _) in pins.items()}
        if listed != wanted:
            raise AuditError(f"the DCP-o-matic source's BUILDINFO commits differ from the pins: {listed}")


def package_docs(root: Path = ROOT) -> tuple[str, ...]:
    """The licence/attribution files every package carries in share/doc/cfa4
    (scripts/ci/check-package-docs.sh, the same list)."""
    fonts = sorted(path.name for path in (root / "assets/fonts").glob("OFL-*.txt"))
    return ("LICENSE", "NOTICE", "ATTRIBUTION.md", "LICENSE-MIT", "LICENSE-APACHE",
            "LICENSE-logo.txt", "copyright", "THIRD-PARTY-LICENSES.txt", "cfa4.cdx.json", *fonts)


class AuditError(ValueError):
    pass


def repo_version(root: Path = ROOT) -> str:
    data = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
    version = data["workspace"]["package"]["version"]
    if not isinstance(version, str) or not re.fullmatch(r"[0-9A-Za-z][0-9A-Za-z.+-]*", version):
        raise AuditError("invalid Cargo.toml workspace package version")
    return version


def expected_names(version: str) -> tuple[str, ...]:
    prefix = f"cfa4-{version}-linux-x86_64"
    return tuple(f"{prefix}.{extension}" for extension in FORMATS)


def file_digest(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as src:
        for block in iter(lambda: src.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def verify_checksums(dist: Path, names: tuple[str, ...]) -> dict[str, str]:
    checksum_file = dist / "SHA256SUMS"
    try:
        lines = checksum_file.read_text(encoding="ascii").splitlines()
    except (OSError, UnicodeError) as exc:
        raise AuditError(f"missing or invalid SHA256SUMS: {exc}") from exc
    received: dict[str, str] = {}
    for line in lines:
        match = re.fullmatch(r"([0-9a-f]{64})  ([^/\\]+)", line)
        if match is None:
            raise AuditError("invalid SHA256SUMS entry")
        sha, name = match.groups()
        if name in received:
            raise AuditError(f"duplicate checksum entry: {name}")
        received[name] = sha
    if set(received) != set(names):
        raise AuditError(f"wrong artifact names in SHA256SUMS: {sorted(received)}")
    for name in names:
        path = dist / name
        if not path.is_file() or path.is_symlink() or not path.stat().st_size:
            raise AuditError(f"missing, empty or unsafe package: {name}")
        actual = file_digest(path)
        if actual != received[name]:
            raise AuditError(f"SHA256 mismatch: {name}")
    return received


def verify_ffmpeg(names: set[str], base: str, package: str) -> None:
    """The FFmpeg libraries (FFMPEG_VERSION) and their licences under `base`, and no restricted codec."""
    for prefix in FFMPEG_REQUIRED:
        if not any(name.startswith(f"{base}/{prefix}") for name in names):
            raise AuditError(f"{package} lacks FFmpeg {FFMPEG_VERSION} {prefix}* in {base}")
    for doc in FFMPEG_DOCS:
        if f"{base}/{doc}" not in names:
            raise AuditError(f"{package} lacks the FFmpeg licence/source file {base}/{doc}")
    restricted = sorted(name for name in names if RESTRICTED.search(name))
    if restricted or any("-restricted/" in name for name in names):
        raise AuditError(f"{package} contains patent-restricted codecs: {restricted}")


def verify_dcpomatic(names: set[str], package: str) -> None:
    """D9: the DCP-o-matic tools, libraries, data and licences in DCPOMATIC_DIR, and nothing that
    starts DCP-o-matic outside CFA4 (PATH, menu, icon, man page)."""
    for entry in DCPOMATIC_REQUIRED:
        path = f"{DCPOMATIC_DIR}/{entry}"
        if not any(name == path or (path.endswith((".", "/")) and name.startswith(path)) for name in names):
            raise AuditError(f"{package} lacks DCP-o-matic {path}")
    exposed = sorted(
        name for name in names
        if "dcpomatic" in name.lower() and not name.startswith(DCPOMATIC_DIR + "/")
        and not name.startswith("usr/lib/cfa4/python/")
    )
    if exposed:
        raise AuditError(f"{package} exposes DCP-o-matic outside {DCPOMATIC_DIR}: {exposed}")


def verify_docs(sizes: dict[str, int], base: str, package: str) -> None:
    """Every licence/attribution file, non-empty, in `base` (a share/doc/cfa4 directory)."""
    missing = [doc for doc in package_docs() if sizes.get(f"{base}/{doc}", 0) <= 0]
    if missing:
        raise AuditError(f"{package} lacks licence/attribution files in {base}: {missing}")


def verify_launcher_is_qt(sizes: dict[str, int], bindir: str, package: str) -> None:
    """Q4.3 (owner 2026-11-12, 2026-11-14): `cfa4` is a copy of the Qt GUI's launcher, never the
    egui editor. A listing gives sizes only: the launcher is a small script of the same size as
    `cfa4-qt`, the editor a native program of many megabytes."""
    cfa4, qt = sizes.get(f"{bindir}/cfa4", 0), sizes.get(f"{bindir}/cfa4-qt", 0)
    if cfa4 != qt:
        raise AuditError(f"{package} {bindir}/cfa4 is not the Qt GUI launcher ({cfa4} bytes, cfa4-qt {qt}); "
                         "the egui editor must not ship")


def repo_catalogs(root: Path = ROOT) -> tuple[str, ...]:
    """The translation catalogs of the checkout (`i18n/<code>.tsv`); every package carries all of them."""
    return tuple(sorted(path.name for path in (root / "i18n").glob("*.tsv")))


def verify_surface_runtime(sizes: dict[str, int], bindir: str, pythondir: str, package: str,
                           catalogs: tuple[str, ...] | None = None) -> None:
    """AC-12 (plan CFA4-HW-CONTROL-SURFACES-001, 13.8.1): what the Controllers page needs is in the
    package: `cfa4-cli` (its `surfaces --adapter <family>` is the adapter child process) and every
    translation catalog under `<pythondir>/cfa4_qt/i18n`. A missing file stops the build."""
    wanted = repo_catalogs() if catalogs is None else catalogs
    if not wanted or "hu.tsv" not in wanted:
        raise AuditError("the checkout has no i18n/hu.tsv: the package check has nothing to compare")
    if sizes.get(f"{bindir}/cfa4-cli", 0) <= 0:
        raise AuditError(f"{package} lacks {bindir}/cfa4-cli (the adapter child process: cfa4-cli surfaces --adapter)")
    missing = [name for name in wanted if sizes.get(f"{pythondir}/cfa4_qt/i18n/{name}", 0) <= 0]
    if missing:
        raise AuditError(f"{package} lacks translation catalogs in {pythondir}/cfa4_qt/i18n: {missing}")


def repo_profiles(root: Path = ROOT) -> dict[str, bytes]:
    """The built-in control-surface profiles of the checkout (`crates/engine/profiles/<id>.json`)."""
    return {path.name: path.read_bytes() for path in sorted((root / "crates/engine/profiles").glob("*.json"))}


def verify_surface_profiles(sizes: dict[str, int], base: str, package: str,
                            profiles: dict[str, bytes] | None = None, read=None) -> None:
    """CFA4-CONTROL-SURFACE-001 F2-B2 (plan 10.4): `<base>` holds exactly the built-in profile files of
    the checkout, each with the source's size, and (where `read(name)` gives the packaged bytes) its
    SHA-256. A missing, extra or changed file stops the build."""
    wanted = repo_profiles() if profiles is None else profiles
    if not wanted:
        raise AuditError("the checkout has no crates/engine/profiles/*.json: the package check has nothing to compare")
    prefix = base + "/"
    present = {name[len(prefix):] for name in sizes if name.startswith(prefix) and "/" not in name[len(prefix):]}
    if present != set(wanted):
        raise AuditError(f"{package} {base}: missing {sorted(set(wanted) - present)}, "
                         f"unexpected {sorted(present - set(wanted))}")
    for name, content in wanted.items():
        if sizes.get(prefix + name, 0) != len(content):
            raise AuditError(f"{package} {base}/{name}: size {sizes.get(prefix + name, 0)} != source {len(content)}")
        if read is not None and hashlib.sha256(read(prefix + name)).hexdigest() != hashlib.sha256(content).hexdigest():
            raise AuditError(f"{package} {base}/{name}: SHA-256 differs from the source file")


# What each Flatpak manifest must still do: the bundle copies the tarball's Python tree (with its
# catalogs) and cfa4-cli; the from-source manifest copies the catalogs itself.
FLATPAK_MANIFEST_LINES = {
    "io.github.ubuntuokos.cfa4.bundle.yml": ("install -Dm755 bin/cfa4-cli /app/bin/cfa4-cli",
                                             "cp -R lib/cfa4/python lib/cfa4/pyside6 /app/lib/cfa4/",
                                             # the credits entry and MIME types, as in every format (C25d)
                                             "/app/share/applications/io.github.ubuntuokos.cfa4.credits.desktop",
                                             "cp -R share/icons/hicolor /app/share/icons/",
                                             "/app/share/mime/packages/io.github.ubuntuokos.cfa4.xml",
                                             "cp -R share/cfa4/control-surfaces /app/share/cfa4/"),
    "io.github.ubuntuokos.cfa4.yml": ("install -Dm755 target/release/cfa4-cli /app/bin/cfa4-cli",
                                      "cp i18n/*.tsv i18n/*.tsv.attribution /app/lib/cfa4/python/cfa4_qt/i18n/",
                                      "/app/share/applications/io.github.ubuntuokos.cfa4.credits.desktop",
                                      "cp -R assets/credits/hicolor /app/share/icons/",
                                      "/app/share/mime/packages/io.github.ubuntuokos.cfa4.xml",
                                      "install -m644 crates/engine/profiles/*.json /app/share/cfa4/control-surfaces/"),
}

# CFA4-TITLE-CREDITS-001 1.1 §18 (C25d, L-15, L-18): every format carries the credits entry
# that opens .cfa4credits / .cfa4credtpl in the Qt GUI; the tarball's is read: it starts
# cfa4-qt --credits, is in the menus with its own icon (§19.4 C23a), claims the two credits types
# and has its name in Hungarian and Spanish (L-18 (1): hu/en/es).
CREDITS_ENTRY = f"share/applications/{APP_ID}.credits.desktop"
CREDITS_ICON = f"share/icons/hicolor/scalable/apps/{APP_ID}.credits.svg"
CREDITS_TYPES = "MimeType=application/x-cfa4-credits;application/x-cfa4-credits-template;"
CREDITS_LANGUAGES = ("hu", "es")


def verify_credits_entry(text: str, package: str) -> None:
    keys = {}
    for line in text.splitlines():
        key, sep, value = line.partition("=")
        if sep:
            keys[key.strip()] = value.strip()
    if not re.search(r"cfa4-qt\"? --credits %f$", keys.get("Exec", "")) or CREDITS_TYPES not in text:
        raise AuditError(f"{package} credits entry does not open the credits types in cfa4-qt")
    if keys.get("NoDisplay", "false") != "false" or keys.get("Icon") != f"{APP_ID}.credits":
        raise AuditError(f"{package} credits entry is hidden from the menus or lacks its own icon")
    missing = [lang for lang in ("", *CREDITS_LANGUAGES) if not keys.get(f"Name[{lang}]" if lang else "Name")]
    if missing:
        raise AuditError(f"{package} credits entry lacks its name in: {[lang or 'en' for lang in missing]}")


FLATPAK_FORBIDDEN = ("libvvdec", "libvvenc", "cfa4-vvc-decode", "/opt/cfa4/vvc")


def verify_flatpak_manifests(root: Path = ROOT) -> None:
    """The Flatpak is not built here: its two manifests are read for the lines that bring
    `cfa4-cli` and the catalogs into the app."""
    for name, lines in FLATPAK_MANIFEST_LINES.items():
        path = root / "packaging/linux/flatpak" / name
        try:
            text = path.read_text(encoding="utf-8")
        except OSError as exc:
            raise AuditError(f"Flatpak manifest unreadable: {path}: {exc}") from exc
        missing = [line for line in lines if line not in text]
        if missing:
            raise AuditError(f"Flatpak manifest {name} no longer has: {missing}")
        # VVC-07a: the Flatpak never carries the H.266/VVC components (extras are .deb only, plan §14.2)
        found = sorted(token for token in FLATPAK_FORBIDDEN if token in text)
        if found:
            raise AuditError(f"Flatpak manifest {name} names patent-restricted VVC components: {found}")

SHOTCUT_SCOPE_SOURCES = (
    "packaging/linux/io.github.ubuntuokos.cfa4.mime.xml",
    "packaging/linux/io.github.ubuntuokos.cfa4.desktop",
    "packaging/linux/io.github.ubuntuokos.cfa4.credits.desktop",
    "packaging/linux/nfpm.yaml",
)
# a foreign project format the package must not claim (CS-3) and the MLT tools it must not need (CS-4)
FOREIGN_FORMAT = re.compile(r"\*\.(mlt|kdenlive)\b|application/(x-)?(mlt|kdenlive)|\bmelt\b|libmlt", re.IGNORECASE)


def verify_shotcut_scope(names: set[str], package: str) -> None:
    """Plan CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001 13.5 (CS-4, CS-6): the package carries no `melt`
    or MLT library (it is only a test oracle) and none of the Shotcut test fixtures or their
    generator script."""
    stray = sorted(
        name for name in names
        if Path(name).name in ("melt", "mlt-melt") or Path(name).name.startswith("libmlt")
        or "tests/data/shotcut" in name or Path(name).name == "sc5-make-fixtures.sh"
    )
    if stray:
        raise AuditError(f"{package} carries Shotcut/MLT test or oracle files: {stray}")


def verify_shotcut_scope_sources(root: Path = ROOT) -> None:
    """CS-3 and CS-4: the MIME definition, the `.desktop` files and `nfpm.yaml` neither claim
    `.mlt`/`.kdenlive` (a Shotcut project is imported through the menu, not registered) nor name
    `melt`/MLT as a dependency."""
    for rel in SHOTCUT_SCOPE_SOURCES:
        try:
            text = (root / rel).read_text(encoding="utf-8")
        except OSError as exc:
            raise AuditError(f"packaging source unreadable: {rel}: {exc}") from exc
        found = sorted({match.group(0) for line in text.splitlines()
                        if not line.lstrip().startswith("#") for match in FOREIGN_FORMAT.finditer(line)})
        if found:
            raise AuditError(f"{rel} claims a foreign project format or an MLT dependency: {found}")


def parse_listing(listing: str, strip: str) -> dict[str, int]:
    """Regular files and links of a `dpkg-deb --contents` / `unsquashfs -lls` listing
    ("-rw-r--r-- root/root 1234 2026-11-08 07:00 ./usr/bin/cfa4"), relative to `strip`, with their
    sizes (a link counts as non-empty)."""
    entries: dict[str, int] = {}
    for line in listing.splitlines():
        fields = line.split(None, 5)
        if len(fields) < 6 or fields[0][:1] not in ("-", "l"):
            continue
        name = fields[5].split(" -> ", 1)[0] if fields[0].startswith("l") else fields[5]
        if not name.startswith(strip):
            raise AuditError(f"unexpected package entry: {name}")
        name = name[len(strip):]
        if not name or ".." in Path(name).parts:
            raise AuditError(f"unsafe package entry: {fields[5]}")
        try:
            size = int(fields[2])
        except ValueError as exc:
            raise AuditError(f"unreadable package listing line: {line}") from exc
        entries[name] = max(size, 1) if fields[0].startswith("l") else size
    return entries


def verify_tarball(path: Path, version: str) -> None:
    folder = f"cfa4-{version}-linux-x86_64"
    required = {
        "install.sh",
        "bin/cfa4",
        "bin/cfa4-cli",
        "bin/cfa4-qt",
        f"share/applications/{APP_ID}.desktop",
        CREDITS_ENTRY,
        CREDITS_ICON,
        f"share/mime/packages/{APP_ID}.xml",
        f"share/metainfo/{APP_ID}.metainfo.xml",
        f"share/icons/hicolor/scalable/apps/{APP_ID}.svg",
    }
    with tarfile.open(path, "r:gz") as archive:
        files = {}
        for member in archive.getmembers():
            name = member.name
            parts = Path(name).parts
            if not parts or parts[0] != folder or ".." in parts or name.startswith("/"):
                raise AuditError(f"unsafe or unrelated tar member: {name}")
            if member.issym() or member.islnk():
                raise AuditError(f"unexpected tar link: {name}")
            if member.isfile():
                relative = "/".join(parts[1:])
                if relative in files:
                    raise AuditError(f"duplicate tar member: {relative}")
                files[relative] = member
        missing = required - files.keys()
        if missing:
            raise AuditError(f"tarball missing required entries: {sorted(missing)}")
        verify_ffmpeg(set(files), FFMPEG_DIR, "tarball")
        verify_docs({name: member.size for name, member in files.items()}, "share/doc/cfa4", "tarball")
        verify_surface_runtime({name: member.size for name, member in files.items()}, "bin", "lib/cfa4/python", "tarball")
        verify_surface_profiles({name: member.size for name, member in files.items()}, "share/cfa4/control-surfaces",
                                "tarball", read=lambda n: (archive.extractfile(files[n]) or io.BytesIO()).read())
        verify_shotcut_scope(set(files), "tarball")
        for name in ("install.sh", "bin/cfa4", "bin/cfa4-cli", "bin/cfa4-qt"):
            if not files[name].mode & 0o111 or files[name].size == 0:
                raise AuditError(f"tarball executable invalid: {name}")
        def read(name: str) -> bytes:
            stream = archive.extractfile(files[name])
            if stream is None:
                raise AuditError(f"cannot read tar member: {name}")
            return stream.read()

        # Q4.3 (owner 2026-11-12, 2026-11-14): no package carries or starts egui; `cfa4` is a copy of
        # the Qt GUI's launcher
        if read("bin/cfa4") != read("bin/cfa4-qt"):
            raise AuditError("tarball bin/cfa4 is not the Qt GUI launcher (the egui editor must not ship)")

        desktop = read(f"share/applications/{APP_ID}.desktop").decode("utf-8")
        if "Name=CFA4" not in desktop or f"Icon={APP_ID}" not in desktop:
            raise AuditError("tar desktop entry lacks CFA4 identity")
        verify_credits_entry(read(CREDITS_ENTRY).decode("utf-8"), "tarball")
        xml = ET.fromstring(read(f"share/metainfo/{APP_ID}.metainfo.xml"))
        if xml.findtext("id") != APP_ID:
            raise AuditError("tar AppStream ID mismatch")
        release = xml.find("./releases/release")
        if release is None or release.get("version") != version:
            raise AuditError("tar AppStream version mismatch")


def verify_deb(path: Path, version: str) -> None:
    with path.open("rb") as source:
        magic = source.read(8)
    if magic != b"!<arch>\n":
        raise AuditError("invalid .deb ar magic")
    def dpkg(*args: str) -> str:
        try:
            return subprocess.check_output(
                ["dpkg-deb", *args], text=True, stderr=subprocess.STDOUT, timeout=30
            ).strip()
        except (OSError, subprocess.CalledProcessError, subprocess.TimeoutExpired) as exc:
            raise AuditError(f"dpkg-deb validation unavailable or failed: {exc}") from exc

    for field, expected in (("Package", "cfa4"), ("Architecture", "amd64")):
        actual = dpkg("--field", str(path), field)
        if actual != expected:
            raise AuditError(f".deb {field}: expected {expected}, got {actual}")
    package_version = dpkg("--field", str(path), "Version")
    if package_version not in (version, f"{version}-1"):
        raise AuditError(f".deb version mismatch: {package_version} != {version}")
    files = dpkg("--contents", str(path))
    sizes = parse_listing(files, "./")
    for entry in (
        "usr/bin/cfa4", "usr/bin/cfa4-cli", "usr/bin/cfa4-qt",
        "usr/lib/udev/rules.d/70-cfa4-surfaces.rules",
        "usr/lib/udev/rules.d/71-cfa4-deck-adapters.rules",
        "usr/lib/cfa4/python/cfa4_qt/__main__.py",
        f"usr/share/applications/{APP_ID}.desktop",
        f"usr/{CREDITS_ENTRY}",
        f"usr/{CREDITS_ICON}",
        f"usr/share/mime/packages/{APP_ID}.xml",
        f"usr/share/metainfo/{APP_ID}.metainfo.xml",
        f"usr/share/icons/hicolor/scalable/apps/{APP_ID}.svg",
    ):
        if sizes.get(entry, 0) <= 0:
            raise AuditError(f".deb missing ./{entry}")
    verify_launcher_is_qt(sizes, "usr/bin", ".deb")
    names = set(sizes)
    verify_ffmpeg(names, FFMPEG_DEB_DIR, ".deb")
    verify_dcpomatic(names, ".deb")
    verify_docs(sizes, "usr/share/doc/cfa4", ".deb")
    verify_surface_runtime(sizes, "usr/bin", "usr/lib/cfa4/python", ".deb")
    verify_surface_profiles(sizes, "usr/share/cfa4/control-surfaces", ".deb")
    verify_shotcut_scope(names, ".deb")
    # the Ubuntu archive provides PySide6 to the .deb; it never carries its own
    if any(name.startswith(PYSIDE6_DIR + "/") for name in names):
        raise AuditError(".deb bundles PySide6; it depends on python3-pyside6.* instead")
    if any(name.startswith(f"usr/{FFMPEG_DIR}") for name in names):
        raise AuditError(".deb carries the relocatable FFmpeg copy; it belongs in /opt/cfa4")
    depends = dpkg("--field", str(path), "Depends")
    if "libgstreamer1.0-0" not in depends:
        raise AuditError(f".deb Depends lacks the system libraries: {depends}")


HEX64 = re.compile(r"[0-9a-f]{64}")
RESTRICTED_SBOM = "usr/share/doc/cfa4-restricted-extras/cfa4-restricted-extras.cdx.json"


def check_restricted_sbom(text: str, actual: dict[str, str]) -> None:
    """SECURITY-001 C6: the SBOM of cfa4-restricted-extras names FFmpeg with its pinned source SHA-256,
    x264, x265 and VVdeC, and holds the SHA-256 of every file the package ships under /opt/cfa4.
    `actual` maps each regular file of the package under opt/cfa4 to the SHA-256 of its content: the
    SBOM must list every one, with that value."""
    try:
        sbom = json.loads(text)
        components = sbom["components"]
        if sbom["bomFormat"] != "CycloneDX" or not isinstance(components, list):
            raise ValueError("not a CycloneDX document")
        by_name = {c["bom-ref"]: c for c in components}
    except (ValueError, KeyError, TypeError) as exc:
        raise AuditError(f"cfa4-restricted-extras SBOM is not a valid CycloneDX document: {exc}") from exc
    source_sha = ""
    for line in (ROOT / "packaging" / "ffmpeg-version.env").read_text(encoding="utf-8").splitlines():
        name, sep, value = line.partition("=")
        if sep and name.strip() == "CFA4_FFMPEG_SOURCE_SHA256":
            source_sha = value.strip()
    ffmpeg = by_name.get(f"pkg:generic/ffmpeg@{FFMPEG_VERSION}")
    if ffmpeg is None or {"alg": "SHA-256", "content": source_sha} not in ffmpeg.get("hashes", []):
        raise AuditError(f"cfa4-restricted-extras SBOM lacks FFmpeg {FFMPEG_VERSION} with its pinned source SHA-256")
    for encoder in ("x264", "x265", "vvdec"):
        if not any(c.get("name") == encoder for c in components):
            raise AuditError(f"cfa4-restricted-extras SBOM lacks {encoder}")
    listed: dict[str, str] = {}
    for component in components:
        if component.get("type") != "file":
            continue
        for entry in component.get("hashes") or []:
            content = entry.get("content") if isinstance(entry, dict) else None
            if (isinstance(entry, dict) and entry.get("alg") == "SHA-256" and isinstance(content, str)
                    and HEX64.fullmatch(content)):
                listed[str(component.get("name", "")).lstrip("/")] = content
    unlisted = sorted(name for name in actual if name not in listed)
    if unlisted:
        raise AuditError(f"cfa4-restricted-extras SBOM has no SHA-256 for: {unlisted[:5]}")
    wrong = sorted(name for name, digest in actual.items() if listed[name] != digest)
    if wrong:
        raise AuditError(f"cfa4-restricted-extras SBOM SHA-256 differs from the packaged file: {wrong[:5]}")


def verify_vvc_extras(names: set[str], sizes: dict[str, int]) -> None:
    """VVC-07a positive check: the extras .deb carries the VVdeC helper, its library and its licence."""
    missing = [entry for entry in VVC_EXTRAS_FILES if sizes.get(entry, 0) <= 0]
    if not any(name.startswith(VVC_EXTRAS_LIB) for name in names):
        missing.append(f"{VVC_EXTRAS_LIB}*")
    if missing:
        raise AuditError(f"restricted .deb lacks the H.266/VVC decoder files: {missing}")


def verify_restricted_deb(path: Path, version: str) -> None:
    """The separate cfa4-restricted-extras .deb (built on request): its FFmpeg is the restricted build
    and its SBOM covers it (SECURITY-001 C6)."""
    def dpkg(*args: str) -> bytes:
        try:
            return subprocess.check_output(["dpkg-deb", *args], stderr=subprocess.STDOUT, timeout=60)
        except (OSError, subprocess.CalledProcessError, subprocess.TimeoutExpired) as exc:
            raise AuditError(f"dpkg-deb validation of the restricted .deb unavailable or failed: {exc}") from exc

    def field(name: str) -> str:
        return dpkg("--field", str(path), name).decode("utf-8").strip()

    if field("Package") != "cfa4-restricted-extras":
        raise AuditError(f"restricted .deb Package: expected cfa4-restricted-extras, got {field('Package')}")
    if field("Architecture") != "amd64":
        raise AuditError(f"restricted .deb Architecture: expected amd64, got {field('Architecture')}")
    # nfpm writes 0.2.0-rc.1 as 0.2.0~rc.1, release 1 (package.sh)
    expected = {f"{version}-1", f"{version.replace('-', '~', 1)}-1", version}
    if field("Version") not in expected:
        raise AuditError(f"restricted .deb Version: expected one of {sorted(expected)}, got {field('Version')}")
    sizes = parse_listing(dpkg("--contents", str(path)).decode("utf-8"), "./")
    names = set(sizes)
    restricted_dir = f"{FFMPEG_DEB_DIR}-restricted"
    for prefix in FFMPEG_REQUIRED:
        if not any(name.startswith(f"{restricted_dir}/{prefix}") for name in names):
            raise AuditError(f"restricted .deb lacks FFmpeg {FFMPEG_VERSION} {prefix}* in {restricted_dir}")
    if sizes.get(RESTRICTED_SBOM, 0) <= 0:
        raise AuditError(f"restricted .deb lacks its SBOM ./{RESTRICTED_SBOM}")
    verify_vvc_extras(names, sizes)
    # one pass over the package contents: the SBOM and the SHA-256 of every regular file under /opt/cfa4
    text = ""
    actual: dict[str, str] = {}
    try:
        with subprocess.Popen(["dpkg-deb", "--fsys-tarfile", str(path)], stdout=subprocess.PIPE) as proc:
            assert proc.stdout is not None
            with tarfile.open(fileobj=proc.stdout, mode="r|") as archive:
                for member in archive:
                    name = member.name.removeprefix("./")
                    if not member.isfile():
                        continue
                    stream = archive.extractfile(member)
                    if stream is None:
                        continue
                    if name == RESTRICTED_SBOM:
                        text = stream.read().decode("utf-8")
                    elif name.startswith("opt/cfa4/"):
                        digest = hashlib.sha256()
                        for block in iter(lambda: stream.read(1024 * 1024), b""):
                            digest.update(block)
                        actual[name] = digest.hexdigest()
    except (OSError, tarfile.TarError, UnicodeError) as exc:
        raise AuditError(f"cannot read the contents of the restricted .deb: {exc}") from exc
    check_restricted_sbom(text, actual)


def appimage_offset(path: Path) -> int:
    """Where the squashfs starts: right after the runtime ELF's section header table."""
    with path.open("rb") as file:
        elf = file.read(64)
        if len(elf) < 64 or elf[:5] != b"\x7fELF\x02" or elf[5] != 1:
            raise AuditError("AppImage is not a 64-bit little-endian ELF")
        if int.from_bytes(elf[18:20], "little") != 62:
            raise AuditError("AppImage ELF machine is not x86_64")
        shoff = int.from_bytes(elf[40:48], "little")
        shentsize = int.from_bytes(elf[58:60], "little")
        shnum = int.from_bytes(elf[60:62], "little")
        offset = shoff + shentsize * shnum
        file.seek(offset)
        if file.read(4) != b"hsqs":
            raise AuditError("AppImage carries no squashfs after its runtime")
    return offset


def verify_appimage(path: Path) -> None:
    offset = appimage_offset(path)
    try:
        listing = subprocess.check_output(
            ["unsquashfs", "-o", str(offset), "-lls", str(path)],
            text=True, stderr=subprocess.STDOUT, timeout=120,
        )
    except (OSError, subprocess.CalledProcessError, subprocess.TimeoutExpired) as exc:
        raise AuditError(f"unsquashfs listing of the AppImage unavailable or failed: {exc}") from exc
    sizes = parse_listing(listing, "squashfs-root/")
    for entry in (
        "AppRun", f"{APP_ID}.desktop", f"{APP_ID}.png", ".DirIcon",
        "usr/bin/cfa4", "usr/bin/cfa4-cli", "usr/bin/cfa4-qt",
        "usr/lib/cfa4/python/cfa4_qt/__main__.py",
        f"{PYSIDE6_DIR}/PySide6/__init__.py",
        f"usr/share/metainfo/{APP_ID}.metainfo.xml",
        f"usr/{CREDITS_ENTRY}",
        f"usr/{CREDITS_ICON}",
        f"usr/share/mime/packages/{APP_ID}.xml",
    ):
        if sizes.get(entry, 0) <= 0:
            raise AuditError(f"AppImage missing {entry}")
    verify_launcher_is_qt(sizes, "usr/bin", "AppImage")
    verify_ffmpeg(set(sizes), f"usr/{FFMPEG_DIR}", "AppImage")
    verify_docs(sizes, "usr/share/doc/cfa4", "AppImage")
    verify_surface_runtime(sizes, "usr/bin", "usr/lib/cfa4/python", "AppImage")
    verify_surface_profiles(sizes, "usr/share/cfa4/control-surfaces", "AppImage")
    verify_shotcut_scope(set(sizes), "AppImage")
    missing = [doc for doc in PYSIDE6_DOCS if sizes.get(f"usr/share/doc/cfa4/pyside6/{doc}", 0) <= 0]
    if missing:
        raise AuditError(f"AppImage lacks the bundled PySide6 / Qt licences: {missing}")


def verify_package_set(dist: Path, version: str) -> dict:
    names = expected_names(version)
    source = dcpomatic_source_name(version)
    hashes = verify_checksums(dist, (*names, source))
    verify_dcpomatic_source(dist / source)
    prefix = f"cfa4-{version}-linux-x86_64"
    verify_deb(dist / f"{prefix}.deb", version)
    verify_appimage(dist / f"{prefix}.AppImage")
    verify_tarball(dist / f"{prefix}.tar.gz", version)
    verify_flatpak_manifests()
    verify_shotcut_scope_sources()
    # The restricted extras are built only on request (package.sh --formats "deb restricted"): checked
    # when present, never required.
    restricted = dist / f"cfa4-restricted-extras-{version}-linux-x86_64.deb"
    if restricted.is_file():
        verify_restricted_deb(restricted, version)
    # Flatpak bundle internal metadata and launch are checked during F5 clean installation.
    return {
        "application": "CFA4",
        "version": version,
        "target": "Ubuntu 26.04 AMD64",
        "status": "PASS_PACKAGE_STRUCTURE_NOT_RUNTIME",
        "files": [{"name": name, "bytes": (dist / name).stat().st_size, "sha256": hashes[name]}
                  for name in names],
        "sources": [{"name": source, "bytes": (dist / source).stat().st_size, "sha256": hashes[source]}],
        "limitations": ["Flatpak ref/runtime not inspected",
                        "AppImage contents listed, its runtime not executed",
                        "no clean-install, distribution or license approval"],
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--dist", type=Path, required=True)
    parser.add_argument("--version")
    args = parser.parse_args()
    try:
        version = repo_version()
        if args.version and args.version != version:
            raise AuditError(f"requested version {args.version} differs from Cargo {version}")
        report = verify_package_set(args.dist.resolve(), version)
    except (AuditError, OSError, tarfile.TarError, ET.ParseError, KeyError) as exc:
        print(f"FAIL CFA4 F4: {exc}", file=sys.stderr)
        return 1
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
