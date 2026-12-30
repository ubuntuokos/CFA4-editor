"""Tools ▸ HFR Timecode: the requests the dialog sends to the engine (``timecode.hfr``), the input
that was edited last and its JSON state. Offscreen, with a fake engine; the ST 12-3 arithmetic is
tested in ``cfa4-time`` and the command in ``crates/engine/src/hfr_timecode.rs``.
"""

import os
import unittest
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

try:
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.hfr_timecode import MODES, HfrTimecodeDialog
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
            on_reply({"frames": 446145, "timecode": "01:02:03:045", "codeword": "0x0000000000000001"}, None)
        return len(self.calls)


@unittest.skipIf(QApplication is None, "PySide6 is not installed")
class HfrTimecodeTests(unittest.TestCase):
    app: Any = None

    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])

    def test_the_modes_are_the_engine_names(self) -> None:
        self.assertEqual(MODES, ("72", "96", "100", "120", "120drop", "120x24"))
        self.assertEqual(HfrTimecodeDialog(FakeEngine()).ui_state()["mode"], "120")

    def test_the_input_edited_last_is_sent(self) -> None:
        eng = FakeEngine()
        d = HfrTimecodeDialog(eng)
        d.set_ui_state({"mode": "100", "frames": 250})
        d.convert()
        self.assertEqual(eng.calls[-1], ("timecode.hfr", {"mode": "100", "frames": 250}))
        d.set_ui_state({"timecode": "00:00:02:050"})
        d.convert()
        self.assertEqual(eng.calls[-1], ("timecode.hfr", {"mode": "100", "timecode": "00:00:02:050"}))

    def test_the_answer_fills_the_fields_and_the_playhead_is_asked_for(self) -> None:
        eng = FakeEngine()
        d = HfrTimecodeDialog(eng)
        d.from_playhead()
        self.assertEqual(eng.calls[-1], ("timecode.hfr", {"mode": "120", "fromPlayhead": True}))
        st = d.ui_state()
        self.assertEqual((st["frames"], st["timecode"], st["codeword"]), (446145, "01:02:03:045", "0x0000000000000001"))

    def test_engine_error_is_shown_and_the_fields_stay(self) -> None:
        d = HfrTimecodeDialog(FakeEngine(fail="bad time"))
        d.set_ui_state({"timecode": "x"})
        d.convert()
        st = d.ui_state()
        self.assertEqual((st["status"], st["timecode"], st["codeword"]), ("bad time", "x", ""))


if __name__ == "__main__":
    unittest.main()
