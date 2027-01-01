"""Effect Controls for a selected transition, as egui's (``transition_controls.rs``): Duration,
Alignment, Reverse and the transition's own settings on the left, its own timeline on the right of
the divider (a time ruler over the cut, the outgoing clip A above, the transition, the incoming
clip B below, the cut and the playhead).

Duration reads and takes timecode, a frame count or a calculation in frames, and scrubs like a
hot number. Dragging the transition's middle in its timeline slides it over the cut, dragging one
of its ends changes its duration from that end (the Timeline's rules, applied by the engine);
clicking or dragging the ruler moves the playhead. Every change is one ``sequence.setTransition``
and a drag or a scrub is one undo step. Dragging the cut line where it crosses the transition moves
the cut and the transition together (one ``timeline.roll`` on release: the clips' In and Out points
change and the sequence keeps its length). The engine describes it with ``transitions.inspect``.

A transition drawn through its own mask (Mask Reveal, F10-C20a) also lists its masks: create an
ellipse or a rectangle, select one to edit it on the Program monitor, invert it, set its Feather and
Expansion, or delete it (``masks.*`` with ``transition``).
"""

from __future__ import annotations

import math
from typing import Any

from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QColor, QFont, QMouseEvent, QPainter, QPaintEvent, QPen, QPolygonF, QStandardItemModel
from PySide6.QtWidgets import (
    QCheckBox,
    QComboBox,
    QFrame,
    QGridLayout,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QPushButton,
    QScrollArea,
    QToolButton,
    QVBoxLayout,
    QWidget,
)

from .. import theme
from ..hot_number import HotSpin
from ..interaction.color import get_color, next_color_gesture
from ..i18n import N_, tr
from ..timecode import TICKS_PER_SECOND, format_timecode
from .effect_controls import (
    Divider,
    as_int,
    color_to_qcolor,
    finite,
    qcolor_to_value,
    ruler_steps,
    snap_frame,
)
from .timeline import duration_frames
from ..design import content
from ..design import scale

RULER_H = 24
BAR_H = 18
EDGE_PX = 7.0  # how far into the transition from either end a press grabs that end
CUT_PX = 3.0  # how far either side of the cut line a press over the transition grabs the cut
ALIGNMENTS = (("center", N_("Center at Cut")), ("start", N_("Start at Cut")), ("end", N_("End at Cut")))


class DurationSpin(HotSpin):
    """A duration in frames shown as timecode; typed: frames, timecode or a calculation."""

    frame = 1  # ticks a frame; class-wide first, as the base class formats while it is set up
    drop = False

    def __init__(self, parent: QWidget) -> None:
        super().__init__(parent, 1, 1e7, 0, 0.25)

    def textFromValue(self, v: float) -> str:
        return format_timecode(round(v) * self.frame, self.frame, self.drop)

    def _typed(self, text: str) -> float | None:
        v = duration_frames(text, round(self.value()), self.frame, self.drop)
        return None if v is None else float(max(self.minimum(), min(self.maximum(), v)))


