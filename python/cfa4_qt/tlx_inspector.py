"""Tools ▸ TLX Inspector… (SZ-E, plan CFA4-SMPTE-GAP-002 2.4, E3).

Reads a SMPTE Extensible Time Label (ST 2120-1/-2) from a JSON file and shows its items and which
RP 2120-3 profiles it conforms to, with what each other profile finds wrong. The dialog only
collects the file and the frame rate: the work is the read-only engine command ``tlx.inspect``.
Nothing in the project changes.

Every widget has an automation id (``tlxInspector.*``) and the dialog's state is readable and
settable as JSON (``ui_state`` / ``set_ui_state``).
"""

from __future__ import annotations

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

from .i18n import tr
from .interaction.spin import CalcDoubleSpinBox

INPUT_FILTER = "TLX JSON (*.json *.tlx);;All files (*)"


def profile_line(name: str, problems: dict[str, Any]) -> str:
    """One list row: the RP 2120-3 profile name with a check mark, or a cross and the first thing wrong."""
    found = problems.get(name)
    if isinstance(found, list) and found:
        return f"✗ {name}: {found[0]}"
    return f"✓ {name}"


class TlxInspectorDialog(QDialog):
    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.setObjectName("dialog.tlxInspector")
        self.setWindowTitle(tr("TLX Inspector"))
        self.resize(560, 460)
        root = QVBoxLayout(self)
        form = QFormLayout()
        row = QHBoxLayout()
        self.source = QLineEdit()
        self.source.setObjectName("tlxInspector.source")
        self.source.editingFinished.connect(self.inspect)
        browse = QPushButton(tr("Browse…"))
        browse.setObjectName("tlxInspector.browse")
        browse.clicked.connect(self._browse)
        row.addWidget(self.source, 1)
        row.addWidget(browse)
        form.addRow(tr("File:"), row)
        self.fps = CalcDoubleSpinBox()
        self.fps.setObjectName("tlxInspector.fps")
        self.fps.setDecimals(3)
        self.fps.setRange(0.0, 1000.0)
        self.fps.setValue(0.0)
        self.fps.setSpecialValueText(" ")
        form.addRow(tr("Frame Rate:"), self.fps)
        root.addLayout(form)
        root.addWidget(QLabel(tr("Items:")))
        self.items = QListWidget()
        self.items.setObjectName("tlxInspector.items")
        root.addWidget(self.items, 1)
        root.addWidget(QLabel(tr("Profiles:")))
        self.profiles = QListWidget()
        self.profiles.setObjectName("tlxInspector.profiles")
        root.addWidget(self.profiles, 2)
        self.status = QLabel("")
        self.status.setObjectName("tlxInspector.status")
        self.status.setWordWrap(True)
        root.addWidget(self.status)
        buttons = QHBoxLayout()
        go = QPushButton(tr("Inspect"))
        go.setObjectName("tlxInspector.inspect")
        go.setDefault(True)
        go.clicked.connect(self.inspect)
        close = QPushButton(tr("Close"))
        close.setObjectName("tlxInspector.close")
        close.clicked.connect(self.close)
        buttons.addStretch(1)
        buttons.addWidget(go)
        buttons.addWidget(close)
        root.addLayout(buttons)

    def ui_state(self) -> dict[str, Any]:
        return {
            "source": self.source.text(),
            "fps": self.fps.value(),
            "items": [self.items.item(i).text() for i in range(self.items.count())],
            "profiles": [self.profiles.item(i).text() for i in range(self.profiles.count())],
            "status": self.status.text(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        if "fps" in patch:
            self.fps.setValue(float(patch["fps"]))
        if "source" in patch:
            self.source.setText(str(patch["source"]))
            self.inspect()

    def params(self) -> dict[str, Any]:
        p: dict[str, Any] = {"path": self.source.text().strip()}
        if self.fps.value() > 0:
            p["fps"] = self.fps.value()
        return p

    def _browse(self) -> None:
        path, _ = QFileDialog.getOpenFileName(self, tr("File:"), "", INPUT_FILTER)
        if path:
            self.source.setText(path)
            self.inspect()

    def inspect(self) -> None:
        """Reads the label of the chosen file (``tlx.inspect``)."""
        params = self.params()
        self.items.clear()
        self.profiles.clear()
        self.status.setText("")
        if not params["path"]:
            return

        def got(r: Any, _b: bytes | None) -> None:
            if not isinstance(r, dict):
                return
            for name in r.get("items", []):
                self.items.addItem(str(name))
            problems = r.get("problems", {})
            for name in [*r.get("profiles", []), *problems]:
                self.profiles.addItem(profile_line(str(name), problems if isinstance(problems, dict) else {}))

        def failed(msg: str) -> None:
            self.status.setText(msg)

        self.engine.execute("tlx.inspect", params, got, failed)


def open_tlx_inspector(win: Any) -> TlxInspectorDialog:
    dlg = getattr(win, "tlx_inspector", None)
    if dlg is None:
        dlg = TlxInspectorDialog(win.engine, win)
        win.tlx_inspector = dlg
    dlg.show()
    dlg.raise_()
    return dlg
