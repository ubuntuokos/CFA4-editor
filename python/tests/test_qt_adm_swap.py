"""Tools ▸ Audio Tools ▸ Swap ADM Tracks: output naming, the requests the dialog sends to the
engine (`audio.admInfo`, `audio.admSwap`) and its JSON state. Offscreen, with a fake engine; the
swap itself is tested in the engine (`crates/engine/src/adm_swap.rs`) and `cfa4-media`.
"""

import os
import unittest
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

try:
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.adm_swap import AdmSwapDialog, object_line, output_path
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
        elif command == "audio.admInfo" and on_reply:
            on_reply(
                {
                    "tracks": 3,
                    "objects": [
                        {"track": 1, "uid": "ATU_00000001", "trackRef": "AT_00010001_01", "packRef": "AP_00010001"},
                        {"track": 2, "uid": "ATU_00000002", "trackRef": "AC_00010002_00", "packRef": ""},
                    ],
                },
                None,
            )
        elif command == "audio.admSwap" and on_reply:
            on_reply({"moved": 2}, None)
        return len(self.calls)


@unittest.skipIf(QApplication is None, "PySide6 is not installed")
class AdmSwapTests(unittest.TestCase):
    app: Any = None

    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])

    def test_output_path_and_object_line(self) -> None:
        self.assertEqual(output_path("/a/b/mix.wav"), "/a/b/mix_swapped.wav")
        self.assertEqual(output_path("/a/b/mix"), "/a/b/mix_swapped.wav")
        self.assertEqual(
            object_line({"track": 2, "uid": "ATU_1", "trackRef": "AC_1", "packRef": ""}), "2: ATU_1  AC_1  -"
        )

    def test_load_lists_objects_and_swap_sends_the_request(self) -> None:
        eng = FakeEngine()
        d = AdmSwapDialog(eng)
        d.set_ui_state({"source": "/nonexistent/in.wav"})
        st = d.ui_state()
        self.assertEqual((st["tracks"], st["objects"], st["canSwap"]), (3, 2, True))
        self.assertEqual(st["output"], "/nonexistent/in_swapped.wav")
        self.assertNotEqual(st["trackA"], st["trackB"])
        d.set_ui_state({"trackA": 1, "trackB": 3})
        d.start()
        cmd, params = eng.calls[-1]
        self.assertEqual(cmd, "audio.admSwap")
        self.assertEqual(
            params,
            {"input": "/nonexistent/in.wav", "output": "/nonexistent/in_swapped.wav", "trackA": 1, "trackB": 3},
        )
        self.assertIn("2", d.ui_state()["status"])

    def test_same_track_and_same_file_are_refused_without_a_request(self) -> None:
        eng = FakeEngine()
        d = AdmSwapDialog(eng)
        d.set_ui_state({"source": "/nonexistent/in.wav", "trackA": 2, "trackB": 2})
        n = len(eng.calls)
        d.start()
        self.assertEqual(len(eng.calls), n)
        d.set_ui_state({"trackB": 3, "output": "/nonexistent/in.wav"})
        d.start()
        self.assertEqual(len(eng.calls), n)

    def test_engine_error_is_shown(self) -> None:
        d = AdmSwapDialog(FakeEngine(fail="no chna"))
        d.set_ui_state({"source": "/nonexistent/in.wav"})
        self.assertEqual(d.ui_state()["status"], "no chna")
        self.assertFalse(d.ui_state()["canSwap"])


if __name__ == "__main__":
    unittest.main()
