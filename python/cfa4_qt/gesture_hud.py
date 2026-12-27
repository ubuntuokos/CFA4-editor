"""Mouse-gesture HUD (CFA4-CONTROL-SURFACE-GESTURE-001, MG3).

The overlay sits inside the CFA4 window and does not take mouse events. It draws what
``surface.gesture.sample`` already decided. Recognition stays in the engine.

MG5: the layer reports wheel steps while a gesture button is held, the object under the
pointer when a stroke starts (a Media Browser file or a Timeline clip), and applies an area
selection the engine hands back to the Media Browser's own selection model.

MG8: the object under the pointer can be a keyframe (Effect Controls lane, a track automation
key, a clip's Volume key); the engine works out its time.

G5 (CFA4-INPUT-ADAPTER-001): the layer observes ``QTabletEvent`` through the existing
``tablet_input`` sample path. Pen strokes are not gestures: the event is left for the widget,
and Qt's mouse fallback stays available. Missing pressure is reported, never invented.
"""

from __future__ import annotations

import re
import time
from dataclasses import dataclass, field
from typing import Any

from PySide6.QtCore import (
    QEvent,
    QItemSelection,
    QItemSelectionModel,
    QLineF,
    QModelIndex,
    QObject,
    QPoint,
    QPointF,
    QRect,
    QRectF,
    Qt,
)
from PySide6.QtGui import (
    QColor,
    QEventPoint,
    QInputDevice,
    QMouseEvent,
    QNativeGestureEvent,
    QPainter,
    QPen,
    QTabletEvent,
    QTouchEvent,
    QWheelEvent,
    QWindow,
)
from PySide6.QtWidgets import (
    QAbstractItemView,
    QAbstractSpinBox,
    QApplication,
    QDialog,
    QHeaderView,
    QLineEdit,
    QListView,
    QListWidget,
    QMenu,
    QPlainTextEdit,
    QScrollArea,
    QScrollBar,
    QSplitterHandle,
    QTableWidget,
    QTextEdit,
    QTreeView,
    QTreeWidget,
    QWidget,
)

from .i18n import N_, TR, tr
from .design import content_panels as CP
from .tablet_input import TabletSample, is_synthetic_mouse, sample_from_mouse, sample_from_qt_tablet_event

# Errors the engine names in the HUD frame (English source; shown translated).
# MG8 [DÖNTÉS 9, t155u]: a binding that needs a keyframe target found none under the pointer.
# MG9 [DÖNTÉS 11, t159u]: nothing under the pointer gives playhead.set a time, or effects.apply an effect.
HUD_ERRORS = (
    N_("No keyframe under the pointer"),
    N_("Nothing to jump to under the pointer"),
    N_("No effect under the pointer"),
    # MG10 [DÖNTÉS 8, t163u]: a bound source.open and no project item under the pointer
    N_("No project item under the pointer"),
    # MG11 [DÖNTÉS 4, 5] (István, 2026-12-10): a bound effects.toggleEnabled and no applied effect under
    # the pointer (or the header is stale)
    N_("No applied effect under the pointer"),
)


# Engine values the user reads (a direction, a role, a warning…) are English words the engine
# sends. They are translated through the catalog's contextual rows ("gesture.<group>" ▸ the exact
# value), so a plain English source such as "left" or "hold" is not shared with other panels, and a
# value without a row shows unchanged.
def gesture_word(group: str, value: str) -> str:
    """``value`` of ``group`` (direction, role, hand, activation, combo, button, state) in the language."""
    return TR.tr_ctx(f"gesture.{group}", value)


_BUTTON_LEARNED = re.compile(r"learned button (?P<n>\d+)")


def button_label(label: str) -> str:
    """The engine's name of a button ("left button", "learned button 2"); a name the user typed stays."""
    learned = _BUTTON_LEARNED.fullmatch(label)
    if learned is not None:
        return gesture_word("button", "learned button {n}").replace("{n}", learned.group("n"))
    return gesture_word("button", label)


# Warnings the engine writes as English sentences (combination conflicts V-12 and V-14, profile
# warnings). ``{name}`` is a value the engine filled in; the same template is the catalog source.
_WARNING_TEMPLATES = (
    "V-14: middle-button emulation is active on this mouse ({devices}): the system turns a primary + secondary rocker or two-button combination into a middle click. Switch it off in System Settings ▸ Mouse, or use an extra button",
    "V-12: the window leaves this button's own press to the GUI (its click, its menu, the middle-button tab close). This runs only in the stroke editor; use a learned button in the window",
    "V-12: the wheel without a gesture button {use} in the GUI. Only the stroke editor sends it; the window keeps the GUI's wheel",
    "a primary-button drag is the panel's own rubber-band selection. It runs only in the stroke editor; the window path leaves the primary button to the GUI",
    "V-14: the system's middle-button emulation can turn a primary + secondary rocker into a middle click. In the window (§2.10, 2026-12-01) the primary waits and the secondary press is taken from the GUI only for this rocker",
    "assignment of gesture {id} is disabled: command is not playback, playhead, window or a V-19 gesture command",
    "gesture template {id} is disabled: more than {n} points",
)
_PLACEHOLDER = re.compile(r"\{(\w+)\}")


def _template_pattern(template: str) -> re.Pattern[str]:
    out: list[str] = []
    last = 0
    for m in _PLACEHOLDER.finditer(template):
        out.append(re.escape(template[last : m.start()]))
        out.append(f"(?P<{m.group(1)}>.*)")
        last = m.end()
    out.append(re.escape(template[last:]))
    return re.compile("".join(out), re.DOTALL)


_WARNING_PATTERNS = tuple((_template_pattern(t), t) for t in _WARNING_TEMPLATES)


def warning_text(text: str) -> str:
    """An engine warning in the language: its template translated, the filled-in values put back."""
    for pattern, template in _WARNING_PATTERNS:
        m = pattern.fullmatch(text)
        if m is None:
            continue
        out = gesture_word("warning", template)
        if out == template:
            return text
        for name, value in m.groupdict().items():
            # a phrase the engine chose (what the wheel does) has its own row
            out = out.replace("{" + name + "}", gesture_word("warning", value) if name == "use" else value)
        return out
    return gesture_word("warning", text)


def qt_int(value: object) -> int:
    number = getattr(value, "value", None)
    return number if isinstance(number, int) else 0


