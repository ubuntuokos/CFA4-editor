"""The engine's hardware and codec reports, as the Settings pages read them (CFA4-SETTINGS-HW-002).

``hardware.inventory`` and ``codecs.capabilities`` (``cfa4-cli serve``) answer the same JSON as
``cfa4-cli hardware`` and ``cfa4-cli codecs``: the GPUs and NPUs the system reports, the backend
chain per job, and what this machine decodes and encodes. The parsers accept partial or odd
answers (an older engine, a field it leaves out) and never raise on them except for a missing top
level object; PCI names come from the system's ``pci.ids`` when it has one.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from .i18n import N_
from .peer_sharing_report import PeerSharing
from .topology_report import GpuPlace, parse_topology

PCI_IDS_PATHS = (Path("/usr/share/hwdata/pci.ids"), Path("/usr/share/misc/pci.ids"))
MAX_PCI_IDS_BYTES = 8 * 1024 * 1024

# cfa4_route::Reason: why a backend is not used for a job
SKIP_REASONS = {
    "no_device": N_("no suitable device"),
    "not_implemented": N_("not implemented yet"),
    "not_registered": N_("not in this build"),
    "not_preferred": N_("left out by the preference"),
    "vendor_locked": N_("vendor-locked backends are switched off"),
    "disabled": N_("switched off in the settings"),
    "failed": N_("failed while running"),
    "not_enough_memory": N_("not enough free memory"),
    "declined": N_("the backend does not take this job here"),
}

# cfa4_route::Family: the jobs the routing table plans
WORKLOAD_TITLES = {
    "display": N_("Preview, compositing and effects"),
    "codec_decode": N_("Video decoding"),
    "codec_encode": N_("Video encoding"),
    "ai": N_("Local AI (speech, voices)"),
    "compute": N_("General compute"),
}


class ReportError(ValueError):
    """The answer is not a report at all."""


def _str(value: Any, default: str = "") -> str:
    return value if isinstance(value, str) else default


def _obj(value: Any) -> dict[str, Any]:
    return value if isinstance(value, dict) else {}


def _ident(value: Any) -> int:
    return value if isinstance(value, int) and not isinstance(value, bool) and 0 <= value <= 0xFFFFF else 0


GPU_UNLOCK_STATUSES = ("measured", "reported", "experimental", "untested", "unsupported")


@dataclass(frozen=True)
class UnlockSource:
    """A pinned GPU Unlock upstream (CFA4-SETTINGS-HW-007)."""

    project: str
    url: str
    commit: str
    version: str = ""
    license: str = ""
    date: str = ""


@dataclass(frozen=True)
class UnlockWatch:
    project: str
    url: str
    device: int
    state: str  # "hardware_blocked" | "partly_works"
    license: str = ""


@dataclass(frozen=True)
class GpuUnlock:
    """``gpuUnlock`` of one NVIDIA GPU in ``hardware.inventory`` (CFA4-SETTINGS-HW-007)."""

    status: str
    source: UnlockSource | None = None
    switch: str = ""
    laptop: bool = False
    watchlist: tuple[UnlockWatch, ...] = ()

    @staticmethod
    def parse(raw: Any) -> GpuUnlock | None:
        if not isinstance(raw, dict) or raw.get("status") not in GPU_UNLOCK_STATUSES:
            return None
        return GpuUnlock(raw["status"], _source(raw.get("source")), _str(raw.get("switch")), raw.get("laptop") is True, _watchlist(raw.get("watchlist")))


@dataclass(frozen=True)
class UnlockSnapshot:
    """The top-level ``gpuUnlock`` of ``hardware.inventory``: the snapshot date, its sources and the watch list."""

    date: str
    sources: tuple[UnlockSource, ...]
    watchlist: tuple[UnlockWatch, ...]

    @staticmethod
    def parse(raw: Any) -> UnlockSnapshot | None:
        if not isinstance(raw, dict) or not isinstance(raw.get("date"), str):
            return None
        sources = tuple(s for s in (_source(x) for x in raw.get("sources") or [] if isinstance(raw.get("sources"), list)) if s is not None)
        return UnlockSnapshot(raw["date"], sources, _watchlist(raw.get("watchlist")))


def _source(raw: Any) -> UnlockSource | None:
    if not isinstance(raw, dict) or not isinstance(raw.get("project"), str):
        return None
    return UnlockSource(raw["project"], _str(raw.get("url")), _str(raw.get("commit")), _str(raw.get("version")), _str(raw.get("license")), _str(raw.get("date")))


def _watchlist(raw: Any) -> tuple[UnlockWatch, ...]:
    return tuple(UnlockWatch(w["project"], _str(w.get("url")), _ident(w.get("device")), _str(w.get("state")), _str(w.get("license")))
                 for w in raw if isinstance(w, dict) and isinstance(w.get("project"), str)) if isinstance(raw, list) else ()


@dataclass(frozen=True)
class AiUse:
    """``aiUse`` of one GPU in ``hardware.inventory`` (CFA4-ADAPTIVE-CAPABILITY-001 §8): whether it takes
    AI work, and the user's switch for it (``setting`` None: not set)."""

    key: str  # "" when the card cannot be identified, so nothing can be saved for it
    enabled: bool
    default: bool
    setting: bool | None
    reason: str = ""
    drives_display: bool | None = None

    @property
    def checked(self) -> bool:
        return self.default if self.setting is None else self.setting

    @staticmethod
    def parse(device: Any) -> AiUse | None:
        raw = _obj(device).get("aiUse")
        if not isinstance(raw, dict) or not isinstance(raw.get("enabled"), bool):
            return None
        setting = raw.get("setting")
        display = _obj(device).get("drivesDisplay")
        return AiUse(_str(raw.get("key")), raw["enabled"], raw.get("default") is True, setting if isinstance(setting, bool) else None,
                     _str(raw.get("reason")), display if isinstance(display, bool) else None)


