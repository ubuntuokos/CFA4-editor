"""Data Source dialog of the Live Graphics window: bind a template graphic's editable
properties to the fields of a local CSV or JSON file (``live.data.read`` / ``live.data.bind``,
``crates/engine/src/live_data.rs``). The values go on the live cue's own copy of the graphic."""

from __future__ import annotations

from pathlib import Path
from typing import Any

from PySide6.QtCore import Signal
from PySide6.QtWidgets import (
    QCheckBox,
    QComboBox,
    QDialog,
    QDialogButtonBox,
    QFileDialog,
    QFormLayout,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..engine import EngineClient
from ..i18n import N_, tr
from ..interaction.spin import CalcSpinBox

DATA_FILTER = N_("Data files (*.csv *.json)")


class LiveDataDialog(QDialog):
    bound = Signal()

    def __init__(self, engine: EngineClient, clip: int, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("dialog.liveData")
        self.setWindowTitle(tr("Data Source"))
        self.engine = engine
        self.clip = clip
        self.combos: dict[str, QComboBox] = {}

        self.path = QLineEdit(self)
        self.path.setObjectName("liveData.path")
        self.path.editingFinished.connect(self.load)
        browse = QPushButton(tr("Browse…"), self)
        browse.setObjectName("liveData.browse")
        browse.clicked.connect(self._browse)
        file_row = QHBoxLayout()
        file_row.addWidget(self.path, 1)
        file_row.addWidget(browse)
        self.row = CalcSpinBox(self)
        self.row.setObjectName("liveData.row")
        self.row.setRange(1, 10_000)
        self.auto = QCheckBox(tr("A change of the file also changes the picture on air"), self)
        self.auto.setObjectName("liveData.auto")
        top = QFormLayout()
        top.addRow(tr("Data file"), file_row)
        top.addRow(tr("Data row"), self.row)
        top.addRow("", self.auto)

        self.fields_form = QFormLayout()
        self.message = QLabel(self)
        self.message.setObjectName("liveData.message")
        self.message.setWordWrap(True)
        buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel, self)
        buttons.accepted.connect(self.bind)
        buttons.rejected.connect(self.reject)
        layout = QVBoxLayout(self)
        layout.addLayout(top)
        layout.addLayout(self.fields_form)
        layout.addWidget(self.message)
        layout.addWidget(buttons)
        self.resize(520, 320)
        self.load()

    def _browse(self) -> None:
        path, _ = QFileDialog.getOpenFileName(self, tr("Data file"), self.path.text() or str(Path.home()), tr(DATA_FILTER))
        if path:
            self.path.setText(path)
            self.load()

    def _error(self, message: str) -> None:
        self.message.setText(message)

    def load(self) -> None:
        params: dict[str, Any] = {"clip": self.clip}
        if self.path.text():
            params["path"] = self.path.text()
        self.engine.execute("live.data.read", params, on_reply=lambda r, _b: self.show_data(r), on_error=self._error)

    def show_data(self, result: Any) -> None:
        if not isinstance(result, dict):
            return
        raw = result.get("binding")
        binding: dict[str, Any] = raw if isinstance(raw, dict) else {}
        chosen = {k: c.currentData() for k, c in self.combos.items()}
        if not self.combos:
            chosen = dict(binding.get("fields") or {})
            if not self.path.text():
                self.path.setText(str(binding.get("path") or ""))
            self.row.setValue(int(binding.get("row") or 0) + 1)
            self.auto.setChecked(bool(binding.get("auto")))
        fields = [str(f) for f in result.get("fields") or []]
        while self.fields_form.rowCount():
            self.fields_form.removeRow(0)
        self.combos = {}
        for control in result.get("controls") or []:
            if not isinstance(control, dict):
                continue
            key = str(control.get("id"))
            combo = QComboBox(self)
            combo.setObjectName(f"liveData.field.{key}")
            combo.addItem("—", None)
            for f in fields:
                combo.addItem(f, f)
            wanted = chosen.get(key)
            index = combo.findData(wanted) if wanted else -1
            combo.setCurrentIndex(max(index, 0))
            self.fields_form.addRow(str(control.get("name") or key), combo)
            self.combos[key] = combo
        if not self.combos:
            self.message.setText(tr("Only a graphic made from a template can take data."))
        else:
            self.message.setText(str(result.get("error") or ""))

    def params(self) -> dict[str, Any]:
        fields = {k: c.currentData() for k, c in self.combos.items() if c.currentData()}
        return {"clip": self.clip, "path": self.path.text().strip() if fields else "", "fields": fields, "row": self.row.value() - 1, "auto": self.auto.isChecked()}

    def bind(self) -> None:
        def done(_r: Any, _b: bytes | None) -> None:
            self.bound.emit()
            self.accept()

        self.engine.execute("live.data.bind", self.params(), on_reply=done, on_error=self._error)
