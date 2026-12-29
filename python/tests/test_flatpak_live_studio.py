"""The live studio in the Flatpak manifests (CFA4-LIVE-STUDIO-001 1.7, XII.4, D17, phase S0p).

The camera and the screen reach libobs through the XDG portals and PipeWire, so the sandbox gets the
portal bus name and the PipeWire socket and nothing wider (no `--device=all`; the generic border test is
test_flatpak_device_border.py). The release bundle carries libobs and the host from the tarball.
"""

from __future__ import annotations

from pathlib import Path

from test_flatpak_device_border import MANIFESTS, finish_args

ROOT = Path(__file__).resolve().parents[2]
BUNDLE = ROOT / "packaging/linux/flatpak/io.github.ubuntuokos.cfa4.bundle.yml"
PORTAL_ARGS = ("--talk-name=org.freedesktop.portal.Desktop", "--filesystem=xdg-run/pipewire-0")


def test_both_manifests_grant_the_portal_and_pipewire() -> None:
    for manifest in MANIFESTS:
        args = finish_args(manifest.read_text(encoding="utf-8"))
        for wanted in PORTAL_ARGS:
            assert wanted in args, (manifest.name, wanted)


def sandbox_args(manifest: Path) -> list[str]:
    """The finish-args up to the `modules:` list (the bundle manifest has no `build-options:` to stop at)."""
    text = manifest.read_text(encoding="utf-8").split("\nmodules:", 1)[0]
    return finish_args(text)


def test_the_two_manifests_keep_the_same_finish_args() -> None:
    lists = [sandbox_args(m) for m in MANIFESTS]
    assert lists[0] == lists[1]


def test_no_manifest_opens_video_devices_directly() -> None:
    for manifest in MANIFESTS:
        args = finish_args(manifest.read_text(encoding="utf-8"))
        assert "--device=all" not in args and "--filesystem=/dev" not in args, manifest.name


def test_the_bundle_installs_libobs_and_the_host_from_the_tarball() -> None:
    text = BUNDLE.read_text(encoding="utf-8")
    assert "cp -R lib/cfa4/libobs-* /app/lib/cfa4/" in text
    assert "install -Dm755 bin/cfa4-studio-host /app/bin/cfa4-studio-host" in text
    assert "cp -R share/doc/cfa4-live-studio /app/share/doc/" in text


def test_the_bundle_script_refuses_a_tarball_with_two_libobs_builds_or_no_host() -> None:
    script = (ROOT / "packaging/linux/flatpak-bundle.sh").read_text(encoding="utf-8")
    assert "libobs builds in lib/cfa4, expected one" in script
    assert "no bin/cfa4-studio-host" in script
