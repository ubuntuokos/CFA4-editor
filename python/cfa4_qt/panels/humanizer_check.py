"""Humanizer panel, Checks tab (CFA4-HUMANIZER-001 H3): the ``humanize.check`` report for the
narration clips of the sequence. Double-clicking a row moves the playhead there."""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Qt, Signal
from PySide6.QtWidgets import (
    QDoubleSpinBox,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QTreeWidget,
    QTreeWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, fmt, tr

TICKS_PER_SECOND = 254_016_000_000
CLIP_ROLE = Qt.ItemDataRole.UserRole + 1

VERDICTS = {
    "pass": N_("Passed"),
    "partial": N_("Partly"),
    "drift": N_("Differs"),
    "notCheckable": N_("Cannot be checked"),
}
CHECKS = {
    "C1": N_("Captions and speech"),
    "C2": N_("Speech length"),
    "C3": N_("Protected content in the audio"),
    "C4": N_("Character voice"),
    "C5": N_("Audio and picture offset"),
}
MESSAGES = (
    N_("The voice gave no word times"),
    N_("There are no captions over the narration"),
    N_("The captions and the speech say different words"),
    N_("A caption starts more than 200 ms from its speech"),
    N_("The captions follow the speech"),
    N_("The speech is within 5% of the target length"),
    N_("The speech misses the target length by more than 5%"),
    N_("No target length was given"),
    N_("The narration audio has no transcript"),
    N_("Some protected content was not recognised in the audio"),
    N_("The protected content is recognised in the audio"),
    N_("There are no character voice profiles"),
    N_("Audio and picture offset needs a person to review it"),
)


class CheckTab(QWidget):
    status = Signal(str)

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = engine
        layout = QVBoxLayout(self)
        self.run_button = QPushButton(tr("Check narration"))
        self.run_button.setObjectName("humanizer.check.run")
        self.run_button.clicked.connect(self.run_checks)
        layout.addWidget(self.run_button)
        length = QHBoxLayout()
        length.addWidget(QLabel(tr("Target length (seconds)")))
        self.target = QDoubleSpinBox(self)
        self.target.setObjectName("humanizer.check.target")
        self.target.setRange(0.0, 1800.0)
        self.target.setDecimals(1)
        length.addWidget(self.target, 1)
        layout.addLayout(length)
        self.tree = QTreeWidget()
        self.tree.setObjectName("humanizer.check.report")
        self.tree.setHeaderLabels([tr("Check"), tr("Result"), tr("Explanation")])
        self.tree.itemActivated.connect(self._go)
        layout.addWidget(self.tree)
        self.empty = QLabel(tr("The sequence has no narration clips"))
        self.empty.hide()
        layout.addWidget(self.empty)

    def params(self) -> dict[str, Any]:
        """A target length applies to one narration: the selected one, else the first."""
        item = self.tree.currentItem() or self.tree.topLevelItem(0)
        if item is not None and item.parent() is not None:
            item = item.parent()
        clip = None if item is None else item.data(0, CLIP_ROLE)
        if self.target.value() <= 0 or not isinstance(clip, int):
            return {}
        return {"clip": clip, "target": round(self.target.value() * TICKS_PER_SECOND)}

    def run_checks(self) -> None:
        self.engine.execute(
            "humanize.check",
            self.params(),
            on_reply=lambda reply, _b=None: self.show_report(reply),
            on_error=self.status.emit,
        )

    def show_report(self, reply: Any) -> None:
        self.tree.clear()
        clips = (reply or {}).get("clips", [])
        self.empty.setVisible(not clips)
        for index, clip in enumerate(clips, 1):
            top = QTreeWidgetItem([fmt(tr("Narration {n}"), n=index), "", ""])
            top.setData(0, Qt.ItemDataRole.UserRole, clip.get("start"))
            top.setData(0, CLIP_ROLE, clip.get("clip"))
            self.tree.addTopLevelItem(top)
            for finding in clip.get("findings", []):
                check, verdict = finding.get("check", ""), finding.get("verdict", "")
                message = finding.get("message", "")
                row = QTreeWidgetItem(
                    [tr(CHECKS.get(check, check)), tr(VERDICTS.get(verdict, verdict)), tr(message)]
                )
                start = finding.get("start")
                row.setData(0, Qt.ItemDataRole.UserRole, clip.get("start") if start is None else start)
                row.setToolTip(2, row.text(2))  # the column is narrower than the sentence
                top.addChild(row)
            top.setExpanded(True)
        for column in range(2):
            self.tree.resizeColumnToContents(column)

    def _go(self, item: QTreeWidgetItem, _column: int) -> None:
        time = item.data(0, Qt.ItemDataRole.UserRole)
        if isinstance(time, int):
            self.engine.execute("playhead.set", {"time": time}, on_error=self.status.emit)
