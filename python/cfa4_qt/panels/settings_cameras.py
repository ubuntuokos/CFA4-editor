"""Hardware & Devices ▸ **Cameras & Card Readers** (``docs/plans/CFA4-SETTINGS-HW-005.md`` R1), on the
shared device page (``device_page.py``). Read-only: the cameras and capture cards come from Qt
(``QMediaDevices.videoInputs()``), the camera cards from the mounted volumes on the user's removable
media places (``/media/<user>``, ``/run/media/<user>``) that hold a known camera folder. Only folder
names are looked at; the Capabilities tab counts the clip files (at most three levels deep). CFA4
opens no camera here; recording belongs to the Live Studio plan. A card's Settings tab opens it in
the Media Browser.

Cameras and phones on a USB cable that speak PTP or MTP (``docs/plans/CFA4-SETTINGS-HW-006.md``)
come from the engine (``devices.usbCameras``, read from sysfs when the page opens and on Detect
Again). Where gvfs mounted one as files (``/run/user/<uid>/gvfs/gphoto2:host=…`` or
``mtp:host=…``), its Settings tab opens that folder in the Media Browser; CFA4 itself mounts
nothing. Without access to the device node the page names the missing udev rule.

Object names: ``settings.cameras.page`` (with the device page's ``.list``, ``.tabs``,
``.tab.<key>``), ``settings.cameras.status``, ``settings.cameras.openMediaBrowser``.

:class:`CardInserted` is the editor's side of ``cameras.onCardInserted`` (R5): it watches the
removable places for the whole session and, for each new camera card, does nothing, shows a message
with an Open button, or opens the card in the Media Browser. It never imports.
"""

from __future__ import annotations

import getpass
import os
import re
import urllib.parse
from collections.abc import Callable
from dataclasses import dataclass, field
from typing import Any

from PySide6.QtCore import QFileSystemWatcher, QObject, Qt, QTimer
from PySide6.QtWidgets import QPushButton, QVBoxLayout, QWidget

from ..i18n import N_, fmt, tr
from .device_page import DeviceEntry, DevicePage
from .settings_devices import LOG_LINES, SettingsRows, Volume, _gb, _label, _settings_tab, _stamp, volumes

CAMERAS_PAGE = "cameras"
CARD_INSERTED_KEY = "cameras.onCardInserted"
CARD_ACTIONS = frozenset({"nothing", "notify", "openMediaBrowser"})
# a mount point appears before the volume is mounted: look again after this long (ms)
MOUNT_SETTLE_MS = 1500
CAMERAS_TITLE = N_("Cameras & Card Readers")
# (folder on the card, what it means); the first match names the card
CARD_FOLDERS = (
    ("PRIVATE/M4ROOT", N_("Sony XAVC")),
    ("PRIVATE/AVCHD", N_("AVCHD")),
    ("XDROOT", N_("Sony XDCAM")),
    ("CONTENTS", N_("Panasonic P2")),
    ("BRAW", N_("Blackmagic RAW")),
    ("CLIP", N_("Camera clips (CLIP)")),
    ("DCIM", N_("Photo and video camera (DCIM)")),
)
CLIP_EXTENSIONS = frozenset({".mp4", ".mov", ".mxf", ".mts", ".m2ts", ".avi", ".mkv", ".braw", ".r3d", ".crm", ".mp3", ".wav",
                             ".jpg", ".jpeg", ".heic", ".heif", ".dng", ".cr2", ".cr3", ".nef", ".arw", ".raf", ".orf", ".rw2"})
CLIP_DEPTH = 3
NOT_MOUNTED = N_("The system did not mount it as files; on GNOME-based desktops opening the file manager mounts it.")
MISSING_ACCESS = N_("This user cannot open the device: the udev rule that grants access is missing. It comes with the distribution's libgphoto2 package (cameras) or libmtp package (phones).")
# a card with more files than this is counted as "at least"
CLIP_LIMIT = 20_000


# ----- cameras -----
@dataclass(frozen=True)
class CameraFormat:
    width: int
    height: int
    min_fps: float
    max_fps: float
    pixel_format: str


@dataclass(frozen=True)
class Camera:
    """One camera or capture card as Qt reports it."""

    key: str
    name: str
    position: str = ""
    default: bool = False
    formats: tuple[CameraFormat, ...] = field(default_factory=tuple)


