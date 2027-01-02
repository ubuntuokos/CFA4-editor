"""Monitor assist views of the Program and Reference monitors (CFA4-PROFESSIONAL-COLOR-SUITE-001
C1): a monitoring LUT, false color, zebra and a gamut / clipping warning.

They are view parameters of a monitor's ``frame.render`` (``assist``), not effects: nothing goes
into the project, and export never sees them. The engine draws them
(``cfa4_render::assist``); this module keeps each monitor's choice, builds its menu and the
thresholds dialog, and paints the false-color legend.
"""

from __future__ import annotations

import math
from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QRectF, Qt
from PySide6.QtGui import QAction, QActionGroup, QColor, QPainter
from PySide6.QtWidgets import (
    QDialog,
    QDialogButtonBox,
    QDoubleSpinBox,
    QFormLayout,
    QGroupBox,
    QHBoxLayout,
    QLabel,
    QMenu,
    QVBoxLayout,
    QWidget,
)

from ..design import content_panels as CP
from ..design import scale
from ..i18n import N_, fmt, tr
from ..interaction.spin import CalcDoubleSpinBox

TOGGLES: tuple[tuple[str, str], ...] = (
    ("falseColor", N_("False Color")),
    ("zebra", N_("Zebra Stripes")),
    ("gamut", N_("Gamut and Clipping Warning")),
)
# the engine's defaults (cfa4_render::assist::Levels::SDR / HDR): IRE and cd/m²
DEFAULT_LEVELS: dict[str, dict[str, Any]] = {
    "sdr": {"falseColor": [2.0, 10.0, 40.0, 50.0, 55.0, 65.0, 95.0, 99.0], "zebraLow": 3.0, "zebraHigh": 95.0},
    "hdr": {"falseColor": [0.05, 1.0, 22.0, 30.0, 60.0, 110.0, 203.0, 1000.0], "zebraLow": 0.1, "zebraHigh": 203.0},
}
GROUPS: tuple[tuple[str, str], ...] = (("sdr", N_("SDR levels (IRE)")), ("hdr", N_("HDR levels (cd/m²)")))
MAX_LEVEL = 10_000.0


def _level(value: Any) -> float | None:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    try:
        x = float(value)
    except OverflowError:
        return None
    return x if math.isfinite(x) and 0.0 <= x <= MAX_LEVEL else None


def _levels(data: Any, default: dict[str, Any]) -> dict[str, Any]:
    """Saved thresholds, checked; anything damaged or out of order is the default."""
    fallback = {"falseColor": list(default["falseColor"]), "zebraLow": default["zebraLow"], "zebraHigh": default["zebraHigh"]}
    if not isinstance(data, dict):
        return fallback
    raw = data.get("falseColor")
    fc = [_level(v) for v in raw] if isinstance(raw, list) and len(raw) == 8 else []
    low, high = _level(data.get("zebraLow")), _level(data.get("zebraHigh"))
    values = [v for v in fc if v is not None]
    if len(values) != 8 or values != sorted(values) or low is None or high is None or low > high:
        return fallback
    return {"falseColor": values, "zebraLow": low, "zebraHigh": high}


def normalize(data: Any) -> dict[str, Any]:
    """A monitor's assist settings from saved (or a control request's) fields."""
    d = data if isinstance(data, dict) else {}
    lut = d.get("lut")
    out: dict[str, Any] = {"lut": lut if isinstance(lut, str) and lut.startswith(("builtin:", "lib:")) else ""}
    for key, _label in TOGGLES:
        out[key] = d.get(key) is True
    for key, default in DEFAULT_LEVELS.items():
        out[key] = _levels(d.get(key), default)
    return out


def is_active(settings: dict[str, Any]) -> bool:
    return bool(settings.get("lut")) or any(settings.get(key) is True for key, _label in TOGGLES)


def build_menu(
    menu: QMenu,
    prefix: str,
    engine: Any,
    current: Callable[[], dict[str, Any]],
    changed: Callable[[dict[str, Any]], None],
) -> None:
    """Fill ``menu`` with the assist views of one monitor; ``prefix`` starts the automation ids."""
    settings = normalize(current())

    def put(**fields: Any) -> None:
        changed(normalize({**current(), **fields}))

    lut_menu = menu.addMenu(tr("Monitoring LUT"))
    lut_menu.setObjectName(f"{prefix}.lut")
    group = QActionGroup(lut_menu)

    def lut_action(ref: str, label: str, target: QMenu) -> None:
        a = QAction(label, target, checkable=True)
        a.setObjectName(f"{prefix}.lut.{ref or 'none'}")
        a.setChecked(normalize(current())["lut"] == ref)
        a.triggered.connect(lambda _c=False, r=ref: put(lut=r))
        group.addAction(a)
        target.addAction(a)

    lut_action("", tr("None"), lut_menu)

    def listed(result: Any, _data: bytes | None = None) -> None:
        if not isinstance(result, dict):
            return
        try:
            for key in ("library", "builtin"):
                entries = [e for e in result.get(key) or [] if isinstance(e, dict) and isinstance(e.get("ref"), str)]
                if entries:
                    lut_menu.addSeparator()
                for e in entries:
                    lut_action(e["ref"], str(e.get("name") or e["ref"]), lut_menu)
        except RuntimeError:  # the menu was closed and rebuilt before the list came
            pass

    engine.execute("lut.list", {}, on_reply=listed, on_error=lambda _m: None)

    for key, label in TOGGLES:
        a = menu.addAction(tr(label))
        a.setObjectName(f"{prefix}.{key}")
        a.setCheckable(True)
        a.setChecked(settings[key])
        a.triggered.connect(lambda on, k=key: put(**{k: bool(on)}))

    levels = menu.addAction(tr("Assist Levels…"))
    levels.setObjectName(f"{prefix}.levels")

    def open_levels() -> None:
        dialog = LevelsDialog(menu.window().parentWidget() or menu.window(), current(), changed)
        dialog.setAttribute(Qt.WidgetAttribute.WA_DeleteOnClose)
        dialog.open()

    levels.triggered.connect(lambda _c=False: open_levels())


