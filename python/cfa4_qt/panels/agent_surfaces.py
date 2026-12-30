"""Agent Surfaces panel (CFA4-AG-UI-INTEGRATION-001 F2): the surfaces the engine holds
(``agentUi.list`` / ``agentUi.get``), each inside a "Made by AI" frame, drawn by
:mod:`cfa4_qt.agent_surface_view`. **Load Sample** replays a recorded surface (``agentUi.sample``),
so the panel can be tried without an AI. It approves and executes nothing.

The panel reads only while it is shown, and again on the engine's ``agentUiChanged`` event; a surface
whose version did not change keeps its widgets, so the user's local input stays.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import Qt, QTimer
from PySide6.QtWidgets import QFrame, QHBoxLayout, QLabel, QPushButton, QScrollArea, QVBoxLayout, QWidget

from ..agent_surface_view import SurfaceView, plain_tooltip
from ..design import scale
from ..i18n import fmt, tr

MAX_SURFACES = 16  # the engine's own limit: what an engine sends is untrusted


class SurfaceFrame(QFrame):
    """One surface with its "Made by AI" header."""

    def __init__(self, panel: AgentSurfacesPanel, snapshot: dict[str, Any]) -> None:
        super().__init__(panel)
        self.surface_id = str(snapshot.get("surfaceId") or "")
        self.version = snapshot.get("version")
        self.setObjectName(f"agentSurfaces.frame.{self.surface_id[:100]}")
        self.setFrameShape(QFrame.Shape.Box)
        self.setAccessibleName(tr("Made by AI"))
        layout = QVBoxLayout(self)
        header = QHBoxLayout()
        badge = QLabel(tr("Made by AI"), self)
        badge.setObjectName("agentSurfaces.badge")
        font = badge.font()
        font.setBold(True)
        badge.setFont(font)
        header.addWidget(badge)
        name = QLabel(self)
        name.setTextFormat(Qt.TextFormat.PlainText)
        name.setText(self.surface_id[:100])
        name.setEnabled(False)
        header.addWidget(name)
        warnings = [str(w) for w in snapshot.get("warnings") or []][:20]
        if warnings:
            note = QLabel(fmt("Compatibility warnings: {count}", count=len(warnings)), self)
            note.setObjectName("agentSurfaces.warnings")
            note.setToolTip(plain_tooltip("\n".join(warnings)))
            note.setAccessibleDescription("\n".join(warnings))
            header.addWidget(note)
        header.addStretch(1)
        close = QPushButton(tr("Close Surface"), self)
        close.setObjectName("agentSurfaces.close")
        close.setAutoDefault(False)
        close.clicked.connect(lambda: panel.close_surface(self.surface_id))
        header.addWidget(close)
        layout.addLayout(header)
        self.view = SurfaceView(snapshot, self)
        self.view.notice.connect(panel.show_notice)
        layout.addWidget(self.view)


class AgentSurfacesPanel(QWidget):
    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.AgentSurfaces")
        self.engine = engine
        self.frames: dict[str, SurfaceFrame] = {}
        self._shown = False
        bar = QHBoxLayout()
        self.sample = QPushButton(tr("Load Sample"), self)
        self.sample.setObjectName("agentSurfaces.sample")
        self.sample.clicked.connect(self.load_sample)
        bar.addWidget(self.sample)
        self.notice = QLabel("", self)
        self.notice.setObjectName("agentSurfaces.notice")
        self.notice.setTextFormat(Qt.TextFormat.PlainText)
        self.notice.setWordWrap(True)
        bar.addWidget(self.notice, 1)
        self.empty = QLabel(tr("No agent surfaces yet."), self)
        self.empty.setObjectName("agentSurfaces.empty")
        self.empty.setEnabled(False)
        host = QWidget()
        self.column = QVBoxLayout(host)
        self.column.setContentsMargins(0, 0, 0, 0)
        self.column.addStretch(1)
        self.area = QScrollArea(self)
        self.area.setWidgetResizable(True)
        self.area.setWidget(host)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(scale.px(8), scale.px(6), scale.px(8), scale.px(6))
        layout.addLayout(bar)
        layout.addWidget(self.empty)
        layout.addWidget(self.area, 1)
        self._again = QTimer(self)
        self._again.setSingleShot(True)
        self._again.setInterval(0)  # several events in one batch are read once
        self._again.timeout.connect(self.refresh)

    # ----- visibility and events -----
    def watch(self, visible: bool) -> None:
        self._shown = visible
        if visible:
            self.refresh()

    def on_changed(self) -> None:
        if self._shown:
            self._again.start()

    def show_notice(self, text: str) -> None:
        self.notice.setText(text)

    # ----- engine -----
    def _execute(self, command: str, params: dict[str, Any], on_reply: Any) -> None:
        if self.engine.running:
            self.engine.execute(command, params, on_reply=on_reply, on_error=self.show_notice)

    def load_sample(self) -> None:
        self.notice.setText("")
        self._execute("agentUi.sample", {}, lambda _r, _b: self.refresh())

    def close_surface(self, surface_id: str) -> None:
        self._execute("agentUi.close", {"surfaceId": surface_id}, lambda _r, _b: self.refresh())

    def refresh(self) -> None:
        self._execute("agentUi.list", {}, self._on_list)

    def _on_list(self, result: Any, _b: bytes | None) -> None:
        raw = result.get("surfaces") if isinstance(result, dict) else None
        listed = {s["surfaceId"]: s.get("version") for s in raw or [] if isinstance(s, dict) and isinstance(s.get("surfaceId"), str)}
        listed = dict(list(listed.items())[:MAX_SURFACES])
        for surface_id in [i for i in self.frames if i not in listed]:
            self._drop(surface_id)
        for surface_id, version in listed.items():
            frame = self.frames.get(surface_id)
            if frame is None or frame.version != version:
                self._execute("agentUi.get", {"surfaceId": surface_id}, self._on_surface)
        self.empty.setVisible(not listed)

    def _on_surface(self, result: Any, _b: bytes | None) -> None:
        if not isinstance(result, dict) or not isinstance(result.get("surfaceId"), str):
            return
        surface_id = result["surfaceId"]
        old = self.frames.get(surface_id)
        if old is not None and old.version == result.get("version"):
            return
        focus = None
        focused = self.focusWidget()
        if old is not None and focused is not None and old.isAncestorOf(focused):
            focus = focused.objectName()
        index = self.column.indexOf(old) if old is not None else self.column.count() - 1
        if old is not None:
            self._drop(surface_id)
        frame = SurfaceFrame(self, result)
        self.frames[surface_id] = frame
        self.column.insertWidget(index, frame)
        self.empty.hide()
        if focus:
            again = frame.findChild(QWidget, focus)
            if again is not None:
                again.setFocus()

    def _drop(self, surface_id: str) -> None:
        frame = self.frames.pop(surface_id, None)
        if frame is not None:
            self.column.removeWidget(frame)
            frame.hide()
            frame.deleteLater()


__all__ = ["AgentSurfacesPanel", "SurfaceFrame"]