# The engine's modifier bits (cfa4_surface_model::gesture::MOD_*). Qt's flags do not fit a u8.
_MODIFIER_BITS = (
    (Qt.KeyboardModifier.ControlModifier, 1),
    (Qt.KeyboardModifier.ShiftModifier, 2),
    (Qt.KeyboardModifier.AltModifier, 4),
    (Qt.KeyboardModifier.MetaModifier, 8),
)
# MG5 area selection: the Media Browser views (plan §13). MG11 [DÖNTÉS 7] adds the Project panel's
# List and Icon views (_PROJECT_AREA_VIEWS, on the panel and on a bin tab or window); the Effects tree,
# the Effect library and the timeline take no area ([DÖNTÉS 9]).
_AREA_VIEWS = ("mediaBrowser.list", "mediaBrowser.thumbnails")
_PATH_ROLE = qt_int(Qt.ItemDataRole.UserRole)
_ENTRY_ROLE = _PATH_ROLE + 1
# MG9: the Effects tree's row roles (panels/effects.py ROLE_ID, ROLE_KIND) and the catalog id the
# engine accepts as an `effect` target (at most 64 bytes of [A-Za-z0-9_.-]).
_EFFECT_ID_ROLE = _PATH_ROLE
_EFFECT_KIND_ROLE = _PATH_ROLE + 1
_EFFECT_ID = re.compile(r"[A-Za-z0-9_.-]{1,64}")
# MG10 [DÖNTÉS 1, 7, t163u]: the Project panel's three views, on the panel (`project`) and on a bin
# tab or window (`projectBin.<k>`): the List view (`project.tree` / `projectBin.<k>.list`), the Icon
# view (`….icons`) and the Freeform canvas (`….freeform`, in its scroll area `….freeformScroll`).
# panels/project.py keeps an item's id in ITEM_ROLE (Qt.UserRole; a bin row has BIN_ROLE instead).
_PROJECT_VIEW = re.compile(r"(?:project|projectBin\.\d+)\.(tree|list|icons|freeform|freeformScroll)")
_PROJECT_ITEM_ROLE = _PATH_ROLE
# MG11 [DÖNTÉS 7]: the Project views an area selection walks through their selection model.
_PROJECT_AREA_VIEWS = ("tree", "list", "icons")
# MG11 [DÖNTÉS 8]: the Freeform canvas (or its scroll area) applies an area to its own selection.
_FREEFORM_VIEWS = ("freeform", "freeformScroll")
# MG11 [DÖNTÉS 10, 11]: the Text panel's lists (panels/text.py ID_ROLE = Qt.UserRole): a Captions
# cell holds the caption id, a Graphics cell (clip, layer); the Transcript has no ids.
_TEXT_ID_ROLE = _PATH_ROLE
_TEXT_LISTS = ("text.captions.list", "text.graphics.list")
# MG11 [DÖNTÉS 4]: an Effect Controls effect header (panels/effect_controls.py EffectHeader), named
# `effectControls.<index>` (the linked audio clip's `effectControls.audio.<index>`); its buttons too.
_EFFECT_HEADER = re.compile(r"effectControls(?:\.audio)?\.\d+")


def engine_modifiers(modifiers: object) -> int:
    flags = qt_int(modifiers)
    bits = 0
    for flag, bit in _MODIFIER_BITS:
        if flags & qt_int(flag):
            bits |= bit
    return bits


class GestureHud(QWidget):
    """An in-window layer. Mouse events pass through it."""

    def __init__(self, parent: QWidget) -> None:
        super().__init__(parent)
        self.setObjectName("gesture.hud")
        self.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents, True)
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        self._frame: dict[str, Any] = {}
        self.hide()

    def set_frame(self, frame: dict[str, Any] | None) -> None:
        self._frame = frame or {}
        show = bool(self._frame.get("show"))
        self.setVisible(show)
        parent = self.parentWidget()
        if show and parent is not None:
            self.setGeometry(parent.rect())
            self.raise_()
        self.update()

    def paintEvent(self, _event: QEvent) -> None:
        frame = self._frame
        if not frame.get("show"):
            return
        painter = QPainter(self)
        contrast = bool(frame.get("contrast"))
        ink = QColor(CP.WHITE) if contrast else QColor(CP.GESTURE_INK)
        painter.setPen(QPen(ink, 2))
        raw_trail = frame.get("trail")
        trail = raw_trail if isinstance(raw_trail, list) else []
        if not frame.get("reduced"):
            previous: tuple[int, int] | None = None
            for point in trail:
                if isinstance(point, (list, tuple)) and len(point) == 2:
                    try:
                        here = (int(point[0]), int(point[1]))
                    except (TypeError, ValueError):
                        continue
                    if previous is not None:
                        painter.drawLine(previous[0], previous[1], here[0], here[1])
                    previous = here
        lines = _lines(frame)
        if not lines:
            painter.end()
            return
        painter.fillRect(12, 12, 280, 18 * len(lines) + 12, QColor(*CP.BLACK_RGB, 180 if contrast else 120))
        painter.setPen(ink)
        for index, line in enumerate(lines):
            painter.drawText(20, 30 + index * 18, line)
        painter.end()


def _panel_widget(name: str) -> bool:
    if _project_widget(name) or _text_widget(name):
        return True
    return name.startswith(("timeline.", "mediaBrowser.", "panel.menu.Timeline", "panel.menu.MediaBrowser")) or name in {
        "panel.Timeline",
        "panel.MediaBrowser",
        # MG9: a stroke over the Effects tree's viewport is named by the tree, so it is in the
        # Effects context (gesture_ui.rs module_of: `effects.*`), as the Media Browser list is
        "effects.tree",
    }


def _project_widget(name: str) -> bool:
    """MG10 [DÖNTÉS 7, t163u]: the Project panel and its bin tabs and windows are the Project context
    (gesture_ui.rs module_of: `panel.Project`, `project.*`, `projectBin.*`); `panel.ProjectNotes`
    is not."""
    return name == "panel.Project" or name.startswith(("project.", "projectBin."))


def _text_widget(name: str) -> bool:
    """MG11 [DÖNTÉS 12] (István, 2026-12-10): the Text panel and its tabs, lists and fields are the
    Text context (gesture_ui.rs module_of: `panel.Text`, `text.*`); `panel.TextToSpeech` is not."""
    return name == "panel.Text" or name.startswith("text.")


def _widget_name(watched: QObject) -> str:
    widget: QWidget | None = watched if isinstance(watched, QWidget) else None
    names: list[str] = []
    while widget is not None:
        name = widget.objectName()
        if name:
            names.append(name)
        widget = widget.parentWidget()
    for name in names:
        if _panel_widget(name):
            return name
    return names[0] if names else ""


def _conflicts(watched: QObject, event: QMouseEvent, code: int) -> bool:
    if event.type() == QEvent.Type.MouseButtonDblClick:
        return True
    if code in (qt_int(Qt.MouseButton.RightButton), qt_int(Qt.MouseButton.MiddleButton)):
        return True
    app = QApplication.instance()
    if isinstance(app, QApplication) and (app.activeModalWidget() is not None or app.activePopupWidget() is not None):
        return True
    widget: QWidget | None = watched if isinstance(watched, QWidget) else None
    protected = (QScrollBar, QSplitterHandle, QLineEdit, QTextEdit, QPlainTextEdit, QAbstractSpinBox, QDialog, QMenu)
    while widget is not None:
        if isinstance(widget, protected):
            return True
        widget = widget.parentWidget()
    return False