def cameras() -> list[Camera]:
    """The video inputs Qt sees now (none when Qt Multimedia is missing)."""
    try:
        from PySide6.QtMultimedia import QCameraDevice, QMediaDevices
    except ImportError:
        return []
    positions = {QCameraDevice.Position.FrontFace: N_("Front"), QCameraDevice.Position.BackFace: N_("Back")}
    out: list[Camera] = []
    for c in QMediaDevices.videoInputs():
        formats = []
        for f in c.videoFormats():
            size = f.resolution()
            pixel = getattr(f.pixelFormat(), "name", str(f.pixelFormat())).removeprefix("Format_")
            formats.append(CameraFormat(size.width(), size.height(), float(f.minFrameRate()), float(f.maxFrameRate()), pixel))
        key = bytes(c.id().data()).decode(errors="replace")
        out.append(Camera(key=key, name=c.description(), position=positions.get(c.position(), ""), default=c.isDefault(),
                          formats=tuple(formats)))
    return out


def format_lines(formats: tuple[CameraFormat, ...]) -> list[str]:
    """One line per resolution, largest first, with its frame rates and pixel formats."""
    by_size: dict[tuple[int, int], tuple[float, float, set[str]]] = {}
    for f in formats:
        lo, hi, pix = by_size.get((f.width, f.height), (f.min_fps, f.max_fps, set()))
        by_size[(f.width, f.height)] = (min(lo, f.min_fps), max(hi, f.max_fps), pix | {f.pixel_format})
    out = []
    for (w, h), (lo, hi, pix) in sorted(by_size.items(), key=lambda x: (-x[0][0] * x[0][1], -x[0][0])):
        fps = f"{hi:g}" if abs(hi - lo) < 0.01 else f"{lo:g}–{hi:g}"
        out.append(fmt("{w} × {h}, {fps} fps ({formats})", w=w, h=h, fps=fps, formats=", ".join(sorted(pix))))
    return out


# ----- PTP / MTP devices on USB (HW-006) -----
PROTOCOL_TITLES = {"ptp": N_("PTP (Picture Transfer Protocol)"), "mtp": N_("MTP (Media Transfer Protocol)")}
GVFS_PREFIXES = ("gphoto2:host=", "mtp:host=")


@dataclass(frozen=True)
class UsbDevice:
    """A camera or phone on USB as ``devices.usbCameras`` reports it."""

    port: str
    protocol: str
    vendor_id: int = 0
    product_id: int = 0
    manufacturer: str = ""
    product: str = ""
    serial: str = ""
    bus: int = 0
    device: int = 0
    node: str = ""
    access: str = "unknown"

    @property
    def title(self) -> str:
        return self.product or self.manufacturer or f"{self.vendor_id:04x}:{self.product_id:04x}"


def usb_devices(reply: Any) -> tuple[list[UsbDevice], list[str]]:
    """The devices and notes of a ``devices.usbCameras`` answer; anything malformed is left out."""
    if not isinstance(reply, dict):
        return [], []

    def num(v: Any) -> int:
        return v if isinstance(v, int) and not isinstance(v, bool) and 0 <= v <= 0xFFFF else 0

    def text(v: Any) -> str:
        return v[:200] if isinstance(v, str) else ""

    out = []
    for d in reply.get("devices") or []:
        if not isinstance(d, dict) or d.get("protocol") not in PROTOCOL_TITLES or not isinstance(d.get("port"), str):
            continue
        access = d.get("access") if d.get("access") in ("yes", "no") else "unknown"
        out.append(UsbDevice(port=text(d["port"]), protocol=str(d["protocol"]), vendor_id=num(d.get("vendorId")),
                             product_id=num(d.get("productId")), manufacturer=text(d.get("manufacturer")),
                             product=text(d.get("product")), serial=text(d.get("serial")), bus=num(d.get("bus")),
                             device=num(d.get("device")), node=text(d.get("node")), access=str(access)))
    notes = [text(n) for n in reply.get("notes") or [] if isinstance(n, str)]
    return out, notes


def gvfs_root() -> str:
    """Where gvfs mounts this user's devices."""
    return f"/run/user/{os.getuid()}/gvfs"


def _plain(text: str) -> str:
    return re.sub(r"[^0-9a-z]+", "_", text.lower()).strip("_")


