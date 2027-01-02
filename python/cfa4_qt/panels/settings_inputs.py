"""Hardware & Devices ▸ **Drawing Tablets** and **MIDI & Control Devices** (CFA4-SETTINGS-HW-005
R2, R3, ``docs/plans/CFA4-SETTINGS-HW-005.md``): two read-only device pages.

* Drawing Tablets: Qt's ``QInputDevice.devices()`` that are pens, airbrushes or pucks, or report
  pressure. CFA4 has no pen feature yet, so the page has no setting of its own (plan D4); the
  pressure curve and the buttons are system settings (libinput, libwacom).
* MIDI & Control Devices: nothing new is detected. The engine's ``surface.devices`` (MIDI
  controllers, jog/shuttle HID devices) and ``timecodeSync.devices`` (the MIDI Timecode ports) on
  one page, each marked by type and whether CFA4 uses it; the settings stay on Control Surfaces
  and Timecode Sync, which the Settings tab links to (plan D5).

Object names: ``settings.tablets.page`` / ``settings.midi.page`` (``.list``, ``.tabs``,
``.tab.<key>``, ``.empty``), ``settings.tablets.status``, ``settings.tablets.refresh``,
``settings.tablets.details``, ``settings.tablets.capabilities``, ``settings.tablets.log``,
``settings.midi.status``, ``settings.midi.refresh``, ``settings.midi.details``,
``settings.midi.capabilities``, ``settings.midi.log``, ``settings.midi.open.controlSurfaces``,
``settings.midi.open.timecodeSync``.
"""

from __future__ import annotations

import datetime
import re
from collections.abc import Callable
from dataclasses import dataclass
from typing import Any

from PySide6.QtCore import QObject, Qt
from PySide6.QtWidgets import QLabel, QPushButton, QVBoxLayout, QWidget

from .. import drawing_tablet_catalog, theme
from ..i18n import N_, fmt, tr
from ..pen_test import PenTestWidget
from .device_page import CAPABILITIES, DETAILS, DIAGNOSTICS, DRIVERS, SETTINGS, DeviceEntry, DevicePage, rows_widget
from .settings_cameras import CAMERAS_PAGE
from .settings_devices import LOG_LINES
from .settings_overview import EXTRA_ROWS, Row
from ..design import scale

TABLETS_PAGE = "tablets"
# the Ink tool's brush, on the Settings tab of a tablet (CFA4-DIGITAL-DRAWING-001 D4b)
BRUSH_KEYS = ("tablets.pressureCurve", "tablets.defaultWidth", "tablets.defaultColor")
BRUSH_NOTE = N_("The brush of the Ink tool on the Program monitor. The pen buttons and the tablet's own pressure curve are system settings.")
MIDI_PAGE = "midi"
TABLETS_TITLE = N_("Drawing Tablets")
MIDI_TITLE = N_("MIDI & Control Devices")
TABLET_KINDS = {"pen": N_("Pen"), "eraser": N_("Eraser"), "airbrush": N_("Airbrush"), "puck": N_("Puck (tablet mouse)")}
CAPABILITY_TITLES = (("pressure", N_("Pressure")), ("tilt", N_("Tilt (X/Y)")), ("rotation", N_("Rotation")),
                     ("tangential", N_("Tangential pressure")), ("hover", N_("Hover")))
MIDI_KINDS = {"midi": N_("MIDI controller"), "hid": N_("Jog/shuttle (HID)"), "osc": N_("OSC"),
              "mtcIn": N_("MIDI Timecode input"), "mtcOut": N_("MIDI Timecode output")}


@dataclass(frozen=True)
class Tablet:
    id: str
    name: str
    kind: str  # pen / eraser / airbrush / puck
    buttons: int = 0
    seat: str = ""
    capabilities: frozenset[str] = frozenset()


@dataclass(frozen=True)
class SysfsTablet:
    """A pen tablet the kernel lists in ``/sys/class/input`` (engine ``devices.tablets``, plan D2).
    What it advertises is the hardware's own claim, never a measured value."""

    sysfs: str
    name: str
    vendor_id: int | None
    product_id: int | None
    driver: str
    advertised: frozenset[str]

    @property
    def usb_id(self) -> str:
        if self.vendor_id is None or self.product_id is None:
            return tr("Not available")
        return f"{self.vendor_id:04x}:{self.product_id:04x}"