def _views(watched: QObject) -> list[QWidget]:
    widget: QWidget | None = watched if isinstance(watched, QWidget) else None
    chain: list[QWidget] = []
    while widget is not None:
        chain.append(widget)
        widget = widget.parentWidget()
    return chain


def _project_area_view(name: str) -> bool:
    """MG11 [DÖNTÉS 7]: the Project panel's List (`project.tree` / `projectBin.<k>.list`) and Icon
    (`….icons`) views take an area selection; the Freeform canvas is not an item view."""
    match = _PROJECT_VIEW.fullmatch(name)
    return match is not None and match.group(1) in _PROJECT_AREA_VIEWS


def _media_view(watched: QObject) -> QAbstractItemView | None:
    """The Media Browser list or thumbnail view under the pointer (MG5): an area view, and its rows
    are `mediaAsset` targets."""
    for widget in _views(watched):
        if isinstance(widget, QAbstractItemView) and widget.objectName() in _AREA_VIEWS:
            return widget
    return None


def _freeform_canvas(widget: QWidget) -> QWidget | None:
    """MG11 [DÖNTÉS 8]: the Project Freeform canvas for a stroke over the canvas or its scroll area
    (`….freeform` / `….freeformScroll`), when it takes an area selection (`select_area`)."""
    match = _PROJECT_VIEW.fullmatch(widget.objectName())
    if match is None or match.group(1) not in _FREEFORM_VIEWS:
        return None
    canvas = widget.widget() if isinstance(widget, QScrollArea) else widget
    return canvas if canvas is not None and callable(getattr(canvas, "select_area", None)) else None


def _area_view(watched: QObject) -> QWidget | None:
    """The view an area selection goes to: a Media Browser view (MG5), a Project List or Icon view
    (MG11 F1) or the Project Freeform canvas (MG11 F2)."""
    for widget in _views(watched):
        if isinstance(widget, QAbstractItemView) and (
            widget.objectName() in _AREA_VIEWS or _project_area_view(widget.objectName())
        ):
            return widget
        canvas = _freeform_canvas(widget)
        if canvas is not None:
            return canvas
    return None


def _area_rows(view: QAbstractItemView) -> list[QModelIndex]:
    """The rows an area selection can take. The Media Browser views: the top-level rows (MG5).
    The Project views (MG11 [DÖNTÉS 7]): every shown row, the ones under an expanded bin included,
    but only items: a bin row is never taken (the panel's `project.select` carries items, and a
    selected bin is the panel's `selected_bin` state)."""
    model = view.model()
    if model is None:
        return []
    if not _project_area_view(view.objectName()):
        return [model.index(row, 0) for row in range(model.rowCount())]
    rows: list[QModelIndex] = []
    pending = [QModelIndex()]
    while pending:
        parent = pending.pop()
        for row in range(model.rowCount(parent)):
            if isinstance(view, (QTreeView, QListView)) and (
                view.isRowHidden(row, parent) if isinstance(view, QTreeView) else view.isRowHidden(row)
            ):
                continue
            index = model.index(row, 0, parent)
            if _ident(index.data(_PROJECT_ITEM_ROLE)) is not None:
                rows.append(index)
            if isinstance(view, QTreeView) and view.isExpanded(index):
                pending.append(index)
    return rows


def _ident(value: object) -> int | None:
    return value if isinstance(value, int) and not isinstance(value, bool) and value >= 0 else None


def _time(value: object) -> int | None:
    return value if isinstance(value, int) and not isinstance(value, bool) and abs(value) < 2**62 else None


def _lane_key(lane: QWidget, pos: QPoint) -> dict[str, Any] | None:
    """MG8: the Effect Controls keyframe under ``pos`` as a ``keyframe`` target (the lane's own hit test)."""
    key_at = getattr(lane, "key_at", None)
    found = key_at(QPointF(pos)) if callable(key_at) else None
    ref = found.get("ref") if isinstance(found, dict) else None
    if not isinstance(ref, tuple) or len(ref) != 5:
        return None
    clip, effect, param, mask, media = ref
    if _ident(clip) is None or _ident(effect) is None or not isinstance(param, str) or _time(media) is None:
        return None
    target: dict[str, Any] = {"kind": "keyframe", "clip": clip, "effect": effect, "param": param, "mediaTime": media}
    if mask is not None:
        if _ident(mask) is None:
            return None
        target["mask"] = mask
    return target


def _timeline_key(canvas: QWidget, pos: QPoint) -> tuple[bool, dict[str, Any] | None]:
    """MG8 [DÖNTÉS 5, t155u]: a track automation key first, then a clip's Volume key. The flag
    tells a track key was hit: one with an unusable reference names nothing, not the clip under it."""
    lane_key_at = getattr(canvas, "lane_key_at", None)
    found = lane_key_at(pos) if callable(lane_key_at) else None
    if isinstance(found, tuple) and len(found) >= 3:
        row, lane, time = found[0], found[1], found[2]
        strip = getattr(row, "short", "")
        key = lane.get("key") if isinstance(lane, dict) else None
        if isinstance(strip, str) and strip and isinstance(key, str) and key and _time(time) is not None:
            return True, {"kind": "trackKeyframe", "strip": strip, "lane": key, "time": time}
        return True, None
    volume_key_at = getattr(canvas, "volume_key_at", None)
    found = volume_key_at(pos) if callable(volume_key_at) else None
    if isinstance(found, tuple) and len(found) >= 5:
        clip, media = found[1], found[4]
        ident = _ident(clip.get("clip")) if isinstance(clip, dict) else None
        if ident is not None and _time(media) is not None:
            # the Timeline knows the Volume effect by its id; the engine finds the key (MG8 F1)
            return True, {"kind": "keyframe", "clip": ident, "effect": "volume", "param": "level", "mediaTime": media}
        return True, None
    return False, None


def _timeline_caption(canvas: QWidget, pos: QPoint) -> tuple[bool, dict[str, Any] | None]:
    """MG9 [DÖNTÉS 3, t159u]: the caption block under ``pos`` (the caption rows, the Timeline's own
    ``caption_at``). The flag tells a block was hit: one with an unusable id names nothing."""
    caption_at = getattr(canvas, "caption_at", None)
    found = caption_at(pos) if callable(caption_at) else None
    if not isinstance(found, tuple) or len(found) < 3:
        return False, None
    caption = found[2]
    ident = _ident(caption.get("id")) if isinstance(caption, dict) else None
    return True, None if ident is None else {"kind": "caption", "caption": ident}


