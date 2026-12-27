"""Hardware & Devices ▸ **Overview** (CFA4-SETTINGS-HW-003 R4): the machine at a glance, read only.

One row per hardware page: a summary line, warnings (``⚠``) when something needs the user, and
**Open…**, which opens that page. The rows come from reports the dialog already asks for
(``hardware.inventory``, ``codecs.capabilities``, ``system.components``, ``surface.devices``), the
audio devices Qt reports and the Memory page's own value; nothing is asked of the system here.
Later pages add their rows through :data:`EXTRA_ROWS` (HW-004: Displays, Storage).

Object names: ``settings.overview``, ``settings.overview.<page>`` (a row's frame),
``settings.overview.<page>.summary``, ``settings.overview.<page>.warning``,
``settings.overview.<page>.open``.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from typing import Any

from PySide6.QtWidgets import QFrame, QHBoxLayout, QLabel, QPushButton, QVBoxLayout, QWidget

from .. import theme
from ..i18n import N_, fmt, tr
from ..design import scale

OVERVIEW_PAGE = "hardwareOverview"
OVERVIEW_TITLE = N_("Overview")


@dataclass(frozen=True)
class Row:
    page: str
    title: str
    summary: str
    warnings: tuple[str, ...] = ()


# extra rows from later pages: (after page id, builder(dialog) -> Row | None)
EXTRA_ROWS: list[tuple[str, Callable[[Any], Row | None]]] = []


def _accelerators(d: Any) -> Row:
    hw = d.hardware.hardware
    warnings: list[str] = []
    if hw is None:
        summary = fmt("Detection failed: {error}", error=d.hardware.hardware_error) if d.hardware.hardware_error else tr("Detecting…")
    else:
        gpus = sum(1 for x in hw.devices if x.kind == "gpu")
        npus = sum(1 for x in hw.devices if x.kind == "npu")
        summary = fmt("{gpus} GPU, {npus} NPU", gpus=gpus, npus=npus) if hw.devices else tr("No GPU or NPU: everything runs on the CPU.")
    rep = d.system.report
    gpu = rep.get("gpu-access") if rep is not None else None
    if gpu is not None and gpu.state == "missing":
        warnings.append(tr("A GPU or NPU cannot be opened: a group membership is missing (System Settings (root))."))
    if gpu is not None and gpu.state == "pending_logout":
        warnings.append(tr("Log out and in again for the GPU group to take effect."))
    return Row("accelerators", tr("Accelerators (GPU / NPU)"), summary, tuple(warnings))


def _decoding(d: Any) -> Row:
    c = d.hardware.codecs
    if c is None:
        summary = fmt("Detection failed: {error}", error=d.hardware.codecs_error) if d.hardware.codecs_error else tr("Detecting…")
        return Row("decoding", tr("Decoding & Encoding"), summary)
    if c.hardware_decoder.name:
        return Row("decoding", tr("Decoding & Encoding"), fmt("Hardware decoder: {name}", name=c.hardware_decoder.name))
    reason = c.hardware_decoder.reason or tr("not found")
    return Row("decoding", tr("Decoding & Encoding"), tr("Software decoding only"), (fmt("No hardware decoder ({reason}).", reason=reason),))


def _system(d: Any) -> Row:
    from .settings_system import COMPONENT_TITLES, STATE_TITLES, SYSTEM_PAGE, SYSTEM_TITLE

    rep = d.system.report
    if rep is None:
        summary = fmt("Check failed: {error}", error=d.system.error) if d.system.error else tr("Checking…")
        return Row(SYSTEM_PAGE, tr(SYSTEM_TITLE), summary)
    parts = [f"{tr(COMPONENT_TITLES.get(c.id, c.id))}: {tr(STATE_TITLES.get(c.state, c.state))}" for c in rep.components]
    warnings = tuple(f"{tr(COMPONENT_TITLES.get(c.id, c.id))}: {c.details[0]}" for c in rep.components
                     if c.state in ("missing", "pending_logout") and c.details)
    return Row(SYSTEM_PAGE, tr(SYSTEM_TITLE), ", ".join(parts) or tr("No component."), warnings)


def _memory(d: Any) -> Row:
    from .settings import get, mb, number

    pages = getattr(d, "memory_pages", None)
    if pages is not None:
        # the machine's memory from hardware.memory (CFA4-SETTINGS-HW-008 N) and the cache warnings
        return Row("memory", tr("Memory"), pages.summary(), tuple(pages.warnings()))
    budget = int(number(get(d.values, "memory.frameCacheMb"), 0)) << 20
    return Row("memory", tr("Memory"), fmt("Decoded frames: {budget}", budget=mb(budget)))


def _audio(d: Any) -> Row:
    pages = getattr(d, "audio", None)
    if pages is not None and pages.devices is not None:
        # the device page's own list (CFA4-SETTINGS-HW-008 M): offline settings are warned about
        outs_n = sum(1 for x in pages.devices if x.output)
        warns = [] if outs_n else [tr("No audio output: playback is silent.")]
        warns += [fmt("{name} is not connected: the system default is used.", name=x.name) for x in pages.rows() if not x.online]
        return Row("audioHardware", tr("Audio Hardware"), fmt("{outputs} output(s), {inputs} input(s)", outputs=outs_n, inputs=len(pages.devices) - outs_n),
                   tuple(warns))
    dev = d.devices() if callable(d.devices) else {}
    dev = dev if isinstance(dev, dict) else {}
    outs = [x for x in dev.get("outputs") or [] if isinstance(x, str)]
    ins = [x for x in dev.get("inputs") or [] if isinstance(x, str)]
    warnings = () if outs else (tr("No audio output: playback is silent."),)
    return Row("audioHardware", tr("Audio Hardware"), fmt("{outputs} output(s), {inputs} input(s)", outputs=len(outs), inputs=len(ins)), warnings)


def _surfaces(d: Any) -> Row | None:
    # HW-005 R4: the row is MIDI & Control Devices and opens that page where the dialog has it
    pages = {str(c.get("id")) for c in d.categories}
    page, title = ("midi", tr("MIDI & Control Devices")) if "midi" in pages else ("controlSurfaces", tr("Control Surfaces"))
    s = d.overview_surfaces
    if s is None:
        return Row(page, title, tr("Detecting…"))
    devices = [x for x in s.get("devices") or [] if isinstance(x, dict)]
    problems = tuple(str(p) for p in s.get("problems") or [] if isinstance(p, str))
    summary = fmt("{count} device(s) connected", count=len(devices)) if devices else tr("No control surface connected.")
    return Row(page, title, summary, problems[:2])


def rows(d: Any) -> list[Row]:
    """The rows in display order, only for pages the dialog has."""
    pages = {str(c.get("id")) for c in d.categories}
    out: list[Row] = []
    for build in (_accelerators, _decoding, _system, _memory, _audio, _surfaces):
        r = build(d)
        if r is not None and r.page in pages:
            out.append(r)
    for after, extra in EXTRA_ROWS:
        r = extra(d)
        if r is None or r.page not in pages:
            continue
        i = next((n + 1 for n, x in enumerate(out) if x.page == after), len(out))
        out.insert(i, r)
    return out


def overview(parent: QWidget, d: Any, label: Callable[..., QLabel]) -> QWidget:
    box = QWidget(parent)
    box.setObjectName("settings.overview")
    col = QVBoxLayout(box)
    col.setContentsMargins(0, 0, 0, 0)
    col.setSpacing(scale.px(8))
    col.addWidget(label(box, tr("Read-only: the state of this machine's hardware at a glance. Each row opens its own page."), dim=True))
    accent = theme.current().accent
    for r in rows(d):
        frame = QFrame(box)
        frame.setObjectName(f"settings.overview.{r.page}")
        frame.setFrameShape(QFrame.Shape.StyledPanel)
        h = QHBoxLayout(frame)
        v = QVBoxLayout()
        v.addWidget(label(frame, r.title, bold=True))
        v.addWidget(label(frame, r.summary, f"settings.overview.{r.page}.summary"))
        if r.warnings:
            w = label(frame, "\n".join(f"⚠ {x}" for x in r.warnings), f"settings.overview.{r.page}.warning")
            w.setStyleSheet(f"color: {accent};")
            v.addWidget(w)
        h.addLayout(v, 1)
        b = QPushButton(tr("Open…"), frame)
        b.setObjectName(f"settings.overview.{r.page}.open")
        b.setAutoDefault(False)
        b.clicked.connect(lambda _c=False, p=r.page: d.select_page(p))
        h.addWidget(b)
        col.addWidget(frame)
    col.addStretch(1)
    return box
