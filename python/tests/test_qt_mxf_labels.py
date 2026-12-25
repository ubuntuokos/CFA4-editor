"""Tools ▸ Audio Tools ▸ MCA / MGA Labels: the request the dialog sends to the engine
(``mxf.audioLabels``), how it lists the answer and its JSON state. Offscreen, with a fake engine; the
label reading is tested in ``cfa4-mxf`` and the command in ``crates/engine/src/mxf_labels.rs``.
"""

import os
import unittest
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

try:
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.mxf_labels import MxfLabelsDialog, label_line, mga_line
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
                    "labels": [
                        {"kind": "channel", "status": "known", "tagSymbol": "L", "channelId": 1, "language": "en"},
                        {"kind": "soundfieldGroup", "status": "notInVocabulary"},
                    ],
                    "mga": {"descriptors": 2, "metadata": [{}, {}, {}], "soundfieldGroups": 1},
                },
                None,
            )
        return len(self.calls)


@unittest.skipIf(QApplication is None, "PySide6 is not installed")
class MxfLabelsTests(unittest.TestCase):
    app: Any = None

    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])

    def test_lines(self) -> None:
        self.assertEqual(
            label_line({"kind": "channel", "status": "known", "tagSymbol": "L", "channelId": 1, "language": "en"}),
            "\u2713  channel  L  #1  en",
        )
        self.assertEqual(label_line({"kind": "soundfieldGroup", "status": "wrongKind"}), "\u2717  soundfieldGroup")
        self.assertEqual(
            mga_line({"descriptors": 2, "metadata": [{}, {}], "soundfieldGroups": 1}),
            "MGA: 2 / metadata 2 / soundfield groups 1",
        )

    def test_the_file_is_sent_and_the_answer_is_listed(self) -> None:
        eng = FakeEngine()
        d = MxfLabelsDialog(eng)
        d.set_ui_state({"source": "/nonexistent/a.mxf"})
        self.assertEqual(eng.calls[-1], ("mxf.audioLabels", {"path": "/nonexistent/a.mxf"}))
        st = d.ui_state()
        self.assertEqual(st["labels"], ["\u2713  channel  L  #1  en", "?  soundfieldGroup"])
        self.assertEqual(st["mga"], "MGA: 2 / metadata 3 / soundfield groups 1")

    def test_no_file_sends_nothing_and_an_engine_error_is_shown(self) -> None:
        eng = FakeEngine()
        MxfLabelsDialog(eng).load()
        self.assertEqual(eng.calls, [])
        d = MxfLabelsDialog(FakeEngine(fail="not an MXF file"))
        d.set_ui_state({"source": "/nonexistent/a.mxf"})
        self.assertEqual((d.ui_state()["status"], d.ui_state()["labels"]), ("not an MXF file", []))


if __name__ == "__main__":
    unittest.main()
