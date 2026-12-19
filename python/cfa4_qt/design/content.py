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
