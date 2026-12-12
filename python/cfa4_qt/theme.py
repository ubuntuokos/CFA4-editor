"""The editor's look: the design system's tokens (``cfa4_qt.design``; for the Darkest, Dark and Light
themes egui's values, crates/ui-egui/src/theme.rs, measured from Premiere's "Darkest" UI), applied to
Qt as the Fusion style, an application palette and a small style sheet. Panels that paint themselves
read ``current()``.

The theme is chosen as egui chooses it, from the engine's Settings ▸ Appearance preferences
(shared with the egui editor): the Appearance Mode (``auto`` follows the system, ``light``,
``dark``) picks the light or the dark theme; the highlight colour and accessible contrast apply
on top (egui's ``with_appearance``).
"""

from __future__ import annotations

from dataclasses import replace
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtGui import QColor, QGuiApplication, QPalette
from PySide6.QtWidgets import QApplication, QProxyStyle, QStyle

from .design import primitives as P
from .design.tokens import BY_KIND, DARK, DARKEST, LIGHT, Tokens
from .i18n import N_

# (pref value, label): egui's Color Theme choices (View ▸ Appearance)
THEMES: tuple[tuple[str, str], ...] = (("darkest", N_("Darkest")), ("dark", N_("Dark")), ("light", N_("Light")))
APPEARANCE_MODES = ("auto", "light", "dark")

__all__ = [
    "APPEARANCE_MODES",
    "BY_KIND",
    "DARK",
    "DARKEST",
    "LIGHT",
    "THEMES",
    "MenuScrollStyle",
    "Tokens",
    "apply",
    "current",
    "palette",
    "style_sheet",
    "system_is_light",
    "tokens_from_prefs",
    "with_appearance",
]

_current: Tokens = DARKEST


def current() -> Tokens:
    return _current


def _hex(c: QColor) -> str:
    return c.name(QColor.NameFormat.HexRgb)


def with_appearance(t: Tokens, highlight: str | None, accessible_contrast: bool) -> Tokens:
    """egui's with_appearance: a highlight colour of the user's own also tints the theme's other
    blues (focus, playhead, timecodes, track targeting); accessible contrast brightens secondary
    text and borders."""
    changes: dict[str, str] = {}
    c = QColor(highlight) if highlight else QColor()
    if c.isValid():
        if _hex(c) != t.accent:

            def tint(s: float, v: float) -> str:
                h, sat, val, _a = c.getHsvF()
                return _hex(QColor.fromHsvF(max(0.0, h), min(1.0, sat * s), min(1.0, val * v)))

            changes.update(focus=tint(0.92, 1.06), playhead=tint(0.92, 1.06), timecode=tint(0.98, 1.09), hot_text=tint(0.98, 1.09), track_target=tint(1.0, 0.865))
        changes.update(accent=_hex(c), accent_hover=_hex(QColor(min(255, c.red() + 16), min(255, c.green() + 16), min(255, c.blue() + 16))))
    if accessible_contrast:
        if t.kind == "light":
            changes.update(text_dim=P.GREY_157, text_faint=P.GREY_314, field_border=P.GREY_431)
        else:
            changes.update(text_dim=t.text, text_faint=P.GREY_659, tab_text=t.tab_text_active, field_border=P.GREY_416, separator=P.GREY_314)
    return replace(t, **changes)


def system_is_light() -> bool | None:
    hints = QGuiApplication.styleHints()
    scheme = hints.colorScheme() if hints is not None else Qt.ColorScheme.Unknown
    if scheme == Qt.ColorScheme.Light:
        return True
    if scheme == Qt.ColorScheme.Dark:
        return False
    return None


def tokens_from_prefs(appearance: dict[str, Any] | None) -> Tokens:
    """The theme the engine's ``appearance`` preferences select (egui's appearance_kind and
    shown_theme): the light or the dark theme of the Appearance Mode, Auto following the system
    (dark when it gives no answer)."""
    a = appearance or {}
    mode = str(a.get("appearanceMode") or "dark")
    light = mode == "light" or (mode == "auto" and system_is_light() is True)
    name = str(a.get("lightTheme") or "light") if light else str(a.get("darkTheme") or "darkest")
    base = BY_KIND.get(name, LIGHT if light else DARKEST)
    hl = a.get("highlightColor")
    return with_appearance(base, hl if isinstance(hl, str) else None, bool(a.get("accessibleContrast")))


def palette(t: Tokens) -> QPalette:
    p = QPalette()
    R, G = QPalette.ColorRole, QPalette.ColorGroup
    for role, name in (
        (R.Window, "panel_bg"),
        (R.WindowText, "text"),
        (R.Base, "panel_bg"),
        (R.AlternateBase, "row_alt"),
        (R.ToolTipBase, "header_bg"),
        (R.ToolTipText, "text"),
        (R.PlaceholderText, "text_faint"),
        (R.Text, "text"),
        (R.Button, "control_surface"),
        (R.ButtonText, "text"),
        (R.BrightText, "danger"),
        (R.Light, "hover"),
        (R.Midlight, "pressed"),
        (R.Mid, "separator"),
        (R.Dark, "app_bg"),
        (R.Shadow, "app_bg"),
        (R.Highlight, "accent"),
        (R.Link, "hot_text"),
        (R.LinkVisited, "hot_text"),
    ):
        p.setColor(role, t.c(name))
    p.setColor(R.HighlightedText, QColor("#ffffff"))
    for role in (R.WindowText, R.Text, R.ButtonText):
        p.setColor(G.Disabled, role, t.c("text_faint"))
    p.setColor(G.Disabled, R.Highlight, t.c("pressed"))
    return p


