"""Hardware & Devices ▸ **Displays** and **Storage Devices** (CFA4-SETTINGS-HW-004 R1–R3,
``docs/plans/CFA4-SETTINGS-HW-004.md``): two read-only device pages and their Overview rows.

Both lists come from Qt, not from the engine (plan D3): ``QGuiApplication.screens()`` (Wayland and
X11 alike; the page follows ``screenAdded`` / ``screenRemoved``) and ``QStorageInfo.mountedVolumes()``
without the pseudo file systems. The engine only tells where CFA4 keeps its files
(``mediaCache.info``, ``file.autoSaveStatus``, ``project.inspect`` and the Media Cache
Database location), so the Storage page can say which disk holds what and warn when one runs out
of space. CFA4 changes nothing on the displays or the disks here; the Colour and Media Cache
settings stay on their own pages and are only linked (plan D4).

Object names (``<p>`` is ``settings.displays.page`` or ``settings.storage.page``): ``<p>``,
``<p>.list``, ``<p>.tabs``, ``<p>.tab.<key>``, ``<p>.empty`` (the device page's),
``settings.displays.refresh``, ``settings.storage.refresh``, ``settings.displays.details``,
``settings.displays.capabilities``, ``settings.displays.log``, ``settings.displays.colorLink``,
``settings.storage.details``, ``settings.storage.places``, ``settings.storage.warning``,
``settings.storage.threshold``, ``settings.storage.log``, ``settings.storage.cacheLink``.

The Settings tabs carry the two Qt-only preferences of R4 (``displays.fullscreenPlayback``:
``auto`` or a display's system name, used by the editor's full-screen view; ``storage.lowSpaceGb``:
the warning threshold, 0 = automatic): ``settings.displays.fullscreenPlayback`` (a combo box) and
``settings.storage.lowSpaceGb`` (a spin box). They are drafts like every other field; OK applies them.
"""

from __future__ import annotations

import datetime
import os
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import PurePosixPath
from typing import Any

from PySide6.QtCore import QObject, Qt
from PySide6.QtWidgets import QComboBox, QFormLayout, QLabel, QPushButton, QSpinBox, QVBoxLayout, QWidget

from .. import theme
from ..i18n import N_, fmt, tr
from .device_page import CAPABILITIES, DETAILS, DIAGNOSTICS, SETTINGS, DeviceEntry, DevicePage, rows_widget
from .settings_overview import EXTRA_ROWS, Row
from ..design import scale
from ..interaction.spin import CalcSpinBox

DISPLAYS_PAGE = "displays"
STORAGE_PAGE = "storage"
DISPLAYS_TITLE = N_("Displays")
STORAGE_TITLE = N_("Storage Devices")
GB = 1 << 30
# the warning threshold without a setting of its own: 10 GB or 5 % of the disk, whichever is more
LOW_GB = 10
LOW_PERCENT = 5
LOW_SPACE_GB_MAX = 100_000  # crates/engine/src/settings.rs LOW_SPACE_GB_MAX
# smallest display CFA4 plays full screen on without scaling the monitor down
FULLSCREEN_MIN = (1280, 720)
# file systems that hold no user files
PSEUDO_FS = frozenset({
    "proc", "sysfs", "tmpfs", "devtmpfs", "devpts", "overlay", "squashfs", "cgroup", "cgroup2", "securityfs",
    "debugfs", "tracefs", "configfs", "fusectl", "mqueue", "hugetlbfs", "pstore", "bpf", "autofs", "ramfs",
    "binfmt_misc", "efivarfs", "nsfs", "rpc_pipefs", "fuse.portal", "fuse.gvfsd-fuse", "fuse.snapfuse",
})
PSEUDO_ROOTS = ("/proc", "/sys", "/dev", "/run/user", "/snap", "/var/snap", "/boot/efi")
LOG_LINES = 50
# what CFA4 keeps where (the Storage page's Capabilities tab)
PLACE_TITLES = {
    "mediaCache": N_("Media cache"),
    "cacheDatabase": N_("Media cache database"),
    "autoSave": N_("Auto-save"),
    "project": N_("Open project"),
}


