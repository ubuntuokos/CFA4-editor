# SPDX-License-Identifier: GPL-3.0-or-later
"""Semantic colour tokens of the Qt6 GUI (CFA4-DESIGN-SYSTEM-001, DS1): what a colour is for, per theme.

Every value is a primitive of :mod:`.primitives`; a theme is a mapping of these names onto the primitives.
The Darkest, Dark and Light themes keep the values the editor had before the design system (Premiere parity,
``docs/ui-parity.md``; the egui editor's ``crates/ui-egui/src/theme.rs``), so moving them here changes no pixel.

No Qt import at module level: tests and tools (contrast checks, inventories) read the tokens without a display.
"""

from __future__ import annotations

from dataclasses import dataclass, replace
from typing import TYPE_CHECKING

from . import primitives as P

if TYPE_CHECKING:
    from PySide6.QtGui import QColor


@dataclass(frozen=True)
class Tokens:
    kind: str
    app_bg: str
    header_bg: str
    panel_bg: str
    tab_bg: str
    tab_text: str
    tab_text_active: str
    focus: str
    accent: str
    accent_hover: str
    text: str
    text_dim: str
    text_faint: str
    icon: str
    hover: str
    pressed: str
    field_bg: str
    field_border: str
    separator: str
    row_alt: str
    row_selected: str
    hot_text: str
    control_surface: str
    button_hover: str
    button_border: str
    scroll_thumb: str
    scroll_thumb_hover: str
    tl_bg: str
    tl_track_bg: str
    tl_track_bg_alt: str
    tl_header_bg: str
    tl_ruler_bg: str
    tl_ruler_tick: str
    tl_ruler_text: str
    playhead: str
    track_target: str
    in_out_shade: str
    clip_selected_border: str
    clip_bar_bg: str  # a clip's bar in Effect Controls' lane (egui's)
    caption_track_bg: str  # the Timeline's caption rows (egui's)
    plot_bg: str  # Fx Editor plots (egui's)
    plot_grid: str
    plot_axis: str
    eq_track: str
    eq_tick: str
    eq_knob: str
    eq_knob_active: str
    eq_node: str
    eq_node_off: str
    crossover_handle: str
    monitor_bg: str
    timecode: str
    meter_bg: str
    meter_readout_bg: str
    danger: str
    text_on_accent: str = P.GREY_1000  # text on an accent / selection background (was a literal #ffffff in the style sheet)

    def c(self, name: str) -> QColor:
        from PySide6.QtGui import QColor  # the token data itself needs no Qt

        return QColor(getattr(self, name))

    @property
    def dark(self) -> bool:
        return self.kind != "light"


