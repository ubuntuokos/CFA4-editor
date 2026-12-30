"""The caption style editor (SUBTITLE-STUDIO-PLAN-001, F3.3): the named styles of a caption track.

The styles live in the engine (``captions.list`` → ``namedStyles``); this window only shows them and
sends commands: ``captions.addStyle``, ``captions.setNamedStyle`` (values and rename),
``captions.deleteStyle`` and, for the captions picked in the Captions tab, ``captions.setCue``
with ``style``. Nothing is kept here that the next ``captions.list`` would not give back.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtGui import QColor
from PySide6.QtWidgets import (
    QCheckBox,
    QColorDialog,
    QComboBox,
    QDialog,
    QDoubleSpinBox,
    QFormLayout,
    QHBoxLayout,
    QLineEdit,
    QListWidget,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..design import scale
from ..i18n import N_, tr
from ..interaction.spin import CalcDoubleSpinBox

OBJ = "text.captions.styles"
ALIGNS = (("left", N_("Left")), ("center", N_("Center")), ("right", N_("Right")))
ANCHORS = (("top", N_("Top")), ("middle", N_("Center")), ("bottom", N_("Bottom")))


def split_color(value: Any) -> QColor:
    """The engine's ``#rrggbbaa`` as a QColor with its alpha (QColor itself reads eight digits as
    ``#aarrggbb``)."""
    text = str(value or "").strip().lstrip("#")
    try:
        if len(text) in (6, 8):
            alpha = int(text[6:8], 16) if len(text) == 8 else 255
            return QColor(int(text[0:2], 16), int(text[2:4], 16), int(text[4:6], 16), alpha)
    except ValueError:
        pass
    return QColor.fromRgba(0xFFFFFFFF)


def color_hex(c: QColor) -> str:
    return f"#{c.red():02x}{c.green():02x}{c.blue():02x}{c.alpha():02x}"


