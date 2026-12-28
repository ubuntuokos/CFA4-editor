"""Tools ▸ Expressions… (CFA4-AX-INTERPRETER-001, X4 / N3-6'): the CFX expression editor.

A non-modal window over the engine's ``expr.*`` commands: the project's expressions, a source editor with
syntax highlighting, the compile state (``expr.check``: ok, or the error with line and column, shown in the
editor), what the expression reads, writes and declares as parameters, the built-in function list (a double
click inserts a call), save and remove (one undo step each), and **Run on a volume…** (``expr.bake``: a
``.vdb`` in, a new ``.vdb`` out, never over the input). It holds no language logic and stores nothing itself.

Approval is not here. The trust of a source is a per-machine decision that ``expr.approve`` (``human_only``,
R5.12) records, and the GUI's own confirmation path for it (ADR 0017) is not on ``main`` yet, so the panel only
*shows* whether this machine trusts the source. The render-path preview (``expr.run_preview``) waits for the
N2 preview path; until then **Run on a volume…** is the way to see a result.

Every widget has an automation id (``expr.*``) and the state reads and sets as JSON (``ui_state`` /
``set_ui_state``).
"""

from __future__ import annotations

import re
from typing import Any

from PySide6.QtCore import QTimer, Qt
from PySide6.QtGui import QColor, QFont, QSyntaxHighlighter, QTextCharFormat, QTextCursor
from PySide6.QtWidgets import (
    QDialog,
    QFileDialog,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QPlainTextEdit,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..i18n import TR, tr
from ..design import content_panels as CP
from ..design import scale

ID_ROLE = int(Qt.ItemDataRole.UserRole)
CHECK_DELAY_MS = 300
# the built-in functions and their signatures (docs/expr-language.md; the test compares the names with the compiler's table)
FUNCTIONS: tuple[tuple[str, str], ...] = (
    ("abs", "abs(x)"),
    ("min", "min(a, b)"),
    ("max", "max(a, b)"),
    ("clamp", "clamp(x, lo, hi)"),
    ("floor", "floor(x)"),
    ("ceil", "ceil(x)"),
    ("round", "round(x)"),
    ("sqrt", "sqrt(x)"),
    ("pow", "pow(a, b)"),
    ("exp", "exp(x)"),
    ("log", "log(x)"),
    ("sin", "sin(x)"),
    ("cos", "cos(x)"),
    ("tan", "tan(x)"),
    ("atan2", "atan2(y, x)"),
    ("lerp", "lerp(a, b, t)"),
    ("smoothstep", "smoothstep(e0, e1, x)"),
    ("step", "step(edge, x)"),
    ("fit", "fit(x, inLo, inHi, outLo, outHi)"),
    ("length", "length(v)"),
    ("dot", "dot(a, b)"),
    ("cross", "cross(a, b)"),
    ("normalize", "normalize(v)"),
    ("noise", "noise(p)"),
    ("hash", "hash(i, ...)"),
    ("rand", "rand(a, b)"),
)
KEYWORDS = ("reads", "writes", "param", "if", "else", "for", "in", "true", "false")
TYPES = ("float", "int", "bool", "vec3")
SAMPLE = "reads @density;\nwrites @density;\n\n@density = @density * 0.5;\n"


def as_int(value: Any) -> int | None:
    """An integer, or None for anything else (a bool is not one)."""
    return value if isinstance(value, int) and not isinstance(value, bool) else None


def _fmt(color: str, bold: bool = False, italic: bool = False) -> QTextCharFormat:
    f = QTextCharFormat()
    f.setForeground(QColor(color))
    if bold:
        f.setFontWeight(QFont.Weight.Bold)
    f.setFontItalic(italic)
    return f


class CfxHighlighter(QSyntaxHighlighter):
    """Colours keywords, types, built-in functions, ``@attributes``, numbers and comments (also ``/* */`` over lines)."""

    def __init__(self, document: Any) -> None:
        super().__init__(document)
        names = "|".join(re.escape(n) for n, _ in FUNCTIONS)
        self._rules: list[tuple[re.Pattern[str], QTextCharFormat]] = [
            (re.compile(r"\b\d+(\.\d+)?([eE][+-]?\d+)?\b"), _fmt(CP.EXPR_NUMBER)),
            (re.compile(rf"\b({names})\b(?=\s*\()"), _fmt(CP.EXPR_FUNCTION)),
            (re.compile(r"\b(" + "|".join(TYPES) + r")\b"), _fmt(CP.EXPR_TYPE, bold=True)),
            (re.compile(r"\b(" + "|".join(KEYWORDS) + r")\b"), _fmt(CP.EXPR_KEYWORD, bold=True)),
            (re.compile(r"@[A-Za-z_][A-Za-z0-9_]*"), _fmt(CP.EXPR_VARIABLE)),
            (re.compile(r"//[^\n]*"), _fmt(CP.EXPR_COMMENT, italic=True)),
        ]
        self._comment = _fmt(CP.EXPR_COMMENT, italic=True)

    def highlightBlock(self, text: str) -> None:  # noqa: N802 (Qt override)
        for pattern, fmt_ in self._rules:
            for m in pattern.finditer(text):
                self.setFormat(m.start(), m.end() - m.start(), fmt_)
        # block comments: state 1 = inside one at the end of the previous line
        self.setCurrentBlockState(0)
        pos = 0
        if self.previousBlockState() == 1:
            end = text.find("*/")
            if end < 0:
                self.setFormat(0, len(text), self._comment)
                self.setCurrentBlockState(1)
                return
            self.setFormat(0, end + 2, self._comment)
            pos = end + 2
        while True:
            start = text.find("/*", pos)
            if start < 0:
                return
            end = text.find("*/", start + 2)
            if end < 0:
                self.setFormat(start, len(text) - start, self._comment)
                self.setCurrentBlockState(1)
                return
            self.setFormat(start, end + 2 - start, self._comment)
            pos = end + 2


class ExprPanel(QDialog):
    def __init__(self, win: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.win = win
        self.engine = win.engine
        self.setObjectName("dialog.expr")
        self.setWindowTitle(tr("Expressions…").rstrip("…"))
        self.setModal(False)
        self.resize(820, 600)
        self._items: list[dict[str, Any]] = []
        self._check: dict[str, Any] = {}
        self._dirty = False
        self._timer = QTimer(self)
        self._timer.setSingleShot(True)
        self._timer.setInterval(CHECK_DELAY_MS)
        self._timer.timeout.connect(self.run_check)

        root = QHBoxLayout(self)
        left = QVBoxLayout()
        self.items = QListWidget()
        self.items.setObjectName("expr.list")
        self.items.currentRowChanged.connect(self._row_changed)
        left.addWidget(self.items, 1)
        left.addWidget(QLabel(tr("Functions:")))
        self.functions = QListWidget()
        self.functions.setObjectName("expr.functions")
        for name, sig in FUNCTIONS:
            it = QListWidgetItem(sig)
            it.setData(ID_ROLE, name)
            self.functions.addItem(it)
        self.functions.itemDoubleClicked.connect(self._insert_function)
        left.addWidget(self.functions, 1)
        root.addLayout(left, 1)

        right = QVBoxLayout()
        name_row = QHBoxLayout()
        name_row.addWidget(QLabel(tr("Name:")))
        self.name = QLineEdit()
        self.name.setObjectName("expr.name")
        self.name.textEdited.connect(self._edited)
        name_row.addWidget(self.name, 1)
        right.addLayout(name_row)
        self.source = QPlainTextEdit()
        self.source.setObjectName("expr.source")
        self.source.setTabStopDistance(32.0)
        font = QFont("monospace")
        font.setStyleHint(QFont.StyleHint.Monospace)
        self.source.setFont(font)
        self.highlighter = CfxHighlighter(self.source.document())
        self.source.textChanged.connect(self._edited)
        right.addWidget(self.source, 3)
        self.state = QLabel("")
        self.state.setObjectName("expr.state")
        self.state.setWordWrap(True)
        right.addWidget(self.state)
        self.diagnostics = QListWidget()
        self.diagnostics.setObjectName("expr.diagnostics")
        self.diagnostics.itemActivated.connect(self._goto_diagnostic)
        self.diagnostics.setMaximumHeight(scale.px(70))
        right.addWidget(self.diagnostics)
        self.info = QListWidget()
        self.info.setObjectName("expr.info")
        self.info.setMaximumHeight(scale.px(90))
        right.addWidget(self.info)
        self.approval = QLabel("")
        self.approval.setObjectName("expr.approval")
        self.approval.setWordWrap(True)
        right.addWidget(self.approval)

        bake = QHBoxLayout()
        self.input = QLineEdit()
        self.input.setObjectName("expr.input")
        self.input.setPlaceholderText("in.vdb")
        self.output = QLineEdit()
        self.output.setObjectName("expr.output")
        self.output.setPlaceholderText("out.vdb")
        browse = QPushButton(tr("Browse…"))
        browse.setObjectName("expr.browseInput")
        browse.clicked.connect(lambda _c=False: self.choose_input())
        bake.addWidget(self.input, 1)
        bake.addWidget(browse)
        bake.addWidget(self.output, 1)
        right.addLayout(bake)

        self.status = QLabel("")
        self.status.setObjectName("expr.status")
        self.status.setWordWrap(True)
        right.addWidget(self.status)

        buttons = QHBoxLayout()
        self.new_button = QPushButton(tr("New"))
        self.new_button.setObjectName("expr.new")
        self.new_button.clicked.connect(lambda _c=False: self.new_expression())
        self.save_button = QPushButton(tr("Save"))
        self.save_button.setObjectName("expr.save")
        self.save_button.clicked.connect(lambda _c=False: self.run_save())
        self.run_button = QPushButton(tr("Run on a volume…"))
        self.run_button.setObjectName("expr.run")
        self.run_button.clicked.connect(lambda _c=False: self.run_bake())
        self.remove_button = QPushButton(tr("Remove"))
        self.remove_button.setObjectName("expr.remove")
        self.remove_button.clicked.connect(lambda _c=False: self.run_remove())
        close = QPushButton(tr("Close"))
        close.setObjectName("expr.close")
        close.clicked.connect(self.close)
        for b in (self.new_button, self.save_button, self.run_button, self.remove_button):
            buttons.addWidget(b)
        buttons.addStretch(1)
        buttons.addWidget(close)
        right.addLayout(buttons)
        root.addLayout(right, 3)
        self._sync()
        self.refresh()

    # ----- engine -----
    def refresh(self) -> None:
        def got(result: Any, _blob: bytes | None) -> None:
            raw = result.get("expressions") if isinstance(result, dict) else None
            self._fill([e for e in raw if isinstance(e, dict)] if isinstance(raw, list) else [])

        self.engine.execute("expr.list", {}, on_reply=got, on_error=self._failed)

    def _failed(self, message: str) -> None:
        self.status.setText(message)

    def current_id(self) -> int | None:
        item = self.items.currentItem()
        return as_int(item.data(ID_ROLE)) if item is not None else None

    def current_item(self) -> dict[str, Any] | None:
        cid = self.current_id()
        return next((e for e in self._items if e.get("id") == cid), None)

    # ----- list -----
    def _fill(self, items: list[dict[str, Any]], select: int | None = None) -> None:
        keep = select if select is not None else self.current_id()
        self._items = items
        self.items.blockSignals(True)
        self.items.clear()
        for e in items:
            eid = as_int(e.get("id"))
            if eid is None:
                continue
            it = QListWidgetItem(str(e.get("name", "")))
            it.setData(ID_ROLE, eid)
            self.items.addItem(it)
            if eid == keep:
                self.items.setCurrentItem(it)
        if self.items.currentItem() is None and self.items.count():
            self.items.setCurrentRow(0)
        self.items.blockSignals(False)
        self._row_changed()

    def _row_changed(self, _row: int = 0) -> None:
        e = self.current_item()
        if e is not None:
            self.name.setText(str(e.get("name", "")))
            self.source.blockSignals(True)
            self.source.setPlainText(str(e.get("source", "")))
            self.source.blockSignals(False)
            self._dirty = False
            self._show_approval(e)
            self.run_check()
        else:
            self._show_approval(None)
        self._sync()

    def _show_approval(self, e: dict[str, Any] | None) -> None:
        if e is None:
            self.approval.setText("")
        elif e.get("approved"):
            self.approval.setText(tr("This machine trusts this source."))
        else:
            self.approval.setText(tr("This machine does not trust this source yet: it cannot be run here."))

    def _sync(self) -> None:
        has = self.current_id() is not None
        self.remove_button.setEnabled(has)
        self.run_button.setEnabled(has and not self._dirty)
        self.save_button.setEnabled(self._dirty or (not has and bool(self.source.toPlainText().strip())))

    # ----- editing -----
    def _edited(self, *_args: Any) -> None:
        self._dirty = True
        self._timer.start()
        self._sync()

    def new_expression(self) -> None:
        self.items.blockSignals(True)
        self.items.setCurrentRow(-1)
        self.items.blockSignals(False)
        self.name.setText(f"expr{len(self._items) + 1}")
        self.source.setPlainText(SAMPLE)
        self._dirty = True
        self._show_approval(None)
        self.run_check()
        self._sync()

    def _insert_function(self, item: QListWidgetItem) -> None:
        self.source.insertPlainText(str(item.data(ID_ROLE)) + "(")
        self.source.setFocus()

    def _goto_diagnostic(self, item: QListWidgetItem) -> None:
        line, col = item.data(ID_ROLE + 1) or (1, 1)
        block = self.source.document().findBlockByNumber(max(int(line) - 1, 0))
        cur = QTextCursor(block)
        cur.movePosition(QTextCursor.MoveOperation.Right, QTextCursor.MoveMode.MoveAnchor, max(int(col) - 1, 0))
        self.source.setTextCursor(cur)
        self.source.setFocus()

    def run_check(self) -> None:
        """``expr.check`` of the text in the editor; an error is data, shown with its line and column."""
        params: dict[str, Any] = {"source": self.source.toPlainText()}

        def got(result: Any, _blob: bytes | None) -> None:
            self._check = result if isinstance(result, dict) else {}
            self._show_check()

        self.engine.execute("expr.check", params, on_reply=got, on_error=self._failed)

    def _show_check(self) -> None:
        r = self._check
        self.diagnostics.clear()
        self.info.clear()
        if r.get("ok"):
            self.state.setText(tr("OK"))
            for key, label in (("reads", "reads"), ("writes", "writes")):
                names = r.get(key)
                if isinstance(names, list) and names:
                    self.info.addItem(label + ": " + ", ".join(str(n) for n in names))
            for p in r.get("params") or []:
                if isinstance(p, dict):
                    self.info.addItem(f"param {p.get('type', '')} {p.get('name', '')} = {p.get('default', '')}")
            for w in r.get("warnings") or []:
                self._add_diag(w)
        else:
            err = r.get("error")
            if isinstance(err, dict):
                self.state.setText(tr("Error"))
                self._add_diag(err)
            else:
                self.state.setText("")

    def _add_diag(self, d: Any) -> None:
        if not isinstance(d, dict):
            return
        msg = d.get("messageHu") if TR.language == "hu" else d.get("messageEn")
        line, col = as_int(d.get("line")) or 1, as_int(d.get("col")) or 1
        text = f"{line}:{col} {d.get('code', '')}: {msg or ''}"
        it = QListWidgetItem(text)
        it.setData(ID_ROLE + 1, (line, col))
        self.diagnostics.addItem(it)

    # ----- actions -----
    def run_save(self) -> None:
        params: dict[str, Any] = {
            "name": self.name.text() or f"expr{len(self._items) + 1}",
            "source": self.source.toPlainText(),
        }
        cid = self.current_id()
        if cid is not None:
            params["id"] = cid

        def ok(result: Any, _blob: bytes | None) -> None:
            self._dirty = False
            self.status.setText(tr("Done"))
            new_id = as_int(result.get("id")) if isinstance(result, dict) else None

            def got(r: Any, _b: bytes | None) -> None:
                raw = r.get("expressions") if isinstance(r, dict) else None
                self._fill([e for e in raw if isinstance(e, dict)] if isinstance(raw, list) else [], select=new_id)

            self.engine.execute("expr.list", {}, on_reply=got, on_error=self._failed)

        self.engine.execute("expr.save", params, on_reply=ok, on_error=self._failed)

    def run_remove(self) -> None:
        cid = self.current_id()
        if cid is None:
            return

        def ok(_result: Any, _blob: bytes | None) -> None:
            self.status.setText(tr("Done"))
            self.source.clear()
            self.name.clear()
            self.refresh()

        self.engine.execute("expr.remove", {"id": cid}, on_reply=ok, on_error=self._failed)

    def choose_input(self) -> None:
        path, _ = QFileDialog.getOpenFileName(self, tr("Input:").rstrip(":"), "", "OpenVDB (*.vdb);;All files (*)")
        if path:
            self.input.setText(path)
            if not self.output.text():
                self.output.setText(re.sub(r"\.vdb$", "", path, flags=re.IGNORECASE) + "-expr.vdb")

    def run_bake(self) -> None:
        cid = self.current_id()
        src, dst = self.input.text().strip(), self.output.text().strip()
        if cid is None or not src or not dst:
            self.status.setText(tr("Error"))
            return

        def ok(result: Any, _blob: bytes | None) -> None:
            self.status.setText(tr("Done") + " " + dst)

        self.engine.execute("expr.bake", {"id": cid, "input": src, "output": dst}, on_reply=ok, on_error=self._failed)

    # ----- state -----
    def ui_state(self) -> dict[str, Any]:
        return {
            "expressions": [
                {"id": e.get("id"), "name": e.get("name"), "approved": e.get("approved")} for e in self._items
            ],
            "current": self.current_id(),
            "name": self.name.text(),
            "source": self.source.toPlainText(),
            "dirty": self._dirty,
            "compiles": bool(self._check.get("ok")),
            "diagnostics": [self.diagnostics.item(i).text() for i in range(self.diagnostics.count())],
            "info": [self.info.item(i).text() for i in range(self.info.count())],
            "approval": self.approval.text(),
            "status": self.status.text(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        cur = as_int(patch.get("current"))
        if cur is not None:
            for i in range(self.items.count()):
                if as_int(self.items.item(i).data(ID_ROLE)) == cur:
                    self.items.setCurrentRow(i)
        if isinstance(patch.get("source"), str):
            self.source.setPlainText(patch["source"])
        if isinstance(patch.get("name"), str):
            self.name.setText(patch["name"])


def open_expr(win: Any) -> ExprPanel:
    """Shows the panel (one per window) with a fresh list."""
    dlg = getattr(win, "expr_panel", None)
    if dlg is None:
        dlg = ExprPanel(win, win)
        win.expr_panel = dlg
    dlg.refresh()
    dlg.show()
    dlg.raise_()
    dlg.activateWindow()
    return dlg
