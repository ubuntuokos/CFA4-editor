"""VVC-07d: the restricted codecs of Settings ▸ Media Backends show the extras package's state (plan CFA4-VVC-PLAN-001, 14.1). Offscreen."""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.media_backends import MediaBackendsDialog, update_command, version_mismatch  # noqa: E402


def vvdec(**extra: Any) -> dict[str, Any]:
    return {
        "id": "vvdec", "name": "VVdeC", "compiledIn": True, "available": True, "enabled": True, "canDisable": True,
        "restricted": [{"id": "vvdec", "name": "VVdeC decoder", "purpose": "H.266/VVC decoding (VVdeC)", "available": True}],
        "restrictedPackage": "cfa4-restricted-extras", **extra,
    }


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def dialog(backend: dict[str, Any]) -> MediaBackendsDialog:
    d = MediaBackendsDialog(lambda *_a, **_k: 0)
    d.set_backends({"backends": [{"id": "builtin", "name": "CFA4 engine", "available": True}, backend]})
    return d


def text(d: MediaBackendsDialog, name: str) -> str | None:
    label = d.findChild(QtWidgets.QLabel, name)
    return label.text() if label is not None else None


def test_mismatch_only_when_both_versions_are_known_and_differ() -> None:
    assert version_mismatch({"restrictedPackageVersion": "1.4.0-1", "basePackageVersion": "1.5.0-1"}) == ("1.4.0-1", "1.5.0-1")
    assert version_mismatch({"restrictedPackageVersion": "1.4.0-1", "basePackageVersion": "1.4.0-1"}) is None
    assert version_mismatch({"restrictedPackageVersion": "1.4.0-1"}) is None  # a checkout or tarball: nothing to compare
    assert version_mismatch({"restrictedPackageVersion": 5, "basePackageVersion": []}) is None  # hostile reply
    assert update_command(["cfa4-restricted-extras"]) == "sudo apt update && sudo apt install cfa4 cfa4-restricted-extras"


def test_the_installed_version_is_shown_without_a_warning_when_it_matches(app: Any) -> None:
    d = dialog(vvdec(restrictedPackageVersion="1.4.0-1", basePackageVersion="1.4.0-1"))
    assert text(d, "mediaBackends.restricted.version") == "cfa4-restricted-extras 1.4.0-1"
    assert text(d, "mediaBackends.restricted.mismatch") is None
    assert text(d, "mediaBackends.restricted.install") is None, "installed: no install command is offered"


def test_a_version_mismatch_warns_with_the_update_command(app: Any) -> None:
    d = dialog(vvdec(restrictedPackageVersion="1.4.0-1", basePackageVersion="1.5.0-1"))
    warning = text(d, "mediaBackends.restricted.mismatch")
    assert warning is not None and "1.4.0-1" in warning and "1.5.0-1" in warning
    assert "sudo apt update && sudo apt install cfa4 cfa4-restricted-extras" in warning


def test_a_missing_package_shows_the_copyable_install_command_and_no_version(app: Any) -> None:
    d = dialog(vvdec(available=False, restricted=[{"id": "vvdec", "name": "VVdeC decoder", "purpose": "x", "available": False}]))
    assert text(d, "mediaBackends.restricted.install") == "To install them: sudo apt install cfa4-restricted-extras"
    assert d.findChild(QtWidgets.QPushButton, "mediaBackends.restricted.copy") is not None
    assert text(d, "mediaBackends.restricted.version") is None
    assert text(d, "mediaBackends.restricted.mismatch") is None