def gvfs_path(dev: UsbDevice, root: str) -> str | None:
    """The gvfs folder of ``dev`` under ``root``: the ``gphoto2:host=`` / ``mtp:host=`` entry whose
    host names its USB bus and device (``usb:BBB,DDD``) or its ``<maker>_<product>_<serial>``. None
    when there is none, or more than one fits."""
    try:
        names = [n for n in os.listdir(root) if n.startswith(GVFS_PREFIXES)]
    except OSError:
        return None
    by_port = f"usb:{dev.bus:03d},{dev.device:03d}" if dev.bus and dev.device else ""
    by_name = _plain(f"{dev.manufacturer}_{dev.product}_{dev.serial}") if dev.serial else ""
    fits = []
    for n in names:
        host = urllib.parse.unquote(n.split("host=", 1)[1]).strip("[]")
        if (by_port and host.lower() == by_port) or (by_name and _plain(host) == by_name):
            fits.append(os.path.join(root, n))
    return fits[0] if len(fits) == 1 else None


# ----- camera cards -----
@dataclass(frozen=True)
class Card:
    """A mounted volume that holds camera folders; ``kinds`` are the folders found, in
    :data:`CARD_FOLDERS` order."""

    volume: Volume
    kinds: tuple[str, ...]

    @property
    def title(self) -> str:
        return self.volume.title

    @property
    def kind(self) -> str:
        return tr(dict(CARD_FOLDERS)[self.kinds[0]]) if self.kinds else ""


def removable_roots() -> list[str]:
    """Where the desktop mounts removable media for this user."""
    try:
        user = getpass.getuser()
    except Exception:  # noqa: BLE001 - no user name: no removable places
        return []
    return [f"/media/{user}", f"/run/media/{user}"]


def card_kinds(root: str) -> tuple[str, ...]:
    """The camera folders on the volume at ``root`` (folder names only, case as written on the card)."""
    found = []
    for folder, _title in CARD_FOLDERS:
        try:
            if os.path.isdir(os.path.join(root, folder)):
                found.append(folder)
        except OSError:
            continue
    return tuple(found)


def cards(found: list[Volume], roots: list[str]) -> list[Card]:
    """The volumes under ``roots`` that hold a camera folder."""
    out = []
    for v in found:
        if not any(v.root.startswith(r.rstrip("/") + "/") for r in roots):
            continue
        kinds = card_kinds(v.root)
        if kinds:
            out.append(Card(v, kinds))
    return out


def count_clips(root: str, kinds: tuple[str, ...], depth: int = CLIP_DEPTH, limit: int = CLIP_LIMIT) -> tuple[int, int, bool]:
    """(files, bytes, cut) of the clip and photo files in the camera folders, at most ``depth``
    levels below each folder and ``limit`` files in all (``cut`` when the limit stopped it)."""
    files = size = 0
    for kind in kinds:
        stack = [(os.path.join(root, kind), 0)]
        while stack:
            path, level = stack.pop()
            try:
                with os.scandir(path) as it:
                    for e in it:
                        if e.is_dir(follow_symlinks=False):
                            if level < depth:
                                stack.append((e.path, level + 1))
                        elif os.path.splitext(e.name)[1].lower() in CLIP_EXTENSIONS:
                            files += 1
                            try:
                                size += e.stat(follow_symlinks=False).st_size
                            except OSError:
                                pass
                            if files >= limit:
                                return files, size, True
            except OSError:
                continue
    return files, size, False


