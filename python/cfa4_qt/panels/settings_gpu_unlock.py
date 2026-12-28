"""GPU Unlock datasheet in Settings ▸ Hardware & Devices (CFA4-SETTINGS-HW-007 L2,
``docs/plans/CFA4-SETTINGS-HW-007.md`` §5).

What the engine's pinned upstream snapshot says about each NVIDIA GPU (``hardware.inventory``
``gpuUnlock``): a line on the Accelerators page's Details tab with a link, and a read-only "GPU Unlock
(information)" section under System Settings (root) with the cards' status, source, commit, licence,
the snapshot date, the watch list and the upstream installation guides. There is no button: CFA4 does
not install it. An older engine without ``gpuUnlock`` shows neither.

Object names: ``settings.accelerators.gpuUnlock.<device node>``, ``settings.system.gpuUnlock``,
``settings.system.gpuUnlock.watchlist``.
"""

from __future__ import annotations

from collections.abc import Callable
from html import escape

from PySide6.QtCore import Qt
from PySide6.QtWidgets import QGroupBox, QLabel, QVBoxLayout, QWidget

from .. import theme
from ..hardware_report import Device, GpuUnlock, Hardware, pci_name
from ..i18n import N_, fmt, tr
from ..design import content_panels as CP
from ..design import scale

STATUS_TITLES = {
    "measured": N_("Upstream measurement"),
    "reported": N_("Reported"),
    "experimental": N_("Experimental"),
    "untested": N_("Untested"),
    "unsupported": N_("Not supported"),
}
STATUS_NOTES = {
    "measured": N_("The upstream measured this exact card, stock and unlocked."),
    "reported": N_("Based on user reports, not on a measurement of this exact card."),
    "experimental": N_("The upstream allows it only with its own switch ({switch}) and the card's exact PCI address."),
    "untested": N_("The module accepts this card, but there is no measurement or report."),
    "unsupported": N_("On no upstream list. Professional cards (RTX A-series, data centre) already run at full tensor rate: there is nothing to unlock."),
}
WATCH_STATES = {
    "hardware_blocked": N_("Hardware-blocked"),
    "partly_works": N_("Partly works, not installable"),
}
# the plan's colours: green, yellow, orange, orange, grey
STATUS_COLOURS = {"measured": CP.GPU_MEASURED, "reported": CP.GPU_REPORTED, "experimental": CP.GPU_EXPERIMENTAL, "untested": CP.GPU_EXPERIMENTAL}


def status_text(g: GpuUnlock) -> str:
    return fmt("GPU Unlock: {status}", status=tr(STATUS_TITLES.get(g.status, g.status)))


def status_note(g: GpuUnlock) -> str:
    text = fmt(STATUS_NOTES.get(g.status, ""), switch=g.switch or "—")
    if g.laptop:
        text += " " + tr("Laptop GPU: the unlock may be lost when the machine powers the GPU down while idle.")
    return text


def _status_label(parent: QWidget, g: GpuUnlock, name: str) -> QLabel:
    label = QLabel(f"<b>{escape(status_text(g))}</b><br>{escape(status_note(g))}", parent)
    label.setObjectName(name)
    label.setWordWrap(True)
    colour = STATUS_COLOURS.get(g.status, theme.current().text_dim)
    label.setStyleSheet(f"QLabel {{ border-left: 3px solid {colour}; padding-left: 6px; }}")
    return label


def accelerator_line(parent: QWidget, d: Device, link: Callable[[QWidget, str, str], QWidget]) -> QWidget | None:
    """The Details tab's GPU Unlock line and its link to the datasheet; ``None`` when there is none."""
    g = d.gpu_unlock
    if g is None:
        return None
    box = QWidget(parent)
    col = QVBoxLayout(box)
    col.setContentsMargins(0, scale.px(6), 0, 0)
    col.addWidget(_status_label(box, g, f"settings.accelerators.gpuUnlock.{d.node or 'gpu'}"))
    col.addWidget(link(box, "settings.accelerators.gpuUnlockLink", tr("GPU Unlock datasheet on System Settings (root)…")), 0, Qt.AlignmentFlag.AlignLeft)
    return box


def system_section(parent: QWidget, hw: Hardware | None) -> QWidget | None:
    """The read-only "GPU Unlock (information)" section; ``None`` without a report or with an older engine."""
    if hw is None or hw.gpu_unlock is None:
        return None
    snap = hw.gpu_unlock
    group = QGroupBox(tr("GPU Unlock (information)"), parent)
    group.setObjectName("settings.system.gpuUnlock")
    col = QVBoxLayout(group)

    def text(t: str, name: str = "", dim: bool = False, rich: bool = False) -> QLabel:
        label = QLabel(t, group)
        label.setWordWrap(True)
        if name:
            label.setObjectName(name)
        if rich:
            label.setTextFormat(Qt.TextFormat.RichText)
            label.setOpenExternalLinks(True)
        if dim:
            label.setStyleSheet(f"color: {theme.current().text_dim};")
        col.addWidget(label)
        return label

    text(tr("CFA4 does not install this. It is a boot-changing, NVIDIA-only, GPL-2.0-only kernel module."), "settings.system.gpuUnlock.notice")
    nvidia = [d for d in hw.devices if d.gpu_unlock is not None]
    if not nvidia:
        text(tr("No NVIDIA GPU found."), "settings.system.gpuUnlock.none", dim=True)
    for i, d in enumerate(nvidia):
        g = d.gpu_unlock
        if g is None:
            continue
        title = pci_name(d.pci_vendor, d.pci_device) or d.name or tr("NVIDIA GPU")
        text(f"<b>{escape(title)}</b> ({escape(d.pci_id)})", rich=True)
        col.addWidget(_status_label(group, g, f"settings.system.gpuUnlock.card{i}"))
        if g.source is not None:
            s = g.source
            text(fmt("Source: {project} {version}, commit {commit}, licence {license}", project=s.project, version=s.version,
                     commit=s.commit[:12], license=s.license), dim=True)
    sources = ", ".join(f"{s.project} {s.version} ({s.commit[:12]})" for s in snap.sources)
    text(fmt("Snapshot of {date}: {sources}", date=snap.date, sources=sources), "settings.system.gpuUnlock.snapshot", dim=True)
    lines = [fmt("{project} (10de:{device}): {state}", project=w.project, device=f"{w.device:04x}", state=tr(WATCH_STATES.get(w.state, w.state)))
             for w in snap.watchlist]
    text(tr("Watch list (not installable):") + "\n" + ("\n".join(lines) or tr("Nothing to report.")), "settings.system.gpuUnlock.watchlist")
    links = " · ".join(f'<a href="{escape(s.url, quote=True)}">{escape(s.project)}</a>' for s in snap.sources if s.url.startswith("https://"))
    if links:
        text(escape(tr("Upstream installation guides:")) + " " + links, "settings.system.gpuUnlock.links", rich=True)
    return group
