"""CycloneDX SBOM of cfa4-restricted-extras (CFA4-SECURITY-001 1.1, C6)."""

from __future__ import annotations

import hashlib
import json
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

import pytest
from cfa4_devtools import sbom_restricted as mod

ENV = Path(__file__).resolve().parents[2] / "packaging" / "ffmpeg-version.env"
VVDEC = "0123456789abcdef0123456789abcdef01234567"
DEPENDS = ["libx264-165", "libx265-209", "libva2"]


def stage(tmp_path: Path, vvdec: str | None = VVDEC) -> Path:
    env = mod.read_env(ENV)
    lib = tmp_path / "opt/cfa4" / f"ffmpeg-{env['CFA4_FFMPEG_VERSION']}-restricted" / "lib"
    lib.mkdir(parents=True)
    (lib / "libavcodec.so.62").write_bytes(b"avcodec")
    (lib / "libavutil.so.60").write_bytes(b"avutil")
    (lib / "libavutil.so").symlink_to("libavutil.so.60")
    doc = lib.parent / "share/doc/ffmpeg"
    doc.mkdir(parents=True)
    (doc / "BUILDINFO").write_bytes(b"buildinfo")
    vvc = tmp_path / "opt/cfa4/vvc"
    (vvc / "bin").mkdir(parents=True)
    (vvc / "bin/cfa4-vvc-decode").write_bytes(b"helper")
    vdoc = tmp_path / "usr/share/doc/cfa4-restricted-extras/vvdec"
    vdoc.mkdir(parents=True)
    if vvdec is not None:
        (vdoc / "SOURCE-COMMIT").write_text(vvdec + "\n", encoding="utf-8")
    return tmp_path


VVENC = "89abcdef0123456789abcdef0123456789abcdef"


def with_vvenc(root: Path, commit: str | None = VVENC) -> Path:
    env = mod.read_env(ENV)
    ffmpeg = root / "opt/cfa4" / f"ffmpeg-{env['CFA4_FFMPEG_VERSION']}-restricted"
    (ffmpeg / "lib/libvvenc.so.1.14").write_bytes(b"vvenc")
    doc = ffmpeg / "share/doc/vvenc"
    doc.mkdir(parents=True)
    (doc / "LICENSE.txt").write_text("licence\n", encoding="utf-8")
    if commit is not None:
        (doc / "SOURCE-COMMIT").write_text(commit + "\n", encoding="utf-8")
    return root


def build(root: Path, depends: list[str] | None = None) -> dict[str, Any]:
    return mod.build_sbom(root, "0.1.0", mod.read_env(ENV), DEPENDS if depends is None else depends)


def by_ref(sbom: dict[str, Any]) -> dict[str, Any]:
    return {c["bom-ref"]: c for c in sbom["components"]}


def test_lists_ffmpeg_with_pinned_source_hash_and_commit(tmp_path: Path) -> None:
    env = mod.read_env(ENV)
    refs = by_ref(build(stage(tmp_path)))
    ffmpeg = refs[f"pkg:generic/ffmpeg@{env['CFA4_FFMPEG_VERSION']}"]
    assert ffmpeg["hashes"] == [{"alg": "SHA-256", "content": env["CFA4_FFMPEG_SOURCE_SHA256"]}]
    assert {"name": "cfa4:git-commit", "value": env["CFA4_FFMPEG_GIT_COMMIT"]} in ffmpeg["properties"]


def test_hashes_every_shipped_file_and_skips_links(tmp_path: Path) -> None:
    refs = by_ref(build(stage(tmp_path)))
    name = next(r for r in refs if r.endswith("/lib/libavcodec.so.62"))
    assert refs[name]["hashes"][0]["content"] == hashlib.sha256(b"avcodec").hexdigest()
    assert not any(r.endswith("/lib/libavutil.so") for r in refs)
    assert "file:/opt/cfa4/vvc/bin/cfa4-vvc-decode" in refs
    # the licence and BUILDINFO files of the install directory are shipped too
    assert any(r.endswith("/share/doc/ffmpeg/BUILDINFO") for r in refs)


