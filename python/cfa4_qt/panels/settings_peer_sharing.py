"""Settings ▸ Hardware & Devices ▸ Accelerators: why card-to-card memory sharing (VRAMShare) does or
does not work on this machine, and what the user can do (CFA4-VRAMSHARE-001 WP-07a, plan chapter 22).

Information only: CFA4 installs, runs and unlocks nothing here. Shown only when the engine reports
two or more NVIDIA GPUs.

Object names: ``settings.accelerators.peerSharing``, ``….pair<n>``, ``….warning``, ``….guide``.
"""

from __future__ import annotations

from PySide6.QtWidgets import QGroupBox, QLabel, QVBoxLayout, QWidget

from .. import theme
from ..i18n import N_, fmt, tr
from ..peer_sharing_report import Pair, PeerSharing

NAME = "settings.accelerators.peerSharing"
# the upstream release the plan was written against (plan chapter 3.1)
GUIDE_VERSION = "v2026.12.20.3"
GUIDE_URL = f"https://github.com/Cinderella-Man/vramshare/blob/{GUIDE_VERSION}/docs/guide.md"

STATE_TEXTS = {
    "notRecommended": N_("Not recommended on this machine."),
    "needsPreparation": N_("Preparation needed."),
    "moduleLoaded": N_("The VRAMShare module is loaded, but the copy between the cards is not verified: run the guide's copy test."),
    "unknown": N_("Cannot be determined: some data cannot be read."),
}
PROBLEM_TEXTS = {
    "cpu": N_("The two cards are on two different processors, so a direct copy can be slower than going through system memory. With the machine switched off, move both cards into slots of the same processor."),
    "chipset": N_("Both cards are behind the chipset, where copies can be lost without an error. Put at least one card into a slot wired to the processor."),
    "bar1": N_("The memory window (BAR1) is small, so only small buffers can be shared. Turn on Above 4G Decoding and Resizable BAR in the BIOS, or see the guide."),
    "secureBoot": N_("Secure Boot is on, so a locally built module cannot be loaded unless you sign it with your own key."),
    "iommu": N_("The IOMMU is translating addresses: the guide needs the kernel option iommu=pt."),
    "driver": N_("This NVIDIA driver branch is not supported (supported: 580, 590, 595, 615, 620)."),
    "module": N_("The VRAMShare module is not loaded."),
}
CHECK_TITLES = {
    "cpu": N_("Processor of each card"),
    "chipset": N_("Slot wiring"),
    "bar1": N_("Memory window (BAR1)"),
    "secureBoot": "Secure Boot",  # product and hardware names: not translated (tr returns them as is)
    "iommu": "IOMMU",
    "driver": N_("NVIDIA driver version"),
    "module": N_("VRAMShare module"),
}
UNREADABLE = N_("Not readable: {items}")
ALWAYS = (
    N_("You do not have to do anything: data moves between the cards through system memory."),
    N_("No CFA4 feature uses VRAMShare yet. Installing it only helps your own programs (llama.cpp, PyTorch, vLLM)."),
    N_("If your cards support CUDA P2P (check with nvidia-smi topo -p2p r), use that instead of VRAMShare."),
)
WARNING = N_("Warning: VRAMShare is experimental. It replaces an NVIDIA kernel module with a rebuilt one. The desktop session stops during the change, a driver or kernel fault can stop the machine and lose data, and support for your pair of cards is not guaranteed.")
GUIDE = N_("Setup guide of the VRAMShare project ({version})")


def pair_text(pair: Pair) -> str:
    lines = [f"{pair.a} ↔ {pair.b}: {tr(STATE_TEXTS[pair.state])}"]
    lines += [f"• {tr(PROBLEM_TEXTS[check])}" for check in pair.having("problem")]
    unknown = pair.having("unknown")
    if unknown:
        lines.append("• " + fmt(UNREADABLE, items=", ".join(tr(CHECK_TITLES[c]) for c in unknown)))
    return "\n".join(lines)


def _label(parent: QWidget, text: str, name: str, style: str = "") -> QLabel:
    label = QLabel(text, parent)
    label.setObjectName(name)
    label.setWordWrap(True)
    if style:
        label.setStyleSheet(f"QLabel {{ {style} }}")
    return label


def peer_sharing_section(parent: QWidget, sharing: PeerSharing | None) -> QWidget | None:
    """The section below the device list; ``None`` when the engine reports no pair."""
    if sharing is None:
        return None
    box = QGroupBox(tr("Memory sharing between graphics cards (VRAMShare)"), parent)
    box.setObjectName(NAME)
    col = QVBoxLayout(box)
    for i, pair in enumerate(sharing.pairs):
        col.addWidget(_label(box, pair_text(pair), f"{NAME}.pair{i}"))
    dim = f"color: {theme.current().text_dim};"
    for i, text in enumerate(ALWAYS):
        col.addWidget(_label(box, tr(text), f"{NAME}.note{i}", dim))
    col.addWidget(_label(box, tr(WARNING), f"{NAME}.warning", "border-left: 3px solid orange; padding-left: 6px;"))
    guide = _label(box, f'<a href="{GUIDE_URL}">{fmt(GUIDE, version=GUIDE_VERSION)}</a>', f"{NAME}.guide")
    guide.setOpenExternalLinks(True)
    col.addWidget(guide)
    return box
