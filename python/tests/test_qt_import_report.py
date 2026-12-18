"""The Import Report window (SC-5.5): the totals, the summary line, the class and text filters, and
the structured entries of a `file.import` answer. Runs offscreen with PySide6."""

import os
import unittest
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

try:
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.import_report import ImportReportDialog, entries_of, open_import_report, tally, target_of
except ImportError:  # pragma: no cover - PySide6 missing
    QApplication = None  # type: ignore[assignment,misc]

ENTRIES: list[dict[str, Any]] = [
    {"level": "warning", "class": "unsupported", "message": "the filter \"contrast\" has no CFA4 equivalent yet", "location": "video track 1, clip \"a.mp4\", frame 12", "count": 1},
    {"level": "warning", "class": "converted", "message": "a luma wipe shape is not imported", "location": None, "count": 3},
    {"level": "info", "class": None, "message": "Shotcut project (MLT 7.22.0)", "count": 1},
]


@unittest.skipIf(QApplication is None, "PySide6 is not installed")
class ImportReportTests(unittest.TestCase):
    app: Any = None

    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])

    def test_totals_count_every_occurrence(self) -> None:
        self.assertEqual(tally(ENTRIES), {"warning": 4, "skipped": 0, "note": 1})

    def test_the_window_filters_by_class_and_text(self) -> None:
        d = ImportReportDialog(ENTRIES)
        state = d.ui_state()
        self.assertEqual(len(state["rows"]), 3)
        self.assertIn("not identical", state["summary"])
        d.kind.setCurrentIndex(d.kind.findData("skipped"))
        self.assertEqual(d.ui_state()["rows"], [])
        d.kind.setCurrentIndex(d.kind.findData("warning"))
        self.assertEqual(len(d.ui_state()["rows"]), 2)
        d.kind.setCurrentIndex(0)
        d.search.setText("CONTRAST")
        rows = d.ui_state()["rows"]
        self.assertEqual(len(rows), 1)
        self.assertTrue(rows[0].startswith("[video track 1"))

    def test_a_clean_import_says_so_and_a_plain_answer_opens_nothing(self) -> None:
        d = ImportReportDialog([ENTRIES[2]])
        self.assertEqual(d.ui_state()["summary"], "")
        self.assertIsNone(open_import_report(None, {"items": [1], "errors": []}))
        self.assertEqual(entries_of({"documents": [{"reportEntries": ENTRIES}, {"report": ["x"]}]}), ENTRIES)

    def test_open_in_timeline_opens_the_sequence_and_moves_the_playhead(self) -> None:
        calls: list[tuple[str, dict[str, Any]]] = []

        class FakeEngine:
            def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> int:
                calls.append((command, params))
                if on_reply:
                    on_reply({})
                return 1

        located = dict(ENTRIES[0], target={"sequence": 7, "kind": "video", "track": 0, "time": 508032000000})
        self.assertIsNone(target_of(ENTRIES[0]))
        d = ImportReportDialog([located, ENTRIES[1]], None, FakeEngine())
        self.assertFalse(d.ui_state()["canJump"])
        d.rows.setCurrentRow(1)  # no place: nothing to open
        self.assertFalse(d.jump_button.isEnabled())
        self.assertFalse(d.jump())
        d.rows.setCurrentRow(0)
        self.assertTrue(d.ui_state()["canJump"])
        self.assertTrue(d.jump())
        self.assertEqual(calls, [("sequence.open", {"item": 7}), ("playhead.set", {"time": 508032000000})])


if __name__ == "__main__":
    unittest.main()
