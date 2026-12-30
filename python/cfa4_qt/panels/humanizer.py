"""Humanizer panel (CFA4-HUMANIZER-001). The Voice tab is in ``humanizer_voice``, the Checks tab in
``humanizer_check``. Text tab (H1a): put a script or a caption next to its
rewrite, see style hints and the protected content, and accept the rewrite only when nothing
protected changed. No language model is used: the rewrite is typed or pasted here.

Every check is a ``humanize.text.*`` engine command. A narration script is taken from and handed
back to the Text to Speech panel, whose Save regenerates the audio in the background.
"""

from __future__ import annotations

import difflib
import html
from collections.abc import Callable
from typing import Any

from PySide6.QtCore import Signal
from PySide6.QtWidgets import (
    QComboBox,
    QHBoxLayout,
    QLabel,
    QPlainTextEdit,
    QPushButton,
    QTabWidget,
    QTextBrowser,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, fmt, tr
from .humanizer_check import CheckTab
from .humanizer_voice import VoiceTab

LANGUAGES = (("hu-HU", "Magyar"), ("en-US", "English"))  # names in their own language
KINDS = {
    "number": N_("Number"),
    "url": N_("Link"),
    "quote": N_("Quotation"),
    "marker": N_("Marker"),
    "name": N_("Name"),
    "term": N_("Term"),
}
CHANGES = {"missing": N_("Missing or changed: {kind} “{value}”"), "added": N_("Added: {kind} “{value}”")}


def diff_html(before: str, after: str) -> str:
    """``after`` against ``before`` by words: deletions struck through, insertions underlined."""
    a, b = before.split(), after.split()
    out: list[str] = []
    for op, i1, i2, j1, j2 in difflib.SequenceMatcher(a=a, b=b, autojunk=False).get_opcodes():
        if op == "equal":
            out.append(html.escape(" ".join(a[i1:i2])))
            continue
        if i2 > i1:
            out.append(f"<s>{html.escape(' '.join(a[i1:i2]))}</s>")
        if j2 > j1:
            out.append(f"<u>{html.escape(' '.join(b[j1:j2]))}</u>")
    return " ".join(out)


def hint_line(hint: dict[str, Any]) -> str:
    kind = hint.get("kind")
    if kind == "phrase":
        return fmt(tr("Stock phrase: “{phrase}”"), phrase=hint.get("value", ""))
    if kind == "repeatedOpening":
        return fmt(tr("{count} sentences start with “{word}”"), count=hint.get("count", 0), word=hint.get("value", ""))
    if kind == "longSentences":
        return fmt(tr("Long sentences: {words} words on average"), words=hint.get("count", 0))
    if kind == "mixedRegister":
        return tr("Formal and informal address are mixed")
    return str(kind)


class HumanizerPanel(QWidget):
    command = Signal(str, dict)
    status = Signal(str)
    to_narration = Signal(str)  # hand the accepted script to the Text to Speech panel

    def __init__(self, engine: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.Humanizer")
        self.engine = engine
        self.narration_text: Callable[[], str] = lambda: ""  # the window sets it
        self.caption: int | None = None
        self.verified: tuple[str, str] | None = None  # (source, rewrite) the engine accepted

        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        self.tabs = QTabWidget(self)
        self.tabs.setObjectName("humanizer.tabs")
        outer.addWidget(self.tabs)
        page = QWidget()
        self.tabs.addTab(page, tr("Text"))
        lay = QVBoxLayout(page)

        row = QHBoxLayout()
        self.source_combo = QComboBox(page)
        self.source_combo.setObjectName("humanizer.source")
        self.source_combo.activated.connect(self._source_picked)
        self.reload_button = self._button(page, tr("Refresh"), "humanizer.refresh", self.reload)
        self.language_combo = QComboBox(page)
        self.language_combo.setObjectName("humanizer.language")
        for code, name in LANGUAGES:
            self.language_combo.addItem(name, code)
        row.addWidget(self.source_combo, 1)
        row.addWidget(self.reload_button)
        row.addWidget(self.language_combo)
        lay.addLayout(row)

        lay.addWidget(QLabel(tr("Original"), page))
        self.source = QPlainTextEdit(page)
        self.source.setObjectName("humanizer.original")
        lay.addWidget(self.source, 1)
        lay.addWidget(QLabel(tr("Rewrite"), page))
        self.rewrite = QPlainTextEdit(page)
        self.rewrite.setObjectName("humanizer.rewrite")
        lay.addWidget(self.rewrite, 1)
        for edit in (self.source, self.rewrite):
            edit.textChanged.connect(self._edited)

        buttons = QHBoxLayout()
        self.hints_button = self._button(page, tr("Style hints"), "humanizer.analyze", self.analyze)
        self.tidy_button = self._button(page, tr("Tidy up"), "humanizer.tidy", self.tidy)
        self.check_button = self._button(page, tr("Check rewrite"), "humanizer.verify", self.verify)
        self.accept_button = self._button(page, tr("Accept"), "humanizer.accept", self.accept)
        self.reject_button = self._button(page, tr("Reject"), "humanizer.reject", self.reject)
        for button in (self.hints_button, self.tidy_button, self.check_button, self.accept_button, self.reject_button):
            buttons.addWidget(button)
        lay.addLayout(buttons)

        self.report = QTextBrowser(page)
        self.report.setObjectName("humanizer.report")
        lay.addWidget(self.report, 1)
        self.voice_tab = VoiceTab(engine, self)
        self.voice_tab.to_narration.connect(self.to_narration)
        self.voice_tab.status.connect(self.status)
        self.tabs.addTab(self.voice_tab, tr("Voice"))
        # H4 (picture) waits for a video lip sync model; the tab says so instead of being missing
        picture = self.tabs.addTab(QWidget(self), tr("Picture (lip sync)"))
        self.tabs.setTabEnabled(picture, False)
        self.tabs.setTabToolTip(picture, tr("Lip sync is not available yet"))
        self.check_tab = CheckTab(engine, self)
        self.check_tab.status.connect(self.status)
        self.tabs.addTab(self.check_tab, tr("Checks"))
        self._fill_sources([])
        self._edited()

    def _button(self, parent: QWidget, text: str, name: str, slot: Callable[[], None]) -> QPushButton:
        button = QPushButton(text, parent)
        button.setObjectName(name)
        button.clicked.connect(lambda _checked=False: slot())
        return button

    def _fill_sources(self, captions: list[dict[str, Any]]) -> None:
        self.source_combo.clear()
        self.source_combo.addItem(tr("Pasted text"), None)
        self.source_combo.addItem(tr("Text to Speech script"), "narration")
        for c in captions:
            self.source_combo.addItem(" ".join(str(c.get("text") or "").split())[:60], c)

    def reload(self) -> None:
        """List the captions of the active sequence as sources."""

        def done(reply: Any, _binary: bytes | None = None) -> None:
            tracks = reply.get("tracks") if isinstance(reply, dict) else None
            self._fill_sources([c for t in tracks or [] for c in t.get("captions") or []])
            self.caption = None
            self._edited()

        self.engine.execute("captions.list", {}, done, self._failed)

    def _source_picked(self, index: int) -> None:
        data = self.source_combo.itemData(index)
        self.caption = int(data["id"]) if isinstance(data, dict) else None
        if isinstance(data, dict):
            self.source.setPlainText(str(data.get("text") or ""))
        elif data == "narration":
            self.source.setPlainText(self.narration_text())
        self.rewrite.setPlainText(self.source.toPlainText())

    def _edited(self) -> None:
        self.verified = None
        has = bool(self.source.toPlainText().strip())
        both = has and bool(self.rewrite.toPlainText().strip())
        self.hints_button.setEnabled(has)
        self.tidy_button.setEnabled(has)
        self.check_button.setEnabled(both)
        self.accept_button.setEnabled(False)
        self.reject_button.setEnabled(bool(self.rewrite.toPlainText()))

    def _failed(self, message: str) -> None:
        self.status.emit(message)
        self.report.setPlainText(message)

    def analyze(self) -> None:
        def done(reply: Any, _binary: bytes | None = None) -> None:
            hints = [hint_line(h) for h in reply.get("hints") or []] or [tr("No style hints")]
            protected = [f"{tr(KINDS.get(p.get('kind'), str(p.get('kind'))))}: {p.get('value')}" for p in reply.get("protected") or []]
            lines = [*hints, "", tr("Protected content"), *protected]
            self.report.setPlainText("\n".join(lines))

        self.engine.execute("humanize.text.analyze", self._params(text=self.source.toPlainText()), done, self._failed)

    def tidy(self) -> None:
        """Put the source with spacing and punctuation tidied into the rewrite box."""

        def done(reply: Any, _binary: bytes | None = None) -> None:
            self.rewrite.setPlainText(str(reply.get("normalized") or ""))

        self.engine.execute("humanize.text.analyze", self._params(text=self.source.toPlainText()), done, self._failed)

    def verify(self) -> None:
        source, rewrite = self.source.toPlainText(), self.rewrite.toPlainText()

        def done(reply: Any, _binary: bytes | None = None) -> None:
            if (source, rewrite) != (self.source.toPlainText(), self.rewrite.toPlainText()):
                return  # edited while the engine was checking
            if reply.get("ok") is True:
                self.verified = (source, rewrite)
                self.accept_button.setEnabled(True)
                self.report.setHtml(f"<p>{html.escape(tr('Nothing protected changed'))}</p><p>{diff_html(source, rewrite)}</p>")
                return
            lines = [
                fmt(
                    tr(CHANGES.get(v.get("change"), CHANGES["missing"])),
                    kind=tr(KINDS.get(v.get("kind"), str(v.get("kind")))),
                    value=v.get("value", ""),
                )
                for v in reply.get("violations") or []
            ]
            self.report.setPlainText("\n".join(lines))

        self.engine.execute("humanize.text.verify", self._params(source=source, candidate=rewrite), done, self._failed)

    def accept(self) -> None:
        if self.verified is None:
            return
        source, rewrite = self.verified
        if self.caption is not None:
            # the engine verifies again against the caption as it is now: one undo step
            def done(_reply: Any, _binary: bytes | None = None) -> None:
                self.status.emit(tr("Rewrite applied"))
                self.reload()

            self.engine.execute("humanize.text.apply", self._params(caption=self.caption, text=rewrite), done, self._failed)
        else:
            if self.source_combo.currentData() == "narration":
                self.to_narration.emit(rewrite)
            self.source.setPlainText(rewrite)
            self.status.emit(tr("Rewrite applied"))

    def reject(self) -> None:
        """Drop the rewrite; the project is not touched."""
        self.rewrite.clear()
        self.report.clear()

    def _params(self, **params: Any) -> dict[str, Any]:
        return {**params, "lang": self.language_combo.currentData()}


__all__ = ["HumanizerPanel", "diff_html", "hint_line"]