def _timeline_transition(canvas: QWidget, pos: QPoint) -> tuple[bool, dict[str, Any] | None]:
    """MG9 [DÖNTÉS 3, 10, t159u]: the transition under ``pos`` (its band under the clip's name strip,
    the Timeline's own ``transition_hit``), after the keys and before the clip, as the panel's press."""
    transition_hit = getattr(canvas, "transition_hit", None)
    found = transition_hit(pos) if callable(transition_hit) else None
    if not isinstance(found, tuple) or len(found) < 2:
        return False, None
    transition = found[1]
    ident = _ident(transition.get("id")) if isinstance(transition, dict) else None
    return True, None if ident is None else {"kind": "transition", "transition": ident}


def _effects_row(tree: QTreeWidget, global_pos: QPoint) -> dict[str, Any] | None:
    """MG9 [DÖNTÉS 6, t159u]: an Effects tree effect or transition row as an ``effect`` target (the
    catalog id its double-click applies). A preset, Lumetri or folder row is no target: their
    commands are not bindable."""
    item = tree.itemAt(tree.viewport().mapFromGlobal(global_pos))
    if item is None or item.data(0, _EFFECT_KIND_ROLE) not in ("effect", "transition"):
        return None
    ident = item.data(0, _EFFECT_ID_ROLE)
    if not isinstance(ident, str) or _EFFECT_ID.fullmatch(ident) is None:
        return None
    return {"kind": "effect", "effect": ident}


def _u64(value: object) -> int | None:
    return value if isinstance(value, int) and not isinstance(value, bool) and 0 <= value < 2**64 else None


def _project_item(widget: QWidget, kind: str, global_pos: QPoint) -> dict[str, Any] | None:
    """MG10 [DÖNTÉS 1, 9, t163u]: the project item under the pointer in a Project view: a List row
    (its first column's ITEM_ROLE), an Icon cell or a Freeform card. A bin row, empty space and a
    card-less spot are no target; the engine checks that the id is an item of the project."""
    ident: object = None
    if kind in ("tree", "list") and isinstance(widget, QTreeWidget):
        row = widget.itemAt(widget.viewport().mapFromGlobal(global_pos))
        ident = row.data(0, _PROJECT_ITEM_ROLE) if row is not None else None
    elif kind == "icons" and isinstance(widget, QListWidget):
        cell = widget.itemAt(widget.viewport().mapFromGlobal(global_pos))
        ident = cell.data(_PROJECT_ITEM_ROLE) if cell is not None else None
    else:
        canvas = widget.widget() if kind == "freeformScroll" and isinstance(widget, QScrollArea) else widget
        card_at = getattr(canvas, "card_at", None)
        if canvas is None or not callable(card_at):
            return None
        card = card_at(QPointF(canvas.mapFromGlobal(global_pos)))
        ident = card.get("item") if isinstance(card, dict) else None
    item = _u64(ident)
    return {"kind": "projectItem", "item": item} if item is not None else None


def _applied_effect(header: QWidget) -> dict[str, Any] | None:
    """MG11 [DÖNTÉS 4] (István, 2026-12-10): the effect an Effect Controls header shows, as an
    `appliedEffect` target: its clip, its index on the clip and its effect id (the engine's guard
    against a header that went stale). The whole row is the target, its "fx", twirl and reset
    buttons too (a gesture starts with a side button; their left click stays the panel's). An
    intrinsic effect (Motion, Opacity …) is a target as well: the engine switches it as its "fx"
    switch does."""
    clip = _u64(getattr(header, "clip", None))
    index = getattr(header, "index", None)
    index = index if isinstance(index, int) and not isinstance(index, bool) and 0 <= index <= 4096 else None
    effect = getattr(header, "effect_id", None)
    if clip is None or index is None or not isinstance(effect, str) or _EFFECT_ID.fullmatch(effect) is None:
        return None
    return {"kind": "appliedEffect", "clip": clip, "index": index, "effect": effect}


def _text_row(table: QTableWidget, global_pos: QPoint) -> dict[str, Any] | None:
    """MG11 [DÖNTÉS 10, 11]: the row under the pointer in the Text panel's Captions list (a
    `caption` target) or Graphics list (the row's clip as a `timelineClip` target; the layer does not
    count). The header and empty space are no target; the engine checks that the object exists."""
    cell = table.itemAt(table.viewport().mapFromGlobal(global_pos))
    value = cell.data(_TEXT_ID_ROLE) if cell is not None else None
    if table.objectName() == "text.captions.list":
        caption = _u64(value)
        return {"kind": "caption", "caption": caption} if caption is not None else None
    clip = _u64(value[0]) if isinstance(value, (tuple, list)) and len(value) == 2 else None
    return {"kind": "timelineClip", "clip": clip} if clip is not None else None


def target_at(watched: QObject, global_pos: QPoint) -> dict[str, Any] | None:
    """The object under the pointer (plan §12): a Media Browser file, a Timeline clip, and since MG8
    a keyframe: an Effect Controls key, a track automation key or a clip's Volume key. Since MG9 a
    caption block and a transition on the Timeline (a title and an audio clip stay clips) and an
    Effects tree effect or transition row; since MG10 a Project panel item in its List, Icon or
    Freeform view; since MG11 a Text panel Captions row (caption) or Graphics row (its clip) and an
    Effect Controls effect header (appliedEffect). Only
    ids go to the engine; it finds the times in the project (GDR-24)."""
    view = _media_view(watched)
    if view is not None:
        index = view.indexAt(view.viewport().mapFromGlobal(global_pos)).siblingAtColumn(0)
        path = index.data(_PATH_ROLE) if index.isValid() else None
        entry = index.data(_ENTRY_ROLE) if index.isValid() else None
        is_dir = isinstance(entry, dict) and bool(entry.get("isDir"))
        if isinstance(path, str) and path and not is_dir:
            return {"kind": "mediaAsset", "path": path}
        return None
    header = False
    for widget in _views(watched):
        header = header or isinstance(widget, QHeaderView)
        if widget.objectName() in _TEXT_LISTS and isinstance(widget, QTableWidget):
            # a list's header row is no target (MG11 [DÖNTÉS 10])
            return None if header else _text_row(widget, global_pos)
        if widget.objectName() == "effects.tree" and isinstance(widget, QTreeWidget):
            return _effects_row(widget, global_pos)
        project_view = _PROJECT_VIEW.fullmatch(widget.objectName())
        if project_view is not None:
            return _project_item(widget, project_view.group(1), global_pos)
        if _EFFECT_HEADER.fullmatch(widget.objectName()) and hasattr(widget, "effect_id"):
            return _applied_effect(widget)
        if widget.objectName() == "effectControls.lane":
            return _lane_key(widget, widget.mapFromGlobal(global_pos))
        hit = getattr(widget, "hit", None)
        if widget.objectName() == "timeline.canvas" and callable(hit):
            pos = widget.mapFromGlobal(global_pos)
            # MG9 [DÖNTÉS 10, t159u]: the caption rows are their own area, above the tracks
            on_caption, caption = _timeline_caption(widget, pos)
            if on_caption:
                return caption
            on_key, key = _timeline_key(widget, pos)
            if on_key:
                return key
            on_transition, transition = _timeline_transition(widget, pos)
            if on_transition:
                return transition
            found = hit(pos)
            clip = found[1] if isinstance(found, tuple) and len(found) > 1 else None
            ident = _ident(clip.get("clip")) if isinstance(clip, dict) else None
            if ident is not None:
                return {"kind": "timelineClip", "clip": ident}
            return None
    return None


