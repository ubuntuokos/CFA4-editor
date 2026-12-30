"""Draws one agent surface (CFA4-AG-UI-INTEGRATION-001 F2) from an ``agentUi.get`` snapshot with
native Qt 6 widgets.

A surface is data from an agent, so it is untrusted: every text is shown as plain text (never rich
text), nothing is loaded from a file or the network, no function of the surface runs, and no element
approves anything. Actions are not connected in this phase: a button says so. Edits of inputs stay in
this widget's copy of the data model.
"""

from __future__ import annotations

import copy
import html
import math
import re
from collections.abc import Callable
from functools import partial
from typing import Any

from PySide6.QtCore import QDate, QDateTime, Qt, QTime, Signal
from PySide6.QtGui import QDoubleValidator
from PySide6.QtWidgets import (
    QAbstractButton,
    QButtonGroup,
    QCheckBox,
    QDateEdit,
    QDateTimeEdit,
    QDialog,
    QDialogButtonBox,
    QFrame,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QPlainTextEdit,
    QPushButton,
    QRadioButton,
    QScrollArea,
    QSlider,
    QTabWidget,
    QTimeEdit,
    QVBoxLayout,
    QWidget,
)

from .design import scale
from .i18n import fmt, tr

MAX_WIDGETS = 2000  # one surface; the engine bounds the data, this bounds the widgets
MAX_DEPTH = 40
MAX_TEXT = 20_000
SLIDER_STEPS = 100
ICONS = {
    "add": "＋", "arrowBack": "←", "arrowForward": "→", "check": "✓", "close": "✕", "delete": "🗑", "edit": "✎",
    "error": "⛔", "favorite": "♥", "favoriteOff": "♡", "folder": "📁", "help": "?", "home": "⌂", "info": "ℹ",
    "lock": "🔒", "menu": "≡", "moreHoriz": "⋯", "moreVert": "⋮", "pause": "⏸", "play": "▶", "refresh": "↻",
    "search": "🔍", "settings": "⚙", "skipNext": "⏭", "skipPrevious": "⏮", "star": "★", "starOff": "☆",
    "stop": "⏹", "warning": "⚠",
}


class Unsupported(ValueError):
    """A value this renderer does not show (a function call)."""


def as_text(value: Any) -> str:
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, (str, int, float)):
        return str(value)[:MAX_TEXT]
    return ""


def absolute(scope: str, path: str) -> str:
    """The absolute JSON pointer of ``path`` seen from ``scope`` (a template item)."""
    if path.startswith("/"):
        return path
    if path in ("", "."):
        return scope
    return f"{scope}/{path}"


def _tokens(pointer: str) -> list[str]:
    return [t.replace("~1", "/").replace("~0", "~") for t in pointer.split("/") if t]


def pointer_get(data: Any, pointer: str) -> Any:
    for token in _tokens(pointer):
        if isinstance(data, dict):
            data = data.get(token)
        elif isinstance(data, list) and token.isascii() and token.isdigit() and int(token) < len(data):
            data = data[int(token)]
        else:
            return None
    return data


def pointer_set(data: Any, pointer: str, value: Any) -> None:
    """Writes an existing container's member; a path whose parents are missing is ignored."""
    tokens = _tokens(pointer)
    if not tokens:
        return
    for token in tokens[:-1]:
        data = pointer_get(data, "/" + token.replace("~", "~0").replace("/", "~1"))
    last = tokens[-1]
    if isinstance(data, dict):
        data[last] = value
    elif isinstance(data, list) and last.isascii() and last.isdigit() and int(last) < len(data):
        data[int(last)] = value


def plain_tooltip(text: str) -> str:
    """Qt shows a tooltip that looks like HTML as HTML; this always shows the text itself."""
    return f"<qt>{html.escape(text)}</qt>"


def _label(text: str, parent: QWidget | None = None) -> QLabel:
    label = QLabel(parent)
    label.setTextFormat(Qt.TextFormat.PlainText)
    label.setWordWrap(True)
    label.setText(text)
    return label


def _mnemonic_free(text: str) -> str:
    return text.replace("&", "&&")


