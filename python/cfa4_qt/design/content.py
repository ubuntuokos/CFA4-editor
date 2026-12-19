"""Content colours of the Qt6 GUI (CFA4-DESIGN-SYSTEM-001, DS3): colours that carry a meaning of their own and look
the same in every theme, as opposed to the theme's semantic tokens (:mod:`.tokens`), which change with the theme.

Examples: the engine's clip label colours (a clip labelled "mango" is mango in Darkest, Dark and Light), the render
bar's status colours along the ruler, the duplicate-frame markers, the white of text and handles drawn over a clip or
label colour. Moved here without change from the panels that had them as literals, so a panel needs no colour literal
of its own; whether a content colour should one day follow the theme is a decision for the theme work (DS5), not for the
move.

Colours are ``#rrggbb`` strings (``QColor(value)`` reads them); translucent ones are ``(r, g, b, a)`` tuples
(``QColor(*value)``), so this module imports no Qt.
"""

from __future__ import annotations

from typing import Final

RGBA = tuple[int, int, int, int]

# --- text and strokes over content colours ----------------------------------------------------------------------
ON_CONTENT: Final = "#ffffff"  # clip names, handles and guides drawn over a clip / label colour
OUTLINE_BLACK: Final = "#000000"  # the dark under-stroke that keeps a white line readable
TAG_TEXT: Final = "#d9d9d9"  # a transition name tag's text
TRANSITION_OUTLINE: Final = "#ebebeb"  # the outline of a transition's hatched body

# --- translucent shades ------------------------------------------------------------------------------------------
LOCKED_HATCH: Final[RGBA] = (128, 128, 128, 90)  # a locked track's diagonal hatch
DROP_NEW_TRACK_BAND: Final[RGBA] = (255, 255, 255, 18)  # the band of the track a drop would add
TRANSITION_SCRIM: Final[RGBA] = (0, 0, 0, 90)  # behind a transition's hatch
TRANSITION_HATCH: Final[RGBA] = (0xD9, 0xD9, 0xD9, 110)  # a transition's hatch lines
TAG_SCRIM: Final[RGBA] = (0, 0, 0, 170)  # behind a transition's name tag
LOCKED_LANE_SCRIM: Final[RGBA] = (0, 0, 0, 70)  # over a locked caption lane
THROUGH_EDIT_DASH: Final[RGBA] = (255, 255, 255, 140)  # the dashed line of a through edit
THROUGH_EDIT_HEAD: Final[RGBA] = (255, 255, 255, 230)  # its bow-tie

# --- the editing marks -------------------------------------------------------------------------------------------
RIPPLE_RED: Final = "#e53e3e"  # egui's trim bracket colours (trim_monitor.rs)
ROLL_YELLOW: Final = "#f2c43d"
DROP_MARKER: Final = "#ffd54a"  # the drop line and the trim / roll preview line
VOLUME_KEY: Final = "#c8c8c8"
LANE_KEY: Final = "#e8c547"  # egui's track keyframe lane
SPLIT_MARK: Final = "#d0d0d0"  # split edit points on the ruler
MARK_CLEAN: Final = "#5ab8f0"  # a clean cut point on the ruler
MARK_WARN: Final = "#d9a33a"  # a cut point that needs attention, and the Out head
MARK_IN: Final = "#3fa36b"  # the In head
VOICEOVER_RED: Final = "#d8503f"
SWITCH_WARN: Final = "#c8892b"  # an active lock / mute switch in a track header
SWITCH_SOLO: Final = "#c8b32b"  # an active solo switch

# --- clips, captions ----------------------------------------------------------------------------------------------
CLIP_VIDEO: Final = "#5b7fb8"  # a clip without a label
CLIP_AUDIO: Final = "#4f9a6a"
CAPTION_FILL: Final = "#6b4f8f"  # egui's caption blocks (fill, selected fill)
CAPTION_FILL_SEL: Final = "#8c6cb4"

# --- the render bar along the ruler's bottom (egui's) -------------------------------------------------------------
RENDER_YELLOW: Final = "#f0f04f"  # should play in real time
RENDER_RED: Final = "#e34850"  # needs rendering
RENDER_GREEN: Final = "#2d9d78"  # rendered preview

# --- engine colour labels -> display colour -----------------------------------------------------------------------
LABEL_COLORS: Final[dict[str, str]] = {
    "violet": "#8f6fd8",
    "iris": "#6f7fd8",
    "caribbean": "#2bb6a5",
    "lavender": "#b39ddb",
    "cerulean": "#3a8fd9",
    "forest": "#4f9a4a",
    "rose": "#d9658f",
    "mango": "#e39a3b",
    "purple": "#9b59b6",
    "blue": "#4a7fd0",
    "teal": "#2f9e9e",
    "magenta": "#c04fc0",
    "tan": "#b89b72",
    "green": "#5aaa55",
    "brown": "#8d6748",
    "yellow": "#d4bf3a",
}

# Duplicate frame marker colours, one per master clip with repeated frames in the order they appear in the sequence
# (the engine's DUPLICATE_FRAME_COLORS)
DUPLICATE_FRAME_COLORS: Final = ("#e84a4a", "#3d9be9", "#4cc25a", "#f2c22e", "#b05ce0", "#f08a2c", "#2cd4c8", "#ec5eb0", "#9acd32", "#f5f5f5")