def apply_freeform_area(canvas: QWidget, start: QPoint, end: QPoint, op: str) -> None:
    """MG11 [DÖNTÉS 8]: the rectangle in the canvas's coordinates to its own selection (the
    marquee's card rule; one ``project.select``)."""
    select_area = getattr(canvas, "select_area", None)
    if callable(select_area):
        select_area(QRectF(QPointF(canvas.mapFromGlobal(start)), QPointF(canvas.mapFromGlobal(end))), op)


def apply_area(view: QAbstractItemView, start: QPoint, end: QPoint, op: str) -> None:
    """Select the rows under the rectangle through the view's own selection model, so the
    panel's selection logic (its ``mediaBrowser.select`` / ``project.select``) runs as for a rubber
    band, once for the whole rectangle."""
    model = view.model()
    selection_model = view.selectionModel()
    if model is None or selection_model is None:
        return
    viewport = view.viewport()
    rect = QRect(viewport.mapFromGlobal(start), viewport.mapFromGlobal(end)).normalized()
    selection = QItemSelection()
    for index in _area_rows(view):
        if view.visualRect(index).intersects(rect):
            selection.select(index, index)
    flags = {
        "select": QItemSelectionModel.SelectionFlag.ClearAndSelect,
        "add": QItemSelectionModel.SelectionFlag.Select,
        "deselect": QItemSelectionModel.SelectionFlag.Deselect,
    }.get(op)
    if flags is None:
        return
    selection_model.select(selection, flags | QItemSelectionModel.SelectionFlag.Rows)


def _lines(frame: dict[str, Any]) -> list[str]:
    lines: list[str] = []
    if frame.get("cancelled"):
        lines.append(tr("Cancelled"))
    direction = frame.get("direction")
    if isinstance(direction, str) and direction:
        lines.append(gesture_word("direction", direction))
    hint = frame.get("hint")
    if isinstance(hint, str) and hint:
        lines.append(hint)
    error = frame.get("error")
    if isinstance(error, str) and error:
        lines.append(tr(error))
    return lines


# G3: the gestures only a touchpad or touch screen makes (no mouse stroke has these ids)
NATIVE_GESTURE_IDS = ("native.pinch.in", "native.pinch.out", "native.rotate.left", "native.rotate.right")

# G3: a touchpad is not always listed as a device; a gesture that arrived proves it
seen_native_gesture = False

# G5: a tablet may appear only after the pen first touches it (Wayland); an event proves it
seen_tablet = False
seen_tablet_pressure = False

_TABLET_KINDS = frozenset(
    {
        QInputDevice.DeviceType.Stylus,
        QInputDevice.DeviceType.Airbrush,
        QInputDevice.DeviceType.Puck,
    }
)


def gesture_capabilities() -> tuple[bool, bool]:
    """(touch screen, touchpad gestures) as Qt reports them; nothing is assumed."""
    kinds = {device.type() for device in QInputDevice.devices()}
    return (
        QInputDevice.DeviceType.TouchScreen in kinds,
        seen_native_gesture or QInputDevice.DeviceType.TouchPad in kinds,
    )


def tablet_capabilities() -> tuple[bool, bool]:
    """(tablet present, pressure reported) as Qt reports them.

    A missing tablet or a tablet that does not report pressure stays false. Pressure is
    never filled in from a mouse or from a default of 0 or 1 (G5, plan 8.2).
    """
    present = seen_tablet
    pressure = seen_tablet_pressure
    try:
        devices = list(QInputDevice.devices())
    except Exception:  # a failing Qt list must not crash the settings page (R2.1)
        devices = []
    for device in devices:
        try:
            kind = device.type()
            has_pressure = device.hasCapability(QInputDevice.Capability.Pressure)
        except Exception:
            continue
        if kind in _TABLET_KINDS or has_pressure:
            present = True
            if has_pressure:
                pressure = True
    if not present:
        return False, False
    return True, pressure


def _permille(value: float) -> int:
    return round(max(-1_000_000.0, min(1_000_000.0, value)) * 1000) if value == value else 0


@dataclass
class TouchSum:
    """What a gesture moved: scale change (1.0 = doubled), degrees clockwise, pixels."""

    fingers: int = 0
    zoom: float = 0.0
    rotate: float = 0.0
    pan: QPointF = field(default_factory=QPointF)


@dataclass
class TouchFingers:
    total: TouchSum = field(default_factory=TouchSum)
    base: dict[int, QPointF] = field(default_factory=dict)
    at: QPointF = field(default_factory=QPointF)

    def add(self, points: dict[int, QPointF]) -> bool:
        """Measure the fingers against where they started; True when the second one arrives."""
        if len(points) < 2:
            return False
        if len(points) > self.total.fingers:  # one more finger: measure from here
            second = self.total.fingers < 2
            self.total = TouchSum(fingers=len(points))
            self.base = dict(points)
            self.at = _centre(points)
            return second
        if points.keys() != self.base.keys():
            return False  # fingers are lifting: keep the last measure
        start, now = _centre(self.base), _centre(points)
        self.total.pan = now - start
        first, second_id = sorted(self.base)[:2]
        before = QLineF(self.base[first], self.base[second_id])
        after = QLineF(points[first], points[second_id])
        if before.length() > 1:
            self.total.zoom = after.length() / before.length() - 1
            # QLineF angles run counter-clockwise on screen
            self.total.rotate = (before.angle() - after.angle() + 180) % 360 - 180
        return False


def _centre(points: dict[int, QPointF]) -> QPointF:
    total = QPointF()
    for p in points.values():
        total += p
    return total / len(points)


