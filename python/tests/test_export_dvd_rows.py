"""The Export window's DVD menu rows make the engine's ``dvdMenu`` parameter."""

from __future__ import annotations

import os

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtWidgets import QApplication, QFormLayout, QWidget

from cfa4_qt.panels.export_dvd import MAX_MENU_CHAPTERS, DvdMenuRows


def _rows() -> tuple[QWidget, DvdMenuRows]:
    QApplication.instance() or QApplication([])
    host = QWidget()
    rows = DvdMenuRows(host)
    rows.add_to(QFormLayout(host))
    return host, rows


def test_no_menu_unless_switched_on() -> None:
    host, rows = _rows()
    assert not rows.enabled.isChecked()
    assert rows.params() == {"dvdMenu": None}
    assert not rows.title.isEnabled() and not rows.chapters.isEnabled()
    rows.enabled.setChecked(True)
    assert rows.title.isEnabled() and rows.chapters.isEnabled()
    host.deleteLater()


def test_params_carry_the_texts_and_the_chapter_menu() -> None:
    host, rows = _rows()
    rows.enabled.setChecked(True)
    rows.title.setText("My disc")
    rows.chapters.setChecked(True)
    assert rows.params() == {"dvdMenu": {"title": "My disc", "chapterMenu": True}}
    host.deleteLater()


def test_the_rows_show_the_resolved_setting_and_hide_off_dvd() -> None:
    host, rows = _rows()
    seen: list[int] = []
    rows.changed.connect(lambda: seen.append(1))
    rows.load({"dvdMenu": {"title": "T", "chapterMenu": True}})
    assert rows.enabled.isChecked() and rows.title.text() == "T" and rows.chapters.isChecked()
    rows.load({"dvdMenu": None})
    assert not rows.enabled.isChecked()
    assert seen == [], "loading a setting is not an edit"
    host.show()
    rows.show(True)
    assert rows.enabled.isVisible()
    rows.show(False)
    assert not rows.enabled.isVisible() and not rows.title.isVisible()
    rows.enabled.setChecked(True)
    assert seen == [1]
    assert MAX_MENU_CHAPTERS == 8
    host.deleteLater()


def test_the_subtitle_switch_makes_the_dvd_subtitles_parameter() -> None:
    host, rows = _rows()
    assert rows.subtitle_params() == {"dvdSubtitles": False}
    rows.subtitles.setChecked(True)
    assert rows.subtitle_params() == {"dvdSubtitles": True}
    rows.load({"dvdSubtitles": False})
    assert not rows.subtitles.isChecked()
    host.deleteLater()
