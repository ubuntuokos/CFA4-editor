"""The menus ``build_menus`` makes stay alive after it returns (Ubuntu 26.04's PySide 6.10 deleted
the ones ``addMenu(title)`` returned, and the window lost its Tools menu)."""

from __future__ import annotations

import gc
import os

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("PySide6.QtWidgets")

from PySide6.QtWidgets import QApplication, QMainWindow, QMenu  # noqa: E402

from cfa4_qt.commands import CommandRegistry  # noqa: E402


def test_menus_survive_build_menus() -> None:
    app = QApplication.instance() or QApplication([])
    window = QMainWindow()
    registry = CommandRegistry(lambda _cmd: None)
    registry.load([{"id": "a.b", "label": "B", "menu": ["View", "Sub"]}])
    registry.build_menus(window.menuBar(), window)
    gc.collect()
    menus = {m.objectName(): m for a in window.menuBar().actions() if isinstance(m := a.menu(), QMenu)}
    menus["menu.View"].addSeparator()
    assert [a.text() for a in menus["menu.View"].actions()][0] == "Sub"
    del window, app