class GestureLayer(QObject):
    """Follows the window size, and feeds the engine only while gestures are armed.

    Armed is off until the user turns it on. While it is off, mouse events are left
    alone, so the timeline and the monitors keep their own behaviour.
    """

    def __init__(self, window: QWidget, engine: Any) -> None:
        super().__init__(window)
        self._window = window
        self._engine = engine
        self._labels: dict[str, str] = {}
        self._labels_language = ""
        self._hud = GestureHud(window)
        self._armed = False
        self._down: set[int] = set()
        self._claims: set[int] = set()
        self._area: tuple[QWidget, QPoint] | None = None
        self._release_at = QPoint()
        # MG5 §2.10 exception (István, 2026-12-01; V-12): GUI buttons in window combinations.
        self._probe_codes: set[int] = set()
        self._button_claims: set[int] = set()
        self._probe: tuple[QWidget, QPoint] | None = None
        self._consumed: set[int] = set()
        self._gui_held: QWidget | None = None
        self._gui_last = QPoint()
        self._synthetic = False
        # MG6: the widget whose engine reply named ``_button_claims`` (a claim is valid only there)
        self._claims_widget: str | None = None
        # MG6: the last mouse event reported, and the widgets it went to, so the copy Qt sends to
        # a parent (propagation) or to the window's own filter is not reported again
        self._last_key: tuple[object, ...] | None = None
        self._last_chain: list[QWidget] = []
        self._gesture: TouchSum | None = None  # G3: the running touchpad gesture
        self._fingers: TouchFingers | None = None  # G3: the running touch screen sequence
        self._last_tablet: TabletSample | None = None  # G5: last validated pen sample
        self._last_mouse: TabletSample | None = None  # G5: mouse fallback, never measured pressure
        window.installEventFilter(self)
        app = QApplication.instance()
        if app is not None:
            app.installEventFilter(self)
        self.refresh()
        if window.isActiveWindow():
            self._window_state("activate")

    @property
    def hud(self) -> GestureHud:
        return self._hud

    def refresh(self) -> None:
        self._engine.execute("surface.gesture.inspect", {}, on_reply=self._inspected, on_error=lambda _m: None)

    def show_frame(self, frame: dict[str, Any] | None) -> None:
        self._hud.set_frame(self._named(frame))

    def _command_labels(self) -> dict[str, str]:
        """Command id → its translated name, from the window's own command list (the one the
        Control Surfaces page offers); kept until the language changes."""
        if self._labels_language != TR.language:
            source = getattr(self._window, "surface_commands", None)
            try:
                rows = source() if callable(source) else []
            except Exception:  # a window still being built: the ids show
                rows = []
            self._labels = {str(row[0]): str(row[1]) for row in rows if isinstance(row, (tuple, list)) and len(row) >= 2}
            self._labels_language = TR.language if self._labels else ""
        return self._labels

    def _named(self, frame: dict[str, Any] | None) -> dict[str, Any] | None:
        """The frame with the action hint shown as the command's name, not its id."""
        hint = frame.get("hint") if isinstance(frame, dict) else None
        if not isinstance(frame, dict) or not isinstance(hint, str) or not hint:
            return frame
        label = self._command_labels().get(hint)
        return {**frame, "hint": label} if label else frame

    # ----- G3: touchpad and touch screen gestures (recognised by the engine) -----
    def _native(self, event: QNativeGestureEvent) -> None:
        global seen_native_gesture
        seen_native_gesture = True
        kind = event.gestureType()
        if kind == Qt.NativeGestureType.BeginNativeGesture:
            self._gesture = TouchSum(fingers=event.fingerCount())
            return
        total = self._gesture
        if total is None:
            return
        total.fingers = max(total.fingers, event.fingerCount())
        if kind == Qt.NativeGestureType.ZoomNativeGesture:
            total.zoom += event.value()
        elif kind == Qt.NativeGestureType.RotateNativeGesture:
            total.rotate += event.value()
        elif kind == Qt.NativeGestureType.PanNativeGesture:
            total.pan += event.delta()
        elif kind == Qt.NativeGestureType.EndNativeGesture:
            self._gesture = None
            self._send_gesture(total, event.globalPosition().toPoint())

    def _touch(self, event: QTouchEvent) -> None:
        """Two or more fingers on a touch screen; one finger stays Qt's synthesized mouse."""
        if event.device().type() != QInputDevice.DeviceType.TouchScreen:
            return
        kind = event.type()
        if kind == QEvent.Type.TouchBegin:
            self._fingers = TouchFingers()
        fingers = self._fingers
        if fingers is None:
            return
        if kind == QEvent.Type.TouchCancel:
            self._fingers = None
            return
        points = {p.id(): p.globalPosition() for p in event.points() if p.state() != QEventPoint.State.Released}
        if fingers.add(points):
            self._cancel_timeline_drag("touch")  # the first finger may have started one
        if kind == QEvent.Type.TouchEnd:
            self._fingers = None
            if fingers.total.fingers >= 2:
                self._send_gesture(fingers.total, fingers.at.toPoint())

    def _send_gesture(self, total: TouchSum, at: QPoint) -> None:
        app = QApplication.instance()
        if isinstance(app, QApplication) and (app.activeModalWidget() is not None or app.activePopupWidget() is not None):
            return
        widget = QApplication.widgetAt(at)
        self._send(
            {
                "op": "native",
                "fingers": total.fingers,
                "zoom": _permille(total.zoom),
                "rotate": _permille(total.rotate),
                "panX": round(total.pan.x()),
                "panY": round(total.pan.y()),
                "tNs": time.monotonic_ns(),
                "from": "window",
                "widget": _widget_name(widget) if widget is not None else "",
            }
        )

    def last_tablet_sample(self) -> TabletSample | None:
        return self._last_tablet

    def last_mouse_sample(self) -> TabletSample | None:
        return self._last_mouse

    def _tablet(self, event: QTabletEvent) -> None:
        """Collect a pen sample. The event stays unaccepted so the widget and Qt's mouse fallback keep it."""
        global seen_tablet, seen_tablet_pressure
        sample = sample_from_qt_tablet_event(event)
        if sample is None:
            return
        seen_tablet = True
        if sample.pressure is not None:
            seen_tablet_pressure = True
        self._last_tablet = sample

    def _mouse_fallback(self, event: QMouseEvent) -> None:
        """A real mouse never carries measured pressure; a synthesized pen-mouse is ignored."""
        if is_synthetic_mouse(event.source()):
            return
        pos = event.position()
        sample = sample_from_mouse(pos.x(), pos.y(), event.timestamp())
        if sample is not None:
            self._last_mouse = sample

    def _cancel_timeline_drag(self, reason: str) -> None:
        """IA-04 / IA-05: the Timeline owns drag cancel; this layer only forwards the gesture."""
        window = getattr(self, "_window", None)
        timeline = getattr(window, "timeline", None)
        canvas = getattr(timeline, "canvas", None)
        cancel = getattr(canvas, "cancel_drag", None)
        if callable(cancel):
            cancel(reason)

    def eventFilter(self, watched: QObject, event: QEvent) -> bool:
        # Qt can deliver this while the object is being constructed or destroyed.
        window = getattr(self, "_window", None)
        hud = getattr(self, "_hud", None)
        if not isinstance(window, QWidget) or not isinstance(hud, GestureHud) or not hasattr(self, "_down"):
            return False
        if watched is window and event.type() == QEvent.Type.Resize:
            hud.setGeometry(window.rect())
            return False
        # G5: observe tablet pressure even when gestures are off; never take the event
        if isinstance(event, QTabletEvent):
            self._tablet(event)
            return False
        if isinstance(event, QMouseEvent) and event.type() in (
            QEvent.Type.MouseButtonPress,
            QEvent.Type.MouseMove,
            QEvent.Type.MouseButtonRelease,
        ):
            self._mouse_fallback(event)
        if watched is window and event.type() == QEvent.Type.WindowActivate:
            # MG6: arming and new combinations made while the window was inactive (Preferences)
            # reach the layer when it is active again, not only at start
            self.refresh()
            # MG7 E7 (plan 3.6, decision 6/6): the evdev path counts only while a CFA4 window is
            # active; the engine is fail-closed until this arrives, armed or not
            self._window_state("activate")
            return False
        if watched is window and event.type() == QEvent.Type.WindowDeactivate and not self._armed:
            # MG7 E7: the armed path below sends ``focus`` as before; unarmed only the signal
            self._window_state("focus")
            self._cancel_timeline_drag("window")
            return False
        if event.type() == QEvent.Type.KeyPress and watched is window:
            key = getattr(event, "key", lambda: None)()
            if key == Qt.Key.Key_Escape:
                # IA-04: Timeline drag cancel does not depend on an armed gesture or ``_down``.
                self._cancel_timeline_drag("escape")
                if self._armed and not self._synthetic and self._down:
                    self._send({"op": "cancel", "from": "window", "tNs": time.monotonic_ns()})
                    self._down.clear()
                    self._claims.clear()
            return False
        if not self._armed or self._synthetic:
            return False
        if event.type() == QEvent.Type.WindowDeactivate and watched is window:
            self._send({"op": "focus", "from": "window", "tNs": time.monotonic_ns()})
            self._down.clear()
            self._reset()
            self._cancel_timeline_drag("window")
            return False
        if isinstance(watched, QWindow):  # once per event, whichever widget is under the fingers
            if isinstance(event, QNativeGestureEvent):
                self._native(event)
                return False
            if isinstance(event, QTouchEvent):
                self._touch(event)
                return False
        if isinstance(event, QWheelEvent):
            return self._wheel(watched, event)
        if not isinstance(event, QMouseEvent):
            return False
        if self._repeated(watched, event):
            return False
        if self._gui_window(watched, event):
            return True
        self._observe(watched, event)
        return False

    def _repeated(self, watched: QObject, event: QMouseEvent) -> bool:
        """MG6: True for the copy of the last reported event that Qt hands to a parent widget
        (an ignored press, move or release propagates) or to the window's own filter. The first
        delivery, to the widget under the pointer, is the one reported (as in MG4)."""
        point = event.globalPosition()
        key: tuple[object, ...] = (
            qt_int(event.type()),
            qt_int(event.button()),
            qt_int(event.buttons()),
            qt_int(event.modifiers()),
            point.x(),
            point.y(),
            event.timestamp(),
        )
        if key == self._last_key and any(watched is widget for widget in self._last_chain):
            return True
        self._last_key = key
        self._last_chain = _views(watched)
        return False

    def _reset(self) -> None:
        self._claims.clear()
        self._button_claims.clear()
        self._consumed.clear()
        self._probe = None
        self._gui_held = None

    def _gui_window(self, watched: QObject, event: QMouseEvent) -> bool:
        """MG5 §2.10 exception (István, 2026-12-01; V-12). A primary press that may start a
        configured combination is reported as a probe and still goes to the panel. A press the
        engine claimed (it completes a two-button combination in the active context) is taken
        from the panel; once the primary joins a combination, the panel sees no more moves and
        gets its release at the last point it saw. Returns True to consume the event.
        Without a configured combination nothing here applies, and the MG4 path is unchanged."""
        kind = event.type()
        code = qt_int(event.button())
        primary = qt_int(Qt.MouseButton.LeftButton)
        gui_codes = (primary, qt_int(Qt.MouseButton.RightButton), qt_int(Qt.MouseButton.MiddleButton))
        if kind == QEvent.Type.MouseButtonDblClick:
            return code in self._consumed or (code == primary and self._gui_held is not None)
        if kind == QEvent.Type.MouseMove:
            if self._gui_held is not None:
                self._send(self._sample("move", event, 0, watched))
                return True
            if self._probe is not None and not self._down:
                self._gui_last = event.globalPosition().toPoint()
            return False
        if kind == QEvent.Type.MouseButtonPress:
            if code in self._down or (code == primary and self._probe is not None):
                return False  # the same press, propagated to a parent
            if self._claimable(watched, event, code):
                body = self._sample("press", event, code, watched)
                body["claimed"] = True
                body["conflict"] = False
                if self._probe is not None:
                    self._gui_held, _start = self._probe
                    self._probe = None
                    self._down.add(primary)
                self._down.add(code)
                self._send(body)
                if code in gui_codes:
                    self._consumed.add(code)
                    event.accept()
                    return True
                return False
            if code == primary and not self._down and primary in self._probe_codes and self._probe_ok(watched, event):
                global_pos = event.globalPosition().toPoint()
                body = self._sample("press", event, code, watched)
                body["probe"] = True
                target = target_at(watched, global_pos)
                if target is not None:
                    body["target"] = target
                view = _area_view(watched)
                self._area = (view, global_pos) if view is not None else None
                if isinstance(watched, QWidget):
                    self._probe = (watched, global_pos)
                    self._gui_last = global_pos
                    self._send_probe(body)
            return False
        if kind != QEvent.Type.MouseButtonRelease:
            return False
        if code in self._consumed:
            self._consumed.discard(code)
            self._release(event, code, watched)
            return True
        if code == primary and self._gui_held is not None:
            grab = self._gui_held
            self._gui_held = None
            self._release(event, code, watched)
            local = QPointF(grab.mapFromGlobal(self._gui_last))
            synthetic = QMouseEvent(
                QEvent.Type.MouseButtonRelease,
                local,
                QPointF(self._gui_last),
                Qt.MouseButton.LeftButton,
                event.buttons() & ~Qt.MouseButton.LeftButton,
                event.modifiers(),
            )
            self._synthetic = True
            try:
                QApplication.sendEvent(grab, synthetic)
            finally:
                self._synthetic = False
            return True
        if code == primary and self._probe is not None and primary not in self._down:
            self._probe = None
            self._area = None
            self._send_probe(self._sample("release", event, code, watched))
        return False

    def _release(self, event: QMouseEvent, code: int, watched: QObject) -> None:
        self._down.discard(code)
        self._release_at = event.globalPosition().toPoint()
        body = self._sample("release", event, code, watched)
        if not self._down:
            self._reset()
        self._send(body)

    def _probe_ok(self, watched: QObject, event: QMouseEvent) -> bool:
        return qt_int(event.modifiers()) == 0 and not _conflicts(watched, event, 0)

    def _claimable(self, watched: QObject, event: QMouseEvent, code: int) -> bool:
        if code == 0 or code not in self._button_claims or not (self._down or self._probe is not None):
            return False
        if not self._probe_ok(watched, event):
            return False
        if _widget_name(watched) != self._claims_widget:
            return False  # MG6: the claims were named for another panel (another context)
        if self._probe is not None:
            moved = (event.globalPosition().toPoint() - self._probe[1]).manhattanLength()
            if moved > QApplication.startDragDistance():
                return False  # the panel is already dragging with the primary
        return True

    def _send_probe(self, body: dict[str, Any]) -> None:
        widget = str(body.get("widget") or "")
        self._engine.execute(
            "surface.gesture.sample",
            body,
            on_reply=lambda state, binary: self._probed(state, binary, widget),
            on_error=lambda _m: None,
        )

    def _probed(self, state: Any, _binary: Any, widget: str | None = None) -> None:
        if isinstance(state, dict):
            self._armed = bool(state.get("armed"))
            self._read_codes(state, widget)

    def _read_codes(self, state: dict[str, Any], widget: str | None) -> None:
        """``probeCodes`` hold anywhere; ``buttonClaims`` only for the widget of the sample they
        answer (MG6: a claim named for one panel is not used over another)."""
        for key, store in (("probeCodes", self._probe_codes), ("buttonClaims", self._button_claims)):
            values = state.get(key)
            if key == "buttonClaims" and widget is None:
                continue
            if isinstance(values, list):
                store.clear()
                store.update(value for value in values if isinstance(value, int) and not isinstance(value, bool))
                if key == "buttonClaims":
                    self._claims_widget = widget

    def _observe(self, watched: QObject, event: QMouseEvent) -> None:
        kind = event.type()
        code = qt_int(event.button())
        # A double-click, the menu button and the middle button stay with the panels.
        # The sample is only a report: this filter never accepts the event.
        if kind == QEvent.Type.MouseButtonDblClick:
            self._send(self._sample("cancel", event, code, watched))
            self._down.clear()
            return
        primary = qt_int(Qt.MouseButton.LeftButton)
        if kind == QEvent.Type.MouseButtonPress and code not in (0, primary):
            body = self._sample("press", event, code, watched)
            if not self._down:
                # MG5: the stroke starts here, so the object under the pointer is its target.
                global_pos = event.globalPosition().toPoint()
                target = target_at(watched, global_pos)
                if target is not None:
                    body["target"] = target
                view = _area_view(watched)
                self._area = (view, global_pos) if view is not None else None
            self._down.add(code)
            self._send(body)
        elif kind == QEvent.Type.MouseButtonRelease and code in self._down:
            self._down.discard(code)
            self._release_at = event.globalPosition().toPoint()
            if not self._down:
                self._reset()
            self._send(self._sample("release", event, code, watched))
        elif kind == QEvent.Type.MouseMove and self._down:
            self._send(self._sample("move", event, 0, watched))

    def _sample(self, op: str, event: QMouseEvent, code: int, watched: QObject) -> dict[str, Any]:
        # MG6 D2 (István, 2026-12-01): window coordinates, the HUD's own, so the trail is drawn
        # where the pointer went and not shifted by the panel's place in the window
        pos = self._window.mapFromGlobal(event.globalPosition())
        # Qt's modifier flags do not fit the engine's u8. A modified click stays with the widget.
        modified = qt_int(event.modifiers()) != 0
        body: dict[str, Any] = {
            "op": op,
            "x": int(pos.x()),
            "y": int(pos.y()),
            "tNs": time.monotonic_ns(),
            "from": "window",
            "modifiers": 0,
            "widget": _widget_name(watched),
            "conflict": _conflicts(watched, event, code) or modified,
        }
        if op not in ("move", "cancel"):
            body["code"] = code
        return body

    def _wheel(self, watched: QObject, event: QWheelEvent) -> bool:
        """Take the wheel only while a gesture button is down and the engine claimed the held
        buttons with these modifiers. Otherwise the panel scrolls and zooms as before (V-12)."""
        if not self._down:
            return False
        modifiers = engine_modifiers(event.modifiers())
        if modifiers not in self._claims:
            return False
        app = QApplication.instance()
        if isinstance(app, QApplication) and (app.activeModalWidget() is not None or app.activePopupWidget() is not None):
            return False
        delta = event.angleDelta()
        self._send(
            {
                "op": "wheel",
                "dx": int(delta.x()),
                "dy": int(delta.y()),
                "tNs": time.monotonic_ns(),
                "from": "window",
                "modifiers": modifiers,
                "widget": _widget_name(watched),
            }
        )
        event.accept()
        return True

    def _send(self, body: dict[str, Any]) -> None:
        widget = body.get("widget")
        name = str(widget) if isinstance(widget, str) else None
        self._engine.execute(
            "surface.gesture.sample",
            body,
            on_reply=lambda state, binary: self._sampled(state, binary, name),
            on_error=lambda _m: None,
        )

    def _window_state(self, op: str) -> None:
        """MG7 E7: ``activate`` or ``focus`` for the window-active gate of the evdev path."""
        self._engine.execute(
            "surface.gesture.sample",
            {"op": op, "from": "window", "tNs": time.monotonic_ns()},
            on_reply=None,
            on_error=lambda _m: None,
        )

    def _inspected(self, state: Any, _binary: Any) -> None:
        if isinstance(state, dict):
            self._armed = bool(state.get("armed"))
            self._read_codes(state, None)
            frame = state.get("hudFrame")
            self.show_frame(frame if isinstance(frame, dict) else None)

    def _sampled(self, state: Any, _binary: Any, widget: str | None = None) -> None:
        if isinstance(state, dict):
            self._armed = bool(state.get("armed"))
            self._read_codes(state, widget)
            claims = state.get("wheelClaims")
            if isinstance(claims, list) and self._down:
                self._claims = {value for value in claims if isinstance(value, int) and not isinstance(value, bool)}
            area = state.get("area")
            if isinstance(area, dict) and self._area is not None:
                view, start = self._area
                self._area = None
                op = str(area.get("op") or "")
                if isinstance(view, QAbstractItemView):
                    apply_area(view, start, self._release_at, op)
                else:
                    apply_freeform_area(view, start, self._release_at, op)
            frame = state.get("hudFrame")
            self.show_frame(frame if isinstance(frame, dict) else None)