def test_lists_x264_x265_and_vvdec_as_restricted(tmp_path: Path) -> None:
    refs = by_ref(build(stage(tmp_path)))
    for ref in ("pkg:deb/ubuntu/libx264-165", "pkg:deb/ubuntu/libx265-209", f"pkg:generic/vvdec@{VVDEC}"):
        assert {"name": "cfa4:patent-restricted", "value": "true"} in refs[ref]["properties"]
    assert "pkg:deb/ubuntu/libva2" not in refs


def test_lists_vvenc_when_the_build_has_libvvenc(tmp_path: Path) -> None:
    sbom = build(with_vvenc(stage(tmp_path)))
    refs = by_ref(sbom)
    assert {"name": "cfa4:patent-restricted", "value": "true"} in refs[f"pkg:generic/vvenc@{VVENC}"]["properties"]
    assert any(r.endswith("/lib/libvvenc.so.1.14") for r in refs)
    assert any(r.endswith("/share/doc/vvenc/LICENSE.txt") for r in refs)
    ffmpeg = next(c for c in sbom["components"] if c["name"] == "ffmpeg")
    assert {"name": "cfa4:build", "value": "restricted (x264, x265, VVenC)"} in ffmpeg["properties"]
    deps = {d["ref"]: d["dependsOn"] for d in sbom["dependencies"]}
    assert f"pkg:generic/vvenc@{VVENC}" in deps[ffmpeg["bom-ref"]]


def test_no_vvenc_component_without_libvvenc(tmp_path: Path) -> None:
    assert not [c for c in build(stage(tmp_path))["components"] if c["name"] == "vvenc"]


@pytest.mark.parametrize("commit", [None, "abc"])
def test_libvvenc_without_a_good_commit_is_an_error(tmp_path: Path, commit: str | None) -> None:
    with pytest.raises(mod.RestrictedSbomError, match="libvvenc is staged"):
        build(with_vvenc(stage(tmp_path), commit))


@pytest.mark.parametrize("depends", [["libx264-165"], ["libx265-209"], []])
def test_missing_encoder_is_an_error(tmp_path: Path, depends: list[str]) -> None:
    with pytest.raises(mod.RestrictedSbomError, match="does not list"):
        build(stage(tmp_path), depends)


@pytest.mark.parametrize("commit", [None, "abc"])
def test_missing_or_bad_vvdec_commit_is_an_error(tmp_path: Path, commit: str | None) -> None:
    with pytest.raises(mod.RestrictedSbomError, match="SOURCE-COMMIT"):
        build(stage(tmp_path, commit))


def test_missing_ffmpeg_libraries_is_an_error(tmp_path: Path) -> None:
    root = stage(tmp_path)
    for path in sorted(root.rglob("*"), reverse=True):
        if "ffmpeg-" in path.as_posix() and (path.is_file() or path.is_symlink()):
            path.unlink()
    with pytest.raises(mod.RestrictedSbomError, match="holds no files"):
        build(root)


def test_deterministic_and_cyclonedx(tmp_path: Path) -> None:
    root = stage(tmp_path)
    first, second = build(root), build(root)
    assert first == second
    assert first["bomFormat"] == "CycloneDX" and first["specVersion"] == "1.6"
    assert first["serialNumber"].startswith("urn:uuid:")
    stamped = mod.build_sbom(root, "0.1.0", mod.read_env(ENV), DEPENDS, datetime(2026, 1, 2, 3, 4, 5, tzinfo=UTC))
    assert stamped["metadata"]["timestamp"] == "2026-01-02T03:04:05Z"


def test_cli_writes_file(tmp_path: Path) -> None:
    root = stage(tmp_path / "stage")
    depends = tmp_path / "depends.txt"
    depends.write_text("\n".join(DEPENDS) + "\n", encoding="utf-8")
    out = tmp_path / "out.cdx.json"
    assert mod.main([str(root), "--version", "0.1.0", "--ffmpeg-env", str(ENV), "--depends", str(depends), "-o", str(out)]) == 0
    assert json.loads(out.read_text(encoding="utf-8"))["metadata"]["component"]["name"] == "cfa4-restricted-extras"
    depends.write_text("libva2\n", encoding="utf-8")
    assert mod.main([str(root), "--version", "0.1.0", "--ffmpeg-env", str(ENV), "--depends", str(depends)]) == 2