class SurfaceView(QWidget):
    """One surface. ``notice`` asks the host to tell the user something."""

    notice = Signal(str)

    def __init__(self, snapshot: dict[str, Any], parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.surface_id = as_text(snapshot.get("surfaceId"))
        raw = snapshot.get("components")
        self.components = {c["id"]: c for c in raw if isinstance(c, dict) and isinstance(c.get("id"), str)} if isinstance(raw, list) else {}
        self.data = copy.deepcopy(snapshot.get("data"))
        self._bindings: list[Callable[[], None]] = []
        self._budget = MAX_WIDGETS
        layout = QVBoxLayout(self)
        layout.setContentsMargins(0, 0, 0, 0)
        layout.addWidget(self.build("root", "", 0))

    # ----- values -----
    def value(self, raw: Any, scope: str) -> Any:
        if isinstance(raw, dict):
            if isinstance(raw.get("@path"), str):
                return pointer_get(self.data, absolute(scope, raw["@path"]))
            raise Unsupported(as_text(raw.get("@call")))
        return raw

    def text(self, raw: Any, scope: str) -> str:
        try:
            return as_text(self.value(raw, scope))
        except Unsupported as e:
            return fmt("Cannot show this element: {reason}", reason=str(e))

    def bind(self, update: Callable[[], None]) -> None:
        self._bindings.append(update)
        update()

    def write(self, raw: Any, scope: str, value: Any) -> None:
        """Keeps an edit in the local data model and redraws what reads it."""
        if isinstance(raw, dict) and isinstance(raw.get("@path"), str):
            pointer_set(self.data, absolute(scope, raw["@path"]), value)
            for update in self._bindings:
                update()

    def _drop_bindings(self, start: int, end: int) -> None:
        """Forgets the bindings of widgets that are gone (a closed dialog's)."""
        for i in range(start, min(end, len(self._bindings))):
            self._bindings[i] = lambda: None

    # ----- tree -----
    def build(self, cid: Any, scope: str, depth: int) -> QWidget:
        self._budget -= 1
        if self._budget < 0 or depth > MAX_DEPTH:
            return self._card(fmt("Cannot show this element: {reason}", reason="limit"))
        component = self.components.get(cid) if isinstance(cid, str) else None
        if component is None:
            return self._placeholder()
        if "error" in component:
            return self._card(fmt("Cannot show this element: {reason}", reason=as_text(component["error"])))
        kind = as_text(component.get("component"))
        maker = getattr(self, f"_make_{kind.lower()}", None) if kind.isalpha() else None
        props = component.get("properties")
        if maker is None or not isinstance(props, dict):
            return self._card(fmt("Cannot show this element: {reason}", reason=kind))
        widget: QWidget = maker(props, scope, depth)
        widget.setObjectName(self._object_name(as_text(cid), scope))
        accessibility = props.get("@accessibility")
        if isinstance(accessibility, dict):
            if accessibility.get("label") is not None:
                widget.setAccessibleName(self.text(accessibility["label"], scope))
            if accessibility.get("description") is not None:
                widget.setAccessibleDescription(self.text(accessibility["description"], scope))
        return widget

    def _object_name(self, cid: str, scope: str) -> str:
        return re.sub(r"[^A-Za-z0-9_.-]", ".", f"agentUi.{self.surface_id}.{cid}{scope}")[:200]

    def _placeholder(self) -> QWidget:
        label = _label(tr("Waiting for content…"))
        label.setEnabled(False)
        return label

    def _card(self, message: str) -> QWidget:
        card = QFrame()
        card.setObjectName("agentUi.errorCard")
        card.setFrameShape(QFrame.Shape.Box)
        layout = QVBoxLayout(card)
        layout.addWidget(_label(message, card))
        return card

    def _children(self, raw: Any, scope: str, depth: int) -> list[QWidget]:
        if isinstance(raw, list):
            return [self.build(c, scope, depth + 1) for c in raw[:MAX_WIDGETS]]
        if isinstance(raw, dict) and isinstance(raw.get("path"), str):
            at = absolute(scope, raw["path"])
            items = pointer_get(self.data, at)
            count = len(items) if isinstance(items, list) else 0
            return [self.build(raw.get("componentId"), f"{at}/{i}", depth + 1) for i in range(min(count, MAX_WIDGETS)) if self._budget >= 0]
        return []

    def _box(self, props: dict[str, Any], scope: str, depth: int, horizontal: bool) -> QWidget:
        host = QWidget()
        layout = QHBoxLayout(host) if horizontal else QVBoxLayout(host)
        layout.setContentsMargins(0, 0, 0, 0)
        layout.setSpacing(scale.px(6))
        justify = props.get("justify")
        if justify in ("end", "center", "spaceEvenly", "spaceAround"):
            layout.addStretch(1)
        for i, child in enumerate(self._children(props.get("children"), scope, depth)):
            if i and justify in ("spaceBetween", "spaceEvenly", "spaceAround"):
                layout.addStretch(1)
            layout.addWidget(child)
        if justify in (None, "start", "center", "spaceEvenly", "spaceAround"):
            layout.addStretch(1)
        return host

    def _make_row(self, props: dict[str, Any], scope: str, depth: int) -> QWidget:
        return self._box(props, scope, depth, True)

    def _make_column(self, props: dict[str, Any], scope: str, depth: int) -> QWidget:
        return self._box(props, scope, depth, False)

    def _make_list(self, props: dict[str, Any], scope: str, depth: int) -> QWidget:
        area = QScrollArea()
        area.setWidgetResizable(True)
        area.setMinimumHeight(scale.px(96))
        area.setWidget(self._box(props, scope, depth, props.get("direction") == "horizontal"))
        return area

    def _make_card(self, props: dict[str, Any], scope: str, depth: int) -> QWidget:
        card = QFrame()
        card.setFrameShape(QFrame.Shape.StyledPanel)
        layout = QVBoxLayout(card)
        layout.addWidget(self.build(props.get("child"), scope, depth + 1))
        return card

    def _make_divider(self, props: dict[str, Any], scope: str, depth: int) -> QWidget:
        line = QFrame()
        line.setFrameShape(QFrame.Shape.VLine if props.get("axis") == "vertical" else QFrame.Shape.HLine)
        return line

    def _make_tabs(self, props: dict[str, Any], scope: str, depth: int) -> QWidget:
        tabs = QTabWidget()
        raw = props.get("tabs")
        for tab in raw if isinstance(raw, list) else []:
            if isinstance(tab, dict):
                index = tabs.addTab(self.build(tab.get("child"), scope, depth + 1), "")
                self.bind(partial(self._title_tab, tabs, index, tab.get("title"), scope))
        return tabs

    def _title_tab(self, tabs: QTabWidget, index: int, title: Any, scope: str) -> None:
        tabs.setTabText(index, _mnemonic_free(self.text(title, scope)))

    def _caption(self, button: QAbstractButton, label: Any, scope: str) -> None:
        button.setText(_mnemonic_free(self.text(label, scope)))

    def _make_modal(self, props: dict[str, Any], scope: str, depth: int) -> QWidget:
        trigger = self.build(props.get("trigger"), scope, depth + 1)

        def open_modal() -> None:
            dialog = QDialog(self.window())
            dialog.setObjectName("agentUi.modal")
            dialog.setWindowTitle(tr("Made by AI"))
            dialog.setAttribute(Qt.WidgetAttribute.WA_DeleteOnClose)
            layout = QVBoxLayout(dialog)
            badge = _label(tr("Made by AI"), dialog)
            badge.setEnabled(False)
            layout.addWidget(badge)
            # bindings of the dialog's widgets end with the dialog
            mark = len(self._bindings)
            layout.addWidget(self.build(props.get("content"), scope, depth + 1))
            buttons = QDialogButtonBox(dialog)
            close = buttons.addButton(tr("Close"), QDialogButtonBox.ButtonRole.RejectRole)
            close.clicked.connect(dialog.reject)
            layout.addWidget(buttons)
            end = len(self._bindings)
            dialog.finished.connect(lambda _r, a=mark, b=end: self._drop_bindings(a, b))
            dialog.open()

        buttons = [trigger] if isinstance(trigger, QPushButton) else trigger.findChildren(QPushButton)
        for button in buttons[:1]:
            button.setProperty("opensModal", True)
            button.clicked.connect(open_modal)
        return trigger

    def _make_text(self, props: dict[str, Any], scope: str, depth: int) -> QWidget:
        label = _label("")
        label.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        if props.get("variant") == "caption":
            label.setEnabled(False)  # the theme's dim text
        self.bind(lambda: label.setText(self.text(props.get("text"), scope)))
        return label

    def _make_icon(self, props: dict[str, Any], scope: str, depth: int) -> QWidget:
        label = _label("")

        def update() -> None:
            name = self.text(props.get("name"), scope)
            label.setText(ICONS.get(name, "•"))
            label.setAccessibleName(name)
            label.setToolTip(plain_tooltip(name))

        self.bind(update)
        return label

    def _make_button(self, props: dict[str, Any], scope: str, depth: int) -> QWidget:
        button = QPushButton()
        button.setAutoDefault(False)
        button.setFlat(props.get("variant") == "borderless")
        child = self.components.get(props.get("child"))
        label = child.get("properties", {}).get("text") if isinstance(child, dict) and child.get("component") == "Text" else None
        icon = child.get("properties", {}).get("name") if isinstance(child, dict) and child.get("component") == "Icon" else None

        def update() -> None:
            if label is not None:
                button.setText(_mnemonic_free(self.text(label, scope)))
            elif icon is not None:
                name = self.text(icon, scope)
                button.setText(ICONS.get(name, "•"))
                button.setAccessibleName(name)

        self.bind(update)
        button.clicked.connect(lambda: None if button.property("opensModal") else self.notice.emit(tr("Actions are not connected yet.")))
        return button

    def _make_checkbox(self, props: dict[str, Any], scope: str, depth: int) -> QWidget:
        box = QCheckBox()
        raw = props.get("value")

        def update() -> None:
            box.setText(_mnemonic_free(self.text(props.get("label"), scope)))
            box.blockSignals(True)
            try:
                box.setChecked(self.value(raw, scope) is True)
            except Unsupported:
                box.setEnabled(False)
            box.blockSignals(False)

        self.bind(update)
        box.toggled.connect(lambda on: self.write(raw, scope, on))
        return box

    def _field(self, props: dict[str, Any], scope: str, editor: QWidget) -> QWidget:
        """A labelled input: the label is the editor's accessible name and keyboard buddy."""
        host = QWidget()
        layout = QVBoxLayout(host)
        layout.setContentsMargins(0, 0, 0, 0)
        layout.setSpacing(scale.px(2))
        if props.get("label") is not None:
            label = _label("", host)
            label.setBuddy(editor)

            def update() -> None:
                text = self.text(props.get("label"), scope)
                label.setText(text)
                editor.setAccessibleName(text)

            self.bind(update)
            layout.addWidget(label)
        layout.addWidget(editor)
        return host

    def _make_textfield(self, props: dict[str, Any], scope: str, depth: int) -> QWidget:
        raw = props.get("value")
        variant = props.get("variant")
        placeholder = self.text(props.get("placeholder"), scope) if props.get("placeholder") is not None else ""
        if variant == "longText":
            area = QPlainTextEdit()
            area.setTabChangesFocus(True)
            area.setMaximumHeight(scale.px(96))
            area.setPlaceholderText(placeholder)

            def update_area() -> None:
                text = self.text(raw, scope)
                if area.toPlainText() != text:
                    area.blockSignals(True)
                    area.setPlainText(text)
                    area.blockSignals(False)

            self.bind(update_area)
            area.textChanged.connect(lambda: self.write(raw, scope, area.toPlainText()))
            return self._field(props, scope, area)
        line = QLineEdit()
        line.setPlaceholderText(placeholder)
        line.setMaxLength(MAX_TEXT)
        if variant == "number":
            line.setValidator(QDoubleValidator(line))

        def update() -> None:
            text = self.text(raw, scope)
            if line.text() != text:
                line.setText(text)

        self.bind(update)
        line.textEdited.connect(lambda text: self.write(raw, scope, text))
        return self._field(props, scope, line)

    def _make_datetimeinput(self, props: dict[str, Any], scope: str, depth: int) -> QWidget:
        raw = props.get("value")
        date, time = props.get("enableDate") is not False, props.get("enableTime") is True
        edit: QDateTimeEdit = QDateTimeEdit() if date and time else QDateEdit() if date else QTimeEdit()
        if date:
            edit.setCalendarPopup(True)

        def parse(text: str) -> Any:
            if date and time:
                return QDateTime.fromString(text, Qt.DateFormat.ISODate)
            return QDate.fromString(text[:10], Qt.DateFormat.ISODate) if date else QTime.fromString(text, Qt.DateFormat.ISODate)

        def apply(setter: Callable[[Any], None], text: str) -> None:
            parsed = parse(text)
            if parsed.isValid():
                setter(parsed)

        lower = edit.setMinimumDateTime if date and time else getattr(edit, "setMinimumDate" if date else "setMinimumTime")
        upper = edit.setMaximumDateTime if date and time else getattr(edit, "setMaximumDate" if date else "setMaximumTime")

        def update() -> None:
            edit.blockSignals(True)
            for name, setter in (("min", lower), ("max", upper)):
                if props.get(name) is not None:
                    apply(setter, self.text(props[name], scope))
            apply(edit.setDateTime if date and time else getattr(edit, "setDate" if date else "setTime"), self.text(raw, scope))
            edit.blockSignals(False)

        self.bind(update)

        def changed() -> None:
            value = edit.dateTime() if date and time else edit.date() if date else edit.time()
            self.write(raw, scope, value.toString(Qt.DateFormat.ISODate))

        edit.dateTimeChanged.connect(lambda _v: changed())
        return self._field(props, scope, edit)

    def _make_choicepicker(self, props: dict[str, Any], scope: str, depth: int) -> QWidget:
        raw = props.get("value")
        single = props.get("variant") == "mutuallyExclusive"
        group_host = QWidget()
        layout = QVBoxLayout(group_host)
        layout.setContentsMargins(0, 0, 0, 0)
        layout.setSpacing(scale.px(2))
        group = QButtonGroup(group_host)
        group.setExclusive(single)
        options = [o for o in props.get("options") or [] if isinstance(o, dict)][:MAX_WIDGETS]
        choices: list[tuple[str, QCheckBox | QRadioButton]] = []
        for option in options:
            button: QCheckBox | QRadioButton = QRadioButton(group_host) if single else QCheckBox(group_host)
            group.addButton(button)
            layout.addWidget(button)
            choices.append((as_text(option.get("value")), button))
            self.bind(partial(self._caption, button, option.get("label"), scope))

        def update() -> None:
            try:
                value = self.value(raw, scope)
            except Unsupported:
                group_host.setEnabled(False)
                return
            chosen = {as_text(v) for v in value} if isinstance(value, list) else set()
            group.setExclusive(False)
            for key, button in choices:
                button.blockSignals(True)
                button.setChecked(key in chosen)
                button.blockSignals(False)
            group.setExclusive(single)

        self.bind(update)
        for _key, button in choices:
            button.toggled.connect(lambda _on: self.write(raw, scope, [k for k, b in choices if b.isChecked()]))
        if props.get("filterable") is True:
            host = QWidget()
            outer = QVBoxLayout(host)
            outer.setContentsMargins(0, 0, 0, 0)
            search = QLineEdit(host)
            search.setPlaceholderText(tr("Filter"))
            search.setAccessibleName(tr("Filter"))
            search.textChanged.connect(lambda text: [b.setVisible(text.casefold() in b.text().casefold()) for _k, b in choices])
            outer.addWidget(search)
            outer.addWidget(group_host)
            return self._field(props, scope, host)
        return self._field(props, scope, group_host)

    def _make_slider(self, props: dict[str, Any], scope: str, depth: int) -> QWidget:
        raw = props.get("value")

        def number(value: Any, default: float) -> float:
            if isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value):
                return default
            return float(value)

        low = number(props.get("min"), 0.0)
        high = number(props.get("max"), low + 1.0)
        if not high > low:
            high = low + 1.0
        span = high - low
        steps = props.get("steps")
        if not isinstance(steps, int) or isinstance(steps, bool):
            steps = int(span) if span.is_integer() and span <= 1000 else SLIDER_STEPS
        steps = max(1, min(steps, 10_000))
        row = QWidget()
        layout = QHBoxLayout(row)
        layout.setContentsMargins(0, 0, 0, 0)
        slider = QSlider(Qt.Orientation.Horizontal, row)
        slider.setRange(0, steps)
        shown = _label("", row)
        shown.setWordWrap(False)
        layout.addWidget(slider, 1)
        layout.addWidget(shown)
        row.setFocusProxy(slider)

        def at(position: int) -> float | int:
            value = low + span * position / steps
            return int(value) if value.is_integer() else round(value, 6)

        def update() -> None:
            try:
                value = number(self.value(raw, scope), low)
            except Unsupported:
                slider.setEnabled(False)
                return
            slider.blockSignals(True)
            slider.setValue(round((min(high, max(low, value)) - low) / span * steps))
            slider.blockSignals(False)
            shown.setText(as_text(at(slider.value())))

        self.bind(update)
        slider.valueChanged.connect(lambda position: self.write(raw, scope, at(position)))
        host = self._field(props, scope, row)
        label = host.findChild(QLabel)
        if label is not None and props.get("label") is not None:
            self.bind(lambda: slider.setAccessibleName(self.text(props.get("label"), scope)))
        return host


__all__ = ["SurfaceView", "plain_tooltip"]
