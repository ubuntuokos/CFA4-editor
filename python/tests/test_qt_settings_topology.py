"""Settings ▸ Accelerators: where each graphics card sits (GPU plan U4)."""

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
from cfa4_qt.panels.settings_topology import topology_section  # noqa: E402
from cfa4_qt.topology_report import parse_topology  # noqa: E402

EMPTY: dict[str, Any] = {"inventory": {"devices": [], "notes": []}, "plans": []}
GPU: dict[str, Any] = {
    "pciBusId": "0000:82:00.0",
    "numaNode": 1,
    "pcieLinkSpeed": "2.5 GT/s PCIe",
    "pcieLinkWidth": 16,
    "pcieMaxLinkSpeed": "16.0 GT/s PCIe",
    "pcieMaxLinkWidth": 16,
    "nvlink": False,
}


@pytest.fixture(scope="module")
def app() -> QtWidgets.QApplication:
    existing = QtWidgets.QApplication.instance()
    return existing if isinstance(existing, QtWidgets.QApplication) else QtWidgets.QApplication([])


def test_section_shows_numa_link_and_nvlink(app: QtWidgets.QApplication) -> None:
    unread = {"pciBusId": "0000:03:00.0", "numaNode": None, "pcieLinkSpeed": None, "nvlink": None}
    hw = Hardware.parse({**EMPTY, "topology": {"gpus": [GPU, unread]}})
    parent = QtWidgets.QWidget()
    box = topology_section(parent, hw.topology)
    assert box is not None
    text = {w.objectName().removeprefix("settings.accelerators.topology."): w.text()
            for w in box.findChildren(QtWidgets.QLabel)}
    for part in ("0000:82:00.0", "NUMA node: 1", "PCIe link: 2.5 GT/s PCIe x16 (at most 16.0 GT/s PCIe x16)", "NVLink: not active"):
        assert part in text["gpu0"]
    for part in ("NUMA node: unknown", "PCIe link: unknown (at most unknown)", "NVLink: unknown"):
        assert part in text["gpu1"]


def test_no_section_for_an_older_engine_or_odd_answers(app: QtWidgets.QApplication) -> None:
    assert Hardware.parse(EMPTY).topology == ()
    parent = QtWidgets.QWidget()
    assert topology_section(parent, ()) is None
    bad: tuple[object, ...] = (None, [], {"gpus": "x"}, {"gpus": [5]}, {"gpus": [{**GPU, "pciBusId": "<img src=x>"}]})
    for raw in bad:
        assert parse_topology(raw) == ()
    odd = parse_topology({"gpus": [{**GPU, "numaNode": -1, "pcieLinkSpeed": "<b>", "pcieMaxLinkWidth": 255, "nvlink": "yes"}]})
    assert (odd[0].numa_node, odd[0].link, odd[0].max_link, odd[0].nvlink) == (None, None, None, None)
