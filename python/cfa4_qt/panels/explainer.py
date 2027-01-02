"""Graphics and Titles ▸ Build Explainer Video: the explainer script window (CFA4-EXPLAINER-VIDEO-001).

Open a scene list (JSON), preview what ``explainer.build`` or ``explainer.update`` would make
(``dryRun``), then run it: each is one undo step.

Automation ids: the dialog ``explainer``, ``explainer.open``, ``explainer.path``, ``explainer.scenes``,
``explainer.build``, ``explainer.update``, ``explainer.cancel``, ``explainer.close``.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtWidgets import (
    QDialog,
    QFileDialog,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QPushButton,
    QVBoxLayout,
    QWidget,
)
from shiboken6 import isValid

from ..design import content_panels as CP
from ..design import scale
from ..engine import EngineClient
from ..i18n import fmt, tr
from ..timecode import TICKS_PER_SECOND


def scene_lines(result: Any) -> list[str]:
    """One line per scene of an ``explainer.build`` / ``explainer.update`` answer."""
    scenes = result.get("scenes") if isinstance(result, dict) else None
    lines: list[str] = []
    for scene in scenes if isinstance(scenes, list) else []:
        if not isinstance(scene, dict):
            continue
        start, duration = scene.get("start"), scene.get("duration")
        if not isinstance(start, int) or not isinstance(duration, int):
            continue
        line = f"{scene.get('id')}   {start / TICKS_PER_SECOND:.2f} s   +{duration / TICKS_PER_SECOND:.2f} s"
        warnings = scene.get("warnings")
        if isinstance(warnings, list) and warnings:
            line += "   ⚠ " + "; ".join(str(w) for w in warnings)
        lines.append(line)
    return lines


class ExplainerDialog(QDialog):
    def __init__(self, parent: QWidget, engine: EngineClient, done: Callable[[str], None]) -> None:
        super().__init__(parent)
        self.setObjectName("explainer")
        self.setWindowTitle(tr("Explainer Script"))
        self.engine = engine
        self.done_message = done
        # only the reply of the newest preview counts; `previewing` while one is on its way
        self._preview_id = 0
        self._previewing = False
        self._previewed = ""
        lay = QVBoxLayout(self)
        top = QHBoxLayout()
        self.path = QLineEdit(self)
        self.path.setObjectName("explainer.path")
        self.path.returnPressed.connect(self.preview)
        self.path.editingFinished.connect(self._path_left)
        top.addWidget(self.path, 1)
        top.addWidget(self._button("explainer.open", tr("Open…"), self.choose))
        lay.addLayout(top)
        self.scenes = QListWidget(self)
        self.scenes.setObjectName("explainer.scenes")
        lay.addWidget(self.scenes, 1)
        self.error = QLabel("", self)
        self.error.setStyleSheet(f"color: {CP.ERROR_SALMON};")
        self.error.setWordWrap(True)
        self.error.hide()
        lay.addWidget(self.error)
        row = QHBoxLayout()
        row.addStretch(1)
        self.cancel_button = self._button("explainer.cancel", tr("Cancel"), self.cancel)
        self.cancel_button.setEnabled(False)
        row.addWidget(self.cancel_button)
        row.addWidget(self._button("explainer.close", tr("Close"), self.reject))
        self.update_button = self._button("explainer.update", tr("Update"), lambda: self.run("explainer.update"))
        row.addWidget(self.update_button)
        self.build_button = self._button("explainer.build", tr("Build"), lambda: self.run("explainer.build"))
        row.addWidget(self.build_button)
        lay.addLayout(row)
        self.resize(scale.px(520), scale.px(360))
        self._ready(None)

    def _button(self, name: str, text: str, slot: Callable[[], None]) -> QPushButton:
        b = QPushButton(text, self)
        b.setObjectName(name)
        b.setAutoDefault(False)
        b.clicked.connect(slot)
        return b

    def _ready(self, command: str | None) -> None:
        """Only the command whose preview succeeded can be run."""
        self.build_button.setEnabled(command == "explainer.build")
        self.update_button.setEnabled(command == "explainer.update")

    def _fail(self, message: str) -> None:
        self.error.setText(message)
        self.error.show()

    def choose(self) -> None:
        path, _f = QFileDialog.getOpenFileName(self, tr("Explainer Script"), "", "JSON (*.json)")
        if path:
            self.path.setText(path)
            self.preview()

    def _path_left(self) -> None:
        """Leaving the field previews a changed path only: a preview speaks the whole list."""
        if self.path.text().strip() != self._previewed:
            self.preview()

    def _busy(self, on: bool) -> None:
        self._previewing = on
        self.cancel_button.setEnabled(on)
        if on:
            self.setCursor(Qt.CursorShape.BusyCursor)
        else:
            self.unsetCursor()

    def preview(self) -> None:
        """A new video is previewed as a build; one the sequence already has, as an update."""
        path = self.path.text().strip()
        self._previewed = path
        self._preview_id += 1
        ticket = self._preview_id
        self.scenes.clear()
        self.error.hide()
        self._ready(None)
        if not path:
            self._busy(False)
            return
        self._busy(True)

        def current() -> bool:
            return isValid(self) and ticket == self._preview_id and path == self.path.text().strip()

        def shown(command: str, result: Any) -> None:
            if not current():
                return
            self._busy(False)
            self.scenes.clear()
            self.scenes.addItems(scene_lines(result))
            self._ready(command)

        def not_new(build_error: str) -> None:
            if not current():
                return

            def refused(_message: str) -> None:
                if current():
                    self._busy(False)
                    self._fail(build_error)

            self.engine.execute(
                "explainer.update",
                {"path": path, "dryRun": True},
                on_reply=lambda r, _b: shown("explainer.update", r),
                on_error=refused,
            )

        self.engine.execute(
            "explainer.build",
            {"path": path, "dryRun": True},
            on_reply=lambda r, _b: shown("explainer.build", r),
            on_error=not_new,
        )

    def cancel(self) -> None:
        """Stop the running command: nothing it made stays in the project."""
        if self._previewing:
            self._preview_id += 1
            self._previewed = ""
            self._busy(False)
        self.cancel_button.setEnabled(False)
        self.engine.execute("explainer.cancel", {})

    def done(self, result: int) -> None:
        """Closing the window also stops a preview that nobody will see."""
        if self._previewing:
            self.cancel()
        super().done(result)

    def run(self, command: str) -> None:
        self.error.hide()
        self._ready(None)
        self._preview_id += 1
        self._busy(False)
        self.cancel_button.setEnabled(True)
        report = self.done_message

        def finished(result: Any, _b: bytes | None) -> None:
            if not isValid(self):
                report(fmt("Explainer video scenes: {count}", count=len(scene_lines(result))))
                return
            self.cancel_button.setEnabled(False)
            self.scenes.clear()
            self.scenes.addItems(scene_lines(result))
            report(fmt("Explainer video scenes: {count}", count=self.scenes.count()))
            self._ready("explainer.update")

        def failed(message: str) -> None:
            if not isValid(self):
                return
            self.cancel_button.setEnabled(False)
            self._fail(message)
            self._ready(command)

        self.engine.execute(command, {"path": self.path.text().strip()}, on_reply=finished, on_error=failed)