def ai_compute(raw: Any) -> dict[str, str]:
    """``aiRuntime.devices``: the NVIDIA compute capability the AI service reads, by PCI address."""
    found: dict[str, str] = {}
    devices = _obj(raw).get("devices")
    for d in devices if isinstance(devices, list) else []:
        pci = _obj(_obj(d).get("topology")).get("pci_bus_id")
        sm = _obj(_obj(_obj(_obj(d).get("compute")).get("architecture")).get("NvidiaSm"))
        major, minor = sm.get("major"), sm.get("minor")
        if isinstance(pci, str) and isinstance(major, int) and isinstance(minor, int):
            found[pci] = f"{major}.{minor}"
    return found


def _count(value: Any) -> int | None:
    return value if isinstance(value, int) and not isinstance(value, bool) and value >= 0 else None


def _flag(value: Any) -> bool | None:
    return value if isinstance(value, bool) else None


def _codec_lines(codecs: Any) -> tuple[str, ...]:
    """``{"nvdec": {"h264": true, …}}`` as ``NVDEC: h264, hevc``."""
    lines = []
    for backend, answers in sorted(_obj(codecs).items()):
        on = [name for name, supported in _obj(answers).items() if supported is True]
        lines.append(f"{str(backend).upper()}: {', '.join(on) or '—'}")
    return tuple(lines)


