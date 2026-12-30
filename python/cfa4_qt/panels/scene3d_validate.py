"""3D Assets ▸ Validate… (CFA4-ANATOMICAL-INTELLIGENCE-001): the technical check of a 3D
character asset (AN-1) and the optional humanoid profile (AN-3). The window calls
``scene3d.validate`` (read-only) and shows the skeleton and the findings; the humanoid settings are
stored in the project with ``scene3d.setHumanoid``. **Save Report…** writes the engine's report text
unchanged.

Every widget has an automation id (``scene3dValidate.*``) and the state reads as JSON.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

from PySide6.QtWidgets import (
    QComboBox,
    QDialog,
    QFileDialog,
    QFormLayout,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QTreeWidget,
    QTreeWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, tr
from ..interaction.spin import CalcDoubleSpinBox

STATUS_TEXT = {
    "PASS": N_("Passed"),
    "WARNING": N_("Warning"),
    "FAIL": N_("Failed"),
    "NOT_VERIFIABLE": N_("Not verifiable"),
    "ERROR": N_("Check error"),
}

FORWARD = (("+Z", [0.0, 0.0, 1.0]), ("-Z", [0.0, 0.0, -1.0]), ("+X", [1.0, 0.0, 0.0]), ("-X", [-1.0, 0.0, 0.0]))
DEFAULT_SYMMETRY_PERCENT = 5.0
DEFAULT_BEND_DEGREES = 10.0


class Scene3dValidateDialog(QDialog):
    def __init__(self, engine: Any, asset_id: int, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = engine
        self.asset_id = asset_id
        self._report = ""
        self.setObjectName("dialog.scene3dValidate")
        self.setWindowTitle(tr("3D Asset Check"))
        self.setModal(False)
        self.resize(560, 560)
        root = QVBoxLayout(self)
        top = QFormLayout()
        self.profile = QComboBox()
        self.profile.setObjectName("scene3dValidate.profile")
        self.profile.addItem(tr("Technical"), "technical")
        self.profile.addItem(tr("Humanoid profile"), "humanoid")
        self.profile.currentIndexChanged.connect(lambda _i: self._profile_changed())
        top.addRow(tr("Profile:"), self.profile)
        root.addLayout(top)
        self._build_humanoid(root)
        root.addWidget(QLabel(tr("Skeleton:")))
        self.skeleton = QTreeWidget()
        self.skeleton.setObjectName("scene3dValidate.skeleton")
        self.skeleton.setHeaderHidden(True)
        root.addWidget(self.skeleton, 1)
        root.addWidget(QLabel(tr("Check results:")))
        self.rules = QTreeWidget()
        self.rules.setObjectName("scene3dValidate.rules")
        self.rules.setColumnCount(2)
        self.rules.setHeaderHidden(True)
        root.addWidget(self.rules, 2)
        self.status = QLabel("")
        self.status.setObjectName("scene3dValidate.status")
        self.status.setWordWrap(True)
        root.addWidget(self.status)
        buttons = QHBoxLayout()
        self.save_button = QPushButton(tr("Save Report…"))
        self.save_button.setObjectName("scene3dValidate.save")
        self.save_button.setEnabled(False)
        self.save_button.clicked.connect(lambda _c=False: self.choose_save())
        close = QPushButton(tr("Close"))
        close.setObjectName("scene3dValidate.close")
        close.clicked.connect(self.close)
        buttons.addWidget(self.save_button)
        buttons.addStretch(1)
        buttons.addWidget(close)
        root.addLayout(buttons)

    def _build_humanoid(self, root: QVBoxLayout) -> None:
        self.humanoid = QWidget()
        self.humanoid.setObjectName("scene3dValidate.humanoid")
        box = QVBoxLayout(self.humanoid)
        box.setContentsMargins(0, 0, 0, 0)
        note = QLabel(tr("Technical animation check, not a medical or biomechanical assessment."))
        note.setObjectName("scene3dValidate.note")
        note.setWordWrap(True)
        box.addWidget(note)
        form = QFormLayout()
        self.forward = QComboBox()
        self.forward.setObjectName("scene3dValidate.forward")
        for label, vector in FORWARD:
            self.forward.addItem(label, vector)
        form.addRow(tr("Facing:"), self.forward)
        self.symmetry = CalcDoubleSpinBox()
        self.symmetry.setObjectName("scene3dValidate.symmetry")
        self.symmetry.setRange(0.0, 100.0)
        self.symmetry.setValue(DEFAULT_SYMMETRY_PERCENT)
        form.addRow(tr("Left/right length difference (%):"), self.symmetry)
        self.bend = CalcDoubleSpinBox()
        self.bend.setObjectName("scene3dValidate.bend")
        self.bend.setRange(0.0, 180.0)
        self.bend.setValue(DEFAULT_BEND_DEGREES)
        form.addRow(tr("Ignored bend (degrees):"), self.bend)
        box.addLayout(form)
        box.addWidget(QLabel(tr("Bone roles:")))
        self.roles = QTreeWidget()
        self.roles.setObjectName("scene3dValidate.roles")
        self.roles.setColumnCount(2)
        self.roles.setHeaderHidden(True)
        box.addWidget(self.roles, 1)
        self.apply_button = QPushButton(tr("Apply"))
        self.apply_button.setObjectName("scene3dValidate.apply")
        self.apply_button.clicked.connect(lambda _c=False: self.apply_humanoid())
        box.addWidget(self.apply_button)
        self._role_boxes: dict[str, QComboBox] = {}
        self.humanoid.setVisible(False)
        root.addWidget(self.humanoid, 2)

    def is_humanoid(self) -> bool:
        return bool(self.profile.currentData() == "humanoid")

    def _profile_changed(self) -> None:
        self.humanoid.setVisible(self.is_humanoid())
        if self.is_humanoid():
            self.resize(self.width(), max(self.height(), 800))
        self.run()

    def run(self) -> None:
        params: dict[str, Any] = {"id": self.asset_id}
        if self.is_humanoid():
            params["profile"] = "humanoid"
        self.engine.execute("scene3d.validate", params, on_reply=self._got, on_error=self._failed)

    def apply_humanoid(self) -> None:
        """Store the settings in the project, then check again."""
        params = {
            "id": self.asset_id,
            "roles": {role: box.currentData() for role, box in self._role_boxes.items()},
            "forward": self.forward.currentData(),
            "symmetryPercent": self.symmetry.value(),
            "bendDegrees": self.bend.value(),
        }
        self.engine.execute("scene3d.setHumanoid", params, on_reply=lambda _r, _b: self.run(), on_error=self._failed)

    def _show_humanoid(self, data: dict[str, Any]) -> None:
        """Fill the settings from the project. A role left on Automatic uses the file's own
        VRM mapping, if it has one."""
        raw = data.get("humanoid")
        stored: dict[str, Any] = raw if isinstance(raw, dict) else {}
        forward = stored.get("forward") or FORWARD[0][1]
        index = next((i for i in range(self.forward.count()) if self.forward.itemData(i) == forward), -1)
        if index < 0:
            self.forward.addItem(", ".join(f"{float(x):g}" for x in forward), forward)
            index = self.forward.count() - 1
        self.forward.setCurrentIndex(index)
        self.symmetry.setValue(float(stored.get("symmetry_percent", DEFAULT_SYMMETRY_PERCENT)))
        self.bend.setValue(float(stored.get("bend_degrees", DEFAULT_BEND_DEGREES)))

        nodes = [str(n) for n in data.get("nodes") or []]
        roles = stored.get("roles") or {}
        self.roles.clear()
        self._role_boxes = {}
        for role in (str(b) for b in data.get("bones") or []):
            item = QTreeWidgetItem([role])
            self.roles.addTopLevelItem(item)
            box = QComboBox()
            box.setObjectName(f"scene3dValidate.role.{role}")
            box.addItem(tr("Automatic"), None)
            for node, name in enumerate(nodes):
                box.addItem(name, node)
            if role in roles:
                box.setCurrentIndex(box.findData(roles[role]))
            self.roles.setItemWidget(item, 1, box)
            self._role_boxes[role] = box
        self.roles.resizeColumnToContents(0)

    def _failed(self, message: str) -> None:
        self.status.setText(message)

    def _got(self, result: Any, _blob: bytes | None) -> None:
        data = result if isinstance(result, dict) else {}
        self._report = str(data.get("reportText") or "")
        self.save_button.setEnabled(bool(self._report))
        self.status.setText(tr("Changed since import") if data.get("changed") else "")
        if self.is_humanoid():
            self._show_humanoid(data)

        self.skeleton.clear()
        raw = data.get("joints")
        joints = [j for j in raw if isinstance(j, dict)] if isinstance(raw, list) else []
        items = {j.get("node"): QTreeWidgetItem([str(j.get("name", ""))]) for j in joints}
        for j in joints:
            item = items[j.get("node")]
            parent = items.get(j.get("parent"))
            if parent is not None and parent is not item:
                parent.addChild(item)
            else:
                self.skeleton.addTopLevelItem(item)
        self.skeleton.expandAll()

        self.rules.clear()
        report = data.get("report")
        rows = report.get("rules") if isinstance(report, dict) else None
        for r in rows if isinstance(rows, list) else []:
            if not isinstance(r, dict):
                continue
            code = str(r.get("status", ""))
            top = QTreeWidgetItem([str(r.get("id", "")), tr(STATUS_TEXT.get(code, code))])
            for f in r.get("findings") or []:
                if isinstance(f, dict):
                    top.addChild(QTreeWidgetItem([str(f.get("element", "")), str(f.get("reason", ""))]))
            if r.get("omitted"):
                top.addChild(QTreeWidgetItem(["…", f"+{r.get('omitted')}"]))
            self.rules.addTopLevelItem(top)
            top.setExpanded(code in ("FAIL", "WARNING", "ERROR"))
        self.rules.resizeColumnToContents(0)

    def choose_save(self) -> None:
        path, _ = QFileDialog.getSaveFileName(self, tr("Save Report…").rstrip("…"), "report.json", "JSON (*.json)")
        if path:
            self.save(path)

    def save(self, path: str) -> None:
        if not self._report:
            return
        try:
            Path(path).write_text(self._report, encoding="utf-8", newline="\n")
        except OSError as e:
            self.status.setText(str(e))
            return
        self.status.setText(tr("The report was saved."))

    def ui_state(self) -> dict[str, Any]:
        def rows(tree: QTreeWidget) -> list[list[str]]:
            out: list[list[str]] = []
            for i in range(tree.topLevelItemCount()):
                item = tree.topLevelItem(i)
                if item is not None:
                    out.append([item.text(c) for c in range(tree.columnCount())])
            return out

        return {
            "profile": self.profile.currentData(),
            "roles": {role: box.currentData() for role, box in self._role_boxes.items()},
            "forward": self.forward.currentData(),
            "symmetryPercent": self.symmetry.value(),
            "bendDegrees": self.bend.value(),
            "skeleton": rows(self.skeleton),
            "rules": rows(self.rules),
            "status": self.status.text(),
        }