# --- project panel, media browser, info panel (DS3b) ------------------------------------------------------------
BIN_FOLDER: Final = "#ed963a"  # the bin / folder glyph
OFFLINE_RED: Final = "#e85c5c"  # an offline item
IN_OUT_BLUE: Final = "#5a9bf0"  # the In/Out bar and the hover-scrub line
ICON_DEFAULT: Final = "#9aa4b2"  # a kind icon without a colour of its own
BADGE_ICON: Final = "#8fb8f5"  # a kind badge on a thumbnail
THUMB_BG: Final = "#0c0c0c"  # behind a card's thumbnail
BIN_CARD_BG: Final = "#1a1a1a"  # a bin's card
PREVIEW_BG: Final = "#0a0a0a"  # behind the preview thumbnail
GRID_THUMB_BG: Final = "#0e0e0e"  # a media browser cell
PROXY_BADGE: Final = "#464646"  # the "P" proxy badge
BADGE_SCRIM: Final[RGBA] = (0, 0, 0, 160)  # behind a kind badge
OFFLINE_BAND: Final[RGBA] = (0x5C, 0x10, 0x16, 230)  # the offline band along a card's thumbnail

# Marker colours (the egui Markers panel's) and item label colours (cfa4_project::Label::rgb)
MARKER_RGB: Final[dict[str, str]] = {
    **dict.fromkeys(("Rose", "Magenta"), "#c13c3d"),
    **dict.fromkeys(("Purple", "Violet", "Lavender"), "#a98caf"),
    **dict.fromkeys(("Mango", "Brown", "Tan"), "#da7639"),
    "Yellow": "#c9a344",
    **dict.fromkeys(("Blue", "Iris", "Cerulean"), "#568bf4"),
    **dict.fromkeys(("Teal", "Caribbean"), "#72f0d7"),
}
DEFAULT_MARKER_RGB: Final = "#758542"
LABEL_RGB: Final[dict[str, str]] = {
    "Violet": "#380ea7", "Iris": "#1d4a64", "Caribbean": "#355418", "Lavender": "#6b1c82",
    "Cerulean": "#23535a", "Forest": "#404a11", "Rose": "#801836", "Mango": "#803f17",
    "Purple": "#590db0", "Blue": "#192d94", "Teal": "#1f4d45", "Magenta": "#791c56",
    "Tan": "#6c5b47", "Green": "#295c2d", "Brown": "#583d14", "Yellow": "#6e6628",
}  # fmt: skip


def pick(pair: tuple[str, str], dark: bool) -> str:
    """The value of a ``(dark, light)`` pair for the theme being painted."""
    return pair[0] if dark else pair[1]


# --- mixer, meters (DS3c) ---------------------------------------------------------------------------------------
MIXER_RED: Final = "#d8503f"  # record arm, the record button, a lit clip light
MIXER_MUTE_ON: Final = "#2d9d78"  # M switch lit
MIXER_SOLO_ON: Final = "#f0f04f"  # S switch lit
MIXER_SAFE_ON: Final = "#c8c8c8"  # ◆ solo-safe switch lit
SWITCH_TEXT_ON: Final = "#111111"  # the letter on a lit switch
PAN51_BORDER: Final = ("#606060", "#969696")  # (dark, light) the 5.1 panner's square
PAN51_FILL: Final = ("#161616", "#c4c4c4")
PAN51_MARK: Final = ("#909090", "#646464")  # the 5.1 panner's speaker marks
FADER_TRACK: Final = ("#101010", "#c4c4c4")  # the fader's groove
FADER_CAP_EDGE: Final = ("#e0e0e0", "#323232")  # the fader cap's outline while not dragged
FADER_CAP_FILL: Final = ("#2a2a2a", "#cdcdcd")
CLIP_LIGHT_OFF: Final = ("#303030", "#9b9b9b")  # the clip light over a meter bar, not lit
METER_TP_OVER: Final = "#e05040"
METER_RED: Final = "#e34850"  # above -3 dB, and the peak line near 0 dB
METER_YELLOW: Final = "#f0f04f"  # above -12 dB
METER_GREEN_LOW: Final = "#579f51"  # egui's green gradient, bottom ...
METER_GREEN_HIGH: Final = "#70dc5d"  # ... and top

# --- Lumetri ------------------------------------------------------------------------------------------------------
CURVE_BG: Final = "#161616"
CURVE_GRID: Final = "#2a2a2a"
SLIDER_TRACK: Final = "#6e6e6e"
SLIDER_KNOB: Final = "#b0b0b0"
SLIDER_GROOVE: Final = "#4b4b4b"
SWITCH_OFF: Final = "#555555"
CURVE_LUMA: Final = "#ffffff"
CURVE_RED: Final = "#e64646"
CURVE_GREEN: Final = "#50c85a"
CURVE_BLUE: Final = "#5082fa"
TEMP_COOL: Final = "#4678e6"  # the temperature slider's gradient ...
TEMP_WARM: Final = "#f09632"
TINT_GREEN: Final = "#3cbe50"  # ... and the tint slider's
TINT_MAGENTA: Final = "#dc46c8"

# --- scopes -------------------------------------------------------------------------------------------------------
SCOPE_GRATICULE: Final = "#2a2a2a"
SCOPE_LABEL: Final = "#b0b0b0"
SCOPE_TITLE: Final = "#6e6e6e"
SCOPE_BLACK: Final = "#000000"
SCOPE_GRID_DARK: Final = "#181818"
SCOPE_GRID: Final = "#282828"
SCOPE_AXIS: Final = "#404040"
SCOPE_NITS_203: Final[RGBA] = (255, 200, 80, 90)  # the 203-nit reference line
SCOPE_ZERO_LINE: Final[RGBA] = (220, 170, 120, 110)

# --- effect editor ------------------------------------------------------------------------------------------------
RESPONSE_BLUE: Final = "#4da3ff"
TRANSFER_ORANGE: Final = "#ffb347"
EQ_BAND_COLOURS: Final = ("#3d6eb4", "#3da06e", "#b49a3d", "#b44f3d")
