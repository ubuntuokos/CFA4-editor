"""File ▸ Import External File… (CFA4-VIDEO-EXTERNAL-SOURCES-001, phase F4, source S0).

Imports the user's own SRT, WebVTT, transcript-JSON or oEmbed-JSON file with the engine command
``external.import`` and shows where the data of the selected item came from (``external.list``).
Nothing here opens a connection: the file is read from disk by the engine, which keeps a record of
its origin (file name and SHA-256, never the folder) next to what it created.

Transcript and oEmbed files belong to a project item: the dialog proposes the item selected in the
Project panel or the Timeline and the user can change it. Captions go to the active sequence.

Every widget has an automation id (``externalImport.*``) and the state is readable and settable as
JSON (``ui_state`` / ``set_ui_state``). The dialog holds no import logic of its own.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

from PySide6.QtWidgets import (
    QDialog,
    QFileDialog,
    QFormLayout,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from .i18n import fmt, tr
from .interaction.spin import CalcSpinBox

FILTER = "SRT, WebVTT, JSON (*.srt *.vtt *.webvtt *.json)"
TEXT_SUFFIXES = (".srt", ".vtt", ".webvtt")


class ExternalImportDialog(QDialog):
    def __init__(self, win: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.win = win
        self.engine = win.engine
        self.setObjectName("dialog.externalImport")
        self.setWindowTitle(tr("Import External File"))
        self.setModal(False)
        self.resize(520, 420)

        root = QVBoxLayout(self)
        form = QFormLayout()
        row = QHBoxLayout()
        self.path = QLineEdit()
        self.path.setObjectName("externalImport.path")
        self.path.textChanged.connect(self._refresh_buttons)
        row.addWidget(self.path)
        self.browse = QPushButton(tr("Choose…"))
        self.browse.setObjectName("externalImport.browse")
        self.browse.clicked.connect(self.choose_file)
        row.addWidget(self.browse)
        form.addRow(tr("File:"), row)
        self.item = CalcSpinBox()
        self.item.setObjectName("externalImport.item")
        self.item.setRange(0, 2_000_000_000)
        self.item.setSpecialValueText(tr("None"))
        self.item.valueChanged.connect(self._refresh_buttons)
        form.addRow(tr("Item:"), self.item)
        root.addLayout(form)
        hint = QLabel(tr("Captions go to the active sequence. A transcript or oEmbed file needs an item."))
        hint.setObjectName("externalImport.hint")
        hint.setWordWrap(True)
        root.addWidget(hint)

        buttons = QHBoxLayout()
        self.run = QPushButton(tr("Import"))
        self.run.setObjectName("externalImport.import")
        self.run.clicked.connect(self.run_import)
        buttons.addWidget(self.run)
        self.refresh_button = QPushButton(tr("Show origins"))
        self.refresh_button.setObjectName("externalImport.refresh")
        self.refresh_button.clicked.connect(self.refresh_records)
        buttons.addWidget(self.refresh_button)
        buttons.addStretch(1)
        root.addLayout(buttons)

        self.records = QListWidget()
        self.records.setObjectName("externalImport.records")
        root.addWidget(self.records, 1)
        self.status = QLabel("")
        self.status.setObjectName("externalImport.status")
        self.status.setWordWrap(True)
        root.addWidget(self.status)
        self._refresh_buttons()

    # ----- actions -----
    def propose_item(self) -> None:
        """Preselects the item the Project panel or the Timeline shows (when the window knows one)."""
        chooser = getattr(self.win, "selected_item", None)
        item = chooser() if callable(chooser) else None
        if isinstance(item, int) and not isinstance(item, bool) and item > 0:
            self.item.setValue(item)

    def choose_file(self) -> None:
        path, _f = QFileDialog.getOpenFileName(self, tr("Import External File"), "", FILTER)
        if path:
            self.path.setText(path)

    def needs_item(self) -> bool:
        return not self.path.text().strip().lower().endswith(TEXT_SUFFIXES)

    def _refresh_buttons(self, _value: object = 0) -> None:
        ready = bool(self.path.text().strip()) and (not self.needs_item() or self.item.value() > 0)
        self.run.setEnabled(ready)

    def params(self) -> dict[str, Any]:
        p: dict[str, Any] = {"path": self.path.text().strip()}
        if self.item.value() > 0:
            p["item"] = self.item.value()
        return p

    def run_import(self) -> None:
        if not self.run.isEnabled():
            return
        self.run.setEnabled(False)
        self.status.setText(tr("Importing…"))

        def done(result: Any, _blob: bytes | None) -> None:
            self._refresh_buttons()
            provider = result.get("provider") if isinstance(result, dict) else None
            self.status.setText(fmt("Imported ({provider}).", provider=str(provider or "")))
            schedule = getattr(self.win, "schedule_refresh", None)
            if callable(schedule):
                schedule()
            self.refresh_records()

        def failed(message: str) -> None:
            self._refresh_buttons()
            self.status.setText(message)

        self.engine.execute("external.import", self.params(), on_reply=done, on_error=failed)

    def refresh_records(self) -> None:
        params: dict[str, Any] = {"item": self.item.value()} if self.item.value() > 0 else {}

        def done(result: Any, _blob: bytes | None) -> None:
            self._fill(result.get("items") if isinstance(result, dict) else None)

        def failed(message: str) -> None:
            self.status.setText(message)

        self.engine.execute("external.list", params, on_reply=done, on_error=failed)

    def _fill(self, items: Any) -> None:
        self.records.clear()
        for entry in items if isinstance(items, list) else []:
            if not isinstance(entry, dict) or not isinstance(entry.get("item"), int):
                continue
            for r in entry.get("records") or []:
                rec = r.get("record") if isinstance(r, dict) else None
                if not isinstance(rec, dict):
                    continue
                raw = rec.get("retrieval")
                retrieval: dict[str, Any] = raw if isinstance(raw, dict) else {}
                self.records.addItem(
                    fmt(
                        "{name} (item {item}): {provider}, revision {revision}, {file}",
                        name=str(entry.get("name") or ""),
                        item=entry["item"],
                        provider=str(rec.get("provider") or ""),
                        revision=str(rec.get("revision") or 1),
                        file=Path(str(retrieval.get("file_name") or "")).name,
                    )
                )

    # ----- state -----
    def ui_state(self) -> dict[str, Any]:
        return {
            "path": self.path.text(),
            "item": self.item.value(),
            "canImport": self.run.isEnabled(),
            "records": [self.records.item(i).text() for i in range(self.records.count()) if self.records.item(i)],
            "status": self.status.text(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        if isinstance(patch.get("path"), str):
            self.path.setText(patch["path"])
        value = patch.get("item")
        if isinstance(value, int) and not isinstance(value, bool):
            self.item.setValue(max(0, min(value, self.item.maximum())))


def open_external_import(win: Any) -> ExternalImportDialog:
    """Shows the dialog (one per window)."""
    dlg = getattr(win, "external_import", None)
    if dlg is None:
        dlg = ExternalImportDialog(win, win)
        win.external_import = dlg
    dlg.propose_item()
    dlg.show()
    dlg.raise_()
    dlg.activateWindow()
    return dlg
