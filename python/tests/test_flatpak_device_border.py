"""The Flatpak border of the control surfaces (CFA4-HW-CONTROL-SURFACES-001, AC-12, plan 13.8.3).

Hidraw access from a Flatpak would need `--device=all`, the widest device permission there is. The
manifests must not ask for it (or for the host's file system or /dev); the udev rule is installed on
the host, and a user who accepts the wider permission does it with `flatpak override`. The narrow
rights other approved plans use stay: `--device=dri` (GPU) and `--device=input` (MG7, evdev mice).
"""

from __future__ import annotations

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MANIFESTS = sorted((ROOT / "packaging/linux/flatpak").glob("*.yml"))
# A broader right is added only by an owner-approved plan of another area (for example the DeckLink
# one, docs/decklink.md): that change names the plan here, in the same PR.
APPROVED_EXCEPTIONS: dict[str, str] = {}
FORBIDDEN = re.compile(r"--device=all|--filesystem=(host|host-os|host-etc|/dev)(:\w+)?")


def finish_args(text: str) -> list[str]:
    block = text.split("finish-args:", 1)[1].split("\nbuild-options:", 1)[0]
    return re.findall(r"(?m)^\s*- (--\S+)", block)


def test_there_are_two_manifests() -> None:
    assert [m.name for m in MANIFESTS] == ["io.github.ubuntuokos.cfa4.bundle.yml", "io.github.ubuntuokos.cfa4.yml"]


def test_no_manifest_asks_for_all_devices_or_the_host() -> None:
    for manifest in MANIFESTS:
        args = finish_args(manifest.read_text(encoding="utf-8"))
        assert args, f"{manifest.name}: no finish-args found"
        bad = [a for a in args if FORBIDDEN.fullmatch(a) and a not in APPROVED_EXCEPTIONS]
        assert not bad, f"{manifest.name} asks for {bad}: hidraw access goes through a host udev rule (docs/control-surfaces-access.md)"


def test_the_approved_narrow_rights_stay() -> None:
    for manifest in MANIFESTS:
        args = finish_args(manifest.read_text(encoding="utf-8"))
        assert "--device=dri" in args and "--device=input" in args, (manifest.name, args)


def test_the_guard_catches_a_wide_right() -> None:
    sample = "finish-args:\n  - --device=dri\n  - --device=all\n  - --filesystem=host\nbuild-options:\n"
    bad = [a for a in finish_args(sample) if FORBIDDEN.fullmatch(a)]
    assert bad == ["--device=all", "--filesystem=host"]
    assert not FORBIDDEN.fullmatch("--device=input") and not FORBIDDEN.fullmatch("--filesystem=home")


def test_the_doc_says_what_the_manifest_does() -> None:
    doc = (ROOT / "docs/control-surfaces-access.md").read_text(encoding="utf-8")
    assert "does not ask for `--device=all`" in doc
    assert "flatpak override --user --device=all io.github.ubuntuokos.cfa4" in doc
    # the doc's claim holds only while no manifest asks for it
    assert not any("--device=all" in finish_args(m.read_text(encoding="utf-8")) for m in MANIFESTS)