def _id16(v: Any) -> int | None:
    return v if isinstance(v, int) and not isinstance(v, bool) and 0 <= v <= 0xFFFF else None


def sysfs_tablets(reply: Any) -> tuple[list[SysfsTablet], list[str]]:
    """``devices.tablets``'s answer as ``SysfsTablet``s and notes; anything malformed is left out."""
    rows = reply.get("devices") if isinstance(reply, dict) else None
    notes = reply.get("notes") if isinstance(reply, dict) else None
    out: list[SysfsTablet] = []
    for r in rows if isinstance(rows, list) else []:
        if not isinstance(r, dict) or not isinstance(r.get("sysfs"), str):
            continue
        adv = r.get("advertised")
        flags = adv if isinstance(adv, dict) else {}
        caps = frozenset(k for k, f in (("pressure", "pressure"), ("tilt", "tilt"), ("hover", "distance")) if flags.get(f) is True)
        name, driver = r.get("name"), r.get("driver")
        out.append(SysfsTablet(r["sysfs"], name if isinstance(name, str) else "", _id16(r.get("vendorId")), _id16(r.get("productId")),
                               driver if isinstance(driver, str) else "", caps))
    return out, [str(n) for n in notes if isinstance(n, str)] if isinstance(notes, list) else []


def _norm(text: str) -> str:
    return re.sub(r"[^a-z0-9]+", " ", text.lower()).strip()


def sysfs_match(t: Tablet, found: list[SysfsTablet]) -> SysfsTablet | None:
    """The kernel entry of a Qt device, when their names agree (one contains the other). Never a guess."""
    a = _norm(t.name)
    for f in found:
        b = _norm(f.name)
        if a and b and (a in b or b in a):
            return f
    return None


def tablets() -> list[Tablet]:
    """The pens, airbrushes and pucks Qt knows now (on Wayland a tablet may only appear after the
    pen first touches it)."""
    from PySide6.QtGui import QGuiApplication, QInputDevice, QPointingDevice

    if QGuiApplication.instance() is None:
        return []
    caps = {"pressure": QInputDevice.Capability.Pressure, "tilt": QInputDevice.Capability.XTilt,
            "rotation": QInputDevice.Capability.Rotation, "tangential": QInputDevice.Capability.TangentialPressure,
            "hover": QInputDevice.Capability.Hover}
    kinds = {QInputDevice.DeviceType.Stylus: "pen", QInputDevice.DeviceType.Airbrush: "airbrush", QInputDevice.DeviceType.Puck: "puck"}
    out: list[Tablet] = []
    for d in QInputDevice.devices():
        kind = kinds.get(d.type(), "")
        if not kind and not d.hasCapability(QInputDevice.Capability.Pressure):
            continue
        if isinstance(d, QPointingDevice):
            if d.pointerType() == QPointingDevice.PointerType.Eraser:
                kind = "eraser"
            buttons = d.buttonCount()
        else:
            buttons = 0
        out.append(Tablet(str(d.systemId()), d.name() or tr("Unknown device"), kind or "pen", buttons, d.seatName(),
                          frozenset(k for k, c in caps.items() if d.hasCapability(c))))
    return out


def _log(lines: list[str], text: str) -> None:
    lines.append(f"{datetime.datetime.now().strftime('%H:%M:%S')}  {text}")
    del lines[:-LOG_LINES]


def _refresh(parent: QWidget, name: str, go: Callable[[], None]) -> QPushButton:
    b = QPushButton(tr("Detect Again"), parent)
    b.setObjectName(name)
    b.setAutoDefault(False)
    b.clicked.connect(lambda _c=False: go())
    return b


def _link(parent: QWidget, name: str, text: str, go: Callable[[], None]) -> QPushButton:
    b = QPushButton(text, parent)
    b.setObjectName(name)
    b.setAutoDefault(False)
    b.setFlat(True)
    b.setStyleSheet(f"QPushButton {{ color: {theme.current().accent}; text-align: left; border: none; }}")
    b.clicked.connect(lambda _c=False: go())
    return b


