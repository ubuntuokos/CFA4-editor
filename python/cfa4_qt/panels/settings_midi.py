"""Hardware & Devices ▸ **MIDI & Control Devices** (``docs/plans/CFA4-SETTINGS-HW-005.md`` R3), on
the shared device page (``device_page.py``). Read-only overview of what the engine already finds:
the MIDI controllers and jog/shuttle devices (``surface.devices``) and the MIDI ports Timecode Sync
can use (``timecodeSync.devices``), marked by type. Nothing is set here: the Settings tab links to
Control Surfaces or Timecode Sync, which stay as they are (D5). The Diagnostics tab carries the
search problems and the profile warnings (``surface.profile.warnings``).

Object names: ``settings.midi.page`` (with the device page's ``.list``, ``.tabs``, ``.tab.<key>``),
``settings.midi.status``, ``settings.midi.open.controlSurfaces``, ``settings.midi.open.timecodeSync``.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtWidgets import QVBoxLayout, QWidget

from ..i18n import N_, fmt, tr
from .device_page import DeviceEntry, DevicePage
from .settings_devices import LOG_LINES, _label, _link, _settings_tab, _stamp

MIDI_PAGE = "midi"
MIDI_TITLE = N_("MIDI & Control Devices")
SURFACES_PAGE = "controlSurfaces"
TIMECODE_PAGE = "timecodeSync"
PROTOCOL_TITLES = {"midi": N_("MIDI controller"), "hid": N_("Jog/shuttle (HID)"), "osc": N_("OSC")}
MTC_IN = N_("MIDI timecode input")
MTC_OUT = N_("MIDI timecode output")


def _dicts(v: Any) -> list[dict[str, Any]]:
    return [x for x in v if isinstance(x, dict)] if isinstance(v, list) else []


def _strings(v: Any) -> list[str]:
    return [str(x) for x in v if isinstance(x, (str, int))] if isinstance(v, list) else []


class MidiPage:
    """``setting(device)`` is the draft's ``controlSurfaces.devices`` entry of a device;
    ``timecode()`` the draft's ``timecodeSync`` values; ``has_page(id)`` / ``open_page(id)`` the
    dialog's pages."""

    def __init__(self, engine: Any, changed: Callable[[], None], setting: Callable[[str], dict[str, Any]],
                 timecode: Callable[[], dict[str, Any]], has_page: Callable[[str], bool], open_page: Callable[[str], None]) -> None:
        self.engine = engine
        self.changed = changed
        self.setting = setting
        self.timecode = timecode
        self.has_page = has_page
        self.open_page = open_page
        self.surfaces: dict[str, Any] | None = None
        self.ports: dict[str, Any] | None = None
        self.profiles: list[dict[str, Any]] = []
        self.warnings: list[str] = []
        self.log: list[str] = []
        self.selected = ""
        self.tab = ""
        self._asked = False
        self._last: tuple[str, ...] | None = None

    def load(self) -> None:
        """Asks the engine once per dialog for the devices, the timecode ports, the profiles and
        their warnings."""
        if self._asked:
            return
        self._asked = True

        def surfaces(r: Any, _b: Any = None) -> None:
            self.surfaces = r if isinstance(r, dict) else {"devices": []}
            self.changed()

        def ports(r: Any, _b: Any = None) -> None:
            self.ports = r if isinstance(r, dict) else {}
            self.changed()

        def profiles(r: Any, _b: Any = None) -> None:
            self.profiles = _dicts(r.get("profiles")) if isinstance(r, dict) else []
            self.changed()

        def warnings(r: Any, _b: Any = None) -> None:
            lines = []
            for row in _dicts(r.get("devices") if isinstance(r, dict) else None):
                lines += [f"{row.get('device')}: {w}" for w in _strings(row.get("warnings"))]
            self.warnings = lines
            self.changed()

        call = getattr(self.engine, "call", None)
        execute = getattr(self.engine, "execute", None)
        if call is None or execute is None:
            self.surfaces, self.ports = {"devices": []}, {}
            return
        call("surface.devices", {}, on_reply=surfaces, on_error=lambda m: surfaces({"devices": [], "problems": [str(m)]}))
        call("timecodeSync.devices", {}, on_reply=ports, on_error=lambda _m: ports({}))
        execute("controlSurfaces.profiles", {}, on_reply=profiles, on_error=lambda _m: None)
        execute("surface.profile.warnings", {}, on_reply=warnings, on_error=lambda _m: None)

    # ----- what is shown: (key, device dict or port name, kind) -----
    def found(self) -> list[tuple[str, Any, str]]:
        out: list[tuple[str, Any, str]] = []
        for d in _dicts((self.surfaces or {}).get("devices")):
            out.append((f"surface:{d.get('device')}", d, "surface"))
        ports = self.ports or {}
        out += [(f"mtcIn:{p}", p, "mtcIn") for p in _strings(ports.get("mtcInputs"))]
        out += [(f"mtcOut:{p}", p, "mtcOut") for p in _strings(ports.get("mtcOutputs"))]
        if self.surfaces is not None and self.ports is not None:
            keys = tuple(k for k, _d, _t in out)
            if keys != self._last:
                self._last = keys
                self.log = (self.log + [fmt("{time} Detected {devices} control device(s) and {ports} MIDI timecode port(s).", time=_stamp(),
                                            devices=sum(1 for _k, _d, t in out if t == "surface"),
                                            ports=sum(1 for _k, _d, t in out if t != "surface"))])[-LOG_LINES:]
        return out

    def problems(self) -> list[str]:
        return _strings((self.surfaces or {}).get("problems"))

    def used(self, item: Any, kind: str) -> bool:
        """Whether CFA4 uses the device or port with the draft settings."""
        if kind == "surface":
            dev = str(item.get("device") or "")
            s = self.setting(dev)
            return bool(s.get("enabled", item.get("enabled", True))) and item.get("state") != "disabled"
        tc = self.timecode() or {}
        if kind == "mtcIn":
            return bool(tc.get("chase")) and tc.get("source") == "mtc" and tc.get("mtcInputPort") == item
        return bool(tc.get("generateMtc")) and tc.get("mtcOutputPort") == item

    def summary(self) -> tuple[str, list[str]]:
        if self.surfaces is None:
            return tr("Checking…"), []
        found = self.found()
        devices = sum(1 for _k, _d, t in found if t == "surface")
        ports = len(found) - devices
        if not found:
            return tr("None connected"), self.problems()
        return fmt("{devices} control device(s), {ports} MIDI timecode port(s)", devices=devices, ports=ports), self.problems()

    def _profile_name(self, item: dict[str, Any]) -> str:
        dev = str(item.get("device") or "")
        pid = str(self.setting(dev).get("profile") or item.get("profile") or "")
        p = next((p for p in self.profiles if p.get("id") == pid), None)
        return tr(str(p.get("name") or pid)) if p else (pid or tr("Default"))

    def page(self, parent: QWidget) -> QWidget:
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(8)
        intro = N_("Read-only: the MIDI controllers, jog/shuttle devices and MIDI timecode ports CFA4 finds. They are set on the Control Surfaces and Timecode Sync pages.")
        col.addWidget(_label(box, tr(intro), dim=True))
        if self.surfaces is None or self.ports is None:
            col.addWidget(_label(box, tr("Looking for devices…"), "settings.midi.status"))
            return box
        found = self.found()
        col.addWidget(_label(box, tr("MIDI & Control Devices") if found else tr("No MIDI or control device found."),
                             "settings.midi.status", bold=bool(found)))
        by_key = {k: (d, t) for k, d, t in found}

        def kind_title(d: Any, t: str) -> str:
            if t == "surface":
                proto = str(d.get("protocol") or "")
                return tr(PROTOCOL_TITLES[proto]) if proto in PROTOCOL_TITLES else proto
            return tr(MTC_IN if t == "mtcIn" else MTC_OUT)

        entries = []
        for k, d, t in found:
            name = str(d.get("name") or d.get("device") or "") if t == "surface" else str(d)
            entries.append(DeviceEntry(k, name or tr("Unknown device"),
                                       " · ".join([kind_title(d, t), tr("In use") if self.used(d, t) else tr("Not used")])))

        def details(p: QWidget, e: DeviceEntry | None) -> QWidget:
            w = QWidget(p)
            v = QVBoxLayout(w)
            got = by_key.get(e.key) if e else None
            if got is None:
                v.addWidget(_label(w, tr("No MIDI or control device found.")))
            else:
                d, t = got
                if t == "surface":
                    vid, pid = d.get("vid"), d.get("pid")
                    ids = f"{vid:04x}:{pid:04x}" if isinstance(vid, int) and isinstance(pid, int) else "—"
                    rows = [(tr("Name"), str(d.get("name") or "—")), (tr("Device"), str(d.get("device") or "—")),
                            (tr("Type"), kind_title(d, t)), (tr("Port"), str(d.get("port") or "—")),
                            (tr("Vendor and product ID"), ids), (tr("Driver"), str(d.get("driver") or "—")),
                            (tr("Status"), str(d.get("state") or "—"))]
                    if d.get("error"):
                        rows.append((tr("Error"), str(d.get("error"))))
                else:
                    rows = [(tr("Port"), str(d)), (tr("Type"), kind_title(d, t))]
                for title, value in rows:
                    v.addWidget(_label(w, f"{title}: {value}"))
            v.addStretch(1)
            return w

        def capabilities(p: QWidget, e: DeviceEntry | None) -> QWidget:
            w = QWidget(p)
            v = QVBoxLayout(w)
            got = by_key.get(e.key) if e else None
            if got is not None:
                d, t = got
                yes_no = tr("Yes") if self.used(d, t) else tr("No")
                if t == "surface":
                    dev = str(d.get("device") or "")
                    bindings = [b for b in self.setting(dev).get("bindings") or [] if isinstance(b, dict)]
                    v.addWidget(_label(w, fmt("Profile: {name}", name=self._profile_name(d)), "settings.midi.profile"))
                    v.addWidget(_label(w, fmt("{count} assignment(s)", count=len(bindings)), "settings.midi.assignments"))
                    v.addWidget(_label(w, f"{tr('In use')}: {yes_no}"))
                elif t == "mtcIn":
                    v.addWidget(_label(w, f"{tr('Receives MIDI timecode')}: {yes_no}", "settings.midi.mtc"))
                else:
                    v.addWidget(_label(w, f"{tr('Sends MIDI timecode')}: {yes_no}", "settings.midi.mtc"))
            v.addStretch(1)
            return w

        def settings(p: QWidget, e: DeviceEntry | None) -> QWidget:
            got = by_key.get(e.key) if e else None
            if got is not None and got[1] != "surface":
                target, text, name = TIMECODE_PAGE, tr("Open Timecode Sync"), "settings.midi.open.timecodeSync"
                intro_text = tr("The MIDI timecode ports are chosen on the Timecode Sync page.")
            else:
                target, text, name = SURFACES_PAGE, tr("Open Control Surfaces"), "settings.midi.open.controlSurfaces"
                intro_text = tr("Use, profile and assignments are set on the Control Surfaces page.")
            link = _link(p, text, name, target, self.open_page if self.has_page(target) else None)
            return _settings_tab(p, intro_text, link, None)

        def diagnostics(p: QWidget, _e: DeviceEntry | None) -> QWidget:
            w = QWidget(p)
            v = QVBoxLayout(w)
            for line in self.problems():
                v.addWidget(_label(w, line, "settings.midi.problem"))
            v.addWidget(_label(w, "\n".join(self.warnings) if self.warnings else tr("No profile warnings."), "settings.midi.warnings"))
            for line in self.log:
                v.addWidget(_label(w, line, dim=True))
            v.addStretch(1)
            return w

        def remember(key: str) -> None:
            self.selected = key

        def remember_tab(key: str) -> None:
            self.tab = key

        page = DevicePage(box, "settings.midi.page", entries,
                          {"details": details, "capabilities": capabilities, "settings": settings, "diagnostics": diagnostics},
                          self.selected, remember, self.tab, remember_tab)
        page.setMinimumHeight(360)
        col.addWidget(page, 0, Qt.AlignmentFlag.AlignTop)
        return box
