"""Hardware & Devices ▸ **Cameras & Card Readers** (CFA4-SETTINGS-HW-005 R1,
``docs/plans/CFA4-SETTINGS-HW-005.md``): the camera device page.

* Cameras and capture cards: Qt's ``QMediaDevices.videoInputs()`` (V4L2, PipeWire), followed
  through ``videoInputsChanged``. The Settings tab of a camera holds its hardware controls and
  profiles (``camera_controls``, CFA4-PRO-CAMERA-SYSTEM-001 P3); recording belongs to Live Studio.
* Camera cards: mounted volumes under the user's removable places (``/media/<user>``,
  ``/run/media/<user>``) that hold a known camera folder (``DCIM``, ``PRIVATE/AVCHD``,
  ``PRIVATE/M4ROOT``, ``XDROOT``, ``CONTENTS``, ``CLIP``, ``BRAW``). Only folder names are looked
  at; the Capabilities tab counts file names (three levels deep at most) and adds up their sizes.
  The removable places are watched with ``QFileSystemWatcher``, without polling.
* USB cameras and phones (CFA4-SETTINGS-HW-006, ``docs/plans/CFA4-SETTINGS-HW-006.md``): the
  engine's ``devices.usbCameras`` (PTP / MTP devices from ``/sys/bus/usb/devices``), asked on
  opening and on Detect Again. Where gvfs mounted one as files (``/run/user/<uid>/gvfs``,
  ``gphoto2:host=…`` / ``mtp:host=…``), the Settings tab opens it in the Media Browser; the match is
  by bus and device number or by name and is skipped when it is not unique. CFA4 mounts nothing.

Object names: ``settings.cameras.page`` (``.list``, ``.tabs``, ``.tab.<key>``, ``.empty``),
``settings.cameras.status``, ``settings.cameras.refresh``, ``settings.cameras.details``,
``settings.cameras.formats``, ``settings.cameras.clips``, ``settings.cameras.openMediaBrowser``,
``settings.cameras.log``, ``settings.cameras.usb.details|capabilities|access|gvfsNote``, ``settings.cameras.onCardInserted`` (the card Settings tab's combo box).

``cameras.onCardInserted`` (CFA4-SETTINGS-HW-005 R5): what the editor does when a camera card is
inserted: ``nothing``, ``notify`` (the default: a status-bar message with an Open button) or
``openMediaBrowser`` (the Media Browser opens on the card's root). Nothing is imported by itself.
``CardWatcher`` notices the new card with the same removable-place watch as the page.
"""

from __future__ import annotations

import datetime
import getpass
import os
import re
import urllib.parse
from collections.abc import Callable
from dataclasses import dataclass, field
from typing import Any

from PySide6.QtCore import QObject, Qt, QTimer, Signal
from PySide6.QtWidgets import QComboBox, QFormLayout, QLabel, QPushButton, QVBoxLayout, QWidget

from ..i18n import N_, fmt, tr
from .camera_controls import CameraControlsPanel
from .device_page import CAPABILITIES, DETAILS, DIAGNOSTICS, SETTINGS, DeviceEntry, DevicePage, rows_widget
from .settings_devices import LOG_LINES, STORAGE_PAGE, Volume, size, volumes
from .settings_overview import EXTRA_ROWS, Row
from ..design import scale

CAMERAS_PAGE = "cameras"
CAMERAS_TITLE = N_("Cameras & Card Readers")
# camera folders at the root of a card, and the format each one means
CARD_FOLDERS: tuple[tuple[str, str], ...] = (
    ("PRIVATE/M4ROOT", N_("Sony XAVC")),
    ("PRIVATE/AVCHD", N_("AVCHD")),
    ("XDROOT", N_("Sony XDCAM")),
    ("CONTENTS", N_("Panasonic P2")),
    ("BRAW", N_("Blackmagic RAW")),
    ("CLIP", N_("Camera clips (CLIP)")),
    ("DCIM", N_("Photo and video camera (DCIM)")),
)
# cameras.onCardInserted: (value, label); the engine repairs anything else to "notify"
CARD_ACTIONS: tuple[tuple[str, str], ...] = (
    ("nothing", N_("Nothing")),
    ("notify", N_("Notify")),
    ("openMediaBrowser", N_("Open the Media Browser")),
)
CARD_ACTION_DEFAULT = "notify"
USB_KIND = N_("USB camera / phone (PTP/MTP)")
CARD_SETTLE_MS = 1500  # a card mounts its partitions one after another
CLIP_DEPTH = 3
CLIP_LIMIT = 100_000  # files counted at most per card


