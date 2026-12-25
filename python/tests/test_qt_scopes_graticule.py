"""The vectorscope graticule draws without an error (CFA4-PY-TYPING-001 T3e).

Its local pixel-per-unit factor was called ``scale`` and hid the ``design.scale`` module, so
``scale.font_px(10)`` raised ``AttributeError`` on every vectorscope paint. Offscreen, with a
fake engine that answers nothing.
"""

import os
import unittest
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

try:
    from PySide6.QtCore import QRectF
    from PySide6.QtGui import QImage, QPainter
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.panels.scopes import ScopesView
except ImportError:  # pragma: no cover - PySide6 missing
    QApplication = None  # type: ignore[assignment,misc]


class SilentEngine:
    def execute(self, *_args: Any, **_kwargs: Any) -> int:
        return 0

    def call(self, *_args: Any, **_kwargs: Any) -> int:
        return 0


@unittest.skipIf(QApplication is None, "PySide6 is not installed")
class VectorGraticuleTest(unittest.TestCase):
    app: Any = None

    @classmethod
    def setUpClass(cls) -> None:
        cls.app = QApplication.instance() or QApplication([])

    def test_yuv_and_hls_graticules_draw(self) -> None:
        view = ScopesView(SilentEngine())
        image = QImage(200, 200, QImage.Format.Format_ARGB32)
        meta: dict[str, Any] = {"extent": 0.6, "hls": [{"cb": 0.1, "cr": 0.2, "name": "R"}]}
        for hls in (False, True):
            painter = QPainter(image)
            try:
                view._vector_graticule(painter, QRectF(0, 0, 200, 200), hls, meta)
            finally:
                painter.end()


if __name__ == "__main__":
    unittest.main()
