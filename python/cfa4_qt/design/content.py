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

# --- mixer, meters, Lumetri, effect editor, scopes (DS3c) ---------------------------------------------------------
# A pair is (dark theme, light theme); ``pick`` chooses by the theme's ``dark`` flag.
ThemePair = tuple[str, str]


def pick(pair: ThemePair, dark: bool) -> str:
    return pair[0] if dark else pair[1]


MIXER_RED: Final = "#d8503f"  # record arm, a level at the ceiling
MUTE_ON: Final = "#2d9d78"
SOLO_ON: Final = "#f0f04f"
SUBMIX_BADGE: Final = "#c8c8c8"  # a submix track's solo-safe diamond
ON_LIT_SWITCH: Final = "#111111"  # the letter on a lit switch
FADER_SLOT: Final[ThemePair] = ("#101010", "#c4c4c4")
FADER_HANDLE: Final[ThemePair] = ("#e0e0e0", "#323232")
FADER_BED: Final[ThemePair] = ("#2a2a2a", "#cdcdcd")
HEADROOM_OFF: Final[ThemePair] = ("#303030", "#9b9b9b")
PAN51_LINE: Final[ThemePair] = ("#606060", "#969696")
PAN51_BED: Final[ThemePair] = ("#161616", "#c4c4c4")
PAN51_DOT: Final[ThemePair] = ("#909090", "#646464")

METER_TP_OVER: Final = "#e05040"  # true peak over
METER_RED: Final = "#e34850"
METER_YELLOW: Final = SOLO_ON
METER_DANGER: Final = METER_RED

CURVE_BG: Final = "#161616"
CURVE_GRID: Final = "#2a2a2a"
SLIDER_TRACK: Final = "#6e6e6e"
SLIDER_KNOB: Final = "#b0b0b0"
SWITCH_OFF: Final = "#555555"
CURVE_HANDLE_FILL: Final = "#4b4b4b"
CURVE_LUMA: Final = "#ffffff"
CURVE_RED: Final = "#e64646"
CURVE_GREEN: Final = "#50c85a"
CURVE_BLUE: Final = "#5082fa"
TEMP_COLD: Final = "#4678e6"  # the temperature slider's gradient
TEMP_WARM: Final = "#f09632"
TINT_GREEN: Final = "#3cbe50"  # the tint slider's gradient
TINT_MAGENTA: Final = "#dc46c8"

RESPONSE_BLUE: Final = "#4da3ff"
TRANSFER_ORANGE: Final = "#ffb347"
EQ_BAND_COLOURS: Final = ("#3d6eb4", "#3da06e", "#b49a3d", "#b44f3d")

SCOPE_BG: Final = "#000000"
SCOPE_GRATICULE: Final = "#2a2a2a"
SCOPE_LABEL: Final = "#b0b0b0"
SCOPE_TITLE: Final = "#6e6e6e"
SCOPE_GRID_FAINT: Final = "#181818"
SCOPE_GRID: Final = "#282828"
SCOPE_GRID_STRONG: Final = "#404040"
SCOPE_HDR_203: Final[RGBA] = (255, 200, 80, 90)  # the 203 nit reference line
SCOPE_SKIN_LINE: Final[RGBA] = (220, 170, 120, 110)  # the skin-tone line of the vectorscope

# --- export, DCP and credits panels (DS3d) -----------------------------------------------------------------------
ERROR_TEXT: Final = "#d04040"  # an error line in the export panel (range warning, problem, failed summary)
SMART_COPY: Final = "#3fa36b"  # smart export: a stream-copied stretch
SMART_BOUNDARY: Final = "#d9a33a"  # re-encoded at a cut
SMART_RENDER: Final = "#d05a4a"  # rendered
SMART_ERROR: Final = "#e08a6a"
DCP_NEUTRAL: Final = "#7a7a7a"  # an unknown or unfinished DCP verdict
DCP_VERDICT_COLOURS: Final[dict[str, str]] = {
    "PASS": "#3a9a50",
    "FAIL": "#c83c3c",
    "WARNING": "#c8961e",
    "INCOMPLETE": DCP_NEUTRAL,
    "INTERRUPTED": DCP_NEUTRAL,
}
CREDITS_PICTURE_BG: Final = "#000000"  # the credits preview picture and its placeholder text
CREDITS_PICTURE_FG: Final = "#888888"
CREDITS_PREVIEW_BG: Final = "#111111"  # behind the template preview
CREDITS_OTHER: Final = "#808080"  # a page strip of an unknown behaviour
CREDITS_KIND: Final[dict[str, str]] = {  # the page strip by behaviour; neutral, readable on light and dark
    "scroll": "#4f7cac",
    "card": "#8a6fb0",
    "crawl": "#5f9c74",
    "title": "#b0864f",
    "opening": "#a8794a",
    "chapter": "#9c6f5f",
    "lowerThird": "#4f9ca0",
}
