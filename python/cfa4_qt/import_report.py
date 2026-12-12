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
    text = str(entry.get("message", ""))
    count = entry_count(entry)
    if count > 1:
        text = f"{text} (×{count})"
    return f"[{where}] {text}" if isinstance(where, str) and where else text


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
    def __init__(self, entries: list[dict[str, Any]], parent: QWidget | None = None) -> None:
        super().__init__(parent)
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
        layout.addWidget(self.rows, 1)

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
            self.rows.addItem(item)

    def ui_state(self) -> dict[str, Any]:
        return {
            "totals": dict(self.totals),
            "summary": self.summary.text(),
            "class": self.kind.currentData() or "",
            "search": self.search.text(),
            "rows": [self.rows.item(i).text() for i in range(self.rows.count())],
        }


def open_import_report(win: Any, result: Any) -> ImportReportDialog | None:
    """Show the report of a ``file.import`` answer, when the documents carry entries."""
    entries = entries_of(result)
    if not entries:
        return None
    dialog = ImportReportDialog(entries, win)
    dialog.setAttribute(Qt.WidgetAttribute.WA_DeleteOnClose)
    win.import_report = dialog
    dialog.show()
    return dialog