class TransitionLane(QWidget):
    """The transition's own timeline: ruler, clip A, the transition, clip B, the cut, the playhead."""

    def __init__(self, view: TransitionControls) -> None:
        super().__init__(view)
        self.view = view
        self.setObjectName("effectControls.transition.timeline")
        self.setMouseTracking(True)
        self.setMinimumWidth(scale.px(30))
        self._drag: dict[str, Any] | None = None
        self._seeking = False

    # ----- geometry -----
    def span_of_view(self) -> tuple[int, int]:
        """The cut with one and a half times the transition's duration either side; held still
        while a drag changes the transition under it."""
        if self._drag is not None:
            view: tuple[int, int] = self._drag["view"]
            return view
        d = self.view.data or {}
        frame = max(1, as_int(d.get("frame"), 1))
        half = max(as_int(d.get("duration")), frame, 1) * 3 // 2
        cut = as_int(d.get("cut"))
        return cut - half, cut + half

    def lane(self) -> QRectF:
        return QRectF(4, 4, max(1.0, self.width() - 10.0), max(1.0, self.height() - 10.0))

    def x_of(self, t: int) -> float:
        lane, (v0, v1) = self.lane(), self.span_of_view()
        f = max(-100.0, min(100.0, (t - v0) / max(1, v1 - v0)))
        return lane.left() + f * lane.width()

    def tick_at(self, x: float) -> int:
        lane, (v0, v1) = self.lane(), self.span_of_view()
        return v0 + round((x - lane.left()) / max(1.0, lane.width()) * (v1 - v0))

    def ruler_rect(self) -> QRectF:
        lane = self.lane()
        return QRectF(lane.left(), lane.top(), lane.width(), RULER_H)

    def row_rect(self, i: int) -> QRectF:
        lane = self.lane()
        return QRectF(lane.left(), lane.top() + RULER_H + 4 + i * (BAR_H + 2), lane.width(), BAR_H)

    def clip_rect(self, key: str) -> QRectF | None:
        """Clip ``a`` (outgoing) or ``b`` (incoming), inside the lane."""
        c = (self.view.data or {}).get(key)
        if not isinstance(c, dict):
            return None
        lane, r = self.lane(), self.row_rect(0 if key == "a" else 2)
        x0, x1 = max(lane.left(), self.x_of(as_int(c.get("start")))), min(lane.right(), self.x_of(as_int(c.get("end"))))
        return QRectF(x0, r.top(), x1 - x0, r.height()) if x1 > x0 else None

    def span_rect(self) -> QRectF:
        d = self.view.data or {}
        start = as_int(d.get("start"))
        x0, x1 = self.x_of(start), self.x_of(start + as_int(d.get("duration")))
        r = self.row_rect(1)
        return QRectF(x0, r.top(), max(1.0, x1 - x0), r.height())

    def cut_x(self) -> float:
        """Where the cut line is drawn: moved by a cut drag until it is released."""
        d = self.view.data or {}
        moved = self._drag["delta"] if self._drag is not None and self._drag.get("edge") == "cut" else 0
        return self.x_of(as_int(d.get("cut")) + moved)

    def cut_rect(self) -> QRectF | None:
        """The cut line where it crosses the transition, between two clips (a one-sided transition
        has no cut to move)."""
        d = self.view.data or {}
        if not isinstance(d.get("a"), dict) or not isinstance(d.get("b"), dict):
            return None
        x, r0, r2 = self.cut_x(), self.row_rect(0), self.row_rect(2)
        return QRectF(x - CUT_PX, r0.top(), 2 * CUT_PX, r2.bottom() - r0.top())

    def edge_at(self, x: float) -> str:
        """The end a press at ``x`` grabs ("in", "out") or "" for the middle."""
        span = self.span_rect()
        zone = min(EDGE_PX, span.width() / 3)
        return "in" if x < span.left() + zone else "out" if x > span.right() - zone else ""

    # ----- painting -----
    def paintEvent(self, _e: QPaintEvent) -> None:
        d = self.view.data
        if not d:
            return
        p = QPainter(self)
        t = theme.current()
        lane = self.lane()
        p.setClipRect(lane)
        p.fillRect(lane, t.c("tl_bg"))
        self._paint_ruler(p, d, t)
        small = QFont(self.font())
        small.setPointSizeF(max(float(scale.MIN_PT), small.pointSizeF() * 0.8))
        p.setFont(small)
        for key in ("a", "b"):
            r = self.clip_rect(key)
            if r is None:
                continue
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(t.c("clip_bar_bg"))
            p.drawRoundedRect(r, 2, 2)
            p.setPen(t.c("text"))
            p.drawText(r.adjusted(4, 0, -2, 0), Qt.AlignmentFlag.AlignVCenter | Qt.AlignmentFlag.AlignLeft,
                       str((d.get(key) or {}).get("name") or ""))
        span = self.span_rect()
        p.fillRect(span, QColor(*content.TRANSITION_SCRIM))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.setPen(QPen(t.c("accent"), 2))
        p.drawRect(span.adjusted(1, 1, -1, -1))
        if span.width() > 30:
            p.setPen(t.c("text"))
            p.drawText(span.adjusted(5, 0, -2, 0), Qt.AlignmentFlag.AlignVCenter | Qt.AlignmentFlag.AlignLeft,
                       tr(str(d.get("name") or "")))
        cx = self.cut_x()
        dragging_cut = self._drag is not None and self._drag.get("edge") == "cut"
        p.setPen(QPen(t.c("accent") if dragging_cut else t.c("text_dim"), 2 if dragging_cut else 1))
        p.drawLine(QPointF(cx, self.row_rect(0).top()), QPointF(cx, self.row_rect(2).bottom()))
        v0, v1 = self.span_of_view()
        ph = as_int(d.get("playhead"), v0 - 1)
        if v0 <= ph <= v1:
            x, ruler = self.x_of(ph), self.ruler_rect()
            top, tip = ruler.bottom() - 13, ruler.bottom()
            p.setRenderHint(QPainter.RenderHint.Antialiasing)
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(t.c("playhead"))
            p.drawPolygon(QPolygonF([QPointF(x - 5, top), QPointF(x + 5, top), QPointF(x + 5, tip - 5), QPointF(x, tip),
                                     QPointF(x - 5, tip - 5)]))
            p.setPen(QPen(t.c("playhead"), 1))
            p.drawLine(QPointF(x, tip), QPointF(x, lane.bottom()))

    def _paint_ruler(self, p: QPainter, d: dict[str, Any], t: Any) -> None:
        ruler = self.ruler_rect()
        v0, v1 = self.span_of_view()
        frame = max(1, as_int(d.get("frame"), 1))
        drop = bool(d.get("dropFrame"))
        frame_px = ruler.width() * frame / max(1, v1 - v0)
        steps = [s for s in ruler_steps(round(TICKS_PER_SECOND / frame)) if s > 0]
        label_step = next((s for s in steps if s * frame_px >= 80), None)
        minor = next((s for s in steps if s * frame_px >= 8 and (label_step is None or label_step % s == 0)), None)
        f0, f1 = v0 // frame, v1 // frame
        small = QFont(self.font())
        small.setPointSizeF(max(float(scale.MIN_PT), small.pointSizeF() * 0.8))
        p.setFont(small)
        base = ruler.bottom() - 1
        for step, h, labelled in ((minor, 3, False), (label_step, 7, True)):
            if step is None:
                continue
            f = f0 // step * step
            for _ in range(4096):  # a step is at least 8 px wide; the cap is for damaged numbers
                if f > f1:
                    break
                x = self.x_of(f * frame)
                p.setPen(t.c("tl_ruler_tick"))
                p.drawLine(QPointF(x, base - h), QPointF(x, base))
                if labelled and f >= 0:
                    p.setPen(t.c("tl_ruler_text"))
                    text = format_timecode(f * frame, frame, drop)
                    p.drawText(QPointF(x - p.fontMetrics().horizontalAdvance(text) / 2, ruler.top() + 11), text)
                f += step

    # ----- mouse -----
    def mousePressEvent(self, e: QMouseEvent) -> None:
        d = self.view.data
        if not d or e.button() != Qt.MouseButton.LeftButton:
            return
        pos = e.position()
        if self.ruler_rect().contains(pos):
            self._seeking = True
            self._seek(pos.x())
        elif (cut := self.cut_rect()) is not None and cut.contains(pos):
            # the cut line over the transition: moves the cut and the transition together, as
            # Premiere's "Move a cut and transition together" (one timeline.roll on release)
            self._drag = {"edge": "cut", "x": pos.x(), "view": self.span_of_view(), "delta": 0}
        elif self.span_rect().contains(pos):
            self._drag = {"edge": self.edge_at(pos.x()), "x": pos.x(), "view": self.span_of_view(), "delta": 0,
                          "start": as_int(d.get("start")), "duration": as_int(d.get("duration")), "begun": False}

    def mouseMoveEvent(self, e: QMouseEvent) -> None:
        pos = e.position()
        if self._seeking:
            self._seek(pos.x())
            return
        drag = self._drag
        if drag is None:
            if (cut := self.cut_rect()) is not None and cut.contains(pos):
                self.setCursor(Qt.CursorShape.SplitHCursor)
            elif self.span_rect().contains(pos):
                self.setCursor(Qt.CursorShape.SizeHorCursor if self.edge_at(pos.x()) else Qt.CursorShape.OpenHandCursor)
            else:
                self.unsetCursor()
            return
        frame = max(1, as_int((self.view.data or {}).get("frame"), 1))
        v0, v1 = drag["view"]
        delta = round((pos.x() - drag["x"]) / max(1.0, self.lane().width()) * (v1 - v0) / frame) * frame
        if delta == drag["delta"]:
            return
        drag["delta"] = delta
        if drag["edge"] == "cut":
            self.update()  # the cut line follows; the edit is made on release
            return
        self.view.send({"drag": {"edge": drag["edge"] or None, "delta": delta, "start": drag["start"],
                                 "duration": drag["duration"]}, "merge": True, "begin": not drag["begun"]})
        drag["begun"] = True

    def mouseReleaseEvent(self, _e: QMouseEvent) -> None:
        self._seeking = False
        drag, self._drag = self._drag, None
        d = self.view.data or {}
        if drag is not None and drag["edge"] == "cut" and drag["delta"]:
            a, b = d.get("a") or {}, d.get("b") or {}
            self.view.panel.command.emit("timeline.roll", {"left": a.get("clip"), "right": b.get("clip"), "delta": drag["delta"]})
        self.update()

    def _seek(self, x: float) -> None:
        d = self.view.data or {}
        lane = self.lane()
        t = self.tick_at(max(lane.left(), min(x, lane.right())))
        t = max(0, snap_frame(t, max(1, as_int(d.get("frame"), 1))))
        if d.get("playhead") != t:
            d["playhead"] = t  # shown at once; the engine's playhead follows
            self.view.panel.seek.emit(t)
            self.update()