@dataclass(frozen=True)
class CameraFormat:
    width: int
    height: int
    min_fps: float
    max_fps: float
    pixel_format: str


@dataclass(frozen=True)
class Camera:
    id: str
    name: str
    default: bool = False
    position: str = ""  # front / back / external, when Qt knows
    formats: tuple[CameraFormat, ...] = ()


@dataclass(frozen=True)
class Card:
    volume: Volume
    folders: tuple[str, ...]  # the camera folders found, in CARD_FOLDERS order
    clips: int = 0
    clip_bytes: int = 0
    formats: tuple[str, ...] = field(default=())

    @property
    def id(self) -> str:
        return "card:" + self.volume.root


@dataclass(frozen=True)
class UsbDevice:
    """One PTP/MTP device of ``devices.usbCameras``; ``files`` is its gvfs folder, if any."""

    sysfs: str
    protocol: str  # "ptp" | "mtp"
    vendor_id: int | None = None
    product_id: int | None = None
    manufacturer: str = ""
    product: str = ""
    serial: str = ""
    bus: int | None = None
    device: int | None = None
    accessible: bool | None = None
    files: str = ""

    @property
    def id(self) -> str:
        return "usb:" + self.sysfs

    @property
    def title(self) -> str:
        name = " ".join(x for x in (self.manufacturer, self.product) if x)
        if self.product and self.manufacturer and self.product.lower().startswith(self.manufacturer.split(" ")[0].lower()):
            name = self.product
        return name or fmt("USB device {id}", id=self.sysfs)


def _int(v: Any) -> int | None:
    return v if isinstance(v, int) and not isinstance(v, bool) and 0 <= v <= 0xFFFF else None


def usb_devices(reply: Any) -> tuple[list[UsbDevice], list[str]]:
    """``devices.usbCameras``'s answer as ``UsbDevice``s and notes; anything malformed is left out."""
    rows = reply.get("devices") if isinstance(reply, dict) else None
    notes = reply.get("notes") if isinstance(reply, dict) else None
    out: list[UsbDevice] = []
    for r in rows if isinstance(rows, list) else []:
        if not isinstance(r, dict) or not isinstance(r.get("sysfs"), str) or r.get("protocol") not in ("ptp", "mtp"):
            continue

        def text(k: str, r: dict[str, Any] = r) -> str:
            v = r.get(k)
            return v if isinstance(v, str) else ""

        acc = r.get("accessible")
        out.append(UsbDevice(r["sysfs"], r["protocol"], _int(r.get("vendorId")), _int(r.get("productId")), text("manufacturer"),
                             text("product"), text("serial"), _int(r.get("bus")), _int(r.get("device")), acc if isinstance(acc, bool) else None))
    return out, [str(n) for n in notes if isinstance(n, str)] if isinstance(notes, list) else []


def gvfs_root() -> str:
    """Where gvfs mounts the user's devices as files."""
    return f"/run/user/{os.getuid()}/gvfs"


def gvfs_dirs(root: str) -> list[str]:
    """The ``gphoto2:host=…`` and ``mtp:host=…`` folders under ``root``."""
    try:
        names = sorted(os.listdir(root))
    except OSError:
        return []
    return [os.path.join(root, n) for n in names if n.startswith(("gphoto2:host=", "mtp:host="))][:256]


def _norm(text: str) -> str:
    return re.sub(r"[^a-z0-9]+", "_", text.lower()).strip("_")


