"""The ``peerSharing`` block of ``hardware.inventory`` (CFA4-VRAMSHARE-001 WP-07a). An older
engine, or a machine with fewer than two NVIDIA GPUs, sends none. Unknown values are dropped."""

from __future__ import annotations

import re
from dataclasses import dataclass
from typing import Any

STATES = ("moduleLoaded", "needsPreparation", "unknown", "notRecommended")
CHECKS = ("cpu", "chipset", "bar1", "secureBoot", "iommu", "driver", "module")
STATUSES = ("ok", "problem", "unknown")
MAX_PAIRS = 28  # eight GPUs
_PCI = re.compile(r"[0-9a-fA-F]{4}:[0-9a-fA-F]{2}:[0-9a-fA-F]{2}\.[0-7]")


@dataclass(frozen=True)
class Pair:
    a: str
    b: str
    state: str
    checks: tuple[tuple[str, str], ...]  # (check id, status)

    def having(self, status: str) -> tuple[str, ...]:
        return tuple(check for check, s in self.checks if s == status)


@dataclass(frozen=True)
class PeerSharing:
    pairs: tuple[Pair, ...]

    @staticmethod
    def parse(raw: Any) -> PeerSharing | None:
        if not isinstance(raw, dict) or not isinstance(raw.get("pairs"), list):
            return None
        pairs = []
        for p in raw["pairs"][:MAX_PAIRS]:
            if not isinstance(p, dict) or p.get("state") not in STATES:
                continue
            a, b = p.get("a"), p.get("b")
            if not (isinstance(a, str) and isinstance(b, str) and _PCI.fullmatch(a) and _PCI.fullmatch(b)):
                continue
            checks = tuple(
                (c["id"], c["status"])
                for c in (p["checks"] if isinstance(p.get("checks"), list) else [])
                if isinstance(c, dict) and c.get("id") in CHECKS and c.get("status") in STATUSES
            )
            pairs.append(Pair(a, b, p["state"], checks))
        return PeerSharing(tuple(pairs)) if pairs else None
