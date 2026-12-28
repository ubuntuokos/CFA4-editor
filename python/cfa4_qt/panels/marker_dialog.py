"""Marker properties and exact custom colours (upstream #1435): the Edit Marker dialog and the
colour entries the marker, clip and project item menus share. Everything it changes goes through
engine commands (``markers.edit``, ``markers.delete``, ``edit.label``, ``colors.removeCustom``)."""

from __future__ import annotations

from collections.abc import Callable
from typing import Any
from urllib.parse import urlsplit

from PySide6.QtCore import Qt, QUrl
from PySide6.QtGui import QColor, QDesktopServices, QIcon, QPixmap
from PySide6.QtWidgets import (
    QCheckBox,
    QColorDialog,
    QComboBox,
    QDialog,
    QDialogButtonBox,
    QFormLayout,
    QHBoxLayout,
    QLineEdit,
    QMenu,
    QPlainTextEdit,
    QPushButton,
    QSpinBox,
    QWidget,
)

from ..design import content
from ..i18n import N_, tr
from ..timecode import frame_ticks

# cfa4_project::Label::ALL; a marker or clip without an exact colour has one of these presets
PRESETS = (
    "Violet", "Iris", "Caribbean", "Lavender", "Cerulean", "Forest", "Rose", "Mango",
    "Purple", "Blue", "Teal", "Magenta", "Tan", "Green", "Brown", "Yellow",
)  # fmt: skip
# (markers.edit `kind`, the engine's MarkerKind name, menu text)
KINDS = (
    ("comment", "Comment", N_("Comment")),
    ("chapter", "Chapter", N_("Chapter")),
    ("segmentation", "Segmentation", N_("Segmentation (AS-11 programme part)")),
    ("webLink", "WebLink", N_("Web Link")),
    ("flashCue", "FlashCue", N_("Flash Cue Point")),
)
Run = Callable[[str, dict[str, Any]], object]


def color_of(value: object) -> QColor:
    """The colour of a preset name or ``#RRGGBB``, as the clips draw it."""
    text = str(value or "")
    if text.startswith("#") and len(text) == 7 and QColor.isValidColorName(text):
        return QColor(text)
    return QColor(content.LABEL_COLORS.get(text.lower(), content.DEFAULT_MARKER_RGB))


def color_icon(value: object) -> QIcon:
    pm = QPixmap(12, 12)
    pm.fill(color_of(value))
    return QIcon(pm)


def saved_colors(sequence: dict[str, Any] | None) -> list[tuple[str, str]]:
    """The project's saved swatches as (hex, name), from ``sequence.inspect``'s ``customColors``."""
    out = []
    for entry in (sequence or {}).get("customColors") or []:
        if isinstance(entry, dict) and isinstance(entry.get("color"), str):
            out.append((entry["color"], str(entry.get("name") or "")))
    return out


def web_url(text: str) -> str | None:
    """``text`` if it is an absolute HTTP(S) address without credentials; imported projects can hold
    anything, so this is checked again before the desktop is asked to open it."""
    text = text.strip()
    if not text or len(text) > 8192 or any(ord(c) < 32 or ord(c) == 127 or c.isspace() for c in text):
        return None
    try:
        parts = urlsplit(text)
        if parts.scheme.lower() not in ("http", "https") or not parts.hostname or parts.username or parts.password:
            return None
    except ValueError:
        return None
    return text


def pick_color(parent: QWidget, initial: object) -> str | None:
    color = QColorDialog.getColor(color_of(initial), parent, tr("Custom Color"))
    return color.name().upper() if color.isValid() else None


def add_custom_color_actions(
    menu: QMenu,
    prefix: str,
    sequence: dict[str, Any] | None,
    current: object,
    pick: Callable[[str], object],
    run: Run,
) -> None:
    """The saved swatches, Custom Color… and Remove Saved Color, after a menu's presets."""
    menu.addSeparator()
    saved = saved_colors(sequence)
    for value, name in saved:
        a = menu.addAction(color_icon(value), name or value)
        a.setObjectName(f"{prefix}.{value}")
        a.setCheckable(True)
        a.setChecked(current == value)
        a.triggered.connect(lambda _c=False, v=value: pick(v))

    def choose() -> None:
        value = pick_color(menu.parentWidget() or menu, current)
        if value is not None:
            pick(value)

    a = menu.addAction(tr("Custom Color…"))
    a.setObjectName(f"{prefix}.custom")
    a.triggered.connect(lambda _c=False: choose())
    if saved:
        remove = menu.addMenu(tr("Remove Saved Color"))
        remove.setObjectName(f"{prefix}.remove")
        for value, name in saved:
            r = remove.addAction(color_icon(value), name or value)
            r.setObjectName(f"{prefix}.remove.{value}")
            r.triggered.connect(lambda _c=False, v=value: run("colors.removeCustom", {"color": v}))