@dataclass(frozen=True)
class Capability:
    """``capability`` of one GPU in ``hardware.inventory``; None and "" are what no driver reports."""

    tier: str = ""
    driver_version: str = ""
    integrated: bool | None = None
    vram_total: int | None = None
    vram_free: int | None = None
    compute: str = ""
    display: bool | None = None
    vulkan: str = ""
    fp16: bool | None = None
    fp64: bool | None = None
    decode: tuple[str, ...] = ()
    encode: tuple[str, ...] = ()
    backends: tuple[tuple[str, bool, str], ...] = ()

    @staticmethod
    def parse(device: Any) -> Capability | None:
        device = _obj(device)
        raw = device.get("capability")
        if not isinstance(raw, dict):
            return None
        precision = _obj(raw.get("precision"))
        codecs = _obj(raw.get("codecs"))
        backends = tuple(
            (b["backend"], b.get("usable") is True, _str(b.get("reason")))
            for b in device.get("backends") or [] if isinstance(b, dict) and isinstance(b.get("backend"), str)
        )
        return Capability(_str(raw.get("supportTier")), _str(raw.get("driverVersion")), _flag(raw.get("integrated")),
                          _count(device.get("vramBytes")), _count(raw.get("vramFreeBytes")), _str(device.get("computeCapability")),
                          _flag(device.get("drivesDisplay")), _str(_obj(raw.get("vulkan")).get("name")), _flag(precision.get("fp16")),
                          _flag(precision.get("fp64")), _codec_lines(codecs.get("decode")), _codec_lines(codecs.get("encode")), backends)


@dataclass(frozen=True)
class Device:
    kind: str
    vendor: str
    pci_vendor: int
    pci_device: int
    driver: str
    node: str
    name: str = ""
    gpu_unlock: GpuUnlock | None = None  # NVIDIA GPUs of an engine with the datasheet (CFA4-SETTINGS-HW-007)
    ai_use: AiUse | None = None  # GPUs of an engine with the per-card AI switch
    capability: Capability | None = None  # GPUs of an engine with the capability report

    @property
    def pci_id(self) -> str:
        return f"{self.pci_vendor:04x}:{self.pci_device:04x}" if self.pci_vendor else "—"


@dataclass(frozen=True)
class Plan:
    workload: str
    chain: tuple[str, ...]
    skipped: tuple[tuple[str, str], ...] = ()


# cfa4_route::TaskId: the jobs the engine routes while it runs (``perf.stats`` ``route.chains``)
TASK_TITLES = {
    "display.composite": N_("Compositing (preview and export)"),
    "video.decode": N_("Video decoding"),
    "video.encode.h264": N_("H.264 export encoding"),
    "video.encode.hevc": N_("H.265 export encoding"),
}
MAX_LIVE_ROUTES = 256
MAX_LIVE_DECLINED = 64


def _declined_text(entry: dict[str, Any]) -> str:
    """One passed-over route as words: ``backend@device: why``."""
    reason = _obj(entry.get("reason"))
    kind = _str(reason.get("kind"))
    why = _str(reason.get("why")) if kind == "declined" else ""
    if not why:
        why = SKIP_REASONS.get(kind, kind or "?")
    if kind == "not_enough_memory":
        why = f"{why} ({_ident(reason.get('free_mb'))} / {_ident(reason.get('need_mb'))} MB)"
    device = _str(entry.get("device"))
    return f"{_str(entry.get('backend'))}{'@' + device if device else ''}: {why}"


@dataclass(frozen=True)
class LiveRoute:
    """A routed task of the running engine: the route that runs first, its fallbacks and the routes
    passed over (``perf.stats`` ``route.chains``)."""

    task: str
    backend: str
    device: str
    fallbacks: tuple[str, ...]
    declined: tuple[str, ...]

    @staticmethod
    def parse_all(raw: Any) -> tuple[LiveRoute, ...]:
        """The routes of a ``perf.stats`` answer; anything else (an older engine) is no routes."""
        chains = _obj(_obj(raw).get("route")).get("chains")
        routes: list[LiveRoute] = []
        for c in chains if isinstance(chains, list) else []:
            if not isinstance(c, dict) or not isinstance(c.get("task"), str) or len(routes) >= MAX_LIVE_ROUTES:
                continue
            hops = [
                (_str(r.get("backend")), _str(r.get("device")))
                for r in c.get("routes") or [] if isinstance(r, dict) and isinstance(r.get("backend"), str)
            ]
            declined = tuple(
                _declined_text(d) for d in (c.get("declined") or [])[:MAX_LIVE_DECLINED] if isinstance(d, dict)
            )
            first = hops[0] if hops else ("none", "")
            routes.append(LiveRoute(c["task"], first[0], first[1], tuple(f"{b}@{d}" for b, d in hops[1:]), declined))
        return tuple(sorted(routes, key=lambda r: r.task))