@dataclass(frozen=True)
class Display:
    id: str
    name: str
    manufacturer: str = ""
    model: str = ""
    serial: str = ""
    width: int = 0  # device pixels
    height: int = 0
    refresh: float = 0.0  # Hz
    physical_mm: tuple[float, float] = (0.0, 0.0)
    dpi: float = 0.0
    ratio: float = 1.0  # device pixels per logical pixel
    x: int = 0
    y: int = 0
    primary: bool = False

    @property
    def title(self) -> str:
        product = " ".join(p for p in (self.manufacturer, self.model) if p)
        return f"{product} ({self.name})" if product and product != self.name else self.name

    @property
    def fullscreen_ok(self) -> bool:
        return self.width >= FULLSCREEN_MIN[0] and self.height >= FULLSCREEN_MIN[1]


@dataclass(frozen=True)
class Volume:
    root: str
    name: str = ""
    device: str = ""
    fs: str = ""
    total: int = 0
    free: int = 0
    read_only: bool = False

    @property
    def title(self) -> str:
        return f"{self.name} ({self.root})" if self.name and self.name != self.root else self.root


def screens() -> list[Display]:
    """The displays Qt reports now, the primary one marked."""
    from PySide6.QtGui import QGuiApplication

    if QGuiApplication.instance() is None:
        return []
    primary = QGuiApplication.primaryScreen()
    out: list[Display] = []
    for i, s in enumerate(QGuiApplication.screens()):
        ratio = s.devicePixelRatio() or 1.0
        g = s.geometry()
        size = s.physicalSize()
        out.append(Display(
            id=s.name() or f"screen{i}", name=s.name() or fmt("Display {n}", n=i + 1), manufacturer=s.manufacturer(),
            model=s.model(), serial=s.serialNumber(), width=round(g.width() * ratio), height=round(g.height() * ratio),
            refresh=s.refreshRate(), physical_mm=(size.width(), size.height()), dpi=s.physicalDotsPerInch(), ratio=ratio,
            x=g.x(), y=g.y(), primary=s is primary,
        ))
    return out


def pseudo(root: str, fs: str) -> bool:
    if fs in PSEUDO_FS or fs.startswith("fuse.") and fs != "fuse.sshfs":
        return True
    return any(root == p or root.startswith(p + "/") for p in PSEUDO_ROOTS)


def volumes() -> list[Volume]:
    """The mounted file systems that can hold files, without the pseudo ones (``proc``, ``tmpfs``…)."""
    from PySide6.QtCore import QStorageInfo

    out: list[Volume] = []
    for v in QStorageInfo.mountedVolumes():
        if not v.isValid() or not v.isReady():
            continue
        root = v.rootPath()
        fs = bytes(v.fileSystemType().data()).decode(errors="replace")
        if pseudo(root, fs):
            continue
        out.append(Volume(root=root, name=v.name() or v.displayName(), device=bytes(v.device().data()).decode(errors="replace"),
                          fs=fs, total=max(0, v.bytesTotal()), free=max(0, v.bytesAvailable()), read_only=v.isReadOnly()))
    return out


def size(n: int) -> str:
    return f"{n / GB:.1f} GB"