class MarkerDialog(QDialog):
    """One marker's name, comment, type, colour, author, web link and length. ``changes`` holds
    only what differs from the marker, so an untouched field is not rewritten."""

    DELETE = 2

    def __init__(self, marker: dict[str, Any], sequence: dict[str, Any] | None, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("markers.dialog")
        self.setWindowTitle(tr("Edit Marker"))
        self.marker = marker
        self.frame = max(1, frame_ticks((sequence or {}).get("settings")))
        form = QFormLayout(self)
        self.name = QLineEdit(str(marker.get("name") or ""), self)
        self.name.setObjectName("markers.dialog.name")
        form.addRow(tr("Name"), self.name)
        self.comment = QPlainTextEdit(str(marker.get("comment") or ""), self)
        self.comment.setObjectName("markers.dialog.comment")
        self.comment.setTabChangesFocus(True)
        form.addRow(tr("Comment"), self.comment)
        self.kind = QComboBox(self)
        self.kind.setObjectName("markers.dialog.kind")
        for kind, engine_name, text in KINDS:
            self.kind.addItem(tr(text), kind)
            if marker.get("kind") == engine_name:
                self.kind.setCurrentIndex(self.kind.count() - 1)
        self._kind = self.kind.currentData()
        form.addRow(tr("Marker Type"), self.kind)
        self.color = QComboBox(self)
        self.color.setObjectName("markers.dialog.color")
        for name in PRESETS:
            self.color.addItem(color_icon(name), tr(name), name)
        for value, label in saved_colors(sequence):
            self.color.addItem(color_icon(value), label or value, value)
        current = str(marker.get("color") or "Green")
        self._color = current
        self.set_color(current)
        custom = QPushButton(tr("Custom Color…"), self)
        custom.setObjectName("markers.dialog.customColor")
        custom.setAutoDefault(False)
        custom.clicked.connect(self._choose)
        row = QHBoxLayout()
        row.addWidget(self.color, 1)
        row.addWidget(custom)
        form.addRow(tr("Color"), row)
        self.save_color = QCheckBox(tr("Save color to project"), self)
        self.save_color.setObjectName("markers.dialog.saveColor")
        form.addRow("", self.save_color)
        self.author = QLineEdit(str(marker.get("author") or ""), self)
        self.author.setObjectName("markers.dialog.author")
        form.addRow(tr("Author"), self.author)
        self.url = QLineEdit(str(marker.get("url") or ""), self)
        self.url.setObjectName("markers.dialog.url")
        self.open_button = QPushButton(tr("Open"), self)
        self.open_button.setObjectName("markers.dialog.openUrl")
        self.open_button.setAutoDefault(False)
        self.open_button.clicked.connect(self._open)
        self.url.textChanged.connect(lambda text: self.open_button.setEnabled(web_url(text) is not None))
        self.open_button.setEnabled(web_url(self.url.text()) is not None)
        row = QHBoxLayout()
        row.addWidget(self.url, 1)
        row.addWidget(self.open_button)
        form.addRow(tr("Web Link"), row)
        self.frames = QSpinBox(self)
        self.frames.setObjectName("markers.dialog.frames")
        self.frames.setRange(0, 10_000_000)
        length = max(0, int(marker.get("duration") or 0))
        self._frames = min(10_000_000, (length + self.frame // 2) // self.frame)
        self.frames.setValue(self._frames)
        form.addRow(tr("Duration (frames)"), self.frames)
        buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel, self)
        delete = buttons.addButton(tr("Delete"), QDialogButtonBox.ButtonRole.DestructiveRole)
        delete.setObjectName("markers.dialog.delete")
        delete.clicked.connect(lambda: self.done(self.DELETE))
        buttons.accepted.connect(self.accept)
        buttons.rejected.connect(self.reject)
        form.addRow(buttons)
        self.name.selectAll()
        self.name.setFocus(Qt.FocusReason.OtherFocusReason)

    def set_color(self, value: str) -> None:
        i = self.color.findData(value)
        if i < 0:
            self.color.addItem(color_icon(value), value, value)
            i = self.color.count() - 1
        self.color.setCurrentIndex(i)

    def _choose(self) -> None:
        value = pick_color(self, self.color.currentData())
        if value is not None:
            self.set_color(value)

    def _open(self) -> None:
        url = web_url(self.url.text())
        if url is not None:
            QDesktopServices.openUrl(QUrl(url))

    def changes(self) -> dict[str, Any]:
        m = self.marker
        out: dict[str, Any] = {}
        for key, value in (("name", self.name.text()), ("comment", self.comment.toPlainText()), ("author", self.author.text()), ("url", self.url.text().strip())):
            if value != str(m.get(key) or ""):
                out[key] = value
        if self.kind.currentData() != self._kind:
            out["kind"] = self.kind.currentData()
        if self.color.currentData() != self._color:
            out["color"] = self.color.currentData()
        if self.frames.value() != self._frames:
            out["durationFrames"] = self.frames.value()
        return out


def commands_for(dialog: MarkerDialog, result: int) -> list[tuple[str, dict[str, Any]]]:
    """The engine commands a closed dialog asks for."""
    owner = {"target": "program", "marker": dialog.marker.get("id")}
    if result == MarkerDialog.DELETE:
        return [("markers.delete", owner)]
    if result != QDialog.DialogCode.Accepted.value:
        return []
    out: list[tuple[str, dict[str, Any]]] = []
    changes = dialog.changes()
    if changes:
        out.append(("markers.edit", {**owner, **changes}))
    color = str(dialog.color.currentData() or "")
    if dialog.save_color.isChecked() and color.startswith("#"):
        out.append(("colors.addCustom", {"color": color}))
    return out


def edit_marker(parent: QWidget, sequence: dict[str, Any] | None, marker: dict[str, Any], run: Run) -> None:
    dialog = MarkerDialog(marker, sequence, parent)
    result = dialog.exec()
    for command, params in commands_for(dialog, result):
        run(command, params)
    dialog.deleteLater()
