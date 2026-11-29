"""GPU Unlock information (``docs/plans/CFA4-SETTINGS-HW-007.md``).

GPU Unlock is an optional, NVIDIA-only, GPL-2.0-only kernel module that lifts the half-rate cap on
the FP16/BF16/TF32 tensor math of GeForce cards. CFA4 does not install it: the pages only show what
the pinned upstream snapshot (``cfa4_route::gpu_unlock``, ``gpuUnlock`` in ``hardware.inventory``)
says about each NVIDIA GPU of this machine.

- Accelerators (GPU / NPU) ▸ Details: one line per NVIDIA GPU and a link to the section below
  (``settings.accelerators.gpuUnlock.<node>``).
- System Settings (root): a read-only section with the cards, the sources and the watch list
  (``settings.system.gpuUnlock``, ``settings.system.gpuUnlock.watchlist``). No buttons.

An engine without ``gpuUnlock`` shows neither.
"""

from __future__ import annotations

from collections.abc import Callable
from html import escape

from PySide6.QtCore import Qt
from PySide6.QtWidgets import QFrame, QLabel, QPushButton, QVBoxLayout, QWidget

from .. import theme
from ..hardware_report import Device, GpuUnlock, Hardware, pci_name
from ..i18n import N_, fmt, tr

STATUS_TITLES = {
    "measured": N_("Upstream measurement"),
    "reported": N_("Reported"),
    "experimental": N_("Experimental"),
    "untested": N_("Untested"),
    "unsupported": N_("Not supported"),
}
STATUS_NOTES = {
    "measured": N_("Upstream measured this exact card before and after unlocking (not a CFA4 measurement)."),
    "reported": N_("Based on user reports for this model."),
    "untested": N_("The module accepts this card, but there is no measurement or report."),
    "unsupported": N_("On no upstream list. Professional RTX A-series cards already run tensor math at full rate."),
}
WATCH_NOTES = {
    "hardware_blocked": N_("vGPU on the RTX 5090: the GPU's firmware stops at registers that are fused off on GeForce cards."),
    "partly_working": N_("The RTX 5090 shown as an RTX PRO 6000: CUDA in one Linux virtual machine; no graphics, one vGPU, no Windows guest. Needs NVIDIA's vGPU driver and licence."),
}
WATCH_TITLES = {
    "hardware_blocked": N_("Hardware-blocked"),
    "partly_working": N_("Partly working, not installable"),
}


def nvidia_gpus(hw: Hardware) -> list[Device]:
    """The GPUs the engine judged (NVIDIA only)."""
    return [d for d in hw.devices if d.gpu_unlock is not None]


def status_title(u: GpuUnlock) -> str:
    return tr(STATUS_TITLES.get(u.status, u.status))


def notes(u: GpuUnlock) -> list[str]:
    """What the status means for this card, then the laptop warning."""
    if u.status == "experimental":
        text = fmt("Upstream allows it only with its experimental switch {flag}.", flag=u.opt_in or "?")
        if u.exact_address:
            text += " " + tr("The card must also be named by its exact PCI address.")
        out = [text]
    else:
        out = [tr(STATUS_NOTES[u.status])] if u.status in STATUS_NOTES else []
    if u.laptop:
        out.append(tr("Laptop GPU: the unlock is lost when the laptop switches the GPU off while idle."))
    return out


def _label(parent: QWidget, text: str, name: str = "", dim: bool = False, bold: bool = False, rich: bool = False) -> QLabel:
    label = QLabel(text, parent)
    label.setWordWrap(True)
    if name:
        label.setObjectName(name)
    if rich:
        label.setTextFormat(Qt.TextFormat.RichText)
        label.setOpenExternalLinks(True)
    else:
        label.setTextFormat(Qt.TextFormat.PlainText)
    style = []
    if dim:
        style.append(f"color: {theme.current().text_dim}; font-size: 11.5px;")
    if bold:
        style.append("font-weight: bold;")
    if style:
        label.setStyleSheet(" ".join(style))
    return label


