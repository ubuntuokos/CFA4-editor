"""The application style sheet (CFA4-DESIGN-SYSTEM-001, DS2): generated from the semantic tokens and the primitive
scales, so a theme or a size change reaches every standard widget. No Qt import: a test reads it without a display.

Colours come from the :class:`~.tokens.Tokens` of the theme; radii, paddings, margins and the control height come
from :mod:`.primitives`. Values that are on no scale stay literal on purpose, and are listed here so DS3/DS6 can
decide them (DS6 scales them with the interface size): ``width``/``height`` 4 px of the main window separator, ``width``/``height`` 10 px of the scroll bars,
``margin-top`` 10 px of the group box, ``padding`` 3 px 6 px of the table header, ``margin-right`` 1 px of a tab and
the 1 px and 2 px borders.
"""

from __future__ import annotations

from . import primitives as P
from .scale import px
from .tokens import Tokens


def style_sheet(t: Tokens, pt: int | None = None) -> str:
    """The style sheet of a theme at an interface size (:mod:`.scale`; ``None`` = the size in effect). At 13 pt it is the
    sheet the editor had before DS6."""

    def z(n: float) -> int:
        return px(n, 0, pt)

    return f"""
QMainWindow {{ background: {t.app_bg}; }}
QMainWindow::separator {{ background: {t.app_bg}; width: {z(4)}px; height: {z(4)}px; }}
QDockWidget {{ color: {t.tab_text}; titlebar-close-icon: none; }}
QDockWidget::title {{ background: {t.tab_bg}; padding: {z(P.SPACE_SM)}px {z(P.SPACE_MD)}px; text-align: left; }}
QTabBar {{ background: {t.app_bg}; }}
QTabBar::tab {{ background: {t.tab_bg}; color: {t.tab_text}; padding: {z(P.SPACE_SM)}px {z(P.SPACE_LG)}px; border: none; margin-right: 1px; }}
QTabBar::tab:selected {{ color: {t.tab_text_active}; border-bottom: 2px solid {t.focus}; }}
QTabBar::tab:hover {{ color: {t.tab_text_active}; }}
QMenuBar {{ background: {t.header_bg}; color: {t.text}; }}
QMenuBar::item:selected {{ background: {t.hover}; }}
QMenu {{ background: {t.header_bg}; color: {t.text}; border: 1px solid {t.separator}; }}
QMenu::item:selected {{ background: {t.accent}; color: {t.text_on_accent}; }}
QMenu::item:disabled {{ color: {t.text_faint}; }}
QMenu::separator {{ height: 1px; background: {t.separator}; margin: {z(P.SPACE_XS)}px {z(P.SPACE_SM)}px; }}
QToolTip {{ background: {t.header_bg}; color: {t.text}; border: 1px solid {t.separator}; }}
QStatusBar {{ background: {t.header_bg}; color: {t.text_dim}; }}
QLineEdit, QSpinBox, QDoubleSpinBox, QComboBox, QPlainTextEdit, QTextEdit {{
    background: {t.field_bg}; color: {t.text}; border: 1px solid {t.field_border}; border-radius: {z(P.RADIUS_SM)}px;
    selection-background-color: {t.accent}; selection-color: {t.text_on_accent}; }}
QLineEdit, QSpinBox, QDoubleSpinBox, QComboBox {{ padding: {z(P.SPACE_XXS)}px {z(P.SPACE_XS)}px; }}
QPushButton {{ background: {t.control_surface}; color: {t.text}; border: 1px solid {t.button_border};
    border-radius: {z(P.RADIUS_MD)}px; padding: {z(P.SPACE_XS)}px {z(P.SPACE_LG)}px; }}
QPushButton:hover {{ background: {t.button_hover}; }}
QPushButton:pressed {{ background: {t.pressed}; }}
QPushButton:disabled {{ color: {t.text_faint}; }}
QPushButton:default {{ background: {t.accent}; color: {t.text_on_accent}; border-color: {t.accent}; }}
QToolButton {{ color: {t.text}; border: 1px solid transparent; border-radius: {z(P.RADIUS_MD)}px; padding: {z(P.SPACE_XXS)}px; }}
QToolButton:hover {{ background: {t.hover}; }}
QToolButton:pressed, QToolButton:checked {{ background: {t.pressed}; }}
QHeaderView::section {{ background: {t.panel_bg}; color: {t.text_dim}; border: none;
    border-right: 1px solid {t.separator}; border-bottom: 1px solid {t.separator}; padding: {z(3)}px {z(6)}px; }}
QTreeView, QListView, QTableView {{ background: {t.panel_bg}; alternate-background-color: {t.row_alt};
    color: {t.text}; border: none; selection-background-color: {t.row_selected}; selection-color: {t.text}; }}
QScrollBar:vertical {{ background: {t.panel_bg}; width: {z(10)}px; margin: 0; }}
QScrollBar:horizontal {{ background: {t.panel_bg}; height: {z(10)}px; margin: 0; }}
QScrollBar::handle {{ background: {t.scroll_thumb}; border-radius: {z(P.RADIUS_MD)}px; min-height: {z(P.CONTROL_HEIGHT)}px; min-width: {z(P.CONTROL_HEIGHT)}px; margin: {z(P.SPACE_XXS)}px; }}
QScrollBar::handle:hover {{ background: {t.scroll_thumb_hover}; }}
QScrollBar::add-line, QScrollBar::sub-line {{ width: 0; height: 0; }}
QScrollBar::add-page, QScrollBar::sub-page {{ background: none; }}
QGroupBox {{ color: {t.text_dim}; border: 1px solid {t.separator}; border-radius: {z(P.RADIUS_MD)}px; margin-top: {z(10)}px; padding-top: {z(P.SPACE_SM)}px; }}
QGroupBox::title {{ subcontrol-origin: margin; left: {z(P.SPACE_MD)}px; padding: 0 {z(P.SPACE_XS)}px; }}
QCheckBox, QRadioButton, QLabel {{ color: {t.text}; }}
"""
