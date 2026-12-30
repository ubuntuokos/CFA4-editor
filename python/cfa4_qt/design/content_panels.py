"""Content colours of the remaining panels (CFA4-DESIGN-SYSTEM-001, DS3e): the colours that the monitors, the multi-camera
view, the settings preview, the shortcut map, the QC table, the expression highlighter, the dialogs and the small
panels drew from literals, moved here without change (the same ``#rrggbb`` / ``(r, g, b, a)`` values), so that none of
those panels names a colour of its own.

Like :mod:`.content` this module imports no Qt: colours are ``#rrggbb`` strings (``QColor(value)``), translucent ones
are ``(r, g, b, a)`` tuples (``QColor(*value)``), and a colour whose alpha is computed is an ``(r, g, b)`` tuple
(``QColor(*value, alpha)``). It is a separate module from :mod:`.content` only so that the DS3d / DS3c panel PRs, which
add their lines to that file, do not collide with this one; the DS4 guard treats both alike. Whether any of these
should one day follow the theme is a decision for the theme work (DS5), not for the move.
"""

from __future__ import annotations

from typing import Final

RGB = tuple[int, int, int]
RGBA = tuple[int, int, int, int]

# --- plain white and black (what ``QColor("white")`` / ``Qt.white`` and ``"black"`` are) ---------------------------
WHITE: Final = "#ffffff"
BLACK: Final = "#000000"
WHITE_RGB: Final[RGB] = (255, 255, 255)  # for a white whose alpha is computed
WHITE_RGBA: Final[RGBA] = (255, 255, 255, 255)
BLACK_RGB: Final[RGB] = (0, 0, 0)
PURE_RED: Final = "#ff0000"  # Qt.red: a failed item in a list
PURE_GREEN: Final = "#00ff00"  # Qt.green
DARK_YELLOW: Final = "#808000"  # Qt.darkYellow
GREY_LABEL_FALLBACK: Final = "#808080"  # a label colour that cannot be read; QSS "gray"
GREY_SWATCH_FALLBACK: Final = "#888888"  # a swatch border; a label swatch without a colour
DIM_GREY: Final = "#8c8c8c"  # a muted caption / icon over the picture

# --- the Program and Source monitors -------------------------------------------------------------------------------
MONITOR_GREEN: Final = "#4cc05a"
MONITOR_YELLOW: Final = "#f0c840"
GRID_LIGHT: Final = "#ffffff"  # the Transparency Grid's two greys
GRID_DARK: Final = "#cccccc"
SAFE_MARGIN_CENTRE: Final[RGBA] = (255, 255, 255, 120)  # the centre cross of the safe margins
PICTURE_SHADE: Final[RGBA] = (0, 0, 0, 110)  # the covered margins of a social zone, a program mask
SOCIAL_OUTLINE: Final[RGBA] = (255, 255, 255, 150)
SOCIAL_LABEL: Final[RGBA] = (255, 255, 255, 170)
WAVEFORM_GREEN: Final = "#4fc37a"
WAVEFORM_RANGE_SHADE: Final[RGBA] = (255, 255, 255, 14)
WAVEFORM_MID_LINE: Final[RGBA] = (255, 255, 255, 30)
KDM_BUTTON_BG: Final = "#5c1016"  # the Load KDM button over the monitor

# --- the multi-camera view ------------------------------------------------------------------------------------------
ANGLE_YELLOW: Final = "#f2c94c"  # the active angle
ANGLE_RED: Final = "#e03a3a"  # the active angle while recording
ANGLE_DIM_RED: Final = "#9a3a3a"  # Multi-Camera Record on, not recording
ANGLE_FRAME_LINE: Final[RGBA] = (255, 255, 255, 90)
ANGLE_LABEL_SCRIM: Final[RGBA] = (0, 0, 0, 160)
RECORD_BUTTON_SCRIM_QSS: Final = "rgba(0,0,0,140)"  # behind the Multi-Camera Record button

# --- the transport bar, time bar, trim monitor ----------------------------------------------------------------------
TRANSPORT_ICON: Final = "#c8c8c8"
TRANSPORT_ACCENT: Final = "#4096f3"
TIME_BAR_RANGE: Final[RGBA] = (0x5C, 0x5C, 0x5C, 128)
TIME_BAR_TRIM_RED: Final = "#e0413a"

# --- guides, the program overlay and graphics ------------------------------------------------------------------------
GUIDE_BLUE: Final = "#3da5ff"
GUIDE_SNAP: Final = "#ff4fd8"
MASK_BLUE: Final = "#5ab4ff"
TEXT_SELECTION: Final[RGBA] = (80, 140, 255, 90)
OBJECT_VIEW_FRAME: Final = "#707078"
OBJECT_VIEW_POINT_RGB: Final[RGB] = (0x4C, 0xC0, 0x5A)  # an audible object, alpha from its gain
OBJECT_VIEW_MUTED: Final[RGBA] = (0x88, 0x88, 0x88, 90)
OBJECT_VIEW_OUTLINE: Final = "#e0e0e0"

# --- the settings preview (a miniature of the main window) ------------------------------------------------------------
PREVIEW_PICTURE_GREEN: Final = "#2c4a2e"
PREVIEW_PICTURE_BROWN: Final = "#4a3c30"
PREVIEW_PICTURE_RED: Final = "#c82a26"
PREVIEW_METER_GREEN: Final = "#4caf50"
PREVIEW_CLIP_VIDEO: Final = "#8a8ae6"
PREVIEW_CLIP_AUDIO: Final = "#2ebbb0"
PREVIEW_CLIP_MUSIC: Final = "#5ea245"