DARKEST = Tokens(
    kind="darkest",
    app_bg=P.GREY_0,
    header_bg=P.GREY_114,
    panel_bg=P.GREY_114,
    tab_bg=P.GREY_114,
    tab_text=P.GREY_690,
    tab_text_active=P.GREY_820,
    focus=P.BLUE_633,
    accent=P.BLUE_529,
    accent_hover=P.BLUE_578,
    text=P.GREY_820,
    text_dim=P.GREY_690,
    text_faint=P.GREY_431,
    icon=P.GREY_690,
    hover=P.GREY_173,
    pressed=P.GREY_294,
    field_bg=P.GREY_55,
    field_border=P.GREY_188,
    separator=P.GREY_188,
    row_alt=P.GREY_129,
    row_selected=P.GREY_200,
    hot_text=P.BLUE_602,
    control_surface=P.GREY_141,
    button_hover=P.GREY_165,
    button_border=P.GREY_294,
    scroll_thumb=P.GREY_294,
    scroll_thumb_hover=P.GREY_416,
    tl_bg=P.GREY_114,
    tl_track_bg=P.GREY_114,
    tl_track_bg_alt=P.GREY_114,
    tl_header_bg=P.GREY_114,
    tl_ruler_bg=P.GREY_114,
    tl_ruler_tick=P.GREY_553,
    tl_ruler_text=P.GREY_690,
    playhead=P.BLUE_635,
    track_target=P.BLUE_453,
    in_out_shade=P.GREY_247,
    clip_selected_border=P.GREY_922,
    clip_bar_bg=P.SLATE_251,
    caption_track_bg=P.SLATE_145,
    plot_bg=P.GREY_94,
    plot_grid=P.GREY_173,
    plot_axis=P.GREY_267,
    eq_track=P.GREY_188,
    eq_tick=P.GREY_376,
    eq_knob=P.GREY_753,
    eq_knob_active=P.GREY_941,
    eq_node=P.GREY_910,
    eq_node_off=P.GREY_439,
    crossover_handle=P.GREY_1000,
    monitor_bg=P.GREY_114,
    timecode=P.BLUE_602,
    meter_bg=P.GREY_0,
    meter_readout_bg=P.GREY_78,
    danger=P.RED_551,
)
DARK = replace(
    DARKEST,
    kind="dark",
    app_bg=P.GREY_78,
    header_bg=P.GREY_196,
    panel_bg=P.GREY_196,
    tab_bg=P.GREY_196,
    field_bg=P.GREY_133,
    tl_bg=P.GREY_196,
    tl_track_bg=P.GREY_196,
    tl_track_bg_alt=P.GREY_196,
    tl_header_bg=P.GREY_196,
    tl_ruler_bg=P.GREY_196,
    monitor_bg=P.GREY_196,
    row_alt=P.GREY_196,
    hover=P.GREY_251,
)
LIGHT = replace(
    DARKEST,
    kind="light",
    clip_bar_bg=P.BLUE_812,
    caption_track_bg=P.VIOLET_878,
    plot_bg=P.GREY_961,
    plot_grid=P.GREY_824,
    plot_axis=P.GREY_667,
    eq_track=P.GREY_769,
    eq_tick=P.GREY_588,
    eq_knob=P.GREY_333,
    eq_knob_active=P.GREY_133,
    eq_node=P.GREY_196,
    eq_node_off=P.GREY_549,
    crossover_handle=P.GREY_196,
    app_bg=P.GREY_706,
    header_bg=P.GREY_839,
    panel_bg=P.GREY_910,
    tab_bg=P.GREY_910,
    tab_text=P.GREY_353,
    tab_text_active=P.GREY_78,
    text=P.GREY_133,
    text_dim=P.GREY_353,
    text_faint=P.GREY_549,
    icon=P.GREY_235,
    hover=P.GREY_824,
    pressed=P.GREY_769,
    field_bg=P.GREY_980,
    field_border=P.GREY_667,
    separator=P.GREY_784,
    row_alt=P.GREY_878,
    row_selected=P.BLUE_804,
    control_surface=P.GREY_855,
    button_hover=P.GREY_824,
    button_border=P.GREY_667,
    scroll_thumb=P.GREY_588,
    scroll_thumb_hover=P.GREY_510,
    in_out_shade=P.GREY_725,
    tl_bg=P.GREY_824,
    tl_track_bg=P.GREY_871,
    tl_track_bg_alt=P.GREY_894,
    tl_header_bg=P.GREY_839,
    tl_ruler_bg=P.GREY_886,
    tl_ruler_text=P.GREY_314,
    meter_bg=P.GREY_804,
    meter_readout_bg=P.GREY_855,
)
# DS5 (CFA4-DESIGN-SYSTEM-001 §5): the editor's own look, not a Premiere measurement (D-DS2): a cool blue-grey scale from
# the CFA4 logo's slate and one accent family from the logo's bronze. The functional colours (danger, clip labels) keep
# their own hues, so the accent never doubles as a warning; the contrast test holds every text pair at 4.5:1.
CFA4 = replace(
    DARKEST,
    kind="cfa4",
    app_bg=P.STEEL_63,
    header_bg=P.STEEL_116,
    panel_bg=P.STEEL_116,
    tab_bg=P.STEEL_116,
    tab_text=P.STEEL_729,
    tab_text_active=P.STEEL_851,
    focus=P.AMBER_675,
    accent=P.AMBER_373,
    accent_hover=P.AMBER_424,
    text=P.STEEL_851,
    text_dim=P.STEEL_729,
    text_faint=P.STEEL_600,
    icon=P.STEEL_729,
    hover=P.STEEL_175,
    pressed=P.STEEL_290,
    field_bg=P.STEEL_84,
    field_border=P.STEEL_200,
    separator=P.STEEL_200,
    row_alt=P.STEEL_135,
    row_selected=P.STEEL_229,
    hot_text=P.AMBER_769,
    control_surface=P.STEEL_149,
    button_hover=P.STEEL_184,
    button_border=P.STEEL_300,
    scroll_thumb=P.STEEL_300,
    scroll_thumb_hover=P.STEEL_420,
    tl_bg=P.STEEL_116,
    tl_track_bg=P.STEEL_116,
    tl_track_bg_alt=P.STEEL_135,
    tl_header_bg=P.STEEL_116,
    tl_ruler_bg=P.STEEL_116,
    tl_ruler_text=P.STEEL_729,
    playhead=P.AMBER_675,
    track_target=P.AMBER_533,
    in_out_shade=P.STEEL_249,
    clip_bar_bg=P.STEEL_249,
    caption_track_bg=P.STEEL_145,
    monitor_bg=P.STEEL_116,
    timecode=P.AMBER_769,
    meter_bg=P.STEEL_63,
    meter_readout_bg=P.STEEL_84,
)
# DS8a (CFA4-DESIGN-SYSTEM-001 §11.12, D-DS17): two more selectable themes with their own names and colours (nothing measured from
# another program); the functional colours keep the DARKEST hues, the contrast test holds every text pair at 4.5:1.
CHARCOAL = replace(
    DARKEST,
    kind="charcoal",
    app_bg=P.COAL_71,
    header_bg=P.COAL_129,
    panel_bg=P.COAL_129,
    tab_bg=P.COAL_129,
    tab_text=P.COAL_720,
    tab_text_active=P.COAL_880,
    text=P.COAL_880,
    text_dim=P.COAL_720,
    text_faint=P.COAL_600,
    icon=P.COAL_720,
    hover=P.COAL_190,
    pressed=P.COAL_261,
    field_bg=P.COAL_90,
    field_border=P.COAL_251,
    separator=P.COAL_220,
    row_alt=P.COAL_155,
    row_selected=P.COAL_251,
    control_surface=P.COAL_169,
    button_hover=P.COAL_210,
    button_border=P.COAL_300,
    scroll_thumb=P.COAL_300,
    scroll_thumb_hover=P.COAL_400,
    tl_bg=P.COAL_129,
    tl_track_bg=P.COAL_129,
    tl_track_bg_alt=P.COAL_155,
    tl_header_bg=P.COAL_129,
    tl_ruler_bg=P.COAL_129,
    tl_ruler_text=P.COAL_720,
    in_out_shade=P.COAL_239,
    clip_bar_bg=P.COAL_239,
    caption_track_bg=P.COAL_180,
    monitor_bg=P.COAL_129,
    meter_bg=P.COAL_71,
    meter_readout_bg=P.COAL_90,
    focus=P.TEAL_620,
    accent=P.TEAL_300,
    accent_hover=P.TEAL_361,
    hot_text=P.TEAL_741,
    playhead=P.TEAL_620,
    track_target=P.TEAL_500,
    timecode=P.TEAL_761,
)
CLASSIC = replace(
    DARKEST,
    kind="classic",
    app_bg=P.SLATE_139,
    header_bg=P.SLATE_200,
    panel_bg=P.SLATE_200,
    tab_bg=P.SLATE_200,
    tab_text=P.SLATE_720,
    tab_text_active=P.SLATE_878,
    text=P.SLATE_878,
    text_dim=P.SLATE_720,
    text_faint=P.SLATE_655,
    icon=P.SLATE_720,
    hover=P.SLATE_261,
    pressed=P.SLATE_329,
    field_bg=P.SLATE_159,
    field_border=P.SLATE_320,
    separator=P.SLATE_290,
    row_alt=P.SLATE_225,
    row_selected=P.SLATE_320,
    control_surface=P.SLATE_239,
    button_hover=P.SLATE_280,
    button_border=P.SLATE_371,
    scroll_thumb=P.SLATE_371,
    scroll_thumb_hover=P.SLATE_469,
    tl_bg=P.SLATE_200,
    tl_track_bg=P.SLATE_200,
    tl_track_bg_alt=P.SLATE_225,
    tl_header_bg=P.SLATE_200,
    tl_ruler_bg=P.SLATE_200,
    tl_ruler_text=P.SLATE_720,
    in_out_shade=P.SLATE_310,
    clip_bar_bg=P.SLATE_310,
    caption_track_bg=P.SLATE_249,
    monitor_bg=P.SLATE_200,
    meter_bg=P.SLATE_139,
    meter_readout_bg=P.SLATE_159,
    focus=P.AZURE_661,
    accent=P.AZURE_380,
    accent_hover=P.AZURE_439,
    hot_text=P.AZURE_780,
    playhead=P.AZURE_661,
    track_target=P.AZURE_500,
    timecode=P.AZURE_800,
)
BY_KIND = {"darkest": DARKEST, "dark": DARK, "light": LIGHT, "cfa4": CFA4, "charcoal": CHARCOAL, "classic": CLASSIC}
