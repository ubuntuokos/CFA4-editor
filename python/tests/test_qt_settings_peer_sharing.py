"""Settings ▸ Accelerators: the information-only VRAMShare section (CFA4-VRAMSHARE-001 WP-07a)."""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.hardware_report import Hardware  # noqa: E402
from cfa4_qt.panels.settings_peer_sharing import peer_sharing_section  # noqa: E402
from cfa4_qt.peer_sharing_report import PeerSharing  # noqa: E402

EMPTY: dict[str, Any] = {"inventory": {"devices": [], "notes": []}, "plans": []}
PAIR: dict[str, Any] = {
    "a": "0000:03:00.0",
    "b": "0000:81:00.0",
    "state": "notRecommended",
    "checks": [
        {"id": "cpu", "status": "problem"},
        {"id": "secureBoot", "status": "unknown"},
        {"id": "module", "status": "ok"},
    ],
}


@pytest.fixture(scope="module")
def app() -> QtWidgets.QApplication:
    existing = QtWidgets.QApplication.instance()
    return existing if isinstance(existing, QtWidgets.QApplication) else QtWidgets.QApplication([])


def labels(box: QtWidgets.QWidget) -> dict[str, str]:
    return {w.objectName().removeprefix("settings.accelerators.peerSharing."): w.text()
            for w in box.findChildren(QtWidgets.QLabel)}


def test_section_states_the_reason_and_what_to_do(app: QtWidgets.QApplication) -> None:
    hw = Hardware.parse({**EMPTY, "peerSharing": {"state": "notRecommended", "pairs": [PAIR]}})
    parent = QtWidgets.QWidget()
    box = peer_sharing_section(parent, hw.peer_sharing)
    assert box is not None
    text = labels(box)
    assert "0000:03:00.0 ↔ 0000:81:00.0: Not recommended on this machine." in text["pair0"]
    assert "two different processors" in text["pair0"]
    assert "Not readable: Secure Boot" in text["pair0"]
    assert "not loaded" not in text["pair0"]  # an ok check says nothing
    assert "You do not have to do anything" in text["note0"]
    assert "experimental" in text["warning"]
    assert "github.com/Cinderella-Man/vramshare/blob/v2026.12.20.3" in text["guide"]


def test_no_section_without_a_usable_pair(app: QtWidgets.QApplication) -> None:
    # an older engine, or fewer than two NVIDIA GPUs
    assert Hardware.parse(EMPTY).peer_sharing is None
    parent = QtWidgets.QWidget()
    assert peer_sharing_section(parent, None) is None
    bad: tuple[object, ...] = (
        None, [], {"pairs": "x"}, {"pairs": []}, {"pairs": [{"state": "notRecommended"}]},
        {"pairs": [{**PAIR, "a": "<img src=x>"}]}, {"pairs": [{**PAIR, "state": "great"}]},
    )
    for raw in bad:
        assert PeerSharing.parse(raw) is None


def test_unknown_checks_are_dropped() -> None:
    raw = {"pairs": [{**PAIR, "checks": [{"id": "new", "status": "problem"}, {"id": "cpu", "status": "?"}, 5]}]}
    sharing = PeerSharing.parse(raw)
    assert sharing is not None and sharing.pairs[0].checks == ()