# cfa4_route::Family the user chooses a device for (``route.preferences``)
CHOICE_TITLES = {
    "display": N_("Preview and compositing"),
    "codec_decode": N_("Video decoding"),
}
MAX_CHOICE_DEVICES = 64


@dataclass(frozen=True)
class FamilyChoice:
    """One family's saved choice (``auto``, ``cpu`` or a device id) and the one in force since start."""

    family: str
    preference: str
    applied: str | None


@dataclass(frozen=True)
class RouteChoices:
    """``route.preferences``: the device choices saved in the user's file against the ones in force."""

    families: tuple[FamilyChoice, ...]
    allow_vendor_locked: bool
    devices: tuple[tuple[str, str], ...]  # (id, name) of the GPUs a family may be pointed at
    restart_required: bool
    warning: str

    @staticmethod
    def parse(raw: Any) -> RouteChoices | None:
        """The answer of ``route.preferences``; ``None`` when it is not one (an older engine)."""
        if not isinstance(raw, dict) or not isinstance(raw.get("families"), list):
            return None
        families = tuple(
            FamilyChoice(_str(f.get("family")), _str(f.get("preference"), "auto"), f["applied"] if isinstance(f.get("applied"), str) else None)
            for f in raw["families"] if isinstance(f, dict) and _str(f.get("family")) in CHOICE_TITLES
        )
        devices = tuple(
            (_str(d.get("id")), _str(d.get("name")) or _str(d.get("id")))
            for d in (raw.get("devices") or [])[:MAX_CHOICE_DEVICES]
            if isinstance(d, dict) and d.get("kind") == "gpu" and _str(d.get("id"))
        ) if isinstance(raw.get("devices"), list) else ()
        return RouteChoices(families, raw.get("allowVendorLocked") is not False, devices, raw.get("restartRequired") is True, _str(raw.get("warning")))

AMD_AVAILABILITY = frozenset({"gpu_experimental", "cpu_only", "unavailable"})


@dataclass(frozen=True)
class Amd:
    """``amd`` of ``hardware.inventory``: what an AMD GPU can do with the ROCm runtime found (read-only; experimental)."""

    availability: str  # "gpu_experimental" | "cpu_only" | "unavailable"
    amd_gpus: int = 0
    reason: str = ""
    version: str = ""

    @staticmethod
    def parse(raw: Any) -> Amd | None:
        a = raw.get("assessment") if isinstance(raw, dict) else None
        if not isinstance(a, dict) or a.get("availability") not in AMD_AVAILABILITY:
            return None
        rocm = raw.get("rocm")
        return Amd(a["availability"], _ident(a.get("amd_gpus")), _str(a.get("reason")), _str(rocm.get("version")) if isinstance(rocm, dict) else "")