def _gvfs_fits(dev: UsbDevice, folder: str) -> bool:
    name = os.path.basename(folder)
    scheme, _, host = name.partition(":host=")
    if (scheme == "mtp") != (dev.protocol == "mtp") and scheme != "gphoto2":
        return False
    host = urllib.parse.unquote(host)
    m = re.search(r"usb:(\d{1,3}),(\d{1,3})", host)
    if m:
        return (int(m.group(1)), int(m.group(2))) == (dev.bus, dev.device)
    h = _norm(host)
    if not h:
        return False
    product = _norm(dev.product)
    if dev.serial:
        return h == _norm(f"{dev.manufacturer} {dev.product} {dev.serial}") or (bool(product) and product in h and h.endswith(_norm(dev.serial)))
    return bool(product) and h in (_norm(f"{dev.manufacturer} {dev.product}"), product)


def match_gvfs(devices: list[UsbDevice], folders: list[str]) -> list[UsbDevice]:
    """Each device with its gvfs folder, where exactly one folder fits it and it fits no other device."""
    fits = {d.sysfs: [f for f in folders if _gvfs_fits(d, f)] for d in devices}
    out: list[UsbDevice] = []
    for d in devices:
        mine = fits[d.sysfs]
        if len(mine) == 1 and sum(mine[0] in fs for fs in fits.values()) == 1:
            out.append(UsbDevice(**{**d.__dict__, "files": mine[0]}))
        else:
            out.append(d)
    return out


def cameras() -> list[Camera]:
    """The cameras and capture cards Qt reports now."""
    try:
        from PySide6.QtMultimedia import QCameraDevice, QMediaDevices
    except ImportError:  # no multimedia runtime (for example libpulse missing): no cameras, never a crash
        return []

    positions = {QCameraDevice.Position.FrontFace: N_("Front"), QCameraDevice.Position.BackFace: N_("Back")}
    out: list[Camera] = []
    for c in QMediaDevices.videoInputs():
        formats = tuple(CameraFormat(f.resolution().width(), f.resolution().height(), f.minFrameRate(), f.maxFrameRate(),
                                     f.pixelFormat().name.removeprefix("Format_")) for f in c.videoFormats())
        out.append(Camera(bytes(c.id().data()).decode(errors="replace"), c.description(), c.isDefault(),
                          positions.get(c.position(), ""), formats))
    return out


def removable_roots() -> list[str]:
    """Where the desktop mounts the user's removable media (udisks2)."""
    try:
        user = getpass.getuser()
    except (OSError, KeyError):
        return []
    return [f"/media/{user}", f"/run/media/{user}"]


def card_folders(root: str) -> tuple[str, ...]:
    """The known camera folders at the root of a volume (folder names only)."""
    found: list[str] = []
    for folder, _fmt in CARD_FOLDERS:
        try:
            if os.path.isdir(os.path.join(root, folder)):
                found.append(folder)
        except OSError:
            continue
    return tuple(found)


def count_clips(root: str, folders: tuple[str, ...]) -> tuple[int, int]:
    """Files and their total size under the camera folders, ``CLIP_DEPTH`` levels deep at most."""
    files = total = 0
    stack = [(os.path.join(root, f), 0) for f in folders]
    seen: set[str] = set()
    while stack and files < CLIP_LIMIT:
        path, depth = stack.pop()
        if path in seen:
            continue
        seen.add(path)
        try:
            entries = list(os.scandir(path))
        except OSError:
            continue
        for e in entries:
            try:
                if e.is_dir(follow_symlinks=False):
                    if depth + 1 < CLIP_DEPTH:
                        stack.append((e.path, depth + 1))
                elif e.is_file(follow_symlinks=False) and not e.name.startswith("."):
                    files += 1
                    total += e.stat(follow_symlinks=False).st_size
            except OSError:
                continue
    return files, total


def find_cards(vols: list[Volume], roots: list[str]) -> list[Card]:
    out: list[Card] = []
    for v in vols:
        if not any(v.root.startswith(r.rstrip("/") + "/") for r in roots):
            continue
        folders = card_folders(v.root)
        if not folders:
            continue
        names = dict(CARD_FOLDERS)
        # PRIVATE/AVCHD inside a Sony card is still AVCHD; DCIM is only named when it is the only folder
        formats = tuple(names[f] for f in folders if f != "DCIM" or len(folders) == 1)
        clips, clip_bytes = count_clips(v.root, folders)
        out.append(Card(v, folders, clips, clip_bytes, formats))
    return out