class CaptionStylesDialog(QDialog):
    """Lists the track's named styles and edits the picked one."""

    def __init__(self, send: Callable[[str, dict[str, Any]], None], selected: Callable[[], list[Any]], parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName(OBJ)
        self.setWindowTitle(tr("Caption styles"))
        self._send = send
        self._selected = selected
        self.track: dict[str, Any] = {}
        self.fonts: list[str] = []
        self._filling = False
        self.listing = QListWidget(self)
        self.listing.setObjectName(f"{OBJ}.list")
        self.listing.currentRowChanged.connect(lambda _r: self._show_current())
        self.add = QPushButton(tr("Add"), self)
        self.add.setObjectName(f"{OBJ}.add")
        self.add.clicked.connect(self._add)
        self.duplicate = QPushButton(tr("Duplicate"), self)
        self.duplicate.setObjectName(f"{OBJ}.duplicate")
        self.duplicate.clicked.connect(lambda: self._add(copy=True))
        self.delete = QPushButton(tr("Delete"), self)
        self.delete.setObjectName(f"{OBJ}.delete")
        self.delete.clicked.connect(self._delete)
        self.assign = QPushButton(tr("Apply"), self)
        self.assign.setObjectName(f"{OBJ}.assign")
        self.assign.clicked.connect(self._assign)
        buttons = QHBoxLayout()
        for b in (self.add, self.duplicate, self.delete):
            buttons.addWidget(b)

        self.name = QLineEdit(self)
        self.name.setObjectName(f"{OBJ}.name")
        self.name.editingFinished.connect(self._renamed)
        self.font_box = QComboBox(self)
        self.font_box.setObjectName(f"{OBJ}.font")
        self.font_box.setEditable(True)
        self.font_box.activated.connect(lambda _i: self._set({"font": self.font_box.currentText()}))
        self.size_box = self._spin("size", 4, 400, 0.5, " px")
        self.line_spacing = self._spin("lineSpacing", 0.8, 4, 0.05, "×")
        self.margin = self._spin("margin", 0, 45, 0.5, " %")
        self.outline = self._spin("outline", 0, 40, 0.5, " px")
        self.align = self._combo("align", ALIGNS)
        self.anchor = self._combo("anchor", ANCHORS)
        self.color = self._swatch("color", N_("Text Color"))
        self.outline_color = self._swatch("outlineColor", N_("Stroke Color"))
        self.background = QCheckBox(tr("Box"), self)
        self.background.setObjectName(f"{OBJ}.background")
        self.background.toggled.connect(lambda on: self._set({"background": on}))
        self.background_color = self._swatch("backgroundColor", N_("Box Color"))
        box = QHBoxLayout()
        box.addWidget(self.background)
        box.addWidget(self.background_color)
        self.form = QFormLayout()
        for label, w in (
            (N_("Name"), self.name),
            (N_("Font"), self.font_box),
            (N_("Size"), self.size_box),
            (N_("Text Color"), self.color),
            (N_("Outline"), self.outline),
            (N_("Stroke Color"), self.outline_color),
            (N_("Align"), self.align),
            (N_("Position"), self.anchor),
            (N_("Margin"), self.margin),
            (N_("Line spacing"), self.line_spacing),
        ):
            self.form.addRow(tr(label), w)
        self.form.addRow(box)

        left = QVBoxLayout()
        left.addWidget(self.listing, 1)
        left.addLayout(buttons)
        right = QVBoxLayout()
        right.addLayout(self.form)
        right.addWidget(self.assign)
        right.addStretch(1)
        row = QHBoxLayout()
        row.addLayout(left, 1)
        row.addLayout(right, 2)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(scale.px(12), scale.px(12), scale.px(12), scale.px(12))
        lay.addLayout(row)
        self.resize(scale.px(560), scale.px(420))
        self._enable()

    # -- widget factories ------------------------------------------------------------------

    def _spin(self, key: str, lo: float, hi: float, step: float, suffix: str) -> QDoubleSpinBox:
        s = CalcDoubleSpinBox(self)
        s.setObjectName(f"{OBJ}.{key}")
        s.setRange(lo, hi)
        s.setSingleStep(step)
        s.setSuffix(suffix)
        s.setKeyboardTracking(False)
        # the margin is a fraction of the frame height in the engine and shown as a percentage
        scale_to_engine = 0.01 if key == "margin" else 1.0
        s.valueChanged.connect(lambda v, k=key, f=scale_to_engine: self._set({k: float(v) * f}))
        return s

    def _combo(self, key: str, items: tuple[tuple[str, str], ...]) -> QComboBox:
        c = QComboBox(self)
        c.setObjectName(f"{OBJ}.{key}")
        for value, label in items:
            c.addItem(tr(label), value)
        c.activated.connect(lambda _i, k=key, w=c: self._set({k: w.currentData()}))
        return c

    def _swatch(self, key: str, title: str) -> QPushButton:
        b = QPushButton(self)
        b.setObjectName(f"{OBJ}.{key}")
        b.setFixedWidth(scale.px(48))
        b.setToolTip(tr(title))
        b.clicked.connect(lambda _c=False, k=key, w=b, t=title: self._pick(k, w, t))
        return b

    # -- data ------------------------------------------------------------------------------

    def named(self) -> list[dict[str, Any]]:
        return [s for s in self.track.get("namedStyles") or [] if isinstance(s, dict)]

    def current(self) -> dict[str, Any] | None:
        i = self.listing.currentRow()
        styles = self.named()
        return styles[i] if 0 <= i < len(styles) else None

    def set_fonts(self, fonts: list[str]) -> None:
        self.fonts = fonts
        self._show_current()

    def set_track(self, track: dict[str, Any]) -> None:
        """Show ``track`` (a ``captions.list`` row); the picked style stays picked by name."""
        keep = (self.current() or {}).get("name")
        self.track = track
        self._filling = True
        try:
            self.listing.clear()
            names = [str(s.get("name")) for s in self.named()]
            self.listing.addItems(names)
            if names:
                self.listing.setCurrentRow(names.index(keep) if keep in names else 0)
        finally:
            self._filling = False
        self._show_current()

    def _show_current(self) -> None:
        s = self.current()
        self._filling = True
        try:
            if s is not None:
                if not self.name.hasFocus():
                    self.name.setText(str(s.get("name") or ""))
                font = str(s.get("font") or "")
                names = self.fonts if font in self.fonts or not font else [font, *self.fonts]
                if [self.font_box.itemText(i) for i in range(self.font_box.count())] != names:
                    self.font_box.clear()
                    self.font_box.addItems(names)
                self.font_box.setCurrentText(font)
                for w, key, k in ((self.size_box, "size", 1.0), (self.line_spacing, "lineSpacing", 1.0), (self.outline, "outline", 1.0), (self.margin, "margin", 100.0)):
                    if not w.hasFocus():
                        w.setValue(float(s.get(key) or 0) * k)
                for combo, key in ((self.align, "align"), (self.anchor, "anchor")):
                    combo.setCurrentIndex(max(0, combo.findData(s.get(key))))
                self.background.setChecked(bool(s.get("background")))
                for b, key in ((self.color, "color"), (self.outline_color, "outlineColor"), (self.background_color, "backgroundColor")):
                    c = split_color(s.get(key))
                    b.setProperty("cfa4_color", color_hex(c))
                    b.setStyleSheet(f"background: {c.name()};")
            else:
                self.name.clear()
        finally:
            self._filling = False
        self._enable()

    def _enable(self) -> None:
        has_track = self.track.get("id") is not None
        s = self.current()
        self.add.setEnabled(has_track)
        self.duplicate.setEnabled(s is not None)
        self.delete.setEnabled(s is not None)
        self.assign.setEnabled(s is not None and bool(self._selected()))
        for w in (self.name, self.font_box, self.size_box, self.line_spacing, self.margin, self.outline, self.align, self.anchor, self.color, self.outline_color, self.background, self.background_color):
            w.setEnabled(s is not None)

    # -- commands --------------------------------------------------------------------------

    def _set(self, params: dict[str, Any]) -> None:
        s = self.current()
        if s is None or self._filling or self.track.get("id") is None:
            return
        self._send("captions.setNamedStyle", {"track": self.track["id"], "name": s.get("name"), **params})

    def _renamed(self) -> None:
        s = self.current()
        new = self.name.text().strip()
        if s is not None and new and new != s.get("name"):
            self._set({"rename": new})
        elif s is not None:
            self.name.setText(str(s.get("name") or ""))

    def _unique(self, base: str) -> str:
        have = {str(s.get("name")) for s in self.named()}
        if base not in have:
            return base
        n = 2
        while f"{base} {n}" in have:
            n += 1
        return f"{base} {n}"

    def _add(self, copy: bool = False) -> None:
        if self.track.get("id") is None:
            return
        s = self.current() if copy else None
        params: dict[str, Any] = {"track": self.track["id"], "name": self._unique(str(s.get("name")) if s else tr("Style"))}
        if s is not None:
            params["from"] = s.get("name")
        self._send("captions.addStyle", params)

    def _delete(self) -> None:
        s = self.current()
        if s is not None:
            self._send("captions.deleteStyle", {"track": self.track.get("id"), "name": s.get("name")})

    def _assign(self) -> None:
        s = self.current()
        if s is None:
            return
        for cid in self._selected():
            self._send("captions.setCue", {"caption": cid, "style": s.get("name")})

    def _pick(self, key: str, button: QPushButton, title: str) -> None:
        current = QColor(split_color(button.property("cfa4_color")))
        color = QColorDialog.getColor(current, self, tr(title), QColorDialog.ColorDialogOption.ShowAlphaChannel)
        if color.isValid():
            self._set({key: color_hex(color)})


__all__ = ["CaptionStylesDialog"]
