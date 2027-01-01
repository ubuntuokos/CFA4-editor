"""Settings ▸ Control Surfaces ▸ Profile: the timecode on the device's display (CFA4-CONTROL-SURFACE-001 F-TC-C).

The switch is the person's own setting (``timecodeFeedback``, off by default; OK applies it). The carrier
says how the timecode reaches the device: a SysEx template with exactly one ``{tc}`` marker, the
encoding and the gap between two messages (``feedbackTimecode``). A template the engine would refuse is
not written to the draft; the reason is shown and the old value stays. Every widget has an automation id
``settings.controlSurfaces.profile.timecode.<name>``.
"""

from __future__ import annotations

import re
from collections.abc import Callable
from typing import Any

from PySide6.QtWidgets import QCheckBox, QComboBox, QHBoxLayout, QLabel, QLineEdit, QVBoxLayout, QWidget

from ..i18n import tr
from ..interaction.spin import CalcSpinBox

MARKER = "{tc}"
MAX_TOKENS = 64
MIN_INTERVAL_MS = 20
MAX_INTERVAL_MS = 1000
DEFAULT_INTERVAL_MS = 100
_HEX = re.compile(r"^[0-9A-Fa-f]{2}$")


def template_ok(text: str) -> bool:
    """The same rules as the engine: F0 … F7, one marker, hex data bytes below 0x80, at most 64 parts."""
    tokens = text.split()
    if not 3 <= len(tokens) <= MAX_TOKENS:
        return False
    if tokens[0].upper() != "F0" or tokens[-1].upper() != "F7":
        return False
    if sum(1 for t in tokens if t == MARKER) != 1:
        return False
    return all(t == MARKER or (_HEX.match(t) is not None and int(t, 16) < 0x80) for t in tokens[1:-1])


def carrier_of(setting: dict[str, Any]) -> dict[str, Any]:
    got = setting.get("feedbackTimecode")
    return got if isinstance(got, dict) else {}


def interval_of(carrier: dict[str, Any]) -> int:
    got = carrier.get("minIntervalMs")
    if isinstance(got, int) and not isinstance(got, bool):
        return min(max(got, MIN_INTERVAL_MS), MAX_INTERVAL_MS)
    return DEFAULT_INTERVAL_MS


def timecode_box(parent: QWidget, layout: QVBoxLayout, device: str, setting: dict[str, Any], state: dict[str, Any],
                 put: Callable[[str, str, Any], None]) -> None:
    """Add the switch and the carrier fields of ``device`` to ``layout``; ``put(device, key, value)`` writes the draft."""
    prefix = "settings.controlSurfaces.profile.timecode"
    carrier = carrier_of(setting)
    has_carrier = bool(carrier) or bool(state.get("timecodeCarrier"))
    switch = QCheckBox(tr("Show the timecode on the device display"), parent)
    switch.setObjectName(f"{prefix}.switch")
    switch.setEnabled(bool(device) and has_carrier)
    switch.setChecked(bool(setting.get("timecodeFeedback")) if device else False)
    if device:
        switch.toggled.connect(lambda on: put(device, "timecodeFeedback", bool(on)))
    layout.addWidget(switch)
    note = QLabel(tr("This profile does not say how to show a timecode, so the switch has no effect."), parent)
    note.setObjectName(f"{prefix}.note")
    note.setWordWrap(True)
    note.setVisible(bool(device) and not has_carrier)
    layout.addWidget(note)

    row = QHBoxLayout()
    row.addWidget(QLabel(tr("Timecode") + " · " + tr("Template"), parent))
    template = QLineEdit(str(carrier.get("template") or ""), parent)
    template.setObjectName(f"{prefix}.template")
    template.setPlaceholderText(f"F0 7D 01 {MARKER} F7")
    row.addWidget(template, 1)
    row.addWidget(QLabel(tr("Encoding"), parent))
    encoding = QComboBox(parent)
    encoding.setObjectName(f"{prefix}.encoding")
    encoding.addItem("ASCII", "ascii")
    encoding.addItem(tr("Digits"), "digits")
    encoding.setCurrentIndex(max(encoding.findData(str(carrier.get("encoding") or "ascii")), 0))
    row.addWidget(encoding)
    row.addWidget(QLabel(tr("Interval"), parent))
    interval = CalcSpinBox(parent)
    interval.setObjectName(f"{prefix}.interval")
    interval.setRange(MIN_INTERVAL_MS, MAX_INTERVAL_MS)
    interval.setSuffix(" ms")
    interval.setValue(interval_of(carrier))
    row.addWidget(interval)
    layout.addLayout(row)
    problem = QLabel(tr("The template must start with F0, end with F7 and contain exactly one TC marker."), parent)
    problem.setObjectName(f"{prefix}.problem")
    problem.setWordWrap(True)
    problem.setVisible(False)
    layout.addWidget(problem)
    for w in (template, encoding, interval):
        w.setEnabled(bool(device))

    def write() -> None:
        text = " ".join(template.text().split())
        if not text:
            problem.setVisible(False)
            put(device, "feedbackTimecode", None)
            return
        ok = template_ok(text)
        problem.setVisible(not ok)
        if ok:
            put(device, "feedbackTimecode", {"template": text.upper().replace(MARKER.upper(), MARKER),
                                             "encoding": str(encoding.currentData() or "ascii"),
                                             "minIntervalMs": int(interval.value())})

    if device:
        template.editingFinished.connect(write)
        encoding.activated.connect(lambda _i: write())
        interval.editingFinished.connect(write)
