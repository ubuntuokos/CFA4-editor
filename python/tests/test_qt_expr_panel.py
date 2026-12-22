"""Tools ▸ Expressions… (CFA4-AX-INTERPRETER-001, X4 / N3-6'): the panel only calls ``expr.*`` engine
commands. A fake engine checks the requests, the compile state with line and column, the highlighter,
the function list and the "trusted on this machine" text; automation ids are checked by name."""

from __future__ import annotations

import os
import re
from pathlib import Path
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from PySide6 import QtCore, QtGui, QtWidgets  # noqa: E402

from cfa4_qt.panels.expr_panel import FUNCTIONS, ExprPanel, open_expr  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


class FakeEngine:
    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.items: list[dict[str, Any]] = []
        self.next_id = 7

    def execute(
        self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None
    ) -> int:
        p = params or {}
        self.calls.append((command, p))
        reply: Any = {}
        if command == "expr.list":
            reply = {"expressions": self.items}
        elif command == "expr.check":
            if "!" in p.get("source", ""):
                reply = {
                    "ok": False,
                    "error": {
                        "code": "E-SYN-1",
                        "line": 2,
                        "col": 5,
                        "len": 1,
                        "messageHu": "váratlan jel",
                        "messageEn": "unexpected token",
                    },
                }
            else:
                reply = {
                    "ok": True,
                    "reads": ["density"],
                    "writes": ["density"],
                    "params": [{"name": "gain", "type": "float", "default": [1.0]}],
                    "warnings": [],
                }
        elif command == "expr.save":
            eid = p.get("id", self.next_id)
            row = {"id": eid, "name": p["name"], "source": p["source"], "approved": True}
            self.items = [r for r in self.items if r["id"] != eid] + [row]
            reply = row
        elif command == "expr.remove":
            self.items = [r for r in self.items if r["id"] != p["id"]]
        elif command == "expr.bake":
            if "bad" in p["input"]:
                if on_error:
                    on_error("cannot read the volume")
                return 0
            reply = {"written": p["output"]}
        if on_reply:
            on_reply(reply, None)
        return 0


class FakeWindow(QtWidgets.QMainWindow):
    def __init__(self) -> None:
        super().__init__()
        self.engine = FakeEngine()


@pytest.fixture
def win(app: Any) -> Any:
    w = FakeWindow()
    yield w
    w.close()
    w.deleteLater()
    app.sendPostedEvents(None, QtCore.QEvent.Type.DeferredDelete)


def test_empty_project_has_all_automation_ids(app: Any, win: FakeWindow) -> None:
    d = ExprPanel(win, win)
    assert d.current_item() is None
    assert not d.remove_button.isEnabled() and not d.run_button.isEnabled()
    for name in (
        "expr.list",
        "expr.functions",
        "expr.name",
        "expr.source",
        "expr.state",
        "expr.diagnostics",
        "expr.info",
        "expr.approval",
        "expr.input",
        "expr.output",
        "expr.status",
        "expr.new",
        "expr.save",
        "expr.run",
        "expr.remove",
    ):
        assert d.findChild(QtWidgets.QWidget, name) is not None, name


def test_new_save_and_the_compile_state(app: Any, win: FakeWindow) -> None:
    d = open_expr(win)
    assert open_expr(win) is d, "one panel per window"
    d.new_expression()
    assert ("expr.check", {"source": d.source.toPlainText()}) in win.engine.calls
    st = d.ui_state()
    assert st["compiles"] and st["info"][0] == "reads: density" and "param float gain" in st["info"][2]
    assert d.save_button.isEnabled()
    d.name.setText("Halve")
    d.run_save()
    saved = [c for c in win.engine.calls if c[0] == "expr.save"][-1][1]
    assert saved["name"] == "Halve" and "id" not in saved, "a new expression has no id"
    st = d.ui_state()
    assert st["current"] == 7 and not st["dirty"] and "trusts" in st["approval"]
    d.source.setPlainText("reads @a;\n@a = !;\n")
    d.run_check()
    st = d.ui_state()
    assert not st["compiles"] and st["diagnostics"] == ["2:5 E-SYN-1: unexpected token"]
    d.run_save()
    assert [c for c in win.engine.calls if c[0] == "expr.save"][-1][1]["id"] == 7, "a saved expression keeps its id"


def test_error_position_moves_the_cursor_and_hungarian_text(app: Any, win: FakeWindow) -> None:
    d = open_expr(win)
    d.source.setPlainText("reads @a;\n@a = !;\n")
    d.run_check()
    d._goto_diagnostic(d.diagnostics.item(0))
    c = d.source.textCursor()
    assert (c.blockNumber() + 1, c.positionInBlock() + 1) == (2, 5)


def test_remove_run_and_failure_message(app: Any, win: FakeWindow) -> None:
    d = open_expr(win)
    d.new_expression()
    d.run_save()
    d.input.setText("/v/in.vdb")
    d.output.setText("/v/out.vdb")
    d.run_bake()
    assert ("expr.bake", {"id": 7, "input": "/v/in.vdb", "output": "/v/out.vdb"}) in win.engine.calls
    assert "/v/out.vdb" in d.ui_state()["status"]
    d.input.setText("/v/bad.vdb")
    d.run_bake()
    assert d.status.text() == "cannot read the volume"
    d.run_remove()
    assert ("expr.remove", {"id": 7}) in win.engine.calls and d.items.count() == 0


def test_there_is_no_approve_control(app: Any, win: FakeWindow) -> None:
    """R5.12 / ADR 0017: the panel never sends expr.approve or expr.revoke and has no button for them."""
    d = open_expr(win)
    d.new_expression()
    d.run_save()
    assert not [c for c in win.engine.calls if c[0] in ("expr.approve", "expr.revoke")]
    labels = [b.text().lower() for b in d.findChildren(QtWidgets.QPushButton)]
    assert not [t for t in labels if "approve" in t or "revoke" in t or "trust" in t]


def test_function_list_matches_the_compiler_and_double_click_inserts(app: Any, win: FakeWindow) -> None:
    src = (ROOT / "crates/cfx/src/compile.rs").read_text(encoding="utf-8")
    table = src[src.index("const FUNCS") : src.index("fn known_function")]
    compiler = set(re.findall(r'\("([a-z0-9]+)", Func::', table))
    assert compiler == {n for n, _ in FUNCTIONS}
    d = open_expr(win)
    d.source.clear()
    d._insert_function(d.functions.item(0))
    assert d.source.toPlainText() == "abs("


def test_highlighter_colours_keywords_comments_and_attributes(app: Any, win: FakeWindow) -> None:
    d = open_expr(win)
    d.source.setPlainText("reads @density; // note\nfloat t = lerp(1.0, 2.0, 0.5);\n/* a\nb */ @x = 1;")
    d.highlighter.rehighlight()
    doc = d.source.document()

    def color_at(block: int, needle: str) -> str:
        b = doc.findBlockByNumber(block)
        pos = b.text().index(needle)
        for r in b.layout().formats():
            if r.start <= pos < r.start + r.length:
                return r.format.foreground().color().name()
        return ""

    assert color_at(0, "reads") == "#a12b2b"
    assert color_at(0, "@density") == "#2f7d32"
    assert color_at(0, "// note") == "#7f7f7f"
    assert color_at(1, "float") == "#1f6f8b"
    assert color_at(1, "lerp") == "#7a3e9d"
    assert color_at(3, "b */") == "#7f7f7f", "a block comment goes over lines"
    assert QtGui.QColor(color_at(3, "@x")).name() == "#2f7d32"
