"""The Import Report window (SC-5.5, plan CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001-SC5-MLT-IMPORT §4.1).

After ``file.import`` has read an interchange document (Shotcut or Kdenlive ``.mlt``, EDL, XML, …)
the engine answers with ``documents[*].reportEntries``: what was converted approximately, what was
left out because CFA4 cannot represent it, and what was left out on purpose, each with the place
in the document (track, clip, frame) and a count. This window shows the totals, a list that can be
filtered by class and by a text, and a summary line that says when the result is not the same as
the source program would show. It holds no import logic: the import has already happened (as one
undo step) when it opens, and closing it changes nothing.

Every widget has an automation id (``importReport.*``) and the state is readable as JSON
(``ui_state``). The window is not modal.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtWidgets import (
    QComboBox,
    QDialog,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from .i18n import N_, fmt, tr

CLASSES = ("warning", "skipped", "note")
# the labels are existing catalog strings ("Warnings": not imported or converted approximately)
CLASS_LABELS = {"warning": N_("Warnings"), "skipped": N_("Skipped"), "note": N_("Notes")}
MAX_ROWS = 5000


def entry_class(entry: dict[str, Any]) -> str:
    """The class of a report entry: a warning (not imported, or converted approximately), a
    deliberate skip, or a note (no class)."""
    cls = entry.get("class")
    if cls in ("unsupported", "converted"):
        return "warning"
    return "skipped" if cls == "skipped" else "note"


def entry_count(entry: dict[str, Any]) -> int:
    count = entry.get("count")
    return count if isinstance(count, int) and not isinstance(count, bool) and count > 0 else 1


def tally(entries: list[dict[str, Any]]) -> dict[str, int]:
    """How many elements fell into each class (every occurrence counts)."""
    totals = {c: 0 for c in CLASSES}
    for e in entries:
        totals[entry_class(e)] += entry_count(e)
    return totals


def summary_line(entries: list[dict[str, Any]]) -> str:
    """The sentence that says the result may differ from the source program's output; empty when
    nothing was left out or approximated."""
    unsupported = sum(entry_count(e) for e in entries if e.get("class") == "unsupported")
    converted = sum(entry_count(e) for e in entries if e.get("class") == "converted")
    if not unsupported and not converted:
        return ""
    return fmt(
        "The result is not identical to the source program's output: {unsupported} elements were not imported and {converted} were converted approximately.",
        unsupported=unsupported,
        converted=converted,
    )


def row_text(entry: dict[str, Any]) -> str:
    where = entry.get("location")
    # fixed sentences of the engine are in the catalogs; others come through unchanged
    text = tr(str(entry.get("message", "")))
    count = entry_count(entry)
    if count > 1:
        text = f"{text} (×{count})"
    return f"[{where}] {text}" if isinstance(where, str) and where else text


def target_of(entry: dict[str, Any]) -> dict[str, Any] | None:
    """The machine-readable place of an entry (``sequence`` item id, ``kind``, ``track``, ``time`` in
    ticks), or None when the importer could not name one."""
    t = entry.get("target")
    if not isinstance(t, dict):
        return None
    seq, time = t.get("sequence"), t.get("time")
    if isinstance(seq, bool) or not isinstance(seq, int) or isinstance(time, bool) or not isinstance(time, int):
        return None
    return t


def entries_of(result: Any) -> list[dict[str, Any]]:
    """The structured report entries of a ``file.import`` answer (all its documents)."""
    out: list[dict[str, Any]] = []
    docs = result.get("documents") if isinstance(result, dict) else None
    for doc in docs if isinstance(docs, list) else []:
        raw = doc.get("reportEntries") if isinstance(doc, dict) else None
        if isinstance(raw, list):
            out.extend(e for e in raw if isinstance(e, dict))
    return out


class ImportReportDialog(QDialog):
    def __init__(self, entries: list[dict[str, Any]], parent: QWidget | None = None, engine: Any = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.jumped: dict[str, Any] | None = None
        self.setObjectName("dialog.importReport")
        self.setWindowTitle(tr("Import Report"))
        self.setModal(False)
        self.resize(720, 460)
        self.entries = entries[:MAX_ROWS]
        self.totals = tally(entries)

        layout = QVBoxLayout(self)
        self.summary = QLabel(summary_line(entries))
        self.summary.setObjectName("importReport.summary")
        self.summary.setWordWrap(True)
        layout.addWidget(self.summary)

        self.counts = QLabel(
            "   ".join(f"{tr(CLASS_LABELS[c])}: {self.totals[c]}" for c in CLASSES)
        )
        self.counts.setObjectName("importReport.counts")
        layout.addWidget(self.counts)

        bar = QHBoxLayout()
        self.kind = QComboBox()
        self.kind.setObjectName("importReport.class")
        self.kind.addItem(tr("All"), "")
        for c in CLASSES:
            self.kind.addItem(tr(CLASS_LABELS[c]), c)
        self.kind.currentIndexChanged.connect(self.refill)
        bar.addWidget(self.kind)
        self.search = QLineEdit()
        self.search.setObjectName("importReport.search")
        self.search.setPlaceholderText(tr("Search"))
        self.search.textChanged.connect(self.refill)
        bar.addWidget(self.search, 1)
        layout.addLayout(bar)

        self.rows = QListWidget()
        self.rows.setObjectName("importReport.list")
        self.rows.currentItemChanged.connect(self._selection_changed)
        self.rows.itemDoubleClicked.connect(lambda _i: self.jump())
        layout.addWidget(self.rows, 1)

        # "Open in Timeline" (an existing catalog string): opens the entry's sequence and puts the playhead there
        self.jump_button = QPushButton(tr("Open in Timeline"))
        self.jump_button.setObjectName("importReport.jump")
        self.jump_button.setEnabled(False)
        self.jump_button.clicked.connect(self.jump)
        layout.addWidget(self.jump_button, 0, Qt.AlignmentFlag.AlignLeft)

        close = QPushButton(tr("Close"))
        close.setObjectName("importReport.close")
        close.clicked.connect(self.close)
        layout.addWidget(close, 0, Qt.AlignmentFlag.AlignRight)
        self.refill()

    def refill(self) -> None:
        want = self.kind.currentData() or ""
        needle = self.search.text().strip().lower()
        self.rows.clear()
        for e in self.entries:
            if want and entry_class(e) != want:
                continue
            text = row_text(e)
            if needle and needle not in text.lower():
                continue
            item = QListWidgetItem(text)
            item.setData(Qt.ItemDataRole.UserRole, entry_class(e))
            item.setData(Qt.ItemDataRole.UserRole + 1, e)
            self.rows.addItem(item)

    def _selected_target(self) -> dict[str, Any] | None:
        item = self.rows.currentItem()
        entry = item.data(Qt.ItemDataRole.UserRole + 1) if item is not None else None
        return target_of(entry) if isinstance(entry, dict) else None

    def _selection_changed(self, *_args: Any) -> None:
        self.jump_button.setEnabled(self._selected_target() is not None and self.engine is not None)

    def jump(self) -> bool:
        """Open the selected entry's sequence and move the playhead to its place."""
        target = self._selected_target()
        if target is None or self.engine is None:
            return False
        self.jumped = target
        time = target["time"]
        self.engine.execute(
            "sequence.open",
            {"item": target["sequence"]},
            on_reply=lambda _r: self.engine.execute("playhead.set", {"time": time}),
        )
        return True

    def ui_state(self) -> dict[str, Any]:
        return {
            "totals": dict(self.totals),
            "summary": self.summary.text(),
            "class": self.kind.currentData() or "",
            "search": self.search.text(),
            "rows": [self.rows.item(i).text() for i in range(self.rows.count())],
            "canJump": self.jump_button.isEnabled(),
            "jumped": self.jumped,
        }


def open_import_report(win: Any, result: Any) -> ImportReportDialog | None:
    """Show the report of a ``file.import`` answer, when the documents carry entries."""
    entries = entries_of(result)
    if not entries:
        return None
    dialog = ImportReportDialog(entries, win, getattr(win, "engine", None))
    dialog.setAttribute(Qt.WidgetAttribute.WA_DeleteOnClose)
    win.import_report = dialog
    dialog.show()
    return dialog
