"""The merged / layers question of ``file.import`` (CFA4-IMAGE-INTELLIGENCE-001 K1.1)."""

import os
import unittest
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

try:
    from PySide6.QtWidgets import QApplication, QMessageBox, QPushButton

    from cfa4_qt.layered_import import ask, layered_paths, several_layers
except ImportError:  # pragma: no cover - PySide6 missing
    QApplication = None  # type: ignore[assignment,misc]


class FakeEngine:
    def __init__(self, layers: int | None) -> None:
        self.layers = layers

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> int:
        assert command == "file.layeredInfo"
        if self.layers is None:
            on_error("unreadable")
        else:
            on_reply({"files": [{"path": p, "layers": self.layers} for p in params["paths"]]}, None)
        return 1


class FakeWindow:
    layered_question: Any = None

    def __init__(self, layers: int | None) -> None:
        self.engine = FakeEngine(layers)


@unittest.skipIf(QApplication is None, "PySide6 is not installed")
class LayeredImportTests(unittest.TestCase):
    app: Any = None

    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])

    def test_only_layered_files_without_a_choice_are_asked_about(self) -> None:
        self.assertEqual(layered_paths({"paths": ["a.PSD", "b.png", "c.ora"]}), ["a.PSD", "c.ora"])
        self.assertEqual(layered_paths({"path": "a.psd", "layered": "layers"}), [])
        self.assertEqual(layered_paths({"paths": ["b.png"]}), [])
        self.assertEqual(several_layers({"files": [{"path": "a", "layers": 1}, {"path": "b", "layers": 2}]}), ["b"])
        self.assertEqual(several_layers(None), [])

    def test_one_layer_or_an_unreadable_file_imports_merged_without_asking(self) -> None:
        for layers in (1, None):
            sent: list[dict[str, Any]] = []
            self.assertTrue(ask(FakeWindow(layers), {"paths": ["a.psd"]}, sent.append))
            self.assertEqual(sent, [{"paths": ["a.psd"], "layered": "merged"}])

    def test_the_answer_goes_with_the_import_and_cancel_sends_nothing(self) -> None:
        for name, expected in (("merged", ["merged"]), ("layers", ["layers"]), ("cancel", [])):
            sent: list[dict[str, Any]] = []
            window = FakeWindow(3)
            ask(window, {"paths": ["dir/a.ora"]}, sent.append)
            box = window.layered_question
            assert isinstance(box, QMessageBox)
            self.assertIn("a.ora", box.text())
            self.assertEqual(box.defaultButton().objectName(), "layeredImport.merged")
            button = box.findChild(QPushButton, f"layeredImport.{name}")
            assert button is not None
            button.click()
            self.assertEqual([p["layered"] for p in sent], expected)


if __name__ == "__main__":
    unittest.main()