class LevelsDialog(QDialog):
    """The false-color and zebra thresholds of SDR and HDR sequences."""

    def __init__(self, parent: QWidget | None, settings: dict[str, Any], changed: Callable[[dict[str, Any]], None]) -> None:
        super().__init__(parent)
        self.setObjectName("dialog.assistLevels")
        self.setWindowTitle(tr("Assist Levels…").rstrip("…"))
        self.settings = normalize(settings)
        self.changed = changed
        self.spins: dict[tuple[str, str], QDoubleSpinBox] = {}
        row = QHBoxLayout()
        for group, title in GROUPS:
            box = QGroupBox(tr(title), self)
            form = QFormLayout(box)
            for i in range(8):
                self._spin(group, f"falseColor{i}", form, fmt("False color level {n}", n=i + 1))
            self._spin(group, "zebraLow", form, tr("Zebra low"))
            self._spin(group, "zebraHigh", form, tr("Zebra high"))
            row.addWidget(box)
        self.error = QLabel(tr("The levels must ascend."), self)
        self.error.setObjectName("dialog.assistLevels.error")
        self.error.hide()
        buttons = QDialogButtonBox(
            QDialogButtonBox.StandardButton.Ok
            | QDialogButtonBox.StandardButton.Cancel
            | QDialogButtonBox.StandardButton.RestoreDefaults,
            self,
        )
        buttons.accepted.connect(self.accept)
        buttons.rejected.connect(self.reject)
        buttons.button(QDialogButtonBox.StandardButton.RestoreDefaults).clicked.connect(lambda: self.show_levels(DEFAULT_LEVELS))
        layout = QVBoxLayout(self)
        layout.addLayout(row)
        layout.addWidget(self.error)
        layout.addWidget(buttons)
        self.show_levels(self.settings)

    def _spin(self, group: str, key: str, form: QFormLayout, label: str) -> None:
        spin = CalcDoubleSpinBox(self)
        spin.setObjectName(f"dialog.assistLevels.{group}.{key}")
        spin.setRange(0.0, MAX_LEVEL)
        spin.setDecimals(2)
        form.addRow(label, spin)
        self.spins[(group, key)] = spin

    def show_levels(self, levels: dict[str, Any]) -> None:
        for group, _title in GROUPS:
            for i, v in enumerate(levels[group]["falseColor"]):
                self.spins[(group, f"falseColor{i}")].setValue(v)
            for key in ("zebraLow", "zebraHigh"):
                self.spins[(group, key)].setValue(levels[group][key])

    def levels(self) -> dict[str, Any] | None:
        """The typed thresholds, or None while they are out of order."""
        out: dict[str, Any] = {}
        for group, _title in GROUPS:
            fc = [self.spins[(group, f"falseColor{i}")].value() for i in range(8)]
            low, high = self.spins[(group, "zebraLow")].value(), self.spins[(group, "zebraHigh")].value()
            if fc != sorted(fc) or low > high:
                return None
            out[group] = {"falseColor": fc, "zebraLow": low, "zebraHigh": high}
        return out

    def accept(self) -> None:
        levels = self.levels()
        if levels is None:
            self.error.show()
            return
        self.changed(normalize({**self.settings, **levels}))
        super().accept()


def paint_legend(p: QPainter, area: QRectF, info: dict[str, Any]) -> None:
    """The false-color scale along the bottom of the monitor, from the frame's ``assist`` reply."""
    zones = info.get("legend")
    if not isinstance(zones, list) or not zones:
        return
    unit = "IRE" if info.get("unit") == "ire" else "cd/m²"
    p.save()
    font = p.font()
    font.setPixelSize(scale.font_px(10))
    p.setFont(font)
    metrics = p.fontMetrics()
    x, y = area.left() + 6.0, area.bottom() - 18.0
    for zone in zones:
        color = zone.get("color") if isinstance(zone, dict) else None
        low = _level(zone.get("from")) if isinstance(zone, dict) else None
        if not isinstance(color, list) or len(color) != 3 or low is None:
            continue
        high = _level(zone.get("to"))
        text = f"{low:g}+" if high is None else f"{low:g}–{high:g}"
        text = f"{text} {unit}"
        width = metrics.horizontalAdvance(text) + 22.0
        if x + width > area.right() and x > area.left() + 6.0:
            x, y = area.left() + 6.0, y - 16.0
        p.fillRect(QRectF(x, y, width - 4.0, 14.0), QColor(*CP.PICTURE_SHADE))
        p.fillRect(QRectF(x + 2.0, y + 2.0, 10.0, 10.0), QColor(*(max(0, min(255, int(c))) for c in color)))
        p.setPen(QColor(*CP.WHITE_RGB))
        p.drawText(QRectF(x + 15.0, y, width - 17.0, 14.0), Qt.AlignmentFlag.AlignVCenter, text)
        x += width
    p.restore()
