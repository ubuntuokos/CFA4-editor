"""CycloneDX SBOM of the cfa4-restricted-extras package (CFA4-SECURITY-001 1.1, C6).

`cfa4_devtools.sbom` describes the Rust code of the base `cfa4` package. The separate
`cfa4-restricted-extras` .deb ships code that is not Rust: CFA4's FFmpeg build with x264 and x265
and the VVdeC helper (and the VVenC library of a `libvvenc` build). This tool lists them, so that neither package stays outside the supply-chain
record: the FFmpeg release with its pinned source SHA-256 and git commit (packaging/ffmpeg-version.env,
R5.11), the SHA-256 of every shipped FFmpeg and VVdeC file, and the x264, x265 packages the build links.

    python -m cfa4_devtools.sbom_restricted STAGE --version 0.1.0 \
        --ffmpeg-env packaging/ffmpeg-version.env --depends restricted-depends.txt \
        -o cfa4-restricted-extras.cdx.json

STAGE is the package root package.sh stages (opt/cfa4/ffmpeg-VERSION-restricted, opt/cfa4/vvc).
The output is deterministic: the serial number comes from the content, the timestamp from
SOURCE_DATE_EPOCH when it is set. A missing x264, x265 or FFmpeg file is an error (never an
SBOM that claims less than the package holds).
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
import uuid
from datetime import datetime
from pathlib import Path
from typing import Any
from urllib.parse import quote

from cfa4_devtools.sbom import SPEC_VERSION, source_date_epoch

SERIAL_NAMESPACE = uuid.UUID("6f6b0f5e-2b8e-4c0e-9a51-3c1f4d7e2a11")
MAX_FILES = 10_000
HEX64 = re.compile(r"[0-9a-f]{64}")
HEX40 = re.compile(r"[0-9a-f]{40}")
# The Ubuntu packages that carry the restricted encoders (stage-ffmpeg.sh writes them to the depends file).
ENCODERS = {"x264": re.compile(r"^libx264-\d+$"), "x265": re.compile(r"^libx265-\d+$")}


class RestrictedSbomError(Exception):
    """The staged package cannot be turned into an SBOM."""


def read_env(path: Path) -> dict[str, str]:
    """KEY=VALUE lines of packaging/ffmpeg-version.env."""
    values: dict[str, str] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        name, sep, value = line.partition("=")
        if sep and not name.lstrip().startswith("#"):
            values[name.strip()] = value.strip()
    return values


def sha256_of(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as src:
        for block in iter(lambda: src.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def file_components(stage: Path, relative: str, owner_ref: str) -> list[dict[str, Any]]:
    """One `file` component per regular file below stage/relative (symbolic links are skipped:
    the target is listed under its own name)."""
    base = stage / relative
    if not base.is_dir():
        raise RestrictedSbomError(f"{relative} is missing in the staged package")
    paths = sorted(p for p in base.rglob("*") if p.is_file() and not p.is_symlink())
    if not paths:
        raise RestrictedSbomError(f"{relative} holds no files")
    if len(paths) > MAX_FILES:
        raise RestrictedSbomError(f"more than {MAX_FILES} files in {relative}; refusing to continue")
    components = []
    for path in paths:
        name = "/" + path.relative_to(stage).as_posix()
        components.append(
            {
                "type": "file",
                "bom-ref": f"file:{name}",
                "name": name,
                "hashes": [{"alg": "SHA-256", "content": sha256_of(path)}],
                "properties": [{"name": "cfa4:part-of", "value": owner_ref}],
            }
        )
    return components


def encoder_components(depends: list[str]) -> list[dict[str, Any]]:
    """x264 and x265 from the Ubuntu packages the build links; both must be present."""
    components = []
    for name, pattern in ENCODERS.items():
        packages = sorted({d for d in depends if pattern.match(d)})
        if not packages:
            raise RestrictedSbomError(f"the restricted build does not list a {name} package (libx{name[1:]}-N)")
        for package in packages:
            ref = f"pkg:deb/ubuntu/{quote(package, safe='-._~')}"
            components.append(
                {
                    "type": "library",
                    "bom-ref": ref,
                    "name": name,
                    "purl": ref,
                    "scope": "required",
                    "licenses": [{"expression": "GPL-2.0-or-later"}],
                    "properties": [
                        {"name": "cfa4:patent-restricted", "value": "true"},
                        {"name": "cfa4:ubuntu-package", "value": package},
                    ],
                }
            )
    return components


def build_sbom(
    stage: Path,
    version: str,
    env: dict[str, str],
    depends: list[str],
    timestamp: datetime | None = None,
) -> dict[str, Any]:
    ffmpeg_version = env.get("CFA4_FFMPEG_VERSION", "")
    source_sha = env.get("CFA4_FFMPEG_SOURCE_SHA256", "")
    git_commit = env.get("CFA4_FFMPEG_GIT_COMMIT", "")
    if not ffmpeg_version or not HEX64.fullmatch(source_sha) or not HEX40.fullmatch(git_commit):
        raise RestrictedSbomError("ffmpeg-version.env lacks the version, source SHA-256 or git commit")

    ffmpeg_ref = f"pkg:generic/ffmpeg@{quote(ffmpeg_version, safe='-._~')}"
    ffmpeg: dict[str, Any] = {
        "type": "library",
        "bom-ref": ffmpeg_ref,
        "name": "ffmpeg",
        "version": ffmpeg_version,
        "purl": ffmpeg_ref,
        "scope": "required",
        "supplier": {"name": "FFmpeg project"},
        "licenses": [{"expression": "GPL-3.0-or-later"}],
        "hashes": [{"alg": "SHA-256", "content": source_sha}],
        "externalReferences": [
            {"type": "distribution", "url": f"https://ffmpeg.org/releases/ffmpeg-{ffmpeg_version}.tar.xz"},
            {"type": "vcs", "url": "https://github.com/FFmpeg/FFmpeg", "comment": f"commit {git_commit}"},
        ],
        "properties": [
            {"name": "cfa4:build", "value": "restricted (x264, x265)"},
            {"name": "cfa4:git-commit", "value": git_commit},
            {"name": "cfa4:install-dir", "value": f"/opt/cfa4/ffmpeg-{ffmpeg_version}-restricted"},
        ],
    }

    commit_file = stage / "usr/share/doc/cfa4-restricted-extras/vvdec/SOURCE-COMMIT"
    vvdec_commit = commit_file.read_text(encoding="utf-8").strip() if commit_file.is_file() else ""
    if not HEX40.fullmatch(vvdec_commit):
        raise RestrictedSbomError("the VVdeC SOURCE-COMMIT file is missing or not a 40-hex git commit")
    vvdec_ref = f"pkg:generic/vvdec@{vvdec_commit}"
    vvdec: dict[str, Any] = {
        "type": "library",
        "bom-ref": vvdec_ref,
        "name": "vvdec",
        "version": vvdec_commit,
        "purl": vvdec_ref,
        "scope": "required",
        "licenses": [{"license": {"id": "BSD-3-Clause-Clear"}}],
        "properties": [
            {"name": "cfa4:patent-restricted", "value": "true"},
            {"name": "cfa4:install-dir", "value": "/opt/cfa4/vvc"},
        ],
    }

    # VVenC (VVC-07f): present when the FFmpeg build has libvvenc; its commit is the pin staged by stage-ffmpeg.sh
    ffmpeg_dir = f"opt/cfa4/ffmpeg-{ffmpeg_version}-restricted"
    vvenc_libs = sorted((stage / ffmpeg_dir / "lib").glob("libvvenc.so*")) if (stage / ffmpeg_dir / "lib").is_dir() else []
    vvenc: dict[str, Any] | None = None
    if vvenc_libs:
        vvenc_file = stage / ffmpeg_dir / "share/doc/vvenc/SOURCE-COMMIT"
        vvenc_commit = vvenc_file.read_text(encoding="utf-8").strip() if vvenc_file.is_file() else ""
        if not HEX40.fullmatch(vvenc_commit):
            raise RestrictedSbomError("libvvenc is staged, but its SOURCE-COMMIT file is missing or not a 40-hex git commit")
        vvenc_ref = f"pkg:generic/vvenc@{vvenc_commit}"
        vvenc = {
            "type": "library",
            "bom-ref": vvenc_ref,
            "name": "vvenc",
            "version": vvenc_commit,
            "purl": vvenc_ref,
            "scope": "required",
            "licenses": [{"license": {"id": "BSD-3-Clause-Clear"}}],
            "properties": [
                {"name": "cfa4:patent-restricted", "value": "true"},
                {"name": "cfa4:install-dir", "value": f"/{ffmpeg_dir}/lib"},
            ],
        }
        ffmpeg["properties"][0] = {"name": "cfa4:build", "value": "restricted (x264, x265, VVenC)"}

    encoders = encoder_components(depends)
    # the whole install directory: the libraries and the licence and BUILDINFO files under share/doc
    files = file_components(stage, f"opt/cfa4/ffmpeg-{ffmpeg_version}-restricted", ffmpeg_ref)
    files += file_components(stage, "opt/cfa4/vvc", vvdec_ref)
    components = sorted([ffmpeg, vvdec, *([vvenc] if vvenc else []), *encoders, *files], key=lambda c: c["bom-ref"])

    product_ref = f"pkg:generic/cfa4-restricted-extras@{version}"
    depends_on = {ffmpeg_ref: [e["bom-ref"] for e in encoders] + ([vvenc["bom-ref"]] if vvenc else []), vvdec_ref: []}
    if vvenc:
        depends_on[vvenc["bom-ref"]] = []
    dependencies: list[dict[str, Any]] = [{"ref": product_ref, "dependsOn": sorted(depends_on)}]
    dependencies += [{"ref": ref, "dependsOn": sorted(deps)} for ref, deps in depends_on.items()]
    dependencies.sort(key=lambda d: d["ref"])

    body = {"components": components, "dependencies": dependencies}
    serial = uuid.uuid5(SERIAL_NAMESPACE, json.dumps([version, body], sort_keys=True))
    metadata_block: dict[str, Any] = {
        "component": {
            "type": "application",
            "bom-ref": product_ref,
            "name": "cfa4-restricted-extras",
            "version": version,
            "licenses": [{"expression": "GPL-3.0-or-later"}],
            "supplier": {"name": "CFA4 contributors"},
        },
        "tools": {"components": [{"type": "application", "name": "cfa4_devtools.sbom_restricted"}]},
        "properties": [{"name": "cfa4:target", "value": "x86_64-unknown-linux-gnu"}],
    }
    if timestamp is not None:
        metadata_block = {"timestamp": timestamp.strftime("%Y-%m-%dT%H:%M:%SZ"), **metadata_block}
    return {
        "bomFormat": "CycloneDX",
        "specVersion": SPEC_VERSION,
        "serialNumber": f"urn:uuid:{serial}",
        "version": 1,
        "metadata": metadata_block,
        **body,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("stage", type=Path, help="the staged cfa4-restricted-extras package root")
    parser.add_argument("--version", required=True, help="the release version the SBOM describes")
    parser.add_argument("--ffmpeg-env", type=Path, required=True, help="packaging/ffmpeg-version.env")
    parser.add_argument("--depends", type=Path, required=True, help="Ubuntu packages the build links, one per line")
    parser.add_argument("-o", "--output", type=Path, help="write the SBOM here instead of stdout")
    args = parser.parse_args(argv)
    try:
        depends = [line.strip() for line in args.depends.read_text(encoding="utf-8").splitlines() if line.strip()]
        sbom = build_sbom(args.stage, args.version, read_env(args.ffmpeg_env), depends, source_date_epoch())
    except (OSError, ValueError, RestrictedSbomError) as exc:
        print(f"sbom_restricted: {exc}", file=sys.stderr)
        return 2
    text = json.dumps(sbom, indent=2, ensure_ascii=False) + "\n"
    if args.output:
        args.output.write_text(text, encoding="utf-8")
    else:
        sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