class CameraPages(QObject):
    """The page's data. ``changed(page)`` runs when a list changed; ``browse(path)`` opens the Media
    Browser on ``path`` (set by the editor; the dialog alone has no Media Browser)."""

    def __init__(self, parent: QObject | None, changed: Callable[[str], None],
                 cameras_fn: Callable[[], list[Camera]] = cameras, volumes_fn: Callable[[], list[Volume]] = volumes,
                 roots_fn: Callable[[], list[str]] = removable_roots, engine: Any = None,
                 gvfs_fn: Callable[[], list[str]] = lambda: gvfs_dirs(gvfs_root())) -> None:
        super().__init__(parent)
        self.changed = changed
        self.engine = engine
        self.gvfs_fn = gvfs_fn
        self.usb: list[UsbDevice] | None = None
        self.cameras_fn = cameras_fn
        self.volumes_fn = volumes_fn
        self.roots_fn = roots_fn
        self.cameras: list[Camera] | None = None
        self.cards: list[Card] | None = None
        self.log: list[str] = []
        self.selected = ""
        self.browse: Callable[[str], None] | None = None
        self.set_value: Callable[[str, Any], None] | None = None
        # set by the dialog: the prefs.schema field of a key, drawn as the dialog draws fields (HW-009)
        self.field: Callable[[QWidget, str], QWidget | None] | None = None
        self.value: Callable[[str], Any] = lambda _k: None
        self._watcher: Any = None
        self._watching_cameras = False

    def load(self, page: str, refresh: bool = False) -> None:
        if page != CAMERAS_PAGE or (self.cameras is not None and not refresh):
            return
        self._read()
        self._watch()

    def _read(self) -> None:
        try:
            self.cameras = self.cameras_fn()
        except Exception as e:  # noqa: BLE001 - a broken multimedia backend must not take the dialog down
            self.cameras = []
            self._note(fmt("Reading the cameras failed: {error}", error=str(e)))
        self._read_cards(log=False)
        self._note(fmt("{cameras} camera(s), {cards} camera card(s) found", cameras=len(self.cameras or []), cards=len(self.cards or [])))
        self.changed(CAMERAS_PAGE)
        self._read_usb()

    def _read_usb(self) -> None:
        call = getattr(self.engine, "call", None)
        if call is None:
            self.usb = []
            return

        def got(r: Any, _b: Any = None) -> None:
            devices, notes = usb_devices(r)
            try:
                folders = self.gvfs_fn()
            except Exception:  # noqa: BLE001 - see above
                folders = []
            self.usb = match_gvfs(devices, folders)
            for n in notes:
                self._note(n)
            self._note(fmt("{count} USB camera(s) or phone(s) found", count=len(self.usb)))
            self.changed(CAMERAS_PAGE)

        def failed(m: Any) -> None:
            self.usb = []
            self._note(fmt("Reading the USB devices failed: {error}", error=str(m)))
            self.changed(CAMERAS_PAGE)

        call("devices.usbCameras", {}, on_reply=got, on_error=failed)

    def _read_cards(self, log: bool = True) -> None:
        try:
            self.cards = find_cards(self.volumes_fn(), self.roots_fn())
        except Exception as e:  # noqa: BLE001 - see above
            self.cards = []
            self._note(fmt("Reading the mounted file systems failed: {error}", error=str(e)))
        if log:
            self._note(fmt("{cards} camera card(s) found", cards=len(self.cards)))

    def _watch(self) -> None:
        from PySide6.QtCore import QFileSystemWatcher

        if not self._watching_cameras:
            self._watching_cameras = True
            try:
                from PySide6.QtMultimedia import QMediaDevices

                self._devices = QMediaDevices(self)
                self._devices.videoInputsChanged.connect(self._cameras_changed)
            except ImportError:
                pass
        dirs = [r for r in self.roots_fn() if os.path.isdir(r)]
        if self._watcher is None:
            self._watcher = QFileSystemWatcher(self)
            self._watcher.directoryChanged.connect(self._cards_changed)
        missing = [d for d in dirs if d not in self._watcher.directories()]
        if missing:
            self._watcher.addPaths(missing)

    def _cameras_changed(self) -> None:
        self._read()

    def _cards_changed(self, _path: str = "") -> None:
        self._read_cards()
        self.changed(CAMERAS_PAGE)
        self.changed(STORAGE_PAGE)

    def _note(self, text: str) -> None:
        self.log.append(f"{datetime.datetime.now().strftime('%H:%M:%S')}  {text}")
        del self.log[:-LOG_LINES]

    # ----- the page -----
    def page(self, parent: QWidget, label: Callable[..., QLabel]) -> QWidget:
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(scale.px(8))
        col.addWidget(label(box, tr("The cameras and capture cards the system reports, and the camera cards connected. CFA4 records nothing here."), dim=True))
        b = QPushButton(tr("Detect Again"), box)
        b.setObjectName("settings.cameras.refresh")
        b.setAutoDefault(False)
        b.clicked.connect(lambda _c=False: self.load(CAMERAS_PAGE, refresh=True))
        col.addWidget(b, 0, Qt.AlignmentFlag.AlignLeft)
        col.addWidget(label(box, tr(CAMERAS_TITLE), "settings.cameras.status", bold=True))
        entries = [DeviceEntry(c.id, c.name, tr("Default") if c.default else "") for c in self.cameras or []]
        for u in self.usb or []:
            state = u.protocol.upper() + " · " + (tr("No access") if u.accessible is False else tr("Available as files") if u.files else tr(USB_KIND))
            entries.append(DeviceEntry(u.id, u.title, state, warn=u.accessible is False))
        for card in self.cards or []:
            what = ", ".join(tr(f) for f in card.formats)
            entries.append(DeviceEntry(card.id, card.volume.title, f"{what} · " + fmt("{size} free", size=size(card.volume.free))))
        col.addWidget(DevicePage(box, "settings.cameras.page", entries, lambda k, e, p: self._tab(k, e, p, label),
                                 (DETAILS, CAPABILITIES, SETTINGS, DIAGNOSTICS), self.selected,
                                 lambda i: setattr(self, "selected", i), tr("No camera, capture card or camera card found.")))
        return box

    def _tab(self, key: str, e: DeviceEntry, parent: QWidget, label: Callable[..., QLabel]) -> QWidget:
        if key == "diagnostics":
            return label(parent, "\n".join(self.log) or tr("Nothing to report."), "settings.cameras.log")
        card = next((c for c in self.cards or [] if c.id == e.id), None)
        if card is not None:
            return self._card_tab(key, card, parent, label)
        usb = next((u for u in self.usb or [] if u.id == e.id), None)
        if usb is not None:
            return self._usb_tab(key, usb, parent, label)
        cam = next((c for c in self.cameras or [] if c.id == e.id), None)
        if cam is None:
            return label(parent, tr("The device is gone."))
        if key == "details":
            return rows_widget(parent, [(tr("Name"), cam.name), (tr("Device"), cam.id), (tr("Position"), tr(cam.position) if cam.position else tr("External")),
                                        (tr("Default"), tr("Yes") if cam.default else tr("No"))], "settings.cameras.details")
        if key == "capabilities":
            return label(parent, "\n".join(format_lines(cam.formats)) or tr("The system reports no format."), "settings.cameras.formats")
        if callable(getattr(self.engine, "execute", None)):
            return CameraControlsPanel(parent, self.engine, (cam.id, cam.name))
        return label(parent, tr("CFA4 does not record from cameras yet: recording comes with Live Studio."), dim=True)

    def _card_tab(self, key: str, card: Card, parent: QWidget, label: Callable[..., QLabel]) -> QWidget:
        v = card.volume
        if key == "details":
            return rows_widget(parent, [(tr("Mount point"), v.root), (tr("Device"), v.device), (tr("File system"), v.fs),
                                        (tr("Size"), size(v.total)), (tr("Free"), size(v.free)),
                                        (tr("Camera folders"), ", ".join(card.folders))], "settings.cameras.details")
        if key == "capabilities":
            text = "\n".join(tr(f) for f in card.formats) + "\n" + fmt("{count} clip or photo file(s), {size}", count=card.clips, size=size(card.clip_bytes))
            return label(parent, text, "settings.cameras.clips")
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        b = QPushButton(tr("Open in Media Browser"), box)
        b.setObjectName("settings.cameras.openMediaBrowser")
        b.setAutoDefault(False)
        b.setEnabled(self.browse is not None)
        b.clicked.connect(lambda _c=False, r=v.root: self.browse(r) if self.browse is not None else None)
        col.addWidget(b, 0, Qt.AlignmentFlag.AlignLeft)
        row = self.field(box, "cameras.onCardInserted") if self.field is not None else None
        if row is not None:
            col.addWidget(row)  # the schema's choice (CFA4-SETTINGS-HW-009)
        else:
            form = QFormLayout()
            combo = QComboBox(box)
            combo.setObjectName("settings.cameras.onCardInserted")
            for value, text in CARD_ACTIONS:
                combo.addItem(tr(text), value)
            combo.setCurrentIndex(max(0, combo.findData(card_action(self.value("cameras.onCardInserted")))))
            combo.currentIndexChanged.connect(lambda n: self._set("cameras.onCardInserted", str(combo.itemData(n) or CARD_ACTION_DEFAULT)))
            form.addRow(tr("When a camera card is inserted:"), combo)
            col.addLayout(form)
        col.addWidget(label(box, tr("CFA4 imports nothing by itself: choose the clips in the Media Browser."), dim=True))
        return box

    def _usb_tab(self, key: str, u: UsbDevice, parent: QWidget, label: Callable[..., QLabel]) -> QWidget:
        def hex4(v: int | None) -> str:
            return f"{v:04x}" if v is not None else "?"

        node = f"/dev/bus/usb/{u.bus:03d}/{u.device:03d}" if u.bus is not None and u.device is not None else ""
        if key == "details":
            return rows_widget(parent, [(tr("Type"), tr(USB_KIND)), (tr("Manufacturer"), u.manufacturer or tr("Not known")),
                                        (tr("Product"), u.product or tr("Not known")), (tr("USB ids"), f"{hex4(u.vendor_id)}:{hex4(u.product_id)}"),
                                        (tr("Serial number"), u.serial or tr("Not known")), (tr("Device"), node or u.sysfs)], "settings.cameras.usb.details")
        if key == "capabilities":
            box = QWidget(parent)
            col = QVBoxLayout(box)
            col.setContentsMargins(0, 0, 0, 0)
            access = tr("Not known") if u.accessible is None else tr("Yes") if u.accessible else tr("No")
            col.addWidget(rows_widget(box, [(tr("Protocol"), "MTP" if u.protocol == "mtp" else "PTP"),
                                            (tr("Available as files"), u.files or tr("No")), (tr("User access"), access)],
                                      "settings.cameras.usb.capabilities"))
            if u.accessible is False:
                package = "libmtp" if u.protocol == "mtp" else "libgphoto2"
                text = fmt("You have no access to {node}. The udev rule that grants it comes with the distribution's {package} package; after installing it, unplug the device and plug it in again.", node=node, package=package)  # noqa: E501
                col.addWidget(label(box, text, "settings.cameras.usb.access"))
            return box
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        if u.files:
            b = QPushButton(tr("Open in Media Browser"), box)
            b.setObjectName("settings.cameras.openMediaBrowser")
            b.setAutoDefault(False)
            b.setEnabled(self.browse is not None)
            b.clicked.connect(lambda _c=False, r=u.files: self.browse(r) if self.browse is not None else None)
            col.addWidget(b, 0, Qt.AlignmentFlag.AlignLeft)
            col.addWidget(label(box, tr("CFA4 imports nothing by itself: choose the clips in the Media Browser."), dim=True))
        else:
            col.addWidget(label(box, tr("The system has not mounted it as files; on GNOME-based desktops opening the file manager mounts it."),
                                "settings.cameras.usb.gvfsNote", dim=True))
        return box

    def _set(self, key: str, value: Any) -> None:
        if self.set_value is not None:
            self.set_value(key, value)