class TabletPages(QObject):
    def __init__(self, parent: QObject | None, changed: Callable[[str], None], tablets_fn: Callable[[], list[Tablet]] = tablets,
                 catalog_fn: Callable[[], dict[str, Any]] = drawing_tablet_catalog.load_catalog, engine: Any = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.sysfs: list[SysfsTablet] = []
        self.changed = changed
        self.tablets_fn = tablets_fn
        self.catalog_fn = catalog_fn
        self.tablets: list[Tablet] | None = None
        self.log: list[str] = []
        self.selected = ""
        self.field: Callable[[QWidget, str], QWidget | None] | None = None  # the prefs.schema field of a key
        self.set_value: Callable[[str, Any], None] | None = None

    def load(self, page: str, refresh: bool = False) -> None:
        if page != TABLETS_PAGE or (self.tablets is not None and not refresh):
            return
        try:
            self.tablets = self.tablets_fn()
        except Exception as e:  # noqa: BLE001 - an odd input device must not take the dialog down
            self.tablets = []
            _log(self.log, fmt("Reading the input devices failed: {error}", error=str(e)))
        else:
            _log(self.log, fmt("{count} tablet device(s) found", count=len(self.tablets)))
        self.changed(TABLETS_PAGE)
        self._read_sysfs()

    def _read_sysfs(self) -> None:
        call = getattr(self.engine, "call", None)
        if call is None:
            return

        def got(r: Any, _b: Any = None) -> None:
            self.sysfs, notes = sysfs_tablets(r)
            for n in notes:
                _log(self.log, n)
            _log(self.log, fmt("{count} tablet device(s) found", count=len(self.sysfs)))
            self.changed(TABLETS_PAGE)

        def failed(m: Any) -> None:
            self.sysfs = []
            _log(self.log, fmt("Reading the input devices failed: {error}", error=str(m)))
            self.changed(TABLETS_PAGE)

        call("devices.tablets", {}, on_reply=got, on_error=failed)

    def _entries(self) -> list[DeviceEntry]:
        """Qt's tablets first, then the kernel's pen devices Qt does not show (on Wayland a tablet may
        appear in Qt only after the pen first touches it)."""
        qt = self.tablets or []
        out = [DeviceEntry(t.id, t.name, tr(TABLET_KINDS.get(t.kind, t.kind))) for t in qt]
        matched = {m.sysfs for t in qt if (m := sysfs_match(t, self.sysfs)) is not None}
        out += [DeviceEntry(f"sysfs:{f.sysfs}", f.name or f.sysfs, tr("Detected by the kernel")) for f in self.sysfs if f.sysfs not in matched]
        return out

    def page(self, parent: QWidget, label: Callable[..., QLabel]) -> QWidget:
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(scale.px(8))
        col.addWidget(label(box, tr("Read-only: the pens, airbrushes and tablet pucks the system reports. On Wayland a tablet sometimes appears only after the pen first touches it."), dim=True))
        col.addWidget(_refresh(box, "settings.tablets.refresh", lambda: self.load(TABLETS_PAGE, refresh=True)), 0, Qt.AlignmentFlag.AlignLeft)
        col.addWidget(label(box, tr(TABLETS_TITLE), "settings.tablets.status", bold=True))
        col.addWidget(DevicePage(box, "settings.tablets.page", self._entries(), lambda k, e, p: self._tab(k, e, p, label),
                                 (DETAILS, CAPABILITIES, SETTINGS, DRIVERS, DIAGNOSTICS), self.selected,
                                 lambda i: setattr(self, "selected", i), tr("No drawing tablet found.")))
        return box

    def _tab(self, key: str, e: DeviceEntry, parent: QWidget, label: Callable[..., QLabel]) -> QWidget:
        if key == "diagnostics":
            return self._diagnostics(parent, label)
        if key == "drivers":
            return self._drivers(parent, label)
        t = next((x for x in self.tablets or [] if x.id == e.id), None)
        k = next((f for f in self.sysfs if f"sysfs:{f.sysfs}" == e.id), None) if t is None else sysfs_match(t, self.sysfs)
        if t is None and k is None:
            return label(parent, tr("The device is gone."))
        if key == "details":
            rows = ([(tr("Name"), t.name), (tr("Type"), tr(TABLET_KINDS.get(t.kind, t.kind))), (tr("Buttons"), str(t.buttons)),
                     (tr("System ID"), t.id), (tr("Seat"), t.seat)] if t is not None else [(tr("Name"), k.name if k else "")])
            if k is not None:
                rows += [(tr("USB ID"), k.usb_id), (tr("Kernel driver"), k.driver or tr("Not available"))]
            return rows_widget(parent, rows, "settings.tablets.details")
        if key == "capabilities":
            have = t.capabilities if t is not None else (k.advertised if k else frozenset())
            box = QWidget(parent)
            col = QVBoxLayout(box)
            col.setContentsMargins(0, 0, 0, 0)
            if t is None:
                col.addWidget(label(box, tr("Reported by the hardware, not measured."), dim=True))
            col.addWidget(rows_widget(box, [(tr(title), tr("Yes") if c in have else tr("No")) for c, title in CAPABILITY_TITLES],
                                      "settings.tablets.capabilities"))
            return box
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        for brush_key in BRUSH_KEYS:
            row = self.field(box, brush_key) if self.field is not None else None
            if row is not None:
                col.addWidget(row)  # the schema's field (CFA4-DIGITAL-DRAWING-001 D4b)
        col.addWidget(label(box, tr(BRUSH_NOTE), dim=True))
        return box


    def _diagnostics(self, parent: QWidget, label: Callable[..., QLabel]) -> QWidget:
        """The log and the live pen test (CFA4-DIGITAL-DRAWING-001 D2, plan 6.1)."""
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        col.addWidget(label(box, "\n".join(self.log) or tr("Nothing to report."), "settings.tablets.log"))
        devices = [f"{f.usb_id if f.vendor_id is not None else 'unknown id'} {f.driver or 'no driver'}".strip() for f in self.sysfs]
        col.addWidget(PenTestWidget(box, devices))
        return box

    def _drivers(self, parent: QWidget, label: Callable[..., QLabel]) -> QWidget:
        """The research catalog (CFA4-DIGITAL-DRAWING-001 D2, plan 6.1): name, package, licence and the
        official page of each component. Read-only; CFA4 installs and checks nothing here, and the
        driver the system actually uses is not shown because it was not detected."""
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        col.addWidget(label(box, tr("A research list, not a support list. CFA4 installs no driver: keep the driver your system already uses."), dim=True))
        try:
            entries = [e for e in self.catalog_fn().get("entries", []) if isinstance(e, dict) and e.get("kind") == "component"]
        except (drawing_tablet_catalog.CatalogError, OSError, ValueError, AttributeError):
            col.addWidget(label(box, tr("The driver catalog could not be read."), "settings.tablets.drivers.error"))
            return box
        col.addWidget(label(box, tr("Driver research catalog"), bold=True))
        rows = [(str(e.get("name", "")), driver_summary(e)) for e in entries]
        col.addWidget(rows_widget(box, rows, "settings.tablets.drivers"))
        manual = manual_rows(entries)
        if manual:
            col.addWidget(label(box, tr("Manual setup. CFA4 runs none of these commands."), bold=True))
            col.addWidget(rows_widget(box, manual, "settings.tablets.drivers.manual"))
        return box


_PACKAGE = re.compile(r"^[a-z0-9][a-z0-9+.-]{0,63}$")


def manual_rows(entries: list[dict[str, Any]]) -> list[tuple[str, str]]:
    """The D6 guide (plan 8, D6): per component its sources and, only when the catalog names an Ubuntu
    package, the install and undo commands as text. Nothing is run; a component without a package gets no
    command (none is invented), and a package name that is not a plain Debian name is left out."""
    rows: list[tuple[str, str]] = []
    for e in entries:
        name = str(e.get("name", ""))
        srcs = e.get("sources")
        urls = [str(x["url"]) for x in srcs if isinstance(x, dict) and isinstance(x.get("url"), str)] if isinstance(srcs, list) else []
        if urls:
            rows.append((f"{name} · {tr('Source')}", "  ".join(urls)))
        pkg = e.get("ubuntuPackage")
        pname = pkg.get("name") if isinstance(pkg, dict) else None
        if isinstance(pname, str) and _PACKAGE.match(pname):
            rows.append((f"{name} · {tr('Install preview (not run)')}", f"sudo apt install {pname}"))
            rows.append((f"{name} · {tr('Undo preview (not run)')}", f"sudo apt remove {pname}"))
    return rows


def driver_summary(e: dict[str, Any]) -> str:
    """``package version · licence · official page`` of a catalog component; a missing fact is
    "Not available" (never guessed)."""
    pkg = e.get("ubuntuPackage")
    package = f"{pkg.get('name', '')} {pkg.get('version', '')}".strip() if isinstance(pkg, dict) else tr("Not available")
    lic = e.get("license")
    spdx = lic.get("spdx") if isinstance(lic, dict) else None
    return " · ".join((package, str(spdx) if spdx else tr("Not available"), str(e.get("officialUrl", ""))))


@dataclass(frozen=True)
class MidiDevice:
    id: str
    name: str
    kind: str  # midi / hid / osc / mtcIn / mtcOut
    used: bool
    port: str = ""
    vendor: str = ""
    error: str = ""
    profile: str = ""


class MidiPages(QObject):
    """``engine.call`` / ``engine.execute`` as the dialog's; ``values()`` is the draft (profiles,
    assignments, the Timecode Sync ports)."""

    def __init__(self, parent: QObject | None, engine: Any, changed: Callable[[str], None], values: Callable[[], dict[str, Any]] = dict) -> None:
        super().__init__(parent)
        self.engine = engine
        self.changed = changed
        self.values = values
        self.surfaces: dict[str, Any] | None = None
        self.ports: dict[str, Any] | None = None
        self.profiles: dict[str, str] = {}
        self.warnings: list[str] = []
        self.log: list[str] = []
        self.selected = ""
        self.open_page: Callable[[str], None] | None = None

    def load(self, page: str, refresh: bool = False) -> None:
        if page != MIDI_PAGE or (self.surfaces is not None and not refresh):
            return
        self.surfaces, self.ports = None, None
        call = getattr(self.engine, "call", None)
        execute = getattr(self.engine, "execute", None)
        if call is None or execute is None:
            self.surfaces, self.ports = {"devices": [], "problems": [tr("no answer")]}, {}
            self.changed(MIDI_PAGE)
            return

        def surfaces(r: Any, _b: Any = None) -> None:
            self.surfaces = r if isinstance(r, dict) else {"devices": []}
            _log(self.log, fmt("{count} control device(s) found", count=len(self._surface_rows())))
            self.changed(MIDI_PAGE)

        def ports(r: Any, _b: Any = None) -> None:
            self.ports = r if isinstance(r, dict) else {}
            self.changed(MIDI_PAGE)

        def profiles(r: Any, _b: Any = None) -> None:
            rows = r.get("profiles") if isinstance(r, dict) else None
            self.profiles = {str(p.get("id")): str(p.get("name") or p.get("id")) for p in rows or [] if isinstance(p, dict)}
            self.changed(MIDI_PAGE)

        def warnings(r: Any, _b: Any = None) -> None:
            rows = r.get("devices") if isinstance(r, dict) else None
            self.warnings = [f"{row.get('device')}: {w}" for row in rows or [] if isinstance(row, dict) for w in row.get("warnings") or []]
            self.changed(MIDI_PAGE)

        execute("controlSurfaces.profiles", {}, on_reply=profiles, on_error=lambda _m: None)
        execute("surface.profile.warnings", {}, on_reply=warnings, on_error=lambda _m: None)
        call("timecodeSync.devices", {}, on_reply=ports, on_error=lambda m: ports({}))
        call("surface.devices", {}, on_reply=surfaces, on_error=lambda m: surfaces({"devices": [], "problems": [str(m)]}))

    def value(self, key: str) -> Any:
        cur: Any = self.values() or {}
        for part in key.split("."):
            cur = cur.get(part) if isinstance(cur, dict) else None
        return cur

    def _surface_rows(self) -> list[dict[str, Any]]:
        return [d for d in (self.surfaces or {}).get("devices") or [] if isinstance(d, dict)]

    def devices(self) -> list[MidiDevice]:
        out: list[MidiDevice] = []
        for d in self._surface_rows():
            vid, pid = d.get("vid"), d.get("pid")
            vendor = f"{vid:04x}:{pid:04x}" if isinstance(vid, int) and isinstance(pid, int) else ""
            out.append(MidiDevice(str(d.get("device") or ""), str(d.get("name") or d.get("device") or ""), str(d.get("protocol") or "midi"),
                                  bool(d.get("enabled", True)) and d.get("state") != "disabled", str(d.get("port") or ""), vendor,
                                  str(d.get("error") or ""), str(d.get("profile") or "")))
        ports = self.ports or {}
        mtc_in = str(self.value("timecodeSync.mtcInputPort") or "")
        mtc_out = str(self.value("timecodeSync.mtcOutputPort") or "")
        chase = bool(self.value("timecodeSync.chase")) and self.value("timecodeSync.source") == "mtc"
        generate = bool(self.value("timecodeSync.generateMtc"))
        for key, kind, chosen, on in (("mtcInputs", "mtcIn", mtc_in, chase), ("mtcOutputs", "mtcOut", mtc_out, generate)):
            for name in ports.get(key) or []:
                if isinstance(name, str):
                    out.append(MidiDevice(f"{kind}:{name}", name, kind, on and chosen == name, name))
        return out

    def bindings(self, device: str) -> int:
        for row in self.value("controlSurfaces.devices") or []:
            if isinstance(row, dict) and row.get("device") == device:
                return len([b for b in row.get("bindings") or [] if isinstance(b, dict)])
        return 0

    def page(self, parent: QWidget, label: Callable[..., QLabel]) -> QWidget:
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(scale.px(8))
        col.addWidget(label(box, tr("Read-only: the MIDI controllers, jog/shuttle devices and MIDI Timecode ports CFA4 found. They are set up on the Control Surfaces and Timecode Sync pages."), dim=True))
        col.addWidget(_refresh(box, "settings.midi.refresh", lambda: self.load(MIDI_PAGE, refresh=True)), 0, Qt.AlignmentFlag.AlignLeft)
        if self.surfaces is None:
            col.addWidget(label(box, tr("Looking for devices…"), "settings.midi.status"))
            return box
        col.addWidget(label(box, tr(MIDI_TITLE), "settings.midi.status", bold=True))
        entries = [DeviceEntry(d.id, d.name, f"{tr(MIDI_KINDS.get(d.kind, d.kind))} · " + (tr("In use") if d.used else tr("Not used")), bool(d.error))
                   for d in self.devices()]
        col.addWidget(DevicePage(box, "settings.midi.page", entries, lambda k, e, p: self._tab(k, e, p, label),
                                 (DETAILS, CAPABILITIES, SETTINGS, DIAGNOSTICS), self.selected,
                                 lambda i: setattr(self, "selected", i), tr("No MIDI or control device found.")))
        return box

    def _tab(self, key: str, e: DeviceEntry, parent: QWidget, label: Callable[..., QLabel]) -> QWidget:
        d = next((x for x in self.devices() if x.id == e.id), None)
        if key == "diagnostics":
            problems = [str(p) for p in (self.surfaces or {}).get("problems") or [] if isinstance(p, str)]
            if d is not None and d.error:
                problems.insert(0, d.error)
            lines = problems + [w for w in self.warnings if d is not None and w.startswith(d.id + ":")] + self.log
            return label(parent, "\n".join(lines) or tr("Nothing to report."), "settings.midi.log")
        if d is None:
            return label(parent, tr("The device is gone."))
        timecode = d.kind in ("mtcIn", "mtcOut")
        if key == "details":
            return rows_widget(parent, [(tr("Name"), d.name), (tr("Type"), tr(MIDI_KINDS.get(d.kind, d.kind))), (tr("Device"), d.id),
                                        (tr("Port"), d.port), (tr("USB ID"), d.vendor)], "settings.midi.details")
        if key == "capabilities":
            if timecode:
                rows = [(tr("MIDI Timecode"), tr("Receives") if d.kind == "mtcIn" else tr("Sends")), (tr("In use"), tr("Yes") if d.used else tr("No"))]
            else:
                rows = [(tr("Profile"), self.profiles.get(d.profile, d.profile)), (tr("Assignments"), str(self.bindings(d.id))),
                        (tr("In use"), tr("Yes") if d.used else tr("No"))]
            return rows_widget(parent, rows, "settings.midi.capabilities")
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        page, text = ("timecodeSync", tr("Timecode Sync…")) if timecode else ("controlSurfaces", tr("Control Surfaces…"))

        def go() -> None:
            if self.open_page is not None:
                self.open_page(page)

        col.addWidget(label(box, tr("This device is set up on its own page."), dim=True))
        col.addWidget(_link(box, f"settings.midi.open.{page}", text, go), 0, Qt.AlignmentFlag.AlignLeft)
        return box


def _tablets_row(d: Any) -> Row | None:
    pages: TabletPages | None = getattr(d, "tablets", None)
    if pages is None:
        return None
    if pages.tablets is None:
        return Row(TABLETS_PAGE, tr(TABLETS_TITLE), tr("Detecting…"))
    return Row(TABLETS_PAGE, tr(TABLETS_TITLE), fmt("{count} tablet device(s)", count=len(pages.tablets)) if pages.tablets else tr("No drawing tablet found."))


if not any(b is _tablets_row for _a, b in EXTRA_ROWS):
    EXTRA_ROWS.append((CAMERAS_PAGE, _tablets_row))
