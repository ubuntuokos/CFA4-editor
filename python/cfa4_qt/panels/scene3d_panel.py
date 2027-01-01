"""Tools ▸ 3D Tools ▸ 3D Assets… (CFA4-OPENUSD-3D-001, U1-A6): the minimal asset panel.

A non-modal window over the engine's ``scene3d.*`` commands: it lists the project's 3D assets
(glTF, GLB, OBJ, STL, and USD through the separate USD worker when it is installed), switches the route per asset (A: external EXR exchange, the default; B:
native), shows what the import did not carry over (the unsupported report) and each dependency's
state, and relinks a missing or changed file. It holds no 3D logic and stores nothing itself:
every change is an engine command, so it is undoable like any edit. 3D is per project: the window
lists only what the open project references, there is no global 3D switch.

Every widget has an automation id (``scene3d.*``) and the state reads and sets as JSON
(``ui_state`` / ``set_ui_state``).
"""

from __future__ import annotations

import os
import tempfile
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtGui import QPixmap
from PySide6.QtWidgets import (
    QAbstractItemView,
    QComboBox,
    QCheckBox,
    QDialog,
    QDoubleSpinBox,
    QFileDialog,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, fmt, tr
from .scene3d_validate import Scene3dValidateDialog
from .scene3d_view import Scene3dViewDialog

ID_ROLE = int(Qt.ItemDataRole.UserRole)
TICKS_PER_SECOND = 254_016_000_000
MAX_CLIP_SECONDS = 86_400.0
ROUTES = (("A", N_("A: external EXR exchange")), ("B", N_("B: native import")))
FILTER = "3D assets (*.gltf *.glb *.obj *.stl *.usd *.usda *.usdc *.usdz);;All files (*)"
EXPORT_FORMATS = (
    ("glb", "glTF binary (.glb)"),
    ("gltf", "glTF with .bin (.gltf)"),
    ("obj", "Wavefront OBJ (.obj)"),
    ("stl", "STL, binary (.stl)"),
)
STATUS_TEXT = {
    "ok": N_("Up to date"),
    "changed": N_("Changed since import"),
    "missing": N_("File not found"),
    "missing-dependency": N_("A dependency is missing"),
    "refused": N_("Path not allowed"),
    "unreadable": N_("Cannot be read"),
}


def as_int(value: Any) -> int | None:
    """An integer, or None for anything else (a bool is not one)."""
    return value if isinstance(value, int) and not isinstance(value, bool) else None


class Scene3dPanel(QDialog):
    def __init__(self, win: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.win = win
        self.engine = win.engine
        self.setObjectName("dialog.scene3d")
        self.setWindowTitle(tr("3D Assets…").rstrip("…"))
        self.setModal(False)
        self.resize(560, 520)
        self._assets: list[dict[str, Any]] = []
        self._status: dict[int, str] = {}
        self._clips: list[dict[str, Any]] = []
        self.export_dialog: Scene3dExportDialog | None = None
        self.validate_dialog: Scene3dValidateDialog | None = None
        self.view_dialog: Scene3dViewDialog | None = None

        root = QVBoxLayout(self)
        self.hint = QLabel(tr("This project has no 3D assets. Import a glTF, GLB, OBJ or STL file."))
        self.hint.setObjectName("scene3d.hint")
        self.hint.setWordWrap(True)
        root.addWidget(self.hint)
        self.assets = QListWidget()
        self.assets.setObjectName("scene3d.assets")
        self.assets.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
        self.assets.currentRowChanged.connect(self._row_changed)
        root.addWidget(self.assets, 1)

        route_row = QHBoxLayout()
        route_row.addWidget(QLabel(tr("Route:")))
        self.route = QComboBox()
        self.route.setObjectName("scene3d.route")
        for key, label in ROUTES:
            self.route.addItem(tr(label), key)
        self.route.activated.connect(self._route_chosen)
        route_row.addWidget(self.route, 1)
        root.addLayout(route_row)

        root.addWidget(QLabel(tr("Not carried over from the file:")))
        self.unsupported = QListWidget()
        self.unsupported.setObjectName("scene3d.unsupported")
        root.addWidget(self.unsupported, 1)
        root.addWidget(QLabel(tr("Files the asset needs:")))
        self.dependencies = QListWidget()
        self.dependencies.setObjectName("scene3d.dependencies")
        root.addWidget(self.dependencies, 1)

        # 3D clips (CFA4-UNREAL-CAPABILITY-ADAPTATION-001, D-6): camera and animation pick per clip
        root.addWidget(QLabel(tr("3D clips of this asset:")))
        self.clips = QListWidget()
        self.clips.setObjectName("scene3d.clips")
        self.clips.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
        self.clips.currentRowChanged.connect(self._clip_row_changed)
        root.addWidget(self.clips, 1)
        pick_row = QHBoxLayout()
        self.clip_camera = QComboBox()
        self.clip_camera.setObjectName("scene3d.clipCamera")
        self.clip_animation = QComboBox()
        self.clip_animation.setObjectName("scene3d.clipAnimation")
        self.clip_duration = QDoubleSpinBox()
        self.clip_duration.setObjectName("scene3d.clipDuration")
        self.clip_duration.setDecimals(3)
        self.clip_duration.setRange(0.001, MAX_CLIP_SECONDS)
        self.clip_duration.setValue(5.0)
        self.clip_duration.setSuffix(" s")
        self.clip_loop = QCheckBox(tr("Loop"))
        self.clip_loop.setObjectName("scene3d.clipLoop")
        for w in (self.clip_camera, self.clip_animation, self.clip_duration, self.clip_loop):
            pick_row.addWidget(w)
        root.addLayout(pick_row)
        clip_buttons = QHBoxLayout()
        self.clip_add_button = QPushButton(tr("Add"))
        self.clip_add_button.setObjectName("scene3d.clipAdd")
        self.clip_add_button.clicked.connect(lambda _c=False: self.run_clip_add())
        self.clip_apply_button = QPushButton(tr("Apply"))
        self.clip_apply_button.setObjectName("scene3d.clipApply")
        self.clip_apply_button.clicked.connect(lambda _c=False: self.run_clip_apply())
        self.clip_preview_button = QPushButton(tr("Preview"))
        self.clip_preview_button.setObjectName("scene3d.clipPreview")
        self.clip_preview_button.clicked.connect(lambda _c=False: self.run_clip_preview(0))
        self.clip_render_button = QPushButton(tr("Render Preview"))
        self.clip_render_button.setObjectName("scene3d.clipRender")
        self.clip_render_button.clicked.connect(lambda _c=False: self.run_clip_render(0))
        self.clip_render_button = QPushButton(tr("Render Preview"))
        self.clip_render_button.setObjectName("scene3d.clipRender")
        self.clip_render_button.clicked.connect(lambda _c=False: self.run_clip_render(0))
        self.clip_place_button = QPushButton(tr("Place on timeline"))
        self.clip_place_button.setObjectName("scene3d.clipPlace")
        self.clip_place_button.clicked.connect(lambda _c=False: self.run_clip_place())
        self.clip_remove_button = QPushButton(tr("Remove"))
        self.clip_remove_button.setObjectName("scene3d.clipRemove")
        self.clip_remove_button.clicked.connect(lambda _c=False: self.run_clip_remove())
        for b in (
            self.clip_add_button,
            self.clip_apply_button,
            self.clip_preview_button,
            self.clip_render_button,
            self.clip_place_button,
            self.clip_remove_button,
        ):
            clip_buttons.addWidget(b)
        root.addLayout(clip_buttons)
        # The 3D preview engine: the built-in software one is the only choice. The picture is a preview.
        engine_row = QHBoxLayout()
        engine_row.addWidget(QLabel(tr("3D preview engine:")))
        self.preview_engine = QComboBox()
        self.preview_engine.setObjectName("scene3d.previewEngine")
        self.preview_engine.addItem(tr("Built-in (software)"), "builtin")
        self.preview_engine.setEnabled(False)
        engine_row.addWidget(self.preview_engine, 1)
        root.addLayout(engine_row)
        self.picture = QLabel(tr("Preview, not a final render: flat shading, no textures or shadows."))
        self.picture.setObjectName("scene3d.picture")
        self.picture.setWordWrap(True)
        self.picture.setAlignment(Qt.AlignmentFlag.AlignCenter)
        root.addWidget(self.picture)

        self.status = QLabel("")
        self.status.setObjectName("scene3d.status")
        self.status.setWordWrap(True)
        root.addWidget(self.status)

        buttons = QHBoxLayout()
        self.import_button = QPushButton(tr("Import…"))
        self.import_button.setObjectName("scene3d.import")
        self.import_button.clicked.connect(lambda _c=False: self.choose_import())
        self.check_button = QPushButton(tr("Check Files"))
        self.check_button.setObjectName("scene3d.check")
        self.check_button.clicked.connect(lambda _c=False: self.run_check())
        self.validate_button = QPushButton(tr("Validate…"))
        self.validate_button.setObjectName("scene3d.validate")
        self.validate_button.clicked.connect(lambda _c=False: self.open_validate())
        self.view_button = QPushButton(tr("3D View…"))
        self.view_button.setObjectName("scene3d.viewButton")
        self.view_button.clicked.connect(lambda _c=False: self.open_view())
        self.relink_button = QPushButton(tr("Relink…"))
        self.relink_button.setObjectName("scene3d.relink")
        self.relink_button.clicked.connect(lambda _c=False: self.choose_relink())
        self.export_button = QPushButton(tr("Export…"))
        self.export_button.setObjectName("scene3d.export")
        self.export_button.clicked.connect(lambda _c=False: self.open_export())
        self.remove_button = QPushButton(tr("Remove"))
        self.remove_button.setObjectName("scene3d.remove")
        self.remove_button.clicked.connect(lambda _c=False: self.run_remove())
        close = QPushButton(tr("Close"))
        close.setObjectName("scene3d.close")
        close.clicked.connect(self.close)
        for b in (self.import_button, self.check_button, self.validate_button, self.view_button, self.relink_button, self.export_button, self.remove_button):
            buttons.addWidget(b)
        buttons.addStretch(1)
        buttons.addWidget(close)
        root.addLayout(buttons)
        self._sync_buttons()
        self.refresh()

    # ----- engine -----
    def refresh(self) -> None:
        def got(result: Any, _blob: bytes | None) -> None:
            raw = result.get("assets") if isinstance(result, dict) else None
            self._fill([a for a in raw if isinstance(a, dict)] if isinstance(raw, list) else [])

        def got_clips(result: Any, _blob: bytes | None) -> None:
            raw = result.get("clips") if isinstance(result, dict) else None
            self._clips = [c for c in raw if isinstance(c, dict)] if isinstance(raw, list) else []
            self._fill_clips()

        self.engine.execute("scene3d.list", {}, on_reply=got, on_error=self._failed)
        self.engine.execute("scene3d.clipList", {}, on_reply=got_clips, on_error=self._failed)

    def _failed(self, message: str) -> None:
        self.status.setText(message)

    def current_id(self) -> int | None:
        item = self.assets.currentItem()
        return as_int(item.data(ID_ROLE)) if item is not None else None

    def current_asset(self) -> dict[str, Any] | None:
        cid = self.current_id()
        return next((a for a in self._assets if a.get("id") == cid), None)

    def _command(self, name: str, params: dict[str, Any], done: str = "") -> None:
        def ok(_result: Any, _blob: bytes | None) -> None:
            if done:
                self.status.setText(done)
            self.refresh()

        self.engine.execute(name, params, on_reply=ok, on_error=self._failed)

    # ----- list -----
    def _fill(self, assets: list[dict[str, Any]]) -> None:
        keep = self.current_id()
        self._assets = assets
        self.assets.blockSignals(True)
        self.assets.clear()
        for a in assets:
            aid = as_int(a.get("id"))
            if aid is None:
                continue
            raw_summary = a.get("summary")
            summary: dict[str, Any] = raw_summary if isinstance(raw_summary, dict) else {}
            text = fmt(
                "{name} ({format}): {triangles} triangles, route {route}",
                name=str(a.get("name", "")),
                format=str(a.get("format", "")).upper(),
                triangles=summary.get("triangles", 0),
                route=str(a.get("route", "A")),
            )
            state = self._status.get(aid)
            if state and state != "ok":
                text += " – " + tr(STATUS_TEXT.get(state, state))
            item = QListWidgetItem(text)
            item.setData(ID_ROLE, aid)
            self.assets.addItem(item)
            if aid == keep:
                self.assets.setCurrentItem(item)
        if self.assets.currentItem() is None and self.assets.count():
            self.assets.setCurrentRow(0)
        self.assets.blockSignals(False)
        self.hint.setVisible(self.assets.count() == 0)
        self._row_changed()

    def _row_changed(self, _row: int = 0) -> None:
        a = self.current_asset()
        self.unsupported.clear()
        self.dependencies.clear()
        if a is not None:
            i = self.route.findData(a.get("route", "A"))
            self.route.setCurrentIndex(max(i, 0))
            for u in a.get("unsupported") or []:
                if isinstance(u, dict):
                    self.unsupported.addItem(str(u.get("detail") or u.get("code") or ""))
            for d in a.get("dependencies") or []:
                if isinstance(d, dict):
                    flag = " – " + tr("File not found") if d.get("missing") else ""
                    self.dependencies.addItem(str(d.get("uri", "")) + flag)
        self._fill_picks(a)
        self._fill_clips()
        self._sync_buttons()

    def _sync_buttons(self) -> None:
        has = self.current_asset() is not None
        for b in (self.check_button, self.validate_button, self.relink_button, self.export_button, self.remove_button, self.route):
            b.setEnabled(has)
        for w in (self.clip_add_button, self.clip_camera, self.clip_animation, self.clip_duration, self.clip_loop):
            w.setEnabled(has)
        has_clip = self.current_clip() is not None
        for b in (self.clip_apply_button, self.clip_preview_button, self.clip_render_button, self.clip_place_button, self.clip_remove_button):
            b.setEnabled(has_clip)

    # ----- 3D clips -----
    def current_clip(self) -> dict[str, Any] | None:
        item = self.clips.currentItem()
        cid = as_int(item.data(ID_ROLE)) if item is not None else None
        return next((c for c in self._clips if c.get("id") == cid), None)

    def _fill_picks(self, asset: dict[str, Any] | None) -> None:
        raw_summary = asset.get("summary") if asset else None
        summary: dict[str, Any] = raw_summary if isinstance(raw_summary, dict) else {}
        for box, key, label in (
            (self.clip_camera, "cameras", "Camera"),
            (self.clip_animation, "animations", "Animation"),
        ):
            box.clear()
            box.addItem(tr("None"), None)
            count = as_int(summary.get(key)) or 0
            for n in range(min(count, 1000)):
                box.addItem(f"{tr(label)} {n + 1}", n)

    def _fill_clips(self) -> None:
        asset = self.current_id()
        keep = as_int(self.clips.currentItem().data(ID_ROLE)) if self.clips.currentItem() is not None else None
        self.clips.blockSignals(True)
        self.clips.clear()
        for c in self._clips:
            cid = as_int(c.get("id"))
            if cid is None or c.get("asset") != asset:
                continue
            secs = (as_int(c.get("duration")) or 0) / TICKS_PER_SECOND
            item = QListWidgetItem(f"{c.get('name', '')}: {secs:.3f} s")
            item.setData(ID_ROLE, cid)
            self.clips.addItem(item)
            if cid == keep:
                self.clips.setCurrentItem(item)
        if self.clips.currentItem() is None and self.clips.count():
            self.clips.setCurrentRow(0)
        self.clips.blockSignals(False)
        self._clip_row_changed()

    def _clip_row_changed(self, _row: int = 0) -> None:
        c = self.current_clip()
        if c is not None:
            for box, key in ((self.clip_camera, "camera"), (self.clip_animation, "animation")):
                box.setCurrentIndex(max(box.findData(c.get(key)), 0))
            self.clip_duration.setValue(max((as_int(c.get("duration")) or 0) / TICKS_PER_SECOND, 0.001))
            self.clip_loop.setChecked(bool(c.get("loop")))
        self._sync_buttons()

    def _clip_params(self) -> dict[str, Any]:
        ticks = round(min(self.clip_duration.value(), MAX_CLIP_SECONDS) * TICKS_PER_SECOND)
        return {
            "camera": self.clip_camera.currentData(),
            "animation": self.clip_animation.currentData(),
            "duration": max(ticks, 1),
            "loop": self.clip_loop.isChecked(),
        }

    def run_clip_add(self) -> None:
        cid = self.current_id()
        if cid is not None:
            self._command("scene3d.clipAdd", {"asset": cid, **self._clip_params()}, tr("The 3D clip was changed."))

    def run_clip_apply(self) -> None:
        clip = self.current_clip()
        if clip is not None:
            self._command("scene3d.clipSet", {"id": clip["id"], **self._clip_params()}, tr("The 3D clip was changed."))

    def run_clip_remove(self) -> None:
        clip = self.current_clip()
        if clip is not None:
            self._command("scene3d.clipRemove", {"id": clip["id"]}, tr("The 3D clip was changed."))

    def run_clip_place(self) -> None:
        """Puts the clip on the timeline at the playhead as a real clip; the built-in 3D preview
        draws its picture in the program monitor."""
        clip = self.current_clip()
        if clip is not None:
            self._command("scene3d.clipPlace", {"id": clip["id"]}, tr("The 3D clip was placed on the timeline."))

    def run_clip_preview(self, at: int) -> None:
        """Asks which animation time a picture is drawn for at `at` ticks into the clip. The answer
        is a request; the picture itself is `run_clip_render`."""
        clip = self.current_clip()
        if clip is None:
            return

        def got(result: Any, _blob: bytes | None) -> None:
            r: dict[str, Any] = result if isinstance(result, dict) else {}
            if r.get("inside"):
                self.status.setText(
                    fmt("Render request: animation time {secs} s (route {route}).", secs=f"{r.get('animationSeconds', 0.0):.3f}", route=r.get("route", "A"))
                )
            else:
                self.status.setText(tr("That time is outside the clip."))

        self.engine.execute("scene3d.clipPreview", {"id": clip["id"], "at": at}, on_reply=got, on_error=self._failed)

    def run_clip_render(self, at: int) -> None:
        """Draws the clip at `at` ticks into it with the engine's built-in software 3D preview and
        shows the picture. A preview only: flat shading, no textures or shadows."""
        clip = self.current_clip()
        if clip is None:
            return
        out = os.path.join(tempfile.gettempdir(), f"cfa4-3d-clip-{clip['id']}.png")

        def got(result: Any, _blob: bytes | None) -> None:
            r: dict[str, Any] = result if isinstance(result, dict) else {}
            if not r.get("rendered"):
                self.status.setText(tr("That time is outside the clip."))
                return
            pix = QPixmap(out)
            if not pix.isNull():
                self.picture.setPixmap(pix.scaledToWidth(min(pix.width(), 480), Qt.TransformationMode.SmoothTransformation))
            self.status.setText(fmt("Rendered {w}×{h}, {n} pixels drawn.", w=r.get("width", 0), h=r.get("height", 0), n=r.get("coveredPixels", 0)))

        self.engine.execute("scene3d.clipRender", {"id": clip["id"], "at": at, "out": out}, on_reply=got, on_error=self._failed)

    # ----- actions -----
    def choose_import(self) -> None:
        path, _ = QFileDialog.getOpenFileName(self, tr("Import…").rstrip("…"), "", FILTER)
        if path:
            self.run_import(path)

    def run_import(self, path: str) -> None:
        def done(result: Any, _blob: bytes | None) -> None:
            existing = isinstance(result, dict) and result.get("existing") is True
            self.status.setText(tr("This file is already in the project.") if existing else tr("The 3D asset was imported."))
            self.refresh()

        self.engine.execute("scene3d.import", {"path": path}, on_reply=done, on_error=self._failed)

    def _route_chosen(self, _index: int = 0) -> None:
        cid = self.current_id()
        if cid is not None:
            self._command("scene3d.setRoute", {"id": cid, "route": str(self.route.currentData())})

    def run_check(self) -> None:
        def got(result: Any, _blob: bytes | None) -> None:
            rows = result.get("results") if isinstance(result, dict) else None
            for r in rows if isinstance(rows, list) else []:
                rid = as_int(r.get("id")) if isinstance(r, dict) else None
                if rid is not None:
                    self._status[rid] = str(r.get("status", ""))
            bad = [s for s in self._status.values() if s != "ok"]
            text = tr("All files are as imported.") if not bad else tr("Some files changed or are missing.")
            if isinstance(result, dict) and result.get("danglingNodes"):
                text += " " + tr("Some scene objects refer to a removed asset.")
            self.status.setText(text)
            self._fill(self._assets)

        self.engine.execute("scene3d.check", {}, on_reply=got, on_error=self._failed)

    def choose_relink(self) -> None:
        path, _ = QFileDialog.getOpenFileName(self, tr("Relink…").rstrip("…"), "", FILTER)
        if path:
            self.run_relink(path, accept=False)

    def run_relink(self, path: str, accept: bool) -> None:
        cid = self.current_id()
        if cid is None:
            return
        params: dict[str, Any] = {"id": cid, "path": path}
        if accept:
            params["accept"] = True

        def ok(_result: Any, _blob: bytes | None) -> None:
            self._status.pop(cid, None)
            self.status.setText(tr("The 3D asset was relinked."))
            self.refresh()

        def failed(message: str) -> None:
            # a different file is never taken silently: the engine asks for consent
            self.status.setText(message)

        self.engine.execute("scene3d.relink", params, on_reply=ok, on_error=failed)

    def open_view(self) -> None:
        dlg = self.view_dialog
        if dlg is None:
            dlg = self.view_dialog = Scene3dViewDialog(self.win, self)
        dlg.show()
        dlg.raise_()
        dlg.activateWindow()
        dlg.reload()

    def open_validate(self) -> Scene3dValidateDialog | None:
        cid = self.current_id()
        if cid is None:
            return None
        dlg = Scene3dValidateDialog(self.engine, cid, self)
        dlg.show()
        dlg.run()
        self.validate_dialog = dlg
        return dlg

    def open_export(self) -> Scene3dExportDialog | None:
        cid = self.current_id()
        asset = self.current_asset()
        if cid is None or asset is None:
            return None
        dlg = Scene3dExportDialog(self.engine, cid, str(asset.get("name", "")), self)
        dlg.show()
        self.export_dialog = dlg
        return dlg

    def run_remove(self) -> None:
        cid = self.current_id()
        if cid is not None:
            self._status.pop(cid, None)
            self._command("scene3d.remove", {"id": cid}, tr("The 3D asset was removed."))

    # ----- state -----
    def ui_state(self) -> dict[str, Any]:
        return {
            "assets": [
                {
                    "id": a.get("id"),
                    "name": a.get("name"),
                    "route": a.get("route"),
                    "status": self._status.get(a.get("id", -1)),
                }
                for a in self._assets
            ],
            "current": self.current_id(),
            "clips": [
                {"id": c.get("id"), "name": c.get("name"), "camera": c.get("camera"), "animation": c.get("animation"), "loop": c.get("loop")}
                for c in self._clips
            ],
            "unsupported": [self.unsupported.item(i).text() for i in range(self.unsupported.count())],
            "dependencies": [self.dependencies.item(i).text() for i in range(self.dependencies.count())],
            "status": self.status.text(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        cur = as_int(patch.get("current"))
        if cur is not None:
            for i in range(self.assets.count()):
                if as_int(self.assets.item(i).data(ID_ROLE)) == cur:
                    self.assets.setCurrentRow(i)


class Scene3dExportDialog(QDialog):
    """Export of one asset (U3a-A8): format, folder and name, then **Show report** (what the target
    format cannot hold, nothing is written); **Export** is enabled only for settings whose report
    was shown, and sends ``accept`` to the engine."""

    def __init__(self, engine: Any, asset_id: int, name: str, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.asset_id = asset_id
        self._reported: tuple[str, str, str] | None = None
        self.setObjectName("dialog.scene3dExport")
        self.setWindowTitle(tr("Export…").rstrip("…"))
        self.setModal(False)
        self.resize(480, 420)
        root = QVBoxLayout(self)
        self.format = QComboBox()
        self.format.setObjectName("scene3dExport.format")
        for key, label in EXPORT_FORMATS:
            self.format.addItem(label, key)
        row = QHBoxLayout()
        row.addWidget(QLabel(tr("Format:")))
        row.addWidget(self.format, 1)
        root.addLayout(row)
        self.folder = QLineEdit()
        self.folder.setObjectName("scene3dExport.folder")
        browse = QPushButton(tr("Browse…"))
        browse.setObjectName("scene3dExport.browse")
        browse.clicked.connect(lambda _c=False: self.choose_folder())
        row = QHBoxLayout()
        row.addWidget(self.folder, 1)
        row.addWidget(browse)
        root.addLayout(row)
        self.name = QLineEdit(name)
        self.name.setObjectName("scene3dExport.name")
        row = QHBoxLayout()
        row.addWidget(QLabel(tr("File Name:")))
        row.addWidget(self.name, 1)
        root.addLayout(row)
        self.overwrite = QCheckBox(tr("Overwrite"))
        self.overwrite.setObjectName("scene3dExport.overwrite")
        root.addWidget(self.overwrite)
        self.report_button = QPushButton(tr("Show report"))
        self.report_button.setObjectName("scene3dExport.report")
        self.report_button.clicked.connect(lambda _c=False: self.show_report())
        root.addWidget(self.report_button)
        root.addWidget(QLabel(tr("Not carried into the exported file:")))
        self.loss = QListWidget()
        self.loss.setObjectName("scene3dExport.loss")
        root.addWidget(self.loss, 1)
        self.status = QLabel("")
        self.status.setObjectName("scene3dExport.status")
        self.status.setWordWrap(True)
        root.addWidget(self.status)
        buttons = QHBoxLayout()
        self.export_button = QPushButton(tr("Export"))
        self.export_button.setObjectName("scene3dExport.export")
        self.export_button.setEnabled(False)
        self.export_button.clicked.connect(lambda _c=False: self.run_export())
        close = QPushButton(tr("Close"))
        close.setObjectName("scene3dExport.close")
        close.clicked.connect(self.close)
        buttons.addStretch(1)
        buttons.addWidget(self.export_button)
        buttons.addWidget(close)
        root.addLayout(buttons)
        self.format.currentIndexChanged.connect(self._settings_changed)
        self.folder.textChanged.connect(self._settings_changed)
        self.name.textChanged.connect(self._settings_changed)

    def _settings(self) -> tuple[str, str, str]:
        return (str(self.format.currentData()), self.folder.text().strip(), self.name.text().strip())

    def _settings_changed(self, *_args: Any) -> None:
        self.export_button.setEnabled(self._reported is not None and self._reported == self._settings())

    def choose_folder(self) -> None:
        path = QFileDialog.getExistingDirectory(self, tr("Output folder"))
        if path:
            self.folder.setText(path)

    def _params(self, accept: bool) -> dict[str, Any]:
        fmt_, folder, name = self._settings()
        p: dict[str, Any] = {"id": self.asset_id, "format": fmt_, "dir": folder}
        if name:
            p["name"] = name
        if self.overwrite.isChecked():
            p["overwrite"] = True
        if accept:
            p["accept"] = True
        return p

    def show_report(self) -> None:
        settings = self._settings()

        def got(result: Any, _blob: bytes | None) -> None:
            self.loss.clear()
            rows = result.get("loss") if isinstance(result, dict) else None
            for r in rows if isinstance(rows, list) else []:
                if isinstance(r, dict):
                    self.loss.addItem(str(r.get("detail") or r.get("code") or ""))
            self._reported = settings
            self._settings_changed()
            self.status.setText("")

        self._reported = None
        self._settings_changed()
        self.engine.execute("scene3d.export", self._params(False), on_reply=got, on_error=self._failed)

    def _failed(self, message: str) -> None:
        self.status.setText(message)

    def run_export(self) -> None:
        if self._reported != self._settings():
            return

        def done(result: Any, _blob: bytes | None) -> None:
            files = result.get("files") if isinstance(result, dict) else None
            self.status.setText(
                fmt("Exported {path}", path=", ".join(str(f) for f in files) if isinstance(files, list) else "")
            )

        self.engine.execute("scene3d.export", self._params(True), on_reply=done, on_error=self._failed)

    def ui_state(self) -> dict[str, Any]:
        return {
            "format": self.format.currentData(),
            "folder": self.folder.text(),
            "name": self.name.text(),
            "overwrite": self.overwrite.isChecked(),
            "report": [self.loss.item(i).text() for i in range(self.loss.count())],
            "canExport": self.export_button.isEnabled(),
            "status": self.status.text(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        if "format" in patch:
            i = self.format.findData(patch["format"])
            if i >= 0:
                self.format.setCurrentIndex(i)
        if "folder" in patch:
            self.folder.setText(str(patch["folder"]))
        if "name" in patch:
            self.name.setText(str(patch["name"]))
        if "overwrite" in patch:
            self.overwrite.setChecked(bool(patch["overwrite"]))


def open_scene3d(win: Any) -> Scene3dPanel:
    """Shows the panel (one per window) with a fresh list."""
    dlg = getattr(win, "scene3d_panel", None)
    if dlg is None:
        dlg = Scene3dPanel(win, win)
        win.scene3d_panel = dlg
    dlg.refresh()
    dlg.show()
    dlg.raise_()
    dlg.activateWindow()
    return dlg