def threshold(v: Volume, low_gb: float = 0) -> int:
    """Bytes under which ``v`` counts as low on space: ``low_gb`` when set, else 10 GB or 5 %."""
    if low_gb > 0:
        return int(low_gb * GB)
    return max(LOW_GB * GB, v.total * LOW_PERCENT // 100)


def is_low(v: Volume, low_gb: float = 0) -> bool:
    return not v.read_only and v.free < threshold(v, low_gb)


def volume_of(path: str, vols: list[Volume]) -> Volume | None:
    """The volume ``path`` lies on: the longest mount point that contains it."""
    if not path:
        return None
    p = PurePosixPath(os.path.normpath(os.path.expanduser(path)))
    best: Volume | None = None
    for v in vols:
        r = PurePosixPath(v.root)
        if (p == r or r in p.parents) and (best is None or len(v.root) > len(best.root)):
            best = v
    return best


def _link(parent: QWidget, name: str, text: str, go: Callable[[], None]) -> QPushButton:
    b = QPushButton(text, parent)
    b.setObjectName(name)
    b.setAutoDefault(False)
    b.setFlat(True)
    b.setStyleSheet(f"QPushButton {{ color: {theme.current().accent}; text-align: left; border: none; }}")
    b.clicked.connect(lambda _c=False: go())
    return b


class DevicePages(QObject):
    """The two pages' data. ``changed(page)`` runs when a list or a CFA4 location arrived;
    ``values()`` is the dialog's draft (the Colour switch, the Media Cache Database location)."""

    def __init__(self, parent: QObject | None, engine: Any, changed: Callable[[str], None],
                 screens_fn: Callable[[], list[Display]] = screens, volumes_fn: Callable[[], list[Volume]] = volumes,
                 values: Callable[[], dict[str, Any]] = dict) -> None:
        super().__init__(parent)
        self.engine = engine
        self.changed = changed
        self.screens_fn = screens_fn
        self.volumes_fn = volumes_fn
        self.values = values
        self.displays: list[Display] | None = None
        self.volumes: list[Volume] | None = None
        self.places: dict[str, str] = {}
        self.log: dict[str, list[str]] = {DISPLAYS_PAGE: [], STORAGE_PAGE: []}
        self.selected: dict[str, str] = {}
        self.open_page: Callable[[str], None] | None = None
        # set by the dialog: write a draft value (OK applies it with the rest)
        self.set_value: Callable[[str, Any], None] | None = None
        # set by the dialog: the prefs.schema field of a key, drawn as the dialog draws fields (HW-009)
        self.field: Callable[[QWidget, str], QWidget | None] | None = None
        self._watching = False

    # ----- reading -----
    def load(self, page: str, refresh: bool = False) -> None:
        if page == DISPLAYS_PAGE and (self.displays is None or refresh):
            self._read_displays()
            self._watch()
        elif page == STORAGE_PAGE and (self.volumes is None or refresh):
            try:
                self.volumes = self.volumes_fn()
            except Exception as e:  # noqa: BLE001 - a broken mount table must not take the dialog down
                self.volumes = []
                self._note(STORAGE_PAGE, fmt("Reading the mounted file systems failed: {error}", error=str(e)))
            else:
                self._note(STORAGE_PAGE, fmt("{count} file system(s) found", count=len(self.volumes)))
            self._ask_places()
            self.changed(STORAGE_PAGE)

    def _read_displays(self) -> None:
        try:
            self.displays = self.screens_fn()
        except Exception as e:  # noqa: BLE001 - see above
            self.displays = []
            self._note(DISPLAYS_PAGE, fmt("Reading the displays failed: {error}", error=str(e)))
        else:
            self._note(DISPLAYS_PAGE, fmt("{count} display(s) found", count=len(self.displays)))
        self.changed(DISPLAYS_PAGE)

    def _watch(self) -> None:
        from PySide6.QtGui import QGuiApplication

        app = QGuiApplication.instance()
        if self._watching or not isinstance(app, QGuiApplication):
            return
        self._watching = True
        # connected to this object's methods: they go away with the dialog
        app.screenAdded.connect(self._screens_changed)
        app.screenRemoved.connect(self._screens_changed)

    def _screens_changed(self, *_a: Any) -> None:
        self._read_displays()

    def _note(self, page: str, text: str) -> None:
        stamp = datetime.datetime.now().strftime("%H:%M:%S")
        lines = self.log.setdefault(page, [])
        lines.append(f"{stamp}  {text}")
        del lines[:-LOG_LINES]

    def _ask_places(self) -> None:
        execute = getattr(self.engine, "execute", None)
        if execute is None:
            return

        def got(key: str, field: str, parent: bool = False) -> Callable[..., None]:
            def done(r: Any, _b: Any = None) -> None:
                v = r.get(field) if isinstance(r, dict) else None
                if isinstance(v, str) and v:
                    self.places[key] = str(PurePosixPath(v).parent) if parent else v
                    self.changed(STORAGE_PAGE)
            return done

        execute("mediaCache.info", {}, on_reply=got("mediaCache", "location"), on_error=lambda _m: None)
        execute("file.autoSaveStatus", {}, on_reply=got("autoSave", "autoSaveDir"), on_error=lambda _m: None)
        execute("project.inspect", {}, on_reply=got("project", "path", parent=True), on_error=lambda _m: None)

    # ----- what the pages show -----
    def value(self, key: str) -> Any:
        cur: Any = self.values() or {}
        for part in key.split("."):
            cur = cur.get(part) if isinstance(cur, dict) else None
        return cur

    def low_gb(self) -> float:
        """The user's threshold in GB (``storage.lowSpaceGb``, CFA4-SETTINGS-HW-004 R4); 0 for the default."""
        v = self.value("storage.lowSpaceGb")
        return float(v) if isinstance(v, (int, float)) and not isinstance(v, bool) and v > 0 else 0.0

    def locations(self) -> list[tuple[str, str]]:
        """``[(place id, path)]`` of the CFA4 locations known so far."""
        cache = self.places.get("mediaCache") or str(self.value("mediaCache.location") or "")
        out = [("mediaCache", cache), ("cacheDatabase", str(self.value("mediaCache.databaseLocation") or "") or cache),
               ("autoSave", self.places.get("autoSave", "")), ("project", self.places.get("project", ""))]
        return [(k, p) for k, p in out if p]

    def places_on(self, v: Volume) -> list[tuple[str, str]]:
        vols = self.volumes or []
        return [(k, p) for k, p in self.locations() if volume_of(p, vols) == v]

    def cache_volume(self) -> Volume | None:
        cache = next((p for k, p in self.locations() if k == "mediaCache"), "")
        return volume_of(cache, self.volumes or [])

    # ----- the pages -----
    def _refresh(self, parent: QWidget, name: str, page: str) -> QPushButton:
        b = QPushButton(tr("Detect Again"), parent)
        b.setObjectName(name)
        b.setAutoDefault(False)
        b.clicked.connect(lambda _c=False: self.load(page, refresh=True))
        return b

    def _go(self, page: str) -> None:
        if self.open_page is not None:
            self.open_page(page)

    def displays_page(self, parent: QWidget, label: Callable[..., QLabel]) -> QWidget:
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(scale.px(8))
        col.addWidget(label(box, tr("Read-only: the displays the system reports. CFA4 changes no display setting here."), dim=True))
        col.addWidget(self._refresh(box, "settings.displays.refresh", DISPLAYS_PAGE), 0, Qt.AlignmentFlag.AlignLeft)
        shown = self.displays or []
        col.addWidget(label(box, tr(DISPLAYS_TITLE), bold=True))
        entries = [DeviceEntry(d.id, d.title, tr("Primary") if d.primary else "") for d in shown]
        col.addWidget(DevicePage(box, "settings.displays.page", entries, lambda k, e, p: self._display_tab(k, e, p, label),
                                 self.display_tabs(), self.selected.get(DISPLAYS_PAGE, ""),
                                 lambda i: self.selected.__setitem__(DISPLAYS_PAGE, i), tr("The system reports no display.")))
        return box

    def display_tabs(self) -> tuple[tuple[str, str], ...]:
        return (DETAILS, CAPABILITIES, SETTINGS, DIAGNOSTICS)

    def _display_tab(self, key: str, e: DeviceEntry, parent: QWidget, label: Callable[..., QLabel]) -> QWidget:
        d = next((x for x in self.displays or [] if x.id == e.id), None)
        if d is None:
            return label(parent, tr("The display is gone."))
        if key == "details":
            w, h = d.physical_mm
            return rows_widget(parent, [
                (tr("Name"), d.name), (tr("Manufacturer"), d.manufacturer), (tr("Model"), d.model), (tr("Serial number"), d.serial),
                (tr("Resolution"), f"{d.width} × {d.height}"), (tr("Refresh rate"), f"{d.refresh:.2f} Hz" if d.refresh > 0 else ""),
                (tr("Physical size"), f"{w:.0f} × {h:.0f} mm" if w > 0 and h > 0 else ""), (tr("Pixel density"), f"{d.dpi:.0f} dpi" if d.dpi > 0 else ""),
                (tr("Scaling"), f"{d.ratio:g}×"), (tr("Position"), f"{d.x}, {d.y}"),
            ], "settings.displays.details")
        if key == "capabilities":
            color = bool(self.value("color.displayColorManagement"))
            return rows_widget(parent, [
                (tr("Full-screen playback"), tr("Suitable") if d.fullscreen_ok else fmt("Smaller than {w} × {h}", w=FULLSCREEN_MIN[0], h=FULLSCREEN_MIN[1])),
                (tr("Monitor pixels"), fmt("1 monitor pixel = {n} display pixel(s)", n=f"{d.ratio:g}")),
                (tr("Color management"), tr("On") if color else tr("Off")),
                (tr("HDR"), tr("Not known")),
            ], "settings.displays.capabilities")
        if key == "settings":
            return self.display_settings(parent, d, label)
        return label(parent, "\n".join(self.log.get(DISPLAYS_PAGE, [])) or tr("Nothing to report."), "settings.displays.log")

    def display_settings(self, parent: QWidget, d: Display, label: Callable[..., QLabel]) -> QWidget:
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        form = QFormLayout()
        combo = QComboBox(box)
        combo.setObjectName("settings.displays.fullscreenPlayback")
        combo.addItem(tr("Auto"), "auto")
        for x in self.displays or []:
            combo.addItem(x.title, x.id)
        current = str(self.value("displays.fullscreenPlayback") or "auto")
        i = combo.findData(current)
        if i < 0:
            # remembered, but not connected now: it counts as Auto until it is back
            combo.addItem(fmt("{name} (not connected)", name=current), current)
            i = combo.count() - 1
        combo.setCurrentIndex(i)
        combo.currentIndexChanged.connect(lambda n: self._set("displays.fullscreenPlayback", str(combo.itemData(n) or "auto")))
        form.addRow(tr("Full-screen playback display:"), combo)
        col.addLayout(form)
        col.addWidget(label(box, tr("Auto: the display the window is on. A display that is not connected counts as Auto."), dim=True))
        col.addWidget(label(box, tr("CFA4's own display settings are on the Color page."), dim=True))
        col.addWidget(_link(box, "settings.displays.colorLink", tr("Color…"), lambda: self._go("color")), 0, Qt.AlignmentFlag.AlignLeft)
        return box

    def _set(self, key: str, value: Any) -> None:
        if self.set_value is not None:
            self.set_value(key, value)

    def storage_page(self, parent: QWidget, label: Callable[..., QLabel]) -> QWidget:
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(scale.px(8))
        col.addWidget(label(box, tr("Read-only: the mounted file systems and where CFA4 keeps its files. CFA4 changes nothing on the disks here."), dim=True))
        col.addWidget(self._refresh(box, "settings.storage.refresh", STORAGE_PAGE), 0, Qt.AlignmentFlag.AlignLeft)
        col.addWidget(label(box, tr(STORAGE_TITLE), bold=True))
        low_gb = self.low_gb()
        entries = []
        for v in self.volumes or []:
            state = [fmt("{size} free", size=size(v.free))]
            if self.places_on(v):
                state.append("CFA4")
            if v.read_only:
                state.append(tr("read-only"))
            low = is_low(v, low_gb)
            entries.append(DeviceEntry(v.root, v.title, ("⚠ " if low else "") + " · ".join(state), low))
        col.addWidget(DevicePage(box, "settings.storage.page", entries, lambda k, e, p: self._storage_tab(k, e, p, label),
                                 (DETAILS, CAPABILITIES, SETTINGS, DIAGNOSTICS), self.selected.get(STORAGE_PAGE, ""),
                                 lambda i: self.selected.__setitem__(STORAGE_PAGE, i), tr("No file system found.")))
        return box

    def _storage_tab(self, key: str, e: DeviceEntry, parent: QWidget, label: Callable[..., QLabel]) -> QWidget:
        v = next((x for x in self.volumes or [] if x.root == e.id), None)
        if v is None:
            return label(parent, tr("The file system is gone."))
        if key == "details":
            return rows_widget(parent, [
                (tr("Mount point"), v.root), (tr("Device"), v.device), (tr("File system"), v.fs), (tr("Size"), size(v.total)),
                (tr("Free"), size(v.free)), (tr("Read-only"), tr("Yes") if v.read_only else tr("No")),
            ], "settings.storage.details")
        if key == "capabilities":
            box = QWidget(parent)
            col = QVBoxLayout(box)
            col.setContentsMargins(0, 0, 0, 0)
            places = self.places_on(v)
            text = "\n".join(f"{tr(PLACE_TITLES.get(k, k))}: {p}" for k, p in places) or tr("CFA4 keeps none of its files here.")
            col.addWidget(label(box, text, "settings.storage.places"))
            low_gb = self.low_gb()
            if is_low(v, low_gb):
                w = label(box, "⚠ " + fmt("Low on space: {free} free on {root}.", free=size(v.free), root=v.root), "settings.storage.warning")
                w.setStyleSheet(f"color: {theme.current().accent};")
                col.addWidget(w)
            if v.read_only and places:
                w = label(box, "⚠ " + tr("This file system is read-only: CFA4 cannot write its files here."), "settings.storage.warning")
                w.setStyleSheet(f"color: {theme.current().accent};")
                col.addWidget(w)
            col.addWidget(label(box, fmt("CFA4 warns below {size} free.", size=size(threshold(v, low_gb))), "settings.storage.threshold", dim=True))
            return box
        if key == "settings":
            return self.storage_settings(parent, label)
        return label(parent, "\n".join(self.log.get(STORAGE_PAGE, [])) or tr("Nothing to report."), "settings.storage.log")

    def storage_settings(self, parent: QWidget, label: Callable[..., QLabel]) -> QWidget:
        box = QWidget(parent)
        col = QVBoxLayout(box)
        col.setContentsMargins(0, 0, 0, 0)
        row = self.field(box, "storage.lowSpaceGb") if self.field is not None else None
        if row is not None:
            # the schema's field (CFA4-SETTINGS-HW-009); 0 reads as Auto
            col.addWidget(row)
            schema_spin = row.findChild(QSpinBox, "settings.storage.lowSpaceGb")
            if schema_spin is not None:
                schema_spin.setSpecialValueText(tr("Auto"))
        else:
            form = QFormLayout()
            spin = CalcSpinBox(box)
            spin.setObjectName("settings.storage.lowSpaceGb")
            spin.setRange(0, LOW_SPACE_GB_MAX)
            spin.setSuffix(" GB")
            spin.setSpecialValueText(tr("Auto"))
            spin.setValue(int(self.low_gb()))
            spin.valueChanged.connect(lambda v: self._set("storage.lowSpaceGb", int(v)))
            form.addRow(tr("Warn when free space is below:"), spin)
            col.addLayout(form)
        col.addWidget(label(box, fmt("Auto: {gb} GB or {percent} % of the disk, whichever is more.", gb=LOW_GB, percent=LOW_PERCENT), dim=True))
        col.addWidget(label(box, tr("Where the media cache lives and how large it may grow is set on the Media Cache page."), dim=True))
        col.addWidget(_link(box, "settings.storage.cacheLink", tr("Media Cache…"), lambda: self._go("mediaCache")), 0, Qt.AlignmentFlag.AlignLeft)
        return box


# ----- the Overview's rows (CFA4-SETTINGS-HW-004 R3) -----
def _displays_row(d: Any) -> Row | None:
    pages: DevicePages | None = getattr(d, "local", None)
    if pages is None:
        return None
    if pages.displays is None:
        return Row(DISPLAYS_PAGE, tr(DISPLAYS_TITLE), tr("Detecting…"))
    if not pages.displays:
        return Row(DISPLAYS_PAGE, tr(DISPLAYS_TITLE), tr("The system reports no display."))
    primary = next((x for x in pages.displays if x.primary), pages.displays[0])
    return Row(DISPLAYS_PAGE, tr(DISPLAYS_TITLE), fmt("{count} display(s), primary: {name}", count=len(pages.displays), name=primary.title))


def _storage_row(d: Any) -> Row | None:
    pages: DevicePages | None = getattr(d, "local", None)
    if pages is None:
        return None
    if pages.volumes is None:
        return Row(STORAGE_PAGE, tr(STORAGE_TITLE), tr("Detecting…"))
    v = pages.cache_volume()
    if v is None:
        return Row(STORAGE_PAGE, tr(STORAGE_TITLE), fmt("{count} file system(s)", count=len(pages.volumes)))
    warnings: list[str] = []
    if is_low(v, pages.low_gb()):
        warnings.append(fmt("Low on space: {free} free on {root}.", free=size(v.free), root=v.root))
    if v.read_only:
        warnings.append(tr("The media cache disk is read-only."))
    return Row(STORAGE_PAGE, tr(STORAGE_TITLE), fmt("{free} free on the media cache disk", free=size(v.free)), tuple(warnings))


if not any(b in (_displays_row, _storage_row) for _a, b in EXTRA_ROWS):
    EXTRA_ROWS.append(("accelerators", _displays_row))
    EXTRA_ROWS.append((DISPLAYS_PAGE, _storage_row))