# --- the keyboard shortcut map --------------------------------------------------------------------------------------
KEY_APP: Final = "#7457c8"
KEY_PANEL: Final = "#4aa684"
KEY_FREE: Final = "#5a5a5e"
KEY_MODIFIER: Final = "#2f62c0"
KEY_WARN: Final = "#e8a03c"
KEY_LABEL: Final[RGBA] = (255, 255, 255, 220)

# --- Essential Graphics / Essential Sound / keyframe curves ----------------------------------------------------------
GRAPHICS_FILL: Final = "#4b4b4b"
GRAPHICS_THUMB: Final = "#2a303a"
GRAPHICS_ROW_SELECTED: Final = "#2e3d55"
SOUND_SWITCH_OFF: Final = "#555555"
SOUND_TRACK: Final = "#6e6e6e"
SOUND_KNOB: Final = "#b0b0b0"
UNSELECTED_KEY: Final = "#b0b0b0"
CURVE_Y: Final = "#60c080"
CURVE_VELOCITY: Final = "#d0a040"

# --- events, QC, presets, GPU status -----------------------------------------------------------------------------------
EVENT_INFO: Final = "#5794ec"
EVENT_WARNING: Final = "#e8b33c"
EVENT_ERROR: Final = "#e04f4f"
QC_PASS: Final = "#3a9a50"
QC_WARN: Final = "#c8961e"
QC_FAIL: Final = "#c83c3c"
QC_NONE: Final = "#7a7a7a"  # incomplete, not run
PRESET_STAR: Final = "#f5c242"
GPU_MEASURED: Final = "#2e9d4f"
GPU_REPORTED: Final = "#c9a227"
GPU_EXPERIMENTAL: Final = "#d9822b"  # also untested

# --- the expression editor's syntax highlighter -----------------------------------------------------------------------
EXPR_NUMBER: Final = "#b5651d"
EXPR_FUNCTION: Final = "#7a3e9d"
EXPR_TYPE: Final = "#1f6f8b"
EXPR_KEYWORD: Final = "#a12b2b"
EXPR_VARIABLE: Final = "#2f7d32"
EXPR_COMMENT: Final = "#7f7f7f"

# --- error and warning texts in dialogs and panels ----------------------------------------------------------------------
ERROR_SALMON: Final = "#e08a6a"  # the error label of most panels
ERROR_SOFT_RED: Final = "#e57373"
ERROR_RED_CLIP: Final = "#e06060"
ERROR_RED_PROFILE: Final = "#e06c6c"
ERROR_RED_TIMECODE: Final = "#e5534b"
ERROR_TEMPLATE: Final = "#ff8080"  # egui's error label
MISSING_FONT: Final = "#ffa060"  # egui's missing font
WARN_AMBER_MEMORY: Final = "#d08a2e"
WARN_AMBER_ENCRYPTION: Final = "#c08000"

# --- the Live panels ----------------------------------------------------------------------------------------------------
LIVE_BG: Final = "#111111"
LIVE_TEXT: Final = "#888888"
LIVE_ON_AIR: Final = "#dd3333"
PREVIEW_PLACEHOLDER_BG: Final = "#0c0c0c"  # the media dialog's preview, with a grey text

# --- the voice-over HUD, the surface images ------------------------------------------------------------------------------
HUD_SCRIM_QSS: Final = "rgba(0,0,0,180)"  # behind the voice-over countdown
GESTURE_INK: Final = "#50a0ff"
SURFACE_BACKGROUND: Final = "#202226"
SURFACE_FOREGROUND: Final = "#ebedf0"
SURFACE_ACCENT: Final = "#4f9dff"

# --- DS3f: what the DS3a-e batches left (CFA4-DESIGN-SYSTEM-001 1.4), moved here without change --------------------------
EXPORT_ERROR_RED: Final = "#d04040"  # the export dialog's range warning, problem and summary labels
CREDITS_PICTURE_BG: Final = "#000000"  # the credits picture (QSS "#000")
CREDITS_PICTURE_TEXT: Final = "#888888"  # QSS "#888"
CREDITS_PREVIEW_BG: Final = "#111111"  # the credits template preview (QSS "#111")
CURVE_PALETTE: Final = ("#4aa3ff", "#ff8a4a", "#58c47a", "#d86ad8", "#e0c341", "#4ad8d0", "#e05a6a")  # recipes: one per curve, cycled
PLAN_MARK_YELLOW: Final[RGBA] = (255, 220, 0, 90)  # the Plan Review's annotation mark
DIFF_ADDED_TEXT: Final[RGB] = (0, 128, 0)  # Compare Versions
DIFF_ADDED_BG: Final[RGBA] = (0, 160, 0, 40)
DIFF_REMOVED_TEXT: Final[RGB] = (176, 0, 0)
DIFF_REMOVED_BG: Final[RGBA] = (200, 0, 0, 40)
DIFF_DIM_TEXT: Final[RGB] = (128, 128, 128)
PLAN_MONO_BG: Final[RGBA] = (128, 128, 128, 40)  # the monospace spans of the Plan Review
SPECTROGRAM_BG: Final[RGB] = (12, 14, 18)
SPECTROGRAM_TEXT: Final[RGB] = (180, 180, 180)

# --- 3D View move gizmo: X, Y, Z (CFA4-THREEJS-PLAN-001 G3) ----------------------------------------------------------
# A list on purpose: a 3-tuple of colours would look like one RGB value to test_content_panels_colours.
GIZMO_AXES: Final[list[RGB]] = [(235, 90, 90), (105, 205, 105), (110, 160, 245)]
