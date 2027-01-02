"""Review Notes: the Tacks of the active sequence (CFA4-FINAL-PLAN F4, W-1). A Tack is a note,
question or error on a time range; it is not a marker, is not saved or exported, and is marked when
its range no longer plays as it did. The engine holds them (``tack.add`` / ``tack.list`` /
``tack.remove``); this panel lists them, goes to one on click and adds or removes them.

*Note on Picture* (CFA4-OPENFILM-CAPABILITY-ADAPTATION-001, OF-4) arms the Program monitor: a
click or a drag there gives the next note its spot (``tack.add`` ``point`` / ``rect``). The listed
spots are drawn on the monitor while the playhead is in their range.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Qt, Signal
from PySide6.QtGui import QHideEvent, QShowEvent
from PySide6.QtWidgets import (
    QAbstractItemView,
    QComboBox,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..engine import EngineClient
from ..i18n import N_, fmt, tr
from ..timecode import drop_frame, format_timecode, frame_ticks
from ..design import scale

# (tack.add `kind`, shown name)
KINDS = (("note", N_("Note")), ("question", N_("Question")), ("error", N_("Error")))
MAX_CHARS = 1000  # cfa4_approval::MAX_TACK_CHARS


class ReviewNotesPanel(QWidget):
    command = Signal(str, dict)  # an engine command to run
    pick_armed = Signal(bool)  # the Program monitor should take (or stop taking) a spot
    spots_changed = Signal(list, object)  # the notes with a spot, and the one waiting to be added

    def __init__(self, engine: EngineClient, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.ReviewNotes")
        self.engine = engine
        self.sequence: dict[str, Any] | None = None
        self.tacks: list[dict[str, Any]] = []
        self.pending: dict[str, Any] | None = None  # the picked spot of the note being written
        self.empty = QLabel(tr("No review notes. A note belongs to the In/Out range, or to the frame at the playhead."), self)
        self.empty.setObjectName("tacks.empty")
        self.empty.setWordWrap(True)
        self.empty.setTextFormat(Qt.TextFormat.PlainText)
        self.list = QListWidget(self)
        self.list.setObjectName("tacks.list")
        self.list.setWordWrap(True)
        self.list.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
        self.list.itemClicked.connect(self._go)
        self.list.itemActivated.connect(self._go)
        self.list.itemSelectionChanged.connect(self._enable)
        self.list.itemSelectionChanged.connect(self._show_spots)
        self.kind = QComboBox(self)
        self.kind.setObjectName("tacks.kind")
        for key, name in KINDS:
            self.kind.addItem(tr(name), key)
        self.text = QLineEdit(self)
        self.text.setObjectName("tacks.text")
        self.text.setMaxLength(MAX_CHARS)
        self.text.setPlaceholderText(tr("Write a note for this range…"))
        self.pick_button = QPushButton(tr("Note on Picture"), self)
        self.pick_button.setObjectName("tacks.pick")
        self.pick_button.setCheckable(True)
        self.pick_button.setToolTip(tr("Click or drag on the Program monitor"))
        self.pick_button.toggled.connect(self._pick_toggled)
        self.text.returnPressed.connect(self.add)
        self.text.textChanged.connect(lambda _t: self._enable())
        self.add_button = QPushButton(tr("Add"), self)
        self.add_button.setObjectName("tacks.add")
        self.add_button.clicked.connect(self.add)
        self.remove_button = QPushButton(tr("Remove"), self)
        self.remove_button.setObjectName("tacks.remove")
        self.remove_button.clicked.connect(self.remove)
        # what to do next while picking, or why a click gave no spot
        self.hint = QLabel(self)
        self.hint.setObjectName("tacks.hint")
        self.hint.setWordWrap(True)
        self.hint.setTextFormat(Qt.TextFormat.PlainText)
        self.hint.hide()
        saved = QLabel(tr("Review notes are not saved with the project."), self)
        saved.setObjectName("tacks.notSaved")
        saved.setWordWrap(True)
        saved.setEnabled(False)  # drawn dimmed, in every theme
        row = QHBoxLayout()
        row.addWidget(self.kind)
        row.addWidget(self.text, 1)
        buttons = QHBoxLayout()
        buttons.addWidget(self.add_button)
        buttons.addWidget(self.pick_button)
        buttons.addStretch(1)
        buttons.addWidget(self.remove_button)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(scale.px(6), scale.px(6), scale.px(6), scale.px(6))
        layout.addWidget(self.empty)
        layout.addWidget(self.list, 1)
        layout.addLayout(row)
        layout.addLayout(buttons)
        layout.addWidget(self.hint)
        layout.addWidget(saved)
        self.set_tacks([])

    def set_sequence(self, sequence: dict[str, Any] | None) -> None:
        """The active sequence, after every project change."""
        if (sequence or {}).get("id") != (self.sequence or {}).get("id"):
            self.clear_spot()
        self.sequence = sequence
        if sequence is None:
            self.set_tacks([])
        elif self.isVisible():
            self.refresh()
        self._enable()

    def showEvent(self, e: QShowEvent) -> None:
        super().showEvent(e)
        self.refresh()

    def hideEvent(self, e: QHideEvent) -> None:
        # a closed panel no longer follows the notes: nothing stays on the picture
        super().hideEvent(e)
        self.clear_spot()
        self.spots_changed.emit([], None)

    # ----- the spot on the picture -----
    def show_hint(self, text: str) -> None:
        self.hint.setText(text)
        self.hint.setVisible(bool(text))

    def _pick_toggled(self, on: bool) -> None:
        self.pick_armed.emit(on and self.pending is None)
        if not on:
            self._set_pending(None)

    def set_spot(self, spot: dict[str, Any]) -> None:
        """The monitor picked a spot: ``{"point" | "rect", "start"}``."""
        if not self.pick_button.isChecked():
            return
        self._set_pending(spot)
        self.text.setFocus(Qt.FocusReason.OtherFocusReason)

    def clear_spot(self) -> None:
        self.pick_button.setChecked(False)

    def _set_pending(self, spot: dict[str, Any] | None) -> None:
        self.pending = spot
        self.show_hint(tr("Spot marked. Write the note, then press Enter.") if spot else "")
        self.text.setPlaceholderText(tr("Write a note for this spot…") if spot else tr("Write a note for this range…"))
        self._show_spots()

    def _show_spots(self) -> None:
        if not self.isVisible():
            return
        selected = self.selected_id()
        shown = [{**t, "selected": t.get("id") == selected} for t in self.tacks if isinstance(t.get("spot"), dict)]
        self.spots_changed.emit(shown, self.pending)

    def refresh(self) -> None:
        # without a sequence the engine refuses the query
        if self.sequence is None or not self.engine.running:
            return
        sequence = self.sequence.get("id")

        def got(result: Any, _b: bytes | None) -> None:
            data = result if isinstance(result, dict) else {}
            if self.sequence is not None and data.get("sequence") == self.sequence.get("id"):
                self.set_tacks(data.get("tacks"))

        self.engine.execute("tack.list", {"sequence": sequence}, on_reply=got)

    def row_text(self, t: dict[str, Any]) -> str:
        settings = (self.sequence or {}).get("settings")
        frame, drop = frame_ticks(settings), drop_frame(settings)
        start = format_timecode(int(t.get("start") or 0), frame, drop)
        end = format_timecode(int(t.get("end") or 0), frame, drop)
        kind = next((tr(name) for key, name in KINDS if key == t.get("kind")), str(t.get("kind") or ""))
        line = f"{start} – {end}  {kind}: {t.get('text') or ''}"
        return fmt("{note} (changed since the note was made)", note=line) if t.get("stale") else line

    def set_tacks(self, tacks: Any) -> None:
        selected = self.selected_id()
        self.tacks = [t for t in tacks if isinstance(t, dict)] if isinstance(tacks, list) else []
        self.list.clear()
        for t in self.tacks:
            item = QListWidgetItem(self.row_text(t))
            item.setData(Qt.ItemDataRole.UserRole, t.get("id"))
            self.list.addItem(item)
            if t.get("id") == selected:
                self.list.setCurrentItem(item)
        self.empty.setVisible(not self.tacks)
        self._enable()
        self._show_spots()

    def selected_id(self) -> int | None:
        items = self.list.selectedItems()
        value = items[0].data(Qt.ItemDataRole.UserRole) if items else None
        return value if isinstance(value, int) else None

    def _enable(self) -> None:
        self.add_button.setEnabled(self.sequence is not None and bool(self.text.text().strip()))
        self.pick_button.setEnabled(self.sequence is not None)
        self.remove_button.setEnabled(self.selected_id() is not None)

    def _go(self, item: QListWidgetItem) -> None:
        tack = next((t for t in self.tacks if t.get("id") == item.data(Qt.ItemDataRole.UserRole)), None)
        if tack is not None:
            self.command.emit("playhead.set", {"time": int(tack.get("start") or 0)})

    def add(self) -> None:
        text = self.text.text().strip()
        if not text or self.sequence is None:
            return
        params = {"text": text, "kind": str(self.kind.currentData()), **(self.pending or {})}
        self.command.emit("tack.add", params)
        self.text.clear()
        self.clear_spot()

    def remove(self) -> None:
        selected = self.selected_id()
        if selected is not None:
            self.command.emit("tack.remove", {"id": selected})