def card_action(value: Any) -> str:
    """``cameras.onCardInserted`` as one of ``CARD_ACTIONS``; anything else is the default."""
    return value if isinstance(value, str) and any(value == v for v, _t in CARD_ACTIONS) else CARD_ACTION_DEFAULT


class CardWatcher(QObject):
    """Notices a newly inserted camera card for the editor (CFA4-SETTINGS-HW-005 R5).

    The removable places (and, while they do not exist yet, their parents) are watched with
    ``QFileSystemWatcher``; a change is read again ``CARD_SETTLE_MS`` later. The cards present at
    ``start()`` are remembered and not announced. ``inserted(root, title)`` runs once per new card;
    only folder names are looked at, no clip is counted."""

    inserted = Signal(str, str)

    def __init__(self, parent: QObject | None, volumes_fn: Callable[[], list[Volume]] = volumes,
                 roots_fn: Callable[[], list[str]] = removable_roots, settle_ms: int = CARD_SETTLE_MS) -> None:
        super().__init__(parent)
        self.volumes_fn = volumes_fn
        self.roots_fn = roots_fn
        self.known: set[str] = set()
        self._watcher: Any = None
        self._timer = QTimer(self)
        self._timer.setSingleShot(True)
        self._timer.setInterval(max(0, settle_ms))
        self._timer.timeout.connect(self.scan)

    def start(self) -> None:
        from PySide6.QtCore import QFileSystemWatcher

        self.known = {root for root, _t in self._cards()}
        self._watcher = QFileSystemWatcher(self)
        self._watcher.directoryChanged.connect(lambda _p: self._timer.start())
        self._watch()

    def _cards(self) -> list[tuple[str, str]]:
        try:
            roots = self.roots_fn()
            vols = self.volumes_fn()
        except Exception:  # noqa: BLE001 - a broken mount table must not take the editor down
            return []
        return [(v.root, v.title) for v in vols
                if any(v.root.startswith(r.rstrip("/") + "/") for r in roots) and card_folders(v.root)]

    def _watch(self) -> None:
        if self._watcher is None:
            return
        want: list[str] = []
        for r in self.roots_fn():
            # /media/<user> appears with the first mount: watch its parent until then
            d = r if os.path.isdir(r) else os.path.dirname(r.rstrip("/"))
            if d and os.path.isdir(d) and d not in want:
                want.append(d)
        have = set(self._watcher.directories())
        missing = [d for d in want if d not in have]
        if missing:
            self._watcher.addPaths(missing)

    def scan(self) -> None:
        cards = self._cards()
        now = {root for root, _t in cards}
        for root, title in cards:
            if root not in self.known:
                self.inserted.emit(root, title)
        self.known = now
        self._watch()