class CamerasPage:
    """``changed()`` runs when a camera or a card comes or goes; ``browse(path)`` opens the Media
    Browser at ``path`` (None: the button is off). The sources default to Qt's lists."""

    def __init__(self, changed: Callable[[], None] | None = None, browse: Callable[[str], None] | None = None,
                 camera_source: Callable[[], list[Camera]] = cameras, volume_source: Callable[[], list[Volume]] = volumes,
                 roots: Callable[[], list[str]] = removable_roots, engine: Any = None,
                 gvfs: Callable[[], str] = gvfs_root) -> None:
        self.changed = changed
        self.engine = engine
        self.gvfs = gvfs
        # devices.usbCameras: None until it answered (or without an engine that has it)
        self.usb: list[UsbDevice] | None = None
        self.usb_notes: list[str] = []
        self.browse = browse
        self.camera_source = camera_source
        self.volume_source = volume_source
        self.roots = roots
        self.log: list[str] = []
        self.selected = ""
        self.tab = ""
        self._last: tuple[str, ...] | None = None
        self._clips: dict[str, tuple[int, int, bool]] = {}
        self._watcher: QFileSystemWatcher | None = None
        self._devices: Any = None

    def watch(self, owner: QObject) -> None:
        """Redraws on a new camera (Qt's ``videoInputsChanged``) or a card mounted or removed (the
        removable places, watched by ``owner``'s lifetime)."""
        if self._watcher is not None:
            return
        self._watcher = QFileSystemWatcher(owner)
        for r in self.roots():
            if os.path.isdir(r):
                self._watcher.addPath(r)
        self._watcher.directoryChanged.connect(self._changed)
        try:
            from PySide6.QtMultimedia import QMediaDevices

            self._devices = QMediaDevices(owner)
            self._devices.videoInputsChanged.connect(self._changed)
        except ImportError:
            self._devices = None

    def _changed(self, *_a: Any) -> None:
        self._clips.clear()
        if self.changed is not None:
            self.changed()

    def load(self, refresh: bool = False) -> None:
        """Asks the engine for the PTP/MTP devices (on opening the page, and on Detect Again)."""
        call = getattr(self.engine, "call", None)
        if call is None or (self.usb is not None and not refresh):
            return

        def got(r: Any, _b: Any = None) -> None:
            self.usb, self.usb_notes = usb_devices(r)
            if self.changed is not None:
                self.changed()

        def failed(m: str) -> None:
            got({"devices": [], "notes": [str(m)]})

        call("devices.usbCameras", {}, on_reply=got, on_error=failed)

    def found(self) -> tuple[list[Camera], list[Card]]:
        cams = self.camera_source()
        found_cards = cards(self.volume_source(), self.roots())
        usb = self.usb or []
        keys = tuple([c.key for c in cams] + [d.port for d in usb] + [c.volume.root for c in found_cards])
        if keys != self._last:
            self._last = keys
            self.log = (self.log + [fmt("{time} Detected {cameras} camera(s) and {cards} camera card(s).", time=_stamp(),
                                        cameras=len(cams) + len(usb), cards=len(found_cards))])[-LOG_LINES:]
        return cams, found_cards

    def summary(self) -> tuple[str, list[str]]:
        cams, found_cards = self.found()
        usb = self.usb or []
        warnings = [fmt("No access to {name}: a udev rule is missing (from libgphoto2 or libmtp).", name=d.title)
                    for d in usb if d.access == "no"]
        if not cams and not found_cards and not usb:
            return tr("No camera or camera card found."), []
        return fmt("{cameras} camera(s), {cards} camera card(s)", cameras=len(cams) + len(usb), cards=len(found_cards)), warnings

    def clips(self, card: Card) -> tuple[int, int, bool]:
        root = card.volume.root
        if root not in self._clips:
            self._clips[root] = count_clips(root, card.kinds)
        return self._clips[root]

    def page(self, parent: QWidget, rows: SettingsRows | None = None) -> QWidget:
        """The page; ``rows`` draws the page's own settings on a card's Settings tab."""
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(8)
        intro = N_("Read-only: the cameras and capture cards the system reports, and the camera cards that are plugged in. CFA4 opens no camera here.")
        col.addWidget(_label(box, tr(intro), dim=True))
        cams, found_cards = self.found()
        usb = self.usb or []
        any_found = bool(cams or found_cards or usb)
        col.addWidget(_label(box, tr("Cameras & Card Readers") if any_found else tr("No camera or camera card found."),
                             "settings.cameras.status", bold=any_found))
        if self.engine is not None:
            refresh = QPushButton(tr("Detect Again"), box)
            refresh.setObjectName("settings.cameras.refresh")
            refresh.setAutoDefault(False)
            refresh.clicked.connect(lambda _c=False: self.load(refresh=True))
            col.addWidget(refresh, 0, Qt.AlignmentFlag.AlignLeft)
        by_key: dict[str, Camera | Card | UsbDevice] = {f"camera:{c.key}": c for c in cams}
        by_key.update({f"usb:{d.port}": d for d in usb})
        by_key.update({f"card:{c.volume.root}": c for c in found_cards})
        entries = [DeviceEntry(f"camera:{c.key}", c.name or tr("Unknown device"), tr("Default") if c.default else "") for c in cams]
        entries += [DeviceEntry(f"usb:{d.port}", d.title, " · ".join([f"USB {d.protocol.upper()}"] + ([tr("No access")] if d.access == "no" else [])))
                    for d in usb]
        entries += [DeviceEntry(f"card:{c.volume.root}", c.title, " · ".join([c.kind, fmt("{free} free", free=_gb(c.volume.free))]))
                    for c in found_cards]

        def details(p: QWidget, e: DeviceEntry | None) -> QWidget:
            w = QWidget(p)
            v = QVBoxLayout(w)
            d = by_key.get(e.key) if e else None
            if isinstance(d, Camera):
                for title, value in ((tr("Name"), d.name or "—"), (tr("Device"), d.key or "—"),
                                     (tr("Position"), tr(d.position) if d.position else tr("External or not known"))):
                    v.addWidget(_label(w, f"{title}: {value}"))
            elif isinstance(d, UsbDevice):
                for title, value in ((tr("Type"), tr("USB camera or phone (PTP/MTP)")), (tr("Manufacturer"), d.manufacturer or "—"), (tr("Product"), d.product or "—"),
                                     (tr("Vendor and product ID"), f"{d.vendor_id:04x}:{d.product_id:04x}"),
                                     (tr("Serial number"), d.serial or "—"), (tr("Port"), d.port),
                                     (tr("Bus and device"), f"{d.bus:03d}/{d.device:03d}" if d.bus else "—"),
                                     (tr("Device node"), d.node or "—")):
                    v.addWidget(_label(w, f"{title}: {value}"))
            elif isinstance(d, Card):
                vol = d.volume
                for title, value in ((tr("Mount point"), vol.root), (tr("Device"), vol.device or "—"), (tr("File system"), vol.fs or "—"),
                                     (tr("Size"), _gb(vol.total)), (tr("Free"), _gb(vol.free)),
                                     (tr("Camera folders"), ", ".join(d.kinds))):
                    v.addWidget(_label(w, f"{title}: {value}"))
            else:
                v.addWidget(_label(w, tr("No camera or camera card found.")))
            v.addStretch(1)
            return w

        def capabilities(p: QWidget, e: DeviceEntry | None) -> QWidget:
            w = QWidget(p)
            v = QVBoxLayout(w)
            d = by_key.get(e.key) if e else None
            if isinstance(d, Camera):
                lines = format_lines(d.formats)
                if not lines:
                    v.addWidget(_label(w, tr("The system reports no video formats for this device.")))
                for line in lines:
                    v.addWidget(_label(w, line))
            elif isinstance(d, UsbDevice):
                path = gvfs_path(d, self.gvfs())
                access = {"yes": tr("Yes"), "no": tr("No")}.get(d.access, tr("not known"))
                v.addWidget(_label(w, f"{tr('Protocol')}: {tr(PROTOCOL_TITLES[d.protocol])}"))
                v.addWidget(_label(w, f"{tr('Available as files')}: {path or tr('No')}", "settings.cameras.gvfs"))
                v.addWidget(_label(w, f"{tr('Access for this user')}: {access}", "settings.cameras.access"))
                if d.access == "no":
                    v.addWidget(_label(w, tr(MISSING_ACCESS), "settings.cameras.accessHelp"))
            elif isinstance(d, Card):
                files, size, cut = self.clips(d)
                v.addWidget(_label(w, tr(dict(CARD_FOLDERS)[d.kinds[0]])))
                text = N_("{files}+ clip or photo file(s), {size}") if cut else N_("{files} clip or photo file(s), {size}")
                v.addWidget(_label(w, fmt(text, files=files, size=_gb(size)), "settings.cameras.clips"))
            v.addStretch(1)
            return w

        def settings(p: QWidget, e: DeviceEntry | None) -> QWidget:
            d = by_key.get(e.key) if e else None
            if isinstance(d, UsbDevice):
                path = gvfs_path(d, self.gvfs())
                if path is None:
                    return _settings_tab(p, tr(NOT_MOUNTED), None, rows)
                b = QPushButton(tr("Open in the Media Browser"), p)
                b.setObjectName("settings.cameras.openMediaBrowser")
                b.setAutoDefault(False)
                b.setEnabled(self.browse is not None)
                if self.browse is not None:
                    browse_usb = self.browse
                    b.clicked.connect(lambda _c=False: browse_usb(path))
                return _settings_tab(p, tr("Import from the device in the Media Browser; CFA4 never imports on its own."), b, rows)
            if isinstance(d, Card):
                b = QPushButton(tr("Open in the Media Browser"), p)
                b.setObjectName("settings.cameras.openMediaBrowser")
                b.setAutoDefault(False)
                b.setEnabled(self.browse is not None)
                root = d.volume.root
                if self.browse is not None:
                    browse = self.browse
                    b.clicked.connect(lambda _c=False: browse(root))
                return _settings_tab(p, tr("Import from the card in the Media Browser; CFA4 never imports on its own."), b, rows)
            # a camera, or nothing found: the page's own setting (what a new card does) is here too
            return _settings_tab(p, tr("Recording from a camera will be part of the Live Studio."), None, rows)

        def diagnostics(p: QWidget, _e: DeviceEntry | None) -> QWidget:
            w = QWidget(p)
            v = QVBoxLayout(w)
            for line in self.usb_notes:
                v.addWidget(_label(w, line, "settings.cameras.note"))
            for line in self.log:
                v.addWidget(_label(w, line, dim=True))
            v.addStretch(1)
            return w

        def remember(key: str) -> None:
            self.selected = key

        def remember_tab(key: str) -> None:
            self.tab = key

        page = DevicePage(box, "settings.cameras.page", entries,
                          {"details": details, "capabilities": capabilities, "settings": settings, "diagnostics": diagnostics},
                          self.selected, remember, self.tab, remember_tab)
        page.setMinimumHeight(380)
        col.addWidget(page, 0, Qt.AlignmentFlag.AlignTop)
        return box


