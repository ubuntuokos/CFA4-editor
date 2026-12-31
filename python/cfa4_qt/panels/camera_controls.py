"""A camera's hardware controls and profiles (CFA4-PRO-CAMERA-SYSTEM-001 P3).

Everything goes through the engine (``devices.camera.*``), which checks every value against the
camera's own control list, reads it back and keeps the profiles; this widget only shows what the
engine answers. Shown on the Settings tab of Settings ▸ Cameras & Card Readers and, for a camera
source, from the Live Studio. No call blocks: the answers come back through the engine client.

Object names: ``camera.controls`` (``.device``, ``.form``, ``.control.<id>``, ``.reset``,
``.profile``, ``.profile.apply|save|remove|restore``, ``.message``).

``CameraRestorer`` asks the engine to apply the profiles marked "restore on reconnect" when the
editor starts and when the system's camera list changes.
"""

from __future__ import annotations

from pathlib import Path
from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QObject, Qt, QTimer
from PySide6.QtGui import QShowEvent
from PySide6.QtWidgets import (
    QCheckBox,
    QComboBox,
    QDialog,
    QFormLayout,
    QHBoxLayout,
    QInputDialog,
    QLabel,
    QLineEdit,
    QMessageBox,
    QPushButton,
    QScrollArea,
    QSlider,
    QVBoxLayout,
    QWidget,
)
from shiboken6 import isValid

from ..design import scale
from ..i18n import fmt, tr
from ..interaction.spin import CalcSpinBox

INT32 = 2**31 - 1
RESTORE_SETTLE_MS = 1500  # a camera shows up as several nodes, one after another


def rows(reply: Any, key: str) -> list[dict[str, Any]]:
    """``reply[key]`` as a list of objects; anything malformed is left out."""
    value = reply.get(key) if isinstance(reply, dict) else None
    return [r for r in value if isinstance(r, dict)] if isinstance(value, list) else []


def number(value: Any, default: int = 0) -> int:
    return value if isinstance(value, int) else default