@dataclass(frozen=True)
class Hardware:
    devices: tuple[Device, ...]
    plans: tuple[Plan, ...]
    notes: tuple[str, ...] = field(default_factory=tuple)
    gpu_unlock: UnlockSnapshot | None = None
    amd: Amd | None = None
    peer_sharing: PeerSharing | None = None
    topology: tuple[GpuPlace, ...] = ()

    @staticmethod
    def parse(raw: Any) -> Hardware:
        if not isinstance(raw, dict) or not isinstance(raw.get("inventory"), dict):
            raise ReportError("hardware report must be an object with an inventory")
        inv = raw["inventory"]
        devices = tuple(
            Device(_str(d.get("kind"), "gpu"), _str(d.get("vendor"), "other"), _ident(d.get("pci_vendor")),
                   _ident(d.get("pci_device")), _str(d.get("driver")), _str(d.get("node")), _str(d.get("name")),
                   GpuUnlock.parse(d.get("gpuUnlock")), AiUse.parse(d), Capability.parse(d))
            for d in inv.get("devices") or [] if isinstance(d, dict)
        )
        plans = []
        for p in raw.get("plans") or []:
            if not isinstance(p, dict) or not isinstance(p.get("workload"), str):
                continue
            chain = tuple(b for b in p.get("chain") or [] if isinstance(b, str)) or ("cpu",)
            # `needs` says what is missing in words; `reason` is the code
            skipped = tuple(
                (s["backend"], _str(s.get("needs")) or SKIP_REASONS.get(_str(s.get("reason")), _str(s.get("reason"))))
                for s in p.get("skipped") or [] if isinstance(s, dict) and isinstance(s.get("backend"), str)
            )
            plans.append(Plan(p["workload"], chain, skipped))
        notes = tuple(n for n in inv.get("notes") or [] if isinstance(n, str))
        return Hardware(devices, tuple(plans), notes, UnlockSnapshot.parse(raw.get("gpuUnlock")), Amd.parse(raw.get("amd")),
                        PeerSharing.parse(raw.get("peerSharing")),
                        parse_topology(raw.get("topology")))


@dataclass(frozen=True)
class CodecRow:
    codec: str
    kind: str
    decode: str
    decode_note: str
    hardware_decode: str | None
    encode: str
    export_format: str | None


@dataclass(frozen=True)
class Backend:
    """A media backend found or not found on this machine (hardware decoder, GStreamer)."""

    name: str | None
    reason: str


@dataclass(frozen=True)
class Codecs:
    rows: tuple[CodecRow, ...]
    hardware_decoder: Backend
    gstreamer: Backend
    gstreamer_compiled_in: bool

    @staticmethod
    def parse(raw: Any) -> Codecs:
        if not isinstance(raw, dict) or not isinstance(raw.get("codecs"), list):
            raise ReportError("codec report must be an object with codecs")
        rows = tuple(
            CodecRow(r["codec"], _str(r.get("kind"), "video"), _str(r.get("decode"), "none"), _str(r.get("decodeNote")),
                     r.get("hardwareDecode") if isinstance(r.get("hardwareDecode"), str) else None,
                     _str(r.get("encode"), "none"),
                     r.get("exportFormat") if isinstance(r.get("exportFormat"), str) else None)
            for r in raw["codecs"] if isinstance(r, dict) and isinstance(r.get("codec"), str)
        )
        hw = _obj(raw.get("hardwareDecoder"))
        gst = _obj(raw.get("gstreamer"))
        return Codecs(
            rows,
            Backend(hw.get("backend") if isinstance(hw.get("backend"), str) else None, _str(hw.get("reason"))),
            Backend(gst.get("version") if gst.get("available") is True and isinstance(gst.get("version"), str) else None,
                    _str(gst.get("reason"))),
            gst.get("compiledIn") is True,
        )


def pci_name(vendor: int, device: int, paths: tuple[Path, ...] = PCI_IDS_PATHS) -> str | None:
    """``Vendor Device`` from the system's pci.ids, or None when it is missing or does not list it."""
    if not vendor:
        return None
    for path in paths:
        try:
            if not path.is_file() or path.stat().st_size > MAX_PCI_IDS_BYTES:
                continue
            text = path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        vendor_name = None
        for line in text.splitlines():
            if not line or line.startswith("#"):
                continue
            if not line.startswith("\t"):
                if vendor_name is not None:
                    break  # past our vendor's block
                if line[:4].lower() == f"{vendor:04x}":
                    vendor_name = line[4:].strip()
            elif vendor_name is not None and not line.startswith("\t\t") and line[1:5].lower() == f"{device:04x}":
                return f"{vendor_name} {line[5:].strip()}"
        if vendor_name is not None:
            return vendor_name
    return None
