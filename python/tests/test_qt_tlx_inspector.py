"""Tools ▸ TLX Inspector: the request the dialog sends to the engine (``tlx.inspect``), how it lists
the answer and its JSON state. Offscreen, with a fake engine; the label rules are tested in
``cfa4-tlx`` and the command in ``crates/engine/src/tlx_inspect.rs``.
"""

import os
import unittest
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

try:
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.tlx_inspector import TlxInspectorDialog, profile_line
except ImportError:  # pragma: no cover - PySide6 missing
    QApplication = None  # type: ignore[assignment,misc]


class FakeEngine:
    def __init__(self, fail: str | None = None) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.fail = fail

    def execute(
        self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None
    ) -> int:
        self.calls.append((command, params or {}))
        if self.fail and on_error:
            on_error(self.fail)
        elif on_reply:
            on_reply(
                {
                    "items": ["TLXptpTimestamp", "TLXst12"],
                    "profiles": ["TimeOnly", "ST12-1"],
                    "problems": {"DBC": ["TLXuniqueSourceID is missing"]},
                },
                None,
            )
        return len(self.calls)


@unittest.skipIf(QApplication is None, "PySide6 is not installed")
class TlxInspectorTests(unittest.TestCase):
    app: Any = None

    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])

    def test_profile_line(self) -> None:
        self.assertEqual(profile_line("ST12-1", {}), "\u2713 ST12-1")
        self.assertEqual(profile_line("DBC", {"DBC": ["no source"]}), "\u2717 DBC: no source")

    def test_the_file_is_sent_and_the_answer_is_listed(self) -> None:
        eng = FakeEngine()
        d = TlxInspectorDialog(eng)
        d.set_ui_state({"fps": 30.0, "source": "/nonexistent/label.json"})
        self.assertEqual(eng.calls[-1], ("tlx.inspect", {"path": "/nonexistent/label.json", "fps": 30.0}))
        st = d.ui_state()
        self.assertEqual(st["items"], ["TLXptpTimestamp", "TLXst12"])
        self.assertEqual(
            st["profiles"],
            ["\u2713 TimeOnly", "\u2713 ST12-1", "\u2717 DBC: TLXuniqueSourceID is missing"],
        )

    def test_no_file_sends_nothing_and_an_engine_error_is_shown(self) -> None:
        eng = FakeEngine()
        d = TlxInspectorDialog(eng)
        d.inspect()
        self.assertEqual(eng.calls, [])
        d2 = TlxInspectorDialog(FakeEngine(fail="not JSON"))
        d2.set_ui_state({"source": "/nonexistent/x.json"})
        self.assertEqual((d2.ui_state()["status"], d2.ui_state()["items"]), ("not JSON", []))


if __name__ == "__main__":
    unittest.main()
