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
from .design import scale
from .design.contrast import ensure_contrast
from .design.qss import style_sheet
from .design.tokens import BY_KIND, CFA4, CHARCOAL, CLASSIC, DARK, DARKEST, LIGHT, Tokens
from .i18n import N_

# (pref value, label): egui's Color Theme choices (View ▸ Appearance)
THEMES: tuple[tuple[str, str], ...] = (("darkest", N_("Darkest")), ("dark", N_("Dark")), ("light", N_("Light")), ("cfa4", N_("CFA4")), ("charcoal", N_("Charcoal")), ("classic", N_("Classic")))
APPEARANCE_MODES = ("auto", "light", "dark")

__all__ = [
    "APPEARANCE_MODES",
    "BY_KIND",
    "CFA4",
    "CHARCOAL",
    "CLASSIC",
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
    "scale",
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
                h, sat, val = c.hsvHueF(), c.hsvSaturationF(), c.valueF()
                return _hex(QColor.fromHsvF(max(0.0, h), min(1.0, sat * s), min(1.0, val * v)))

            changes.update(focus=tint(0.92, 1.06), playhead=tint(0.92, 1.06), timecode=tint(0.98, 1.09), hot_text=tint(0.98, 1.09), track_target=tint(1.0, 0.865))
        changes.update(accent=_hex(c), accent_hover=_hex(QColor(min(255, c.red() + 16), min(255, c.green() + 16), min(255, c.blue() + 16))))
    if accessible_contrast:
        if t.kind == "light":
            changes.update(text_dim=P.GREY_157, text_faint=P.GREY_314, field_border=P.GREY_431)
        else:
            changes.update(text_dim=t.text, text_faint=P.GREY_659, tab_text=t.tab_text_active, field_border=P.GREY_416, separator=P.GREY_314)
        # DS4 (D-DS3): the highlighted text and the timecode read with 4.5:1 on the panel in this layer; the parity
        # themes keep their values
        for name in ("hot_text", "timecode"):
            changes[name] = ensure_contrast(changes.get(name, getattr(t, name)), t.panel_bg)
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
    scale.set_size(a.get("uiFontSize"))  # DS6: the interface size travels with the theme; a missing key is 13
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
    p.setColor(R.HighlightedText, t.c("text_on_accent"))
    for role in (R.WindowText, R.Text, R.ButtonText):
        p.setColor(G.Disabled, role, t.c("text_faint"))
    p.setColor(G.Disabled, R.Highlight, t.c("pressed"))
    return p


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
    _apply_font_size(app)
    sheet = style_sheet(t)
    if app.styleSheet() != sheet:  # re-polishing every widget is the slow part
        app.setStyleSheet(sheet)


def _apply_font_size(app: QApplication) -> None:
    """DS6: the application font follows the interface size (``appearance.uiFontSize``); the font the platform gave
    the application is the 13 pt one, so the default size leaves it as it is."""
    base = app.property("cfa4BasePointSizeF")
    if not isinstance(base, float):
        base = app.font().pointSizeF()
        app.setProperty("cfa4BasePointSizeF", base)
    if base <= 0:
        return
    f = app.font()
    want = base * scale.factor()
    if abs(f.pointSizeF() - want) > 0.01:
        f.setPointSizeF(want)
        app.setFont(f)