class CardInserted:
    """``cameras.onCardInserted`` in the editor. ``browse(path)`` opens the Media Browser;
    ``show(text, path)`` shows a message, with an Open button for ``path`` when it is not None. The
    cards present at start are not new."""

    def __init__(self, owner: QObject, browse: Callable[[str], None], show: Callable[[str, str | None], None],
                 volume_source: Callable[[], list[Volume]] = volumes, roots: Callable[[], list[str]] = removable_roots) -> None:
        self.browse = browse
        self.show = show
        self.volume_source = volume_source
        self.roots = roots
        self.action = "notify"
        self.known = self._roots_now()
        self._watcher = QFileSystemWatcher(owner)
        self._watcher.directoryChanged.connect(self._changed)
        self._owner = owner
        self._arm()

    def set_action(self, value: Any) -> None:
        self.action = value if value in CARD_ACTIONS else "notify"

    def _roots_now(self) -> set[str]:
        try:
            return {c.volume.root for c in cards(self.volume_source(), self.roots())}
        except Exception:  # noqa: BLE001 - no volume list: nothing known
            return set()

    def _arm(self) -> None:
        """Watch each removable place, or the folder it will be made in (``/media`` before the
        first card makes ``/media/<user>``)."""
        want = []
        for r in self.roots():
            if os.path.isdir(r):
                want.append(r)
            elif os.path.isdir(os.path.dirname(r)):
                want.append(os.path.dirname(r))
        have = set(self._watcher.directories())
        for path in want:
            if path not in have:
                self._watcher.addPath(path)

    def _changed(self, *_a: Any) -> None:
        self._arm()
        self.check()
        QTimer.singleShot(MOUNT_SETTLE_MS, self._owner, self.check)

    def check(self) -> list[Card]:
        """The cards that appeared since the last look; each one is acted on once."""
        try:
            found = cards(self.volume_source(), self.roots())
        except Exception:  # noqa: BLE001 - no volume list now: try at the next change
            return []
        new = [c for c in found if c.volume.root not in self.known]
        self.known = {c.volume.root for c in found}
        for card in new:
            self.inserted(card)
        return new

    def inserted(self, card: Card) -> None:
        if self.action == "nothing":
            return
        text = fmt("Camera card inserted: {name} ({kind})", name=card.volume.name or os.path.basename(card.volume.root) or card.volume.root,
                   kind=card.kind)
        if self.action == "openMediaBrowser":
            self.browse(card.volume.root)
            self.show(text, None)
        else:
            self.show(text, card.volume.root)