def snap(value: int, low: int, high: int, step: int) -> int:
    """The nearest value the control takes: ``low`` plus whole steps, within ``high``."""
    step = max(1, step)
    steps = (min(max(value, low), high) - low + step // 2) // step
    return low + min(steps, (high - low) // step) * step


def sandbox_without_cameras(root: str = "/") -> bool:
    """A Flatpak with no video device node: the package grants no camera access."""
    base = Path(root)
    return (base / ".flatpak-info").exists() and not any((base / "dev").glob("video*"))


def failures(reply: Any) -> list[str]:
    """One line per control of a reset or profile reply that was not applied."""
    return [f"{r.get('name', '')}: {r.get('message', r.get('status', ''))}" for r in rows(reply, "results") if r.get("status") != "applied"]


class CameraControlsPanel(QWidget):
    def __init__(self, parent: QWidget | None, engine: Any, preferred: tuple[str, ...] = ()) -> None:
        """``preferred``: the id, node or name of the camera to show first."""
        super().__init__(parent)
        self.setObjectName("camera.controls")
        self.engine = engine
        self.preferred = tuple(p for p in preferred if p)
        self.controls: list[dict[str, Any]] = []
        self.profiles: list[dict[str, Any]] = []
        self._loaded = False
        col = QVBoxLayout(self)
        col.setContentsMargins(0, 0, 0, 0)
        col.setSpacing(scale.px(6))
        self.device = QComboBox(self)
        self.device.setObjectName("camera.controls.device")
        self.device.currentIndexChanged.connect(lambda _n: self.load_controls())
        col.addWidget(self.device)
        self.unstable: set[str] = set()  # cameras known only by their node number
        self.unstable_note = QLabel(tr("This camera has no permanent identifier; its device number can change."), self)
        self.unstable_note.setObjectName("camera.controls.unstable")
        self.unstable_note.setWordWrap(True)
        self.unstable_note.hide()
        col.addWidget(self.unstable_note)

        profiles = QHBoxLayout()
        profiles.addWidget(QLabel(tr("Profile"), self))
        self.profile = QComboBox(self)
        self.profile.setObjectName("camera.controls.profile")
        self.profile.currentIndexChanged.connect(lambda _n: self._show_profile())
        profiles.addWidget(self.profile, 1)
        self.apply_button = self._button("camera.controls.profile.apply", tr("Apply"), self.apply_profile, profiles)
        self.save_button = self._button("camera.controls.profile.save", tr("Save As…"), self.ask_name, profiles)
        self.remove_button = self._button("camera.controls.profile.remove", tr("Remove"), self.ask_remove, profiles)
        col.addLayout(profiles)
        self.restore = QCheckBox(tr("Restore when the camera is reconnected"), self)
        self.restore.setObjectName("camera.controls.profile.restore")
        self.restore.clicked.connect(self.set_restore)
        col.addWidget(self.restore)

        self.form_box = QVBoxLayout()
        col.addLayout(self.form_box)
        self.form: QWidget | None = None
        row = QHBoxLayout()
        self.reset_button = self._button("camera.controls.reset", tr("Reset to Defaults"), self.reset, row)
        row.addStretch(1)
        col.addLayout(row)
        self.message = QLabel("", self)
        self.message.setObjectName("camera.controls.message")
        self.message.setWordWrap(True)
        self.message.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        col.addWidget(self.message)
        self._show_profile()

    def _button(self, name: str, text: str, run: Callable[[], None], row: QHBoxLayout) -> QPushButton:
        b = QPushButton(text, self)
        b.setObjectName(name)
        b.setAutoDefault(False)
        b.clicked.connect(lambda _c=False: run())
        row.addWidget(b)
        return b

    def showEvent(self, event: QShowEvent) -> None:  # noqa: N802
        super().showEvent(event)
        if not self._loaded:
            self.load()

    # ----- engine -----
    def _run(self, command: str, params: dict[str, Any], done: Callable[[Any], None], then_failed: Callable[[], None] | None = None) -> None:
        # the page may be rebuilt while the answer is on its way: an answer for a deleted widget is dropped
        def ok(result: Any, _b: Any = None) -> None:
            if isValid(self):
                done(result)

        def failed(message: Any) -> None:
            if isValid(self):
                self.message.setText(str(message))
                if then_failed is not None:
                    then_failed()

        self.engine.execute(command, params, on_reply=ok, on_error=failed)

    def load(self) -> None:
        self._loaded = True
        self._run("devices.camera.list", {}, self._show_cameras)
        self.load_profiles()

    def camera_id(self) -> str:
        return str(self.device.currentData() or "")

    def _show_cameras(self, reply: Any) -> None:
        cameras = [c for c in rows(reply, "cameras") if isinstance(c.get("id"), str)]
        self.unstable = {c["id"] for c in cameras if c.get("stable") is False}
        self.device.blockSignals(True)
        self.device.clear()
        for c in cameras:
            self.device.addItem(str(c.get("name") or c["id"]), c["id"])
        for p in self.preferred:
            at = next((n for n, c in enumerate(cameras) if p in (c["id"], c.get("node"), c.get("name"))), -1)
            if at >= 0:
                self.device.setCurrentIndex(at)
                break
        self.device.blockSignals(False)
        if sandbox_without_cameras():
            self.message.setText(tr("Camera control is not available in this package."))
        elif not cameras:
            self.message.setText(tr("No camera found."))
        self.load_controls()

    def load_controls(self) -> None:
        device = self.camera_id()
        self.unstable_note.setVisible(device in self.unstable)
        if not device:
            self._show_controls([])
            return

        def got(reply: Any) -> None:
            if device == self.camera_id():  # not an answer for the camera shown before
                self._show_controls(rows(reply, "controls"))

        self._run("devices.camera.controls", {"device": device}, got)

    def set_control(self, control: int, value: Any) -> None:
        def done(_r: Any = None) -> None:
            self.message.setText("")
            self.load_controls()  # a switch can turn other controls on or off

        self._run("devices.camera.control.set", {"device": self.camera_id(), "control": control, "value": value}, done, self.load_controls)

    def reset(self) -> None:
        self._run("devices.camera.control.reset", {"device": self.camera_id()}, self._report, self.load_controls)

    def _report(self, reply: Any) -> None:
        lines = failures(reply)
        self.message.setText("\n".join([tr("Some values were not applied:"), *lines]) if lines else "")
        self.load_controls()

    # ----- profiles -----
    def load_profiles(self, select: str = "") -> None:
        def got(reply: Any) -> None:
            keep = select or self.profile.currentText()
            self.profiles = [p for p in rows(reply, "profiles") if isinstance(p.get("name"), str)]
            self.profile.blockSignals(True)
            self.profile.clear()
            self.profile.addItems([p["name"] for p in self.profiles])
            self.profile.setCurrentIndex(max(self.profile.findText(keep), 0 if self.profiles else -1))
            self.profile.blockSignals(False)
            self._show_profile()

        self._run("devices.camera.profile.list", {}, got)

    def _show_profile(self) -> None:
        chosen = next((p for p in self.profiles if p["name"] == self.profile.currentText()), None)
        self.restore.setChecked(bool(chosen and chosen.get("restoreOnReconnect")))
        for w in (self.apply_button, self.remove_button, self.restore):
            w.setEnabled(chosen is not None)
        self.save_button.setEnabled(bool(self.camera_id()))

    def ask_name(self) -> None:
        name, ok = QInputDialog.getText(self, tr("Profile"), tr("Name:"), text=self.profile.currentText())
        if ok and name.strip():
            self.save_profile(name.strip())

    def save_profile(self, name: str) -> None:
        def done(_r: Any) -> None:
            self.message.setText("")
            self.load_profiles(name)

        self._run("devices.camera.profile.save", {"name": name, "device": self.camera_id()}, done)

    def apply_profile(self) -> None:
        params = {"name": self.profile.currentText()}
        if self.camera_id():
            params["device"] = self.camera_id()
        self._run("devices.camera.profile.apply", params, self._report, self.load_controls)

    def set_restore(self, on: bool) -> None:
        self._run("devices.camera.profile.set", {"name": self.profile.currentText(), "restoreOnReconnect": bool(on)},
                  lambda _r: self.load_profiles(), self.load_profiles)

    def ask_remove(self) -> None:
        name = self.profile.currentText()
        answer = QMessageBox.question(self, tr("Remove"), fmt("Remove the camera profile {name}?", name=name))
        if answer == QMessageBox.StandardButton.Yes:
            self.remove_profile(name)

    def remove_profile(self, name: str) -> None:
        self._run("devices.camera.profile.remove", {"name": name}, lambda _r: self.load_profiles())

    # ----- the controls -----
    def _show_controls(self, controls: list[dict[str, Any]]) -> None:
        self.controls = controls
        if self.form is not None:
            # hidden and unnamed until Qt deletes it: its widgets must not be found by name again
            for w in [self.form, *self.form.findChildren(QWidget)]:
                w.setObjectName("")
            self.form.hide()
            self.form_box.removeWidget(self.form)
            self.form.deleteLater()
        self.form = QWidget(self)
        self.form.setObjectName("camera.controls.form")
        form = QFormLayout(self.form)
        form.setContentsMargins(0, 0, 0, 0)
        for c in controls:
            form.addRow(QLabel(str(c.get("name", "")), self.form), self._editor(self.form, c))
        if not controls and self.camera_id():
            form.addRow(QLabel(tr("This camera has no controls."), self.form))
        self.form_box.addWidget(self.form)
        self.reset_button.setEnabled(bool(controls))
        self.save_button.setEnabled(bool(self.camera_id()))

    def _editor(self, parent: QWidget, c: dict[str, Any]) -> QWidget:
        kind, control = c.get("kind"), number(c.get("id"))
        value = c.get("value")
        low, high, step = number(c.get("min")), number(c.get("max")), max(1, number(c.get("step"), 1))
        w: QWidget
        if kind == "boolean":
            box = QCheckBox(parent)
            box.setChecked(bool(value))
            box.clicked.connect(lambda on: self.set_control(control, int(on)))
            w = box
        elif kind in ("menu", "integerMenu"):
            combo = QComboBox(parent)
            for item in rows(c, "menu"):
                combo.addItem(str(item.get("label", "")), item.get("index"))
            combo.setCurrentIndex(combo.findData(value))
            combo.activated.connect(lambda n, b=combo: self.set_control(control, b.itemData(n)))
            w = combo
        elif kind == "button":
            button = QPushButton(tr("Press"), parent)
            button.setAutoDefault(False)
            button.clicked.connect(lambda _c=False: self.set_control(control, 0))
            w = button
        elif kind == "integer" and -INT32 <= low <= high <= INT32 and step <= INT32:
            w = self._number(parent, control, value, low, high, step)
        elif kind in ("integer", "integer64", "bitmask", "string"):
            edit = QLineEdit("" if value is None else str(value), parent)
            edit.editingFinished.connect(lambda e=edit, k=kind: self._typed(control, e, str(k)))
            w = edit
        else:
            w = QLabel("" if value is None else str(value), parent)
        w.setObjectName(f"camera.controls.control.{control}")
        w.setEnabled(not any(c.get(flag) for flag in ("disabled", "grabbed", "readOnly", "inactive")))
        return w

    def _number(self, parent: QWidget, control: int, value: Any, low: int, high: int, step: int) -> QWidget:
        box = QWidget(parent)
        row = QHBoxLayout(box)
        row.setContentsMargins(0, 0, 0, 0)
        slider = QSlider(Qt.Orientation.Horizontal, box)
        spin = CalcSpinBox(box)
        for w in (slider, spin):
            w.setRange(low, high)
            w.setSingleStep(step)
            w.setValue(number(value, low))
        slider.setTracking(False)  # one write when the handle is let go, not one per pixel
        spin.setKeyboardTracking(False)

        def write(v: int) -> None:
            v = snap(v, low, high, step)
            for w in (slider, spin):
                w.blockSignals(True)
                w.setValue(v)
                w.blockSignals(False)
            if v != value:
                self.set_control(control, v)

        slider.valueChanged.connect(write)
        spin.valueChanged.connect(write)
        row.addWidget(slider, 1)
        row.addWidget(spin)
        return box

    def _typed(self, control: int, edit: QLineEdit, kind: str) -> None:
        if not edit.isModified():
            return
        edit.setModified(False)
        value: Any = edit.text()
        if kind != "string":
            try:
                value = int(edit.text().strip(), 0)
            except ValueError:
                self.load_controls()
                return
        self.set_control(control, value)


def controls_dialog(parent: QWidget | None, engine: Any, device: str) -> QDialog:
    """The controls of one camera in their own window (the Live Studio's camera sources)."""
    d = QDialog(parent)
    d.setObjectName("camera.controls.dialog")
    d.setWindowTitle(tr("Camera controls"))
    d.setAttribute(Qt.WidgetAttribute.WA_DeleteOnClose)
    d.resize(scale.px(520), scale.px(560))
    col = QVBoxLayout(d)
    scroll = QScrollArea(d)
    scroll.setWidgetResizable(True)
    scroll.setWidget(CameraControlsPanel(None, engine, (device,)))
    col.addWidget(scroll)
    return d


class CameraSurfaceFeed(QObject):
    """A fader or knob on a camera control (CFA4-PRO-CAMERA-SYSTEM-001 P4). A control surface
    reports faster than a camera takes values: one write is under way at a time, and meanwhile only
    the newest position (or the sum of the encoder steps) of each control is kept."""

    def __init__(self, parent: QObject | None, engine: Any, report: Callable[[str], None]) -> None:
        super().__init__(parent)
        self.engine = engine
        self.report = report
        self.pending: dict[tuple[str, str], dict[str, Any]] = {}
        self.busy = False

    def push(self, params: dict[str, Any]) -> None:
        key = (str(params.get("device") or ""), str(params.get("control")))
        waiting = self.pending.get(key)
        if waiting is not None and "delta" in params and "delta" in waiting:
            params = {**params, "delta": params["delta"] + waiting["delta"]}
        self.pending[key] = dict(params)
        self._send()

    def apply_profile(self, params: dict[str, Any]) -> None:
        """A button applies a saved profile; what could not be applied is reported."""

        def done(reply: Any, _b: Any = None) -> None:
            lines = failures(reply)
            if lines:
                self.report("; ".join(lines))

        self.engine.execute("devices.camera.profile.apply", dict(params), on_reply=done, on_error=lambda m: self.report(str(m)))

    def _send(self) -> None:
        if self.busy or not self.pending:
            return
        self.busy = True
        params = self.pending.pop(next(iter(self.pending)))

        def done(_r: Any = None, _b: Any = None) -> None:
            self.busy = False
            self._send()

        def failed(message: Any) -> None:
            self.report(str(message))
            done()

        self.engine.execute("devices.camera.control.set", params, on_reply=done, on_error=failed)


class CameraRestorer(QObject):
    """Applies the profiles marked for it when a camera appears."""

    def __init__(self, parent: QObject | None, engine: Any, report: Callable[[str], None], settle_ms: int = RESTORE_SETTLE_MS) -> None:
        super().__init__(parent)
        self.engine = engine
        self.report = report
        self._devices: QObject | None = None
        self._timer = QTimer(self)
        self._timer.setSingleShot(True)
        self._timer.setInterval(max(0, settle_ms))
        self._timer.timeout.connect(self.restore)

    def start(self) -> None:
        try:
            from PySide6.QtMultimedia import QMediaDevices
        except ImportError:  # no multimedia runtime: no notice of new cameras, never a crash
            pass
        else:
            devices = QMediaDevices(self)
            devices.videoInputsChanged.connect(lambda: self._timer.start())
            self._devices = devices
        self._timer.start()

    def restore(self) -> None:
        if not getattr(self.engine, "running", False):
            return

        def done(reply: Any, _b: Any = None) -> None:
            lines = [f"{r.get('profile', '')}: {line}" for r in rows(reply, "restored") if not r.get("complete")
                     for line in failures(r) or [str(r.get("message", ""))]]
            if lines:
                self.report("; ".join(lines))

        self.engine.execute("devices.camera.profile.restore", {}, on_reply=done, on_error=lambda m: self.report(str(m)))