class TransitionControls(QWidget):
    """The transition view of Effect Controls: its settings, the divider, its timeline."""

    def __init__(self, panel: Any) -> None:
        super().__init__(panel)
        self.panel = panel
        self.setObjectName("effectControls.transition")
        self.data: dict[str, Any] | None = None
        self._shape: tuple[Any, ...] | None = None
        self.params: dict[str, Any] = {}  # param id -> its editor(s)
        self.mask_rows: dict[int, dict[str, Any]] = {}  # mask index -> its editors
        self._mask_gesture = 0
        self.left = QWidget(self)
        left = QVBoxLayout(self.left)
        left.setContentsMargins(scale.px(10), scale.px(6), scale.px(10), scale.px(6))
        left.setSpacing(scale.px(4))
        self.title = QLabel(self.left)
        self.title.setObjectName("effectControls.transition.title")
        self.title.setStyleSheet(f"color: {theme.current().text_dim};")
        left.addWidget(self.title)
        self.scroll_area = QScrollArea(self.left)
        self.scroll_area.setWidgetResizable(True)
        self.scroll_area.setFrameShape(QFrame.Shape.NoFrame)
        self.scroll_area.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        left.addWidget(self.scroll_area, 1)
        self.divider = Divider(panel, self)
        self.divider.setObjectName("effectControls.transition.divider")
        self.lane = TransitionLane(self)
        layout = QHBoxLayout(self)
        layout.setContentsMargins(0, 0, 0, 0)
        layout.setSpacing(0)
        layout.addWidget(self.left)
        layout.addWidget(self.divider)
        layout.addWidget(self.lane, 1)
        self.duration = DurationSpin(self)
        self.duration.setObjectName("effectControls.transition.duration")
        self.duration.edited.connect(lambda v, begin: self.send({"frames": round(v), "merge": self.duration.merge, "begin": begin}))
        self.duration.cancelled.connect(self.cancel_gesture)
        self.alignment = QComboBox(self)
        self.alignment.setObjectName("effectControls.transition.alignment")
        for key, label in ALIGNMENTS:
            self.alignment.addItem(tr(label), key)
        self.alignment.addItem(tr("Custom Start"), "custom")
        self.alignment.activated.connect(self._align)
        self.reverse = QCheckBox(self)
        self.reverse.setObjectName("effectControls.transition.reverse")
        self.reverse.clicked.connect(lambda on: self.send({"reverse": bool(on)}))
        self.reset = QPushButton(tr("Reset"), self)
        self.reset.setObjectName("effectControls.transition.reset")
        self.reset.clicked.connect(lambda: self.send({"reset": True}))

    def set_split(self, width: int) -> None:
        self.left.setFixedWidth(width)
        self.lane.update()

    def send(self, params: dict[str, Any]) -> None:
        if self.data is not None:
            self.panel.command.emit("sequence.setTransition", {**params, "transition": self.data.get("transition")})

    def mask_cmd(self, command: str, params: dict[str, Any]) -> None:
        """A ``masks.*`` command on this transition's masks."""
        if self.data is not None:
            self.panel.command.emit(command, {**params, "transition": self.data.get("transition")})

    def _mask_edit(self, k: int, key: str, value: float, begin: bool, spin: HotSpin) -> None:
        if begin:
            self._mask_gesture += 1
        merge = spin.merge if isinstance(spin.merge, str) else f"transition-{key}-{k}-{self._mask_gesture}"
        self.mask_cmd("masks.set", {"mask": k, key: value, "merge": merge})

    def cancel_gesture(self, key: str) -> None:
        """Esc during a drag of a number: its edits are taken back."""
        self.panel.command.emit("history.cancelGesture", {"key": key})

    def _mask_select(self, k: int) -> None:
        row = self.mask_rows.get(k)
        if row is not None and row["selected"]:
            self.mask_cmd("masks.select", {"none": True})
        else:
            self.mask_cmd("masks.select", {"mask": k})

    def _align(self, index: int) -> None:
        key = self.alignment.itemData(index)
        if key in ("center", "start", "end") and self.data is not None and key != self.data.get("align"):
            self.send({"align": key})

    # ----- showing -----
    def show_transition(self, data: dict[str, Any]) -> None:
        self.data = data
        name = tr(str(data.get("name") or ""))
        self.title.setText(f"{data.get('sequenceName') or ''} · {name}")
        params = [p for p in data.get("params") or [] if isinstance(p, dict)]
        masks = [m for m in data.get("masks") or [] if isinstance(m, dict)] if data.get("takesMasks") else []
        shape = (data.get("transition"), data.get("effect"), tuple((p.get("id"), p.get("type")) for p in params),
                 bool(data.get("takesMasks")), tuple(str(m.get("name") or "") for m in masks))
        if shape != self._shape:
            self._shape = shape
            self._build(params, masks if data.get("takesMasks") else None)
        self.duration.frame = max(1, as_int(data.get("frame"), 1))
        self.duration.drop = bool(data.get("dropFrame"))
        self.duration.setMaximum(max(1, as_int(data.get("maxFrames"), 1)))
        self.duration.set_value(max(1, as_int(data.get("frames"), 1)))
        align = str(data.get("align") or "center")
        # Custom Start is shown, not chosen (it is where a dragged transition ends up)
        model = self.alignment.model()
        custom = model.item(self.alignment.findData("custom")) if isinstance(model, QStandardItemModel) else None
        if custom is not None:
            custom.setEnabled(align == "custom")
        self.alignment.setCurrentIndex(max(0, self.alignment.findData(align)))
        self.alignment.setEnabled(not data.get("oneSided"))
        self.reverse.setChecked(bool(data.get("reverse")))
        for p in params:
            self._show_param(p)
        for m in masks:
            self._show_mask(m)
        self.lane.update()

    def _build(self, params: list[dict[str, Any]], masks: list[dict[str, Any]] | None = None) -> None:
        old = self.scroll_area.takeWidget()
        for w in (self.duration, self.alignment, self.reverse, self.reset):
            w.setParent(self)
        if old is not None:
            old.deleteLater()
        self.params = {}
        self.mask_rows = {}
        column = QWidget()
        grid = QGridLayout(column)
        grid.setContentsMargins(0, 0, 0, 0)
        grid.setHorizontalSpacing(scale.px(14))
        grid.setVerticalSpacing(scale.px(4))
        row = 0

        def add(label: str, editor: QWidget) -> None:
            nonlocal row
            grid.addWidget(QLabel(label, column), row, 0)
            grid.addWidget(editor, row, 1, Qt.AlignmentFlag.AlignLeft)
            line = QFrame(column)
            line.setFrameShape(QFrame.Shape.HLine)
            line.setStyleSheet(f"color: {theme.current().separator};")
            grid.addWidget(line, row + 1, 0, 1, 2)
            row += 2

        add(tr("Duration"), self.duration)
        add(tr("Alignment"), self.alignment)
        add(tr("Reverse"), self.reverse)
        for p in params:
            editor = self._param_editor(p, column)
            if editor is not None:
                add(tr(str(p.get("label") or p.get("id") or "")), editor)
        if masks is not None:
            add(tr("Mask"), self._mask_tools(column))
            for m in masks:
                k = as_int(m.get("mask"))
                add(str(m.get("name") or ""), self._mask_row(column, k))
        grid.addWidget(self.reset, row, 0, 1, 2, Qt.AlignmentFlag.AlignLeft)
        grid.setRowStretch(row + 1, 1)
        grid.setColumnStretch(1, 1)
        self.scroll_area.setWidget(column)

    def _mask_tools(self, parent: QWidget) -> QWidget:
        tools = QWidget(parent)
        tools.setObjectName("effectControls.transition.maskTools")
        h = QHBoxLayout(tools)
        h.setContentsMargins(0, 0, 0, 0)
        h.setSpacing(scale.px(2))
        for text, kind, tip in (("◯", "ellipse", N_("Create ellipse mask")), ("▭", "rectangle", N_("Create 4-point polygon mask"))):
            b = QToolButton(tools)
            b.setObjectName(f"effectControls.transition.mask.{kind}")
            b.setText(text)
            b.setAutoRaise(True)
            b.setToolTip(tr(tip))
            b.clicked.connect(lambda _c=False, k=kind: self.mask_cmd("masks.add", {"shape": k}))
            h.addWidget(b)
        h.addStretch(1)
        return tools

    def _mask_row(self, parent: QWidget, k: int) -> QWidget:
        """One mask: select it (for the Program monitor), Inverted, Feather, Expansion, delete."""
        eid = f"effectControls.transition.mask.{k}"
        row = QWidget(parent)
        row.setObjectName(eid)
        h = QHBoxLayout(row)
        h.setContentsMargins(0, 0, 0, 0)
        h.setSpacing(scale.px(6))
        pick = QToolButton(row)
        pick.setObjectName(f"{eid}.select")
        pick.setText("⬚")
        pick.setCheckable(True)
        pick.setAutoRaise(True)
        pick.setToolTip(tr("Mask"))
        pick.clicked.connect(lambda _c=False: self._mask_select(k))
        inverted = QCheckBox(tr("Inverted"), row)
        inverted.setObjectName(f"{eid}.inverted")
        inverted.clicked.connect(lambda on: self.mask_cmd("masks.set", {"mask": k, "inverted": bool(on)}))
        feather = HotSpin(row, 0.0, 2000.0, 1, 0.5, "px")
        feather.setObjectName(f"{eid}.feather")
        feather.setToolTip(tr("Feather"))
        feather.edited.connect(lambda v, begin: self._mask_edit(k, "feather", v, begin, feather))
        feather.cancelled.connect(self.cancel_gesture)
        expansion = HotSpin(row, -10000.0, 10000.0, 1, 0.5, "px")
        expansion.setObjectName(f"{eid}.expansion")
        expansion.setToolTip(tr("Expansion"))
        expansion.edited.connect(lambda v, begin: self._mask_edit(k, "expansion", v, begin, expansion))
        expansion.cancelled.connect(self.cancel_gesture)
        delete = QToolButton(row)
        delete.setObjectName(f"{eid}.delete")
        delete.setText("✕")
        delete.setAutoRaise(True)
        delete.setToolTip(tr("Delete Mask"))
        delete.clicked.connect(lambda _c=False: self.mask_cmd("masks.remove", {"mask": k}))
        for w in (pick, inverted, feather, expansion, delete):
            h.addWidget(w)
        h.addStretch(1)
        self.mask_rows[k] = {"select": pick, "inverted": inverted, "feather": feather, "expansion": expansion, "selected": False}
        return row

    def _show_mask(self, m: dict[str, Any]) -> None:
        row = self.mask_rows.get(as_int(m.get("mask")))
        if row is None:
            return
        row["selected"] = m.get("selected") is True
        row["select"].setChecked(row["selected"])
        row["inverted"].setChecked(m.get("inverted") is True)
        row["feather"].set_value(finite(m.get("feather")))
        row["expansion"].set_value(finite(m.get("expansion")))

    def _param_editor(self, p: dict[str, Any], parent: QWidget) -> QWidget | None:
        pid = str(p.get("id") or "")
        eid = f"effectControls.transition.param.{pid}"
        kind = p.get("type")

        def number(lo: float, hi: float, decimals: int, speed: float, suffix: str, name: str) -> HotSpin:
            spin = HotSpin(parent, lo, hi, decimals, speed, suffix)
            spin.setObjectName(name)
            return spin

        editor: QWidget
        if kind == "float":
            lo, hi = finite(p.get("min"), -1e6), finite(p.get("max"), 1e6)
            soft = (finite(p.get("softMax"), hi) - finite(p.get("softMin"), lo)) / 200
            unit = str(p.get("unit") or "")
            editor = number(lo, hi, max(0, min(6, as_int(p.get("decimals"), 1))), max(0.001, soft), unit, eid)
            editor.edited.connect(lambda v, begin, pid=pid, s=editor: self.send({"params": {pid: v}, "merge": s.merge, "begin": begin}))
            editor.cancelled.connect(self.cancel_gesture)
        elif kind == "angle":
            editor = number(-1e6, 1e6, 1, 0.5, "°", eid)
            editor.edited.connect(lambda v, begin, pid=pid, s=editor: self.send({"params": {pid: v}, "merge": s.merge, "begin": begin}))
            editor.cancelled.connect(self.cancel_gesture)
        elif kind == "bool":
            editor = QCheckBox(parent)
            editor.setObjectName(eid)
            editor.clicked.connect(lambda on, pid=pid: self.send({"params": {pid: bool(on)}}))
        elif kind == "choice":
            editor = QComboBox(parent)
            editor.setObjectName(eid)
            for o in p.get("options") or []:
                editor.addItem(tr(str(o)))
            editor.activated.connect(lambda i, pid=pid: self.send({"params": {pid: i}}))
        elif kind == "text":
            # typed text (Text Reveal, F10-C20b): sent when editing finishes
            line = QLineEdit(parent)
            line.setObjectName(eid)
            line.setMinimumWidth(scale.px(160))
            line.editingFinished.connect(lambda pid=pid, line=line: self._send_text(pid, line))
            editor = line
        elif kind == "color":
            editor = QToolButton(parent)
            editor.setObjectName(eid)
            editor.setFixedSize(scale.px(36), scale.px(18))
            editor.clicked.connect(lambda _c=False, pid=pid: self._pick_color(pid))
        elif kind == "point":
            editor = QWidget(parent)
            h = QHBoxLayout(editor)
            h.setContentsMargins(0, 0, 0, 0)
            xs, ys = number(-1e6, 1e6, 1, 1.0, "", f"{eid}.x"), number(-1e6, 1e6, 1, 1.0, "", f"{eid}.y")
            h.addWidget(QLabel("x", editor))
            h.addWidget(xs)
            h.addWidget(QLabel("y", editor))
            h.addWidget(ys)
            for spin in (xs, ys):
                spin.edited.connect(lambda _v, begin, pid=pid, xs=xs, ys=ys, s=spin: self.send(
                    {"params": {pid: [xs.value(), ys.value()]}, "merge": s.merge, "begin": begin}))
                spin.cancelled.connect(self.cancel_gesture)
            editor.setObjectName(eid)
            self.params[pid] = (xs, ys)
            return editor
        else:
            editor = QLabel(parent)
            editor.setObjectName(eid)
            editor.setStyleSheet(f"color: {theme.current().text_faint};")
        self.params[pid] = editor
        return editor

    def _show_param(self, p: dict[str, Any]) -> None:
        pid = str(p.get("id") or "")
        editor = self.params.get(pid)
        value = p.get("value")
        kind = p.get("type")
        if editor is None:
            return
        if kind == "point" and isinstance(editor, tuple):
            size = (self.data or {}).get("frameSize") or [0, 0]
            v = value if isinstance(value, list) and len(value) == 2 else [None, None]
            # an automatic point (null) is the frame's centre until it is moved
            for spin, c, full in zip(editor, v, size, strict=False):
                fallback = finite(full) / 2
                spin.set_value(fallback if c is None or not math.isfinite(finite(c, math.nan)) else finite(c))
        elif isinstance(editor, HotSpin):
            editor.set_value(finite(value))
            editor.set_default(p.get("default"))
        elif isinstance(editor, QCheckBox):
            editor.setChecked(value is True)
        elif isinstance(editor, QComboBox):
            editor.setCurrentIndex(as_int(value, 0))
        elif isinstance(editor, QToolButton):
            c = color_to_qcolor(value)
            editor.setProperty("cfa4_color", value)
            editor.setStyleSheet(f"background: {c.name()}; border: 1px solid {theme.current().separator};")
        elif isinstance(editor, QLineEdit):
            if not editor.hasFocus():
                editor.setText(value if isinstance(value, str) else "")
        elif isinstance(editor, QLabel):
            editor.setText(str(value))

    def _send_text(self, pid: str, line: QLineEdit) -> None:
        text = line.text()
        current = next((p.get("value") for p in (self.data or {}).get("params") or []
                        if isinstance(p, dict) and p.get("id") == pid), None)
        if text != current:
            self.send({"params": {pid: text}})

    def _pick_color(self, pid: str) -> None:
        editor = self.params.get(pid)
        if not isinstance(editor, QToolButton):
            return
        key = next_color_gesture(editor.objectName())
        previewed: list[bool] = []

        def preview(c: QColor) -> None:
            self.send({"params": {pid: qcolor_to_value(c)}, "merge": key, "begin": not previewed})
            previewed.append(True)

        color = get_color(color_to_qcolor(editor.property("cfa4_color")), self.panel, tr("Color"), alpha=True,
                          on_preview=preview, on_cancel=lambda: self.cancel_gesture(key))
        if color.isValid():
            self.send({"params": {pid: qcolor_to_value(color)}, **({"merge": key, "begin": False} if previewed else {})})

