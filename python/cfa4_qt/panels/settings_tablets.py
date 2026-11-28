"""Hardware & Devices ▸ **Drawing Tablets** (``docs/plans/CFA4-SETTINGS-HW-005.md`` R2), on the
shared device page (``device_page.py``). Read-only: the pens, airbrushes and tablet pucks Qt knows
(``QInputDevice.devices()``), plus any other pointing device that reports pressure. Qt has no signal
for a new input device, so the list is read again whenever the page or the Overview is drawn; on
Wayland a tablet often appears only after the pen first touched it. The pressure curve and the
buttons are system settings; no CFA4 feature uses a pen yet, so the page has no setting of its own
(D4).

Object names: ``settings.tablets.page`` (with the device page's ``.list``, ``.tabs``,
``.tab.<key>``), ``settings.tablets.status``.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass, field

from PySide6.QtCore import Qt
from PySide6.QtWidgets import QVBoxLayout, QWidget

from ..i18n import N_, fmt, tr
from .device_page import DeviceEntry, DevicePage
from .settings_devices import LOG_LINES, _label, _stamp

TABLETS_PAGE = "tablets"
TABLETS_TITLE = N_("Drawing Tablets")
KIND_TITLES = {"stylus": N_("Pen"), "airbrush": N_("Airbrush"), "puck": N_("Puck (tablet mouse)"),
               "pressure": N_("Pressure-sensitive device")}
# (capability, title) in the order the Capabilities tab lists them
CAPABILITIES = (("pressure", N_("Pressure")), ("tilt", N_("Tilt (X/Y)")), ("rotation", N_("Rotation")),
                ("tangentialPressure", N_("Tangential pressure")), ("hover", N_("Hover")))


@dataclass(frozen=True)
class Tablet:
    """One pen, airbrush or puck as Qt reports it; ``area`` is the desktop area it maps to
    (x, y, width, height; empty when Qt does not say)."""

    key: str
    name: str
    kind: str
    buttons: int = 0
    system_id: int = 0
    seat: str = ""
    capabilities: frozenset[str] = field(default_factory=frozenset)
    area: tuple[int, int, int, int] = (0, 0, 0, 0)


def tablets() -> list[Tablet]:
    """The tablet devices Qt sees now."""
    from PySide6.QtGui import QInputDevice, QPointingDevice

    kinds = {QInputDevice.DeviceType.Stylus: "stylus", QInputDevice.DeviceType.Airbrush: "airbrush", QInputDevice.DeviceType.Puck: "puck"}
    flags = QInputDevice.Capability
    out: list[Tablet] = []
    for d in QInputDevice.devices():
        caps = d.capabilities()
        has = {"pressure": bool(caps & flags.Pressure), "tilt": bool(caps & flags.XTilt) and bool(caps & flags.YTilt),
               "rotation": bool(caps & flags.Rotation), "tangentialPressure": bool(caps & flags.TangentialPressure),
               "hover": bool(caps & flags.Hover)}
        kind = kinds.get(d.type())
        if kind is None:
            if not has["pressure"]:
                continue
            kind = "pressure"
        buttons = d.buttonCount() if isinstance(d, QPointingDevice) else 0
        serial = d.uniqueId().numericId() if isinstance(d, QPointingDevice) else 0
        geo = d.availableVirtualGeometry()
        key = f"{d.systemId()}:{serial}:{kind}"
        out.append(Tablet(key=key, name=d.name(), kind=kind, buttons=buttons, system_id=int(d.systemId()), seat=d.seatName(),
                          capabilities=frozenset(k for k, v in has.items() if v),
                          area=(geo.x(), geo.y(), geo.width(), geo.height())))
    return out


def screen_for(area: tuple[int, int, int, int]) -> str:
    """The display the area belongs to: its name, "All displays" for the whole desktop, else the
    area itself ("" when Qt gives no area)."""
    x, y, w, h = area
    if w <= 0 or h <= 0:
        return ""
    from PySide6.QtGui import QGuiApplication

    screens = QGuiApplication.screens()
    for s in screens:
        g = s.geometry()
        if (g.x(), g.y(), g.width(), g.height()) == area:
            return s.name()
    if screens:
        v = screens[0].virtualGeometry()
        if (v.x(), v.y(), v.width(), v.height()) == area:
            return tr("All displays")
    return fmt("{w} × {h} at {x}, {y}", w=w, h=h, x=x, y=y)


class TabletsPage:
    """``source`` lists the tablets (Qt's list by default)."""

    def __init__(self, source: Callable[[], list[Tablet]] = tablets) -> None:
        self.source = source
        self.log: list[str] = []
        self.selected = ""
        self.tab = ""
        self._last: tuple[str, ...] | None = None

    def found(self) -> list[Tablet]:
        try:
            got = self.source()
        except Exception:  # noqa: BLE001 - a Qt without input devices lists none
            got = []
        keys = tuple(t.key for t in got)
        if keys != self._last:
            self._last = keys
            self.log = (self.log + [fmt("{time} Detected {count} tablet device(s).", time=_stamp(), count=len(got))])[-LOG_LINES:]
        return got

    def summary(self) -> tuple[str, list[str]]:
        found = self.found()
        if not found:
            return tr("No drawing tablet found."), []
        return fmt("{count} tablet device(s)", count=len(found)), []

    def page(self, parent: QWidget) -> QWidget:
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(8)
        intro = N_("Read-only: the pens, airbrushes and tablet pucks the system reports. On Wayland a tablet may appear only after the pen first touched it.")
        col.addWidget(_label(box, tr(intro), dim=True))
        found = self.found()
        col.addWidget(_label(box, tr("Drawing Tablets") if found else tr("No drawing tablet found."), "settings.tablets.status", bold=bool(found)))
        by_key = {t.key: t for t in found}
        entries = [DeviceEntry(t.key, t.name or tr("Unknown device"), tr(KIND_TITLES[t.kind])) for t in found]

        def details(p: QWidget, e: DeviceEntry | None) -> QWidget:
            w = QWidget(p)
            v = QVBoxLayout(w)
            t = by_key.get(e.key) if e else None
            if t is None:
                v.addWidget(_label(w, tr("No drawing tablet found.")))
            else:
                display = screen_for(t.area)
                for title, value in ((tr("Name"), t.name or "—"), (tr("Type"), tr(KIND_TITLES[t.kind])),
                                     (tr("Buttons"), str(t.buttons)), (tr("System ID"), str(t.system_id)),
                                     (tr("Seat"), t.seat or "—"), (tr("Display"), display or tr("not known"))):
                    v.addWidget(_label(w, f"{title}: {value}"))
            v.addStretch(1)
            return w

        def capabilities(p: QWidget, e: DeviceEntry | None) -> QWidget:
            w = QWidget(p)
            v = QVBoxLayout(w)
            t = by_key.get(e.key) if e else None
            if t is not None:
                for key, title in CAPABILITIES:
                    v.addWidget(_label(w, f"{tr(title)}: {tr('Yes') if key in t.capabilities else tr('No')}", f"settings.tablets.cap.{key}"))
            v.addStretch(1)
            return w

        def settings(p: QWidget, _e: DeviceEntry | None) -> QWidget:
            w = QWidget(p)
            v = QVBoxLayout(w)
            note = N_("The pressure curve and the pen buttons are set in the system settings. No CFA4 feature uses a pen yet, so there is nothing to set here.")
            v.addWidget(_label(w, tr(note), dim=True))
            v.addStretch(1)
            return w

        def diagnostics(p: QWidget, _e: DeviceEntry | None) -> QWidget:
            w = QWidget(p)
            v = QVBoxLayout(w)
            for line in self.log:
                v.addWidget(_label(w, line, dim=True))
            v.addStretch(1)
            return w

        def remember(key: str) -> None:
            self.selected = key

        def remember_tab(key: str) -> None:
            self.tab = key

        page = DevicePage(box, "settings.tablets.page", entries,
                          {"details": details, "capabilities": capabilities, "settings": settings, "diagnostics": diagnostics},
                          self.selected, remember, self.tab, remember_tab)
        page.setMinimumHeight(340)
        col.addWidget(page, 0, Qt.AlignmentFlag.AlignTop)
        return box
