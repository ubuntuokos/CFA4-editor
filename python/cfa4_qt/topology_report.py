"""The ``topology`` block of ``hardware.inventory`` (GPU plan U4): where each GPU sits. An older
engine sends none. Unknown values stay ``None``; odd ones are dropped."""

from __future__ import annotations

import re
from dataclasses import dataclass
from typing import Any

MAX_GPUS = 16
_PCI = re.compile(r"[0-9a-fA-F]{4}:[0-9a-fA-F]{2}:[0-9a-fA-F]{2}\.[0-7]")
_SPEED = re.compile(r"[0-9]{1,3}(\.[0-9])? GT/s( PCIe)?")


@dataclass(frozen=True)
class GpuPlace:
    pci_bus_id: str
    numa_node: int | None = None
    link: str | None = None  # as negotiated now, for example "16.0 GT/s PCIe x16"
    max_link: str | None = None
    nvlink: bool | None = None


def _int(value: Any, low: int, high: int) -> int | None:
    return value if isinstance(value, int) and not isinstance(value, bool) and low <= value <= high else None


def _link(speed: Any, width: Any) -> str | None:
    lanes = _int(width, 1, 32)
    if lanes is None or not isinstance(speed, str) or not _SPEED.fullmatch(speed):
        return None
    return f"{speed} x{lanes}"


def parse_topology(raw: Any) -> tuple[GpuPlace, ...]:
    gpus = raw.get("gpus") if isinstance(raw, dict) else None
    places = []
    for g in gpus[:MAX_GPUS] if isinstance(gpus, list) else []:
        if not isinstance(g, dict) or not isinstance(g.get("pciBusId"), str) or not _PCI.fullmatch(g["pciBusId"]):
            continue
        nvlink = g.get("nvlink")
        places.append(GpuPlace(g["pciBusId"], _int(g.get("numaNode"), 0, 1023),
                               _link(g.get("pcieLinkSpeed"), g.get("pcieLinkWidth")),
                               _link(g.get("pcieMaxLinkSpeed"), g.get("pcieMaxLinkWidth")),
                               nvlink if isinstance(nvlink, bool) else None))
    return tuple(places)
