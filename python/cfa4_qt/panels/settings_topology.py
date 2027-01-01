"""Settings ▸ Hardware & Devices ▸ Accelerators: where each graphics card sits (GPU plan U4).
Information only. A value the engine cannot read is shown as unknown.

Object names: ``settings.accelerators.topology``, ``….gpu<n>``, ``….note``.
"""

from __future__ import annotations

from PySide6.QtWidgets import QGroupBox, QLabel, QVBoxLayout, QWidget

from .. import theme
from ..i18n import N_, fmt, tr
from ..topology_report import GpuPlace

NAME = "settings.accelerators.topology"
NVLINK = {True: N_("NVLink: active"), False: N_("NVLink: not active"), None: N_("NVLink: unknown")}


def place_text(gpu: GpuPlace) -> str:
    unknown = tr("unknown")
    node = unknown if gpu.numa_node is None else gpu.numa_node
    return "\n".join((
        gpu.pci_bus_id,
        "• " + fmt("NUMA node: {value}", value=node),
        "• " + fmt("PCIe link: {now} (at most {max})", now=gpu.link or unknown, max=gpu.max_link or unknown),
        "• " + tr(NVLINK[gpu.nvlink]),
    ))


def topology_section(parent: QWidget, places: tuple[GpuPlace, ...]) -> QWidget | None:
    """The section below the device list; ``None`` when the engine reports no GPU."""
    if not places:
        return None
    box = QGroupBox(tr("Placement of the graphics cards"), parent)
    box.setObjectName(NAME)
    col = QVBoxLayout(box)
    for i, gpu in enumerate(places):
        label = QLabel(place_text(gpu), box)
        label.setObjectName(f"{NAME}.gpu{i}")
        col.addWidget(label)
    note = QLabel(tr("An idle card may run its link below the maximum."), box)
    note.setObjectName(f"{NAME}.note")
    note.setWordWrap(True)
    note.setStyleSheet(f"QLabel {{ color: {theme.current().text_dim}; }}")
    col.addWidget(note)
    return box
