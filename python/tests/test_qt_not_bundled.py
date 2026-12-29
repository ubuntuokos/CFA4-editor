"""No package carries Qt / PySide6 (#220, F1-01; owner decisions 2026-11-09 and 2026-12-24, qt-parity 1.10).

The only packages are the .deb and the tarball (owner decision 2026-12-24). Both use PySide6 from
Ubuntu's archive (python3-pyside6.*), whose packages carry the LGPL-3.0 notices: they bundle nothing.
No package script or manifest copies, downloads or pip-installs Qt. A change to that must change
docs/audit/F1-01-SBOM-2026-10-25.md §4 together with this test.
"""

from __future__ import annotations

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LINUX = ROOT / "packaging" / "linux"
QT_PAYLOAD = re.compile(r"pyside6|shiboken6|libqt6|qtwebengine|pip3?\s+install", re.IGNORECASE)


def code_lines(path: Path) -> list[str]:
    """The file's lines without shell/YAML comments."""
    lines = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.lstrip().startswith("#"):
            lines.append(line)
    return lines


def nfpm_contents(path: Path) -> list[str]:
    """The src/dst lines of an nfpm manifest's contents section."""
    lines, inside = [], False
    for line in code_lines(path):
        if not line.startswith((" ", "\t")):
            inside = line.startswith("contents:")
        elif inside and re.match(r"\s*-?\s*(src|dst):", line):
            lines.append(line)
    return lines


def test_deb_ships_no_qt_payload() -> None:
    for manifest in ("nfpm.yaml", "nfpm-restricted.yaml", "nfpm-live-studio.yaml"):
        contents = nfpm_contents(LINUX / manifest)
        assert contents, f"{manifest}: no contents entries parsed"
        for line in contents:
            assert not QT_PAYLOAD.search(line), f"{manifest}: {line.strip()}"


def test_deb_takes_pyside6_from_ubuntu() -> None:
    text = (LINUX / "nfpm.yaml").read_text(encoding="utf-8")
    for module in ("qtcore", "qtgui", "qtwidgets"):
        assert f"python3-pyside6.{module}" in text


def test_tarball_installer_and_package_script_copy_only_cfa4_code() -> None:
    for script in (LINUX / "install.sh", LINUX / "package.sh", ROOT / "packaging" / "env.sh"):
        for line in code_lines(script):
            assert not QT_PAYLOAD.search(line), f"{script.name}: {line.strip()}"


def test_payload_pattern_catches_a_bundled_wheel() -> None:
    assert QT_PAYLOAD.search("  - src: ${STAGE}/usr/lib/cfa4/python/PySide6/")
    assert QT_PAYLOAD.search('pip install --target "$QT_PY" PySide6')
    assert QT_PAYLOAD.search("cp libQt6WebEngineCore.so.6 $dest/usr/lib")
    assert not QT_PAYLOAD.search('cp -R "$ROOT/python/cfa4_qt" "$QT_PY/"')