def format_lines(formats: tuple[CameraFormat, ...]) -> list[str]:
    """One line per resolution, largest first: ``1920 × 1080, 5–60 fps (MJPEG, YUYV)``."""
    by_size: dict[tuple[int, int], list[CameraFormat]] = {}
    for f in formats:
        by_size.setdefault((f.width, f.height), []).append(f)
    out: list[str] = []
    for (w, h), fs in sorted(by_size.items(), key=lambda kv: kv[0][0] * kv[0][1], reverse=True):
        lo = min(f.min_fps for f in fs)
        hi = max(f.max_fps for f in fs)
        rate = f"{hi:g} fps" if abs(hi - lo) < 0.01 else f"{lo:g}–{hi:g} fps"
        kinds = ", ".join(dict.fromkeys(f.pixel_format for f in fs if f.pixel_format))
        out.append(f"{w} × {h}, {rate}" + (f" ({kinds})" if kinds else ""))
    return out


def _cameras_row(d: Any) -> Row | None:
    pages: CameraPages | None = getattr(d, "cameras", None)
    if pages is None:
        return None
    if pages.cameras is None:
        return Row(CAMERAS_PAGE, tr(CAMERAS_TITLE), tr("Detecting…"))
    usb = pages.usb or []
    warnings = tuple(fmt("No access to {name}", name=u.title) for u in usb if u.accessible is False)
    return Row(CAMERAS_PAGE, tr(CAMERAS_TITLE), fmt("{cameras} camera(s), {cards} camera card(s)", cameras=len(pages.cameras) + len(usb), cards=len(pages.cards or [])),
               warnings)


if not any(b is _cameras_row for _a, b in EXTRA_ROWS):
    EXTRA_ROWS.append((STORAGE_PAGE, _cameras_row))