def style_sheet(t: Tokens) -> str:
    return f"""
QMainWindow {{ background: {t.app_bg}; }}
QMainWindow::separator {{ background: {t.app_bg}; width: 4px; height: 4px; }}
QDockWidget {{ color: {t.tab_text}; titlebar-close-icon: none; }}
QDockWidget::title {{ background: {t.tab_bg}; padding: 6px 8px; text-align: left; }}
QTabBar {{ background: {t.app_bg}; }}
QTabBar::tab {{ background: {t.tab_bg}; color: {t.tab_text}; padding: 6px 12px; border: none; margin-right: 1px; }}
QTabBar::tab:selected {{ color: {t.tab_text_active}; border-bottom: 2px solid {t.focus}; }}
QTabBar::tab:hover {{ color: {t.tab_text_active}; }}
QMenuBar {{ background: {t.header_bg}; color: {t.text}; }}
QMenuBar::item:selected {{ background: {t.hover}; }}
QMenu {{ background: {t.header_bg}; color: {t.text}; border: 1px solid {t.separator}; }}
QMenu::item:selected {{ background: {t.accent}; color: #ffffff; }}
QMenu::item:disabled {{ color: {t.text_faint}; }}
QMenu::separator {{ height: 1px; background: {t.separator}; margin: 4px 6px; }}
QToolTip {{ background: {t.header_bg}; color: {t.text}; border: 1px solid {t.separator}; }}
QStatusBar {{ background: {t.header_bg}; color: {t.text_dim}; }}
QLineEdit, QSpinBox, QDoubleSpinBox, QComboBox, QPlainTextEdit, QTextEdit {{
    background: {t.field_bg}; color: {t.text}; border: 1px solid {t.field_border}; border-radius: 3px;
    selection-background-color: {t.accent}; selection-color: #ffffff; }}
QLineEdit, QSpinBox, QDoubleSpinBox, QComboBox {{ padding: 2px 4px; }}
QPushButton {{ background: {t.control_surface}; color: {t.text}; border: 1px solid {t.button_border};
    border-radius: 4px; padding: 4px 12px; }}
QPushButton:hover {{ background: {t.button_hover}; }}
QPushButton:pressed {{ background: {t.pressed}; }}
QPushButton:disabled {{ color: {t.text_faint}; }}
QPushButton:default {{ background: {t.accent}; color: #ffffff; border-color: {t.accent}; }}
QToolButton {{ color: {t.text}; border: 1px solid transparent; border-radius: 4px; padding: 2px; }}
QToolButton:hover {{ background: {t.hover}; }}
QToolButton:pressed, QToolButton:checked {{ background: {t.pressed}; }}
QHeaderView::section {{ background: {t.panel_bg}; color: {t.text_dim}; border: none;
    border-right: 1px solid {t.separator}; border-bottom: 1px solid {t.separator}; padding: 3px 6px; }}
QTreeView, QListView, QTableView {{ background: {t.panel_bg}; alternate-background-color: {t.row_alt};
    color: {t.text}; border: none; selection-background-color: {t.row_selected}; selection-color: {t.text}; }}
QScrollBar:vertical {{ background: {t.panel_bg}; width: 10px; margin: 0; }}
QScrollBar:horizontal {{ background: {t.panel_bg}; height: 10px; margin: 0; }}
QScrollBar::handle {{ background: {t.scroll_thumb}; border-radius: 4px; min-height: 24px; min-width: 24px; margin: 2px; }}
QScrollBar::handle:hover {{ background: {t.scroll_thumb_hover}; }}
QScrollBar::add-line, QScrollBar::sub-line {{ width: 0; height: 0; }}
QScrollBar::add-page, QScrollBar::sub-page {{ background: none; }}
QGroupBox {{ color: {t.text_dim}; border: 1px solid {t.separator}; border-radius: 4px; margin-top: 10px; padding-top: 6px; }}
QGroupBox::title {{ subcontrol-origin: margin; left: 8px; padding: 0 4px; }}
QCheckBox, QRadioButton, QLabel {{ color: {t.text}; }}
"""


class MenuScrollStyle(QProxyStyle):
    """Fusion, with menus taller than the screen scrolling (arrows at the top and bottom, the
    wheel) instead of running off the bottom of the screen or splitting into columns: the
    timeline's clip menu is the longest."""

    def __init__(self) -> None:
        super().__init__("Fusion")

    def styleHint(self, hint: QStyle.StyleHint, option: Any = None, widget: Any = None, data: Any = None) -> int:
        if hint == QStyle.StyleHint.SH_Menu_Scrollable:
            return 1
        return super().styleHint(hint, option, widget, data)


def apply(t: Tokens, app: QApplication | None = None) -> None:
    """Make ``t`` the look of the whole application."""
    global _current
    _current = t
    app = app or QApplication.instance()  # type: ignore[assignment]
    if not isinstance(app, QApplication):
        return
    if not app.property("cfa4MenuScrollStyle"):  # app.style() is the style sheet's wrapper
        app.setStyle(MenuScrollStyle())
        app.setProperty("cfa4MenuScrollStyle", True)
    app.setPalette(palette(t))
    sheet = style_sheet(t)
    if app.styleSheet() != sheet:  # re-polishing every widget is the slow part
        app.setStyleSheet(sheet)
