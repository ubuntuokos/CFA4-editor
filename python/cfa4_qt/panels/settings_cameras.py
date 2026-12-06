"""Hardware & Devices ▸ **Cameras & Card Readers** (CFA4-SETTINGS-HW-005 R1,
``docs/plans/CFA4-SETTINGS-HW-005.md``): a read-only device page.

* Cameras and capture cards: Qt's ``QMediaDevices.videoInputs()`` (V4L2, PipeWire), followed
  through ``videoInputsChanged``. CFA4 opens no camera here; recording belongs to Live Studio.
* Camera cards: mounted volumes under the user's removable places (``/media/<user>``,
  ``/run/media/<user>``) that hold a known camera folder (``DCIM``, ``PRIVATE/AVCHD``,
  ``PRIVATE/M4ROOT``, ``XDROOT``, ``CONTENTS``, ``CLIP``, ``BRAW``). Only folder names are looked
  at; the Capabilities tab counts file names (three levels deep at most) and adds up their sizes.
  The removable places are watched with ``QFileSystemWatcher``, without polling.

Object names: ``settings.cameras.page`` (``.list``, ``.tabs``, ``.tab.<key>``, ``.empty``),
``settings.cameras.status``, ``settings.cameras.refresh``, ``settings.cameras.details``,
``settings.cameras.formats``, ``settings.cameras.clips``, ``settings.cameras.openMediaBrowser``,
``settings.cameras.log``, ``settings.cameras.onCardInserted`` (the card Settings tab's combo box).

``cameras.onCardInserted`` (CFA4-SETTINGS-HW-005 R5): what the editor does when a camera card is
inserted: ``nothing``, ``notify`` (the default: a status-bar message with an Open button) or
``openMediaBrowser`` (the Media Browser opens on the card's root). Nothing is imported by itself.
``CardWatcher`` notices the new card with the same removable-place watch as the page.
"""

from __future__ import annotations

import datetime
import getpass
import os
from collections.abc import Callable
from dataclasses import dataclass, field
from typing import Any

from PySide6.QtCore import QObject, Qt, QTimer, Signal
from PySide6.QtWidgets import QComboBox, QFormLayout, QLabel, QPushButton, QVBoxLayout, QWidget

from ..i18n import N_, fmt, tr
from .device_page import CAPABILITIES, DETAILS, DIAGNOSTICS, SETTINGS, DeviceEntry, DevicePage, rows_widget
from .settings_devices import LOG_LINES, STORAGE_PAGE, Volume, size, volumes
from .settings_overview import EXTRA_ROWS, Row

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


def cameras() -> list[Camera]:
    """The cameras and capture cards Qt reports now."""
    from PySide6.QtMultimedia import QCameraDevice, QMediaDevices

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
                 roots_fn: Callable[[], list[str]] = removable_roots) -> None:
        super().__init__(parent)
        self.changed = changed
        self.cameras_fn = cameras_fn
        self.volumes_fn = volumes_fn
        self.roots_fn = roots_fn
        self.cameras: list[Camera] | None = None
        self.cards: list[Card] | None = None
        self.log: list[str] = []
        self.selected = ""
        self.browse: Callable[[str], None] | None = None
        self.set_value: Callable[[str, Any], None] | None = None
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
        col.setSpacing(8)
        col.addWidget(label(box, tr("Read-only: the cameras and capture cards the system reports, and the camera cards connected. CFA4 opens no camera here."), dim=True))
        b = QPushButton(tr("Detect Again"), box)
        b.setObjectName("settings.cameras.refresh")
        b.setAutoDefault(False)
        b.clicked.connect(lambda _c=False: self.load(CAMERAS_PAGE, refresh=True))
        col.addWidget(b, 0, Qt.AlignmentFlag.AlignLeft)
        col.addWidget(label(box, tr(CAMERAS_TITLE), "settings.cameras.status", bold=True))
        entries = [DeviceEntry(c.id, c.name, tr("Default") if c.default else "") for c in self.cameras or []]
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
        cam = next((c for c in self.cameras or [] if c.id == e.id), None)
        if cam is None:
            return label(parent, tr("The device is gone."))
        if key == "details":
            return rows_widget(parent, [(tr("Name"), cam.name), (tr("Device"), cam.id), (tr("Position"), tr(cam.position) if cam.position else tr("External")),
                                        (tr("Default"), tr("Yes") if cam.default else tr("No"))], "settings.cameras.details")
        if key == "capabilities":
            return label(parent, "\n".join(format_lines(cam.formats)) or tr("The system reports no format."), "settings.cameras.formats")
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
    return Row(CAMERAS_PAGE, tr(CAMERAS_TITLE), fmt("{cameras} camera(s), {cards} camera card(s)", cameras=len(pages.cameras), cards=len(pages.cards or [])))


if not any(b is _cameras_row for _a, b in EXTRA_ROWS):
    EXTRA_ROWS.append((STORAGE_PAGE, _cameras_row))