def device_rows(parent: QWidget, layout: QVBoxLayout, d: Device, open_page: Callable[[str], None] | None, system_page: str) -> None:
    """The Accelerators ▸ Details lines of one NVIDIA GPU."""
    u = d.gpu_unlock
    if u is None:
        return
    layout.addWidget(_label(parent, fmt("GPU Unlock: {status}", status=status_title(u)), f"settings.accelerators.gpuUnlock.{d.node}"))
    for line in notes(u):
        layout.addWidget(_label(parent, line, dim=True))
    if open_page is not None:
        b = QPushButton(tr("GPU Unlock details: System Settings (root)…"), parent)
        b.setObjectName(f"settings.accelerators.gpuUnlock.{d.node}.open")
        b.setAutoDefault(False)
        b.setFlat(True)
        b.setStyleSheet(f"color: {theme.current().accent}; text-align: left;")
        b.clicked.connect(lambda _c=False: open_page(system_page))
        layout.addWidget(b, 0, Qt.AlignmentFlag.AlignLeft)


def section(parent: QWidget, hw: Hardware | None) -> QWidget | None:
    """The System Settings (root) section, or None when the engine sent no snapshot."""
    snap = hw.gpu_unlock if hw is not None else None
    if hw is None or snap is None:
        return None
    frame = QFrame(parent)
    frame.setObjectName("settings.system.gpuUnlock")
    frame.setFrameShape(QFrame.Shape.StyledPanel)
    v = QVBoxLayout(frame)
    v.addWidget(_label(frame, tr("GPU Unlock (information)"), bold=True))
    v.addWidget(_label(frame, tr("CFA4 does not install this. It is an NVIDIA-only, GPL-2.0-only kernel module that changes how the system boots."), dim=True))
    gpus = nvidia_gpus(hw)
    if not gpus:
        v.addWidget(_label(frame, tr("No NVIDIA GPU found."), "settings.system.gpuUnlock.none"))
    for d in gpus:
        u = d.gpu_unlock
        if u is None:
            continue
        name = pci_name(d.pci_vendor, d.pci_device) or d.name or tr("Unknown device")
        v.addWidget(_label(frame, f"{name} ({d.pci_id}): {status_title(u)}", f"settings.system.gpuUnlock.{d.node}"))
        for line in notes(u):
            v.addWidget(_label(frame, line, dim=True))
        if u.source is not None:
            s = u.source
            text = fmt("Source: {project} {version}, commit {commit} ({date}), licence {licence}. Installation guide: upstream page.",
                       project=s.project, version=s.version, commit=s.commit[:12], date=s.date, licence=s.licence)
            link = f'<a href="{escape(s.url, quote=True)}">{escape(s.project)}</a>'
            v.addWidget(_label(frame, escape(text).replace(escape(s.project), link, 1), dim=True, rich=True))
    v.addWidget(_label(frame, fmt("Card list as of {date}, from fixed upstream commits; CFA4 downloads nothing.", date=snap.date), dim=True))
    if snap.watchlist:
        v.addWidget(_label(frame, tr("Watch list (not installable)"), bold=True))
        box = QWidget(frame)
        box.setObjectName("settings.system.gpuUnlock.watchlist")
        rows = QVBoxLayout(box)
        rows.setContentsMargins(0, 0, 0, 0)
        for w in snap.watchlist:
            link = f'<a href="{escape(w.url, quote=True)}">{escape(w.project)}</a>'
            state = escape(tr(WATCH_TITLES.get(w.status, w.status)))
            rows.addWidget(_label(box, f"{link}: {state}", f"settings.system.gpuUnlock.watch.{w.status}", rich=True))
            note = tr(WATCH_NOTES[w.status]) if w.status in WATCH_NOTES else w.note
            rows.addWidget(_label(box, f"{note} " + fmt("Licence: {licence}.", licence=w.licence), dim=True))
        v.addWidget(box)
    return frame
