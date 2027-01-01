"""Humanizer panel, Voice tab (CFA4-HUMANIZER-001, H2): a narration script phrase by phrase, with
its tempo, pauses and pronunciations, fitted to a length, and a few takes to compare.

The plan and the script are made by the ``humanize.voice.*`` engine commands. Synthesis and
playback are the Text to Speech panel's: the window sets ``listen``, ``prepare``, ``voice`` and
``narration_text``.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtCore import Qt, Signal
from PySide6.QtWidgets import (
    QComboBox,
    QHBoxLayout,
    QHeaderView,
    QLabel,
    QPlainTextEdit,
    QPushButton,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, fmt, tr
from ..interaction.spin import CalcDoubleSpinBox

TICKS_PER_SECOND = 254_016_000_000
MAX_TAKES = 5
FIT_STATUS = {
    "fits": N_("The length fits"),
    "adjusted": N_("Tempo adjusted to the length"),
    "needsShorterText": N_("A shorter text is needed"),
    "needsLongerText": N_("A longer text is needed"),
}


def parse_lexicon(text: str) -> list[dict[str, str]]:
    """``written = spoken`` lines; other lines are left out."""
    pairs = (line.split("=", 1) for line in text.splitlines() if "=" in line)
    return [{"written": w.strip(), "spoken": s.strip()} for w, s in pairs if w.strip() and s.strip()]


class VoiceTab(QWidget):
    to_narration = Signal(str)  # the finished script, for the Text to Speech panel
    status = Signal(str)

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.Humanizer.voice")
        self.engine = engine
        self.narration_text: Callable[[], str] = lambda: ""
        self.voice: Callable[[], dict[str, Any]] = dict
        self.listen: Callable[[str], None] = lambda _script: None
        self.prepare: Callable[[str, Callable[[], None]], None] = lambda _script, then: then()
        self.takes: list[dict[str, Any]] = []

        lay = QVBoxLayout(self)
        self.source = QPlainTextEdit(self)
        self.source.setObjectName("humanizer.voice.script")
        self.source.setPlaceholderText(tr("Narration script"))
        lay.addWidget(self.source, 1)
        row = QHBoxLayout()
        self.load_button = self._button(tr("Text to Speech script"), "humanizer.voice.load", self.load)
        self.plan_button = self._button(tr("Plan delivery"), "humanizer.voice.plan", self.plan)
        row.addWidget(self.load_button)
        row.addWidget(self.plan_button)
        lay.addLayout(row)

        self.table = QTableWidget(0, 3, self)
        self.table.setObjectName("humanizer.voice.phrases")
        self.table.setHorizontalHeaderLabels([tr("Phrase"), tr("Length scale"), tr("Pause in milliseconds")])
        self.table.horizontalHeader().setSectionResizeMode(0, QHeaderView.ResizeMode.Stretch)
        lay.addWidget(self.table, 2)
        lay.addWidget(QLabel(tr("Pronunciations, one per line: written = spoken"), self))
        self.lexicon = QPlainTextEdit(self)
        self.lexicon.setObjectName("humanizer.voice.lexicon")
        lay.addWidget(self.lexicon, 1)

        fit = QHBoxLayout()
        fit.addWidget(QLabel(tr("Target length (seconds)"), self))
        self.target = CalcDoubleSpinBox(self)
        self.target.setObjectName("humanizer.voice.target")
        self.target.setRange(0.0, 1800.0)
        self.target.setDecimals(1)
        self.fit_button = self._button(tr("Fit length"), "humanizer.voice.fit", self.fit)
        fit.addWidget(self.target, 1)
        fit.addWidget(self.fit_button)
        lay.addLayout(fit)

        takes = QHBoxLayout()
        self.take_combo = QComboBox(self)
        self.take_combo.setObjectName("humanizer.voice.takes")
        self.take_combo.activated.connect(self._pick_take)
        self.take_button = self._button(tr("Save take"), "humanizer.voice.saveTake", self.save_take)
        takes.addWidget(self.take_combo, 1)
        takes.addWidget(self.take_button)
        lay.addLayout(takes)

        act = QHBoxLayout()
        self.listen_button = self._button(tr("Listen"), "humanizer.voice.listen", lambda: self._with_script(self.listen))
        self.send_button = self._button(tr("Send to Text to Speech"), "humanizer.voice.send", lambda: self._with_script(self.to_narration.emit))
        act.addWidget(self.listen_button)
        act.addWidget(self.send_button)
        lay.addLayout(act)
        self.report = QLabel(self)
        self.report.setObjectName("humanizer.voice.report")
        self.report.setWordWrap(True)
        lay.addWidget(self.report)
        self._enable()

    def _button(self, text: str, name: str, slot: Callable[[], None]) -> QPushButton:
        button = QPushButton(text, self)
        button.setObjectName(name)
        button.clicked.connect(lambda _checked=False: slot())
        return button

    def _enable(self) -> None:
        has = self.table.rowCount() > 0
        for button in (self.fit_button, self.take_button, self.listen_button, self.send_button):
            button.setEnabled(has)

    def _failed(self, message: str) -> None:
        self.status.emit(message)
        self.report.setText(message)

    def load(self) -> None:
        self.source.setPlainText(self.narration_text())

    def plan(self) -> None:
        self.engine.execute("humanize.voice.plan", {"text": self.source.toPlainText()}, self.show_plan, self._failed)

    def show_plan(self, plan: dict[str, Any], _binary: bytes | None = None) -> None:
        phrases = plan.get("phrases") or []
        self.table.setRowCount(len(phrases))
        for row, p in enumerate(phrases):
            values = (p.get("text", ""), f"{float(p.get('lengthScale', 1.0)):.2f}", str(p.get("pauseMs", 0)))
            for col, value in enumerate(values):
                item = QTableWidgetItem(str(value))
                if col:
                    item.setTextAlignment(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
                self.table.setItem(row, col, item)
        self.lexicon.setPlainText("\n".join(f"{s['written']} = {s['spoken']}" for s in plan.get("lexicon") or []))
        self.report.clear()
        self._enable()

    def current(self) -> dict[str, Any]:
        """The plan as edited. Values are checked by the engine; only non-numbers fail here."""
        phrases = []
        for row in range(self.table.rowCount()):
            cells = [self.table.item(row, col) for col in range(3)]
            text, scale, pause = (c.text().strip() if c else "" for c in cells)
            phrases.append({"text": text, "lengthScale": float(scale.replace(",", ".")), "pauseMs": int(pause or 0)})
        return {"phrases": phrases, "lexicon": parse_lexicon(self.lexicon.toPlainText())}

    def _current(self) -> dict[str, Any] | None:
        try:
            return self.current()
        except ValueError:
            self._failed(tr("Length scale and pause must be numbers"))
            return None

    def _with_script(self, then: Callable[[str], None]) -> None:
        plan = self._current()
        if plan is not None:
            self.engine.execute("humanize.voice.script", plan, lambda r, _b=None: then(str(r.get("script") or "")), self._failed)

    def fit(self) -> None:
        plan = self._current()
        if plan is None or self.target.value() <= 0:
            return
        target = round(self.target.value() * TICKS_PER_SECOND)

        def done(reply: dict[str, Any], _binary: bytes | None = None) -> None:
            self.show_plan(reply)
            seconds = int(reply.get("measured") or 0) / TICKS_PER_SECOND
            verdict = tr(FIT_STATUS.get(str(reply.get("status")), "The length fits"))
            self.report.setText(fmt(tr("{verdict}: {seconds} seconds"), verdict=verdict, seconds=f"{seconds:.1f}"))

        def measure() -> None:
            self.engine.execute("humanize.voice.fit", {**self.voice(), **plan, "target": target}, done, self._failed)

        # synthesize in the background first, so that the measurement finds it ready
        self._with_script(lambda script: self.prepare(script, measure))

    def save_take(self) -> None:
        plan = self._current()
        if plan is None:
            return
        if len(self.takes) >= MAX_TAKES:
            self.takes.pop(0)
        self.takes.append(plan)
        self.take_combo.clear()
        self.take_combo.addItems([fmt(tr("Saved take {n}"), n=i + 1) for i in range(len(self.takes))])
        self.take_combo.setCurrentIndex(len(self.takes) - 1)

    def _pick_take(self, index: int) -> None:
        if 0 <= index < len(self.takes):
            self.show_plan(self.takes[index])


__all__ = ["VoiceTab", "parse_lexicon"]
