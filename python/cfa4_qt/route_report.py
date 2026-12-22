"""The router's live decisions, as the Routes page reads them (CFA4-ACCEL-G5-REMAINING-001, R1/a).

``perf.stats`` answers ``route`` = ``{"chains": [...], "inventory": {...}, "coverage": [...]}`` (``cfa4_route::report``):
for every routed job the routes in the order they are tried (the first runs, the rest are the
fallback) and the routes passed over with the reason. The parser accepts partial or odd answers and
never raises on them; a user-visible reason is a stable code that this module maps to a translated
sentence, so the engine's English text is shown only as a detail.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any

from .i18n import N_, fmt, tr

# cfa4_route::TaskId -> the job as the user knows it
TASK_TITLES = {
    "display.composite": N_("Preview and compositing"),
    "video.decode": N_("Video decoding"),
    "video.encode.h264": N_("H.264 encoding"),
    "video.encode.hevc": N_("H.265 (HEVC) encoding"),
    "media.fallback": N_("Media import fallback"),
    "ai.speech.whisper": N_("Speech recognition"),
    "ai.speech.kokoro": N_("Speech synthesis"),
}

# cfa4_route::Reason (serde tag "kind")
REASON_TEXT = {
    "not_implemented": N_("not implemented yet"),
    "not_registered": N_("not in this build"),
    "vendor_locked": N_("vendor-locked backends are switched off"),
    "disabled": N_("switched off in the settings"),
    "no_device": N_("no suitable device"),
    "not_preferred": N_("left out by the preference"),
    "declined": N_("declined by the backend"),
    "not_enough_memory": N_("not enough free video memory ({free} MB free, {needed} MB needed)"),
    "failed": N_("failed while running"),
}

MAX_CHAINS = 256
MAX_ROUTES = 64


def _str(value: Any, default: str = "") -> str:
    return value if isinstance(value, str) else default


def _int(value: Any) -> int:
    return value if isinstance(value, int) and not isinstance(value, bool) and 0 <= value <= 1 << 40 else 0


@dataclass(frozen=True)
class RouteEntry:
    backend: str
    device: str
    experimental: bool = False


@dataclass(frozen=True)
class Passed:
    """A route passed over, with the reason code and (for ``declined``) the engine's own words."""

    backend: str
    device: str
    reason: str
    detail: str = ""
    free_mb: int = 0
    need_mb: int = 0

    def text(self) -> str:
        """The translated reason; an unknown code is shown as it is, never hidden."""
        template = REASON_TEXT.get(self.reason)
        if template is None:
            return self.reason or tr("unknown reason")
        if self.reason == "not_enough_memory":
            return fmt(template, free=self.free_mb, needed=self.need_mb)
        return tr(template)


@dataclass(frozen=True)
class Chain:
    task: str
    routes: tuple[RouteEntry, ...]
    passed: tuple[Passed, ...] = ()

    @property
    def title(self) -> str:
        known = TASK_TITLES.get(self.task)
        return tr(known) if known else self.task

    @property
    def runs_on(self) -> RouteEntry | None:
        return self.routes[0] if self.routes else None

    @property
    def fallback(self) -> tuple[RouteEntry, ...]:
        return self.routes[1:]

    @property
    def cpu_only(self) -> bool:
        first = self.runs_on
        return first is not None and first.device == "cpu" and not self.fallback


@dataclass(frozen=True)
class Routes:
    chains: tuple[Chain, ...] = ()
    adapter: str = field(default="")

    @staticmethod
    def parse(stats: Any) -> Routes:
        """The chains of a ``perf.stats`` answer (``route`` may be missing: an older engine)."""
        route = stats.get("route") if isinstance(stats, dict) else None
        if not isinstance(route, dict):
            return Routes()
        chains: list[Chain] = []
        for c in route.get("chains") or []:
            if not isinstance(c, dict) or not isinstance(c.get("task"), str) or len(chains) >= MAX_CHAINS:
                continue
            routes = tuple(
                RouteEntry(_str(r.get("backend")), _str(r.get("device")), r.get("experimental") is True)
                for r in (c.get("routes") or [])[:MAX_ROUTES]
                if isinstance(r, dict) and isinstance(r.get("backend"), str)
            )
            passed = []
            for d in (c.get("declined") or [])[:MAX_ROUTES]:
                if not isinstance(d, dict) or not isinstance(d.get("backend"), str):
                    continue
                reason = d.get("reason")
                r = reason if isinstance(reason, dict) else {}
                passed.append(
                    Passed(
                        d["backend"],
                        _str(d.get("device")),
                        _str(r.get("kind")),
                        _str(r.get("why")),
                        _int(r.get("free_mb")),
                        _int(r.get("need_mb")),
                    )
                )
            chains.append(Chain(c["task"], routes, tuple(passed)))
        chains.sort(key=lambda ch: ch.task)
        return Routes(tuple(chains), _str(route.get("adapter")))
