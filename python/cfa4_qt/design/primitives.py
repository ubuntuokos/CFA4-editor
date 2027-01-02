"""Primitive design tokens of the Qt6 GUI (CFA4-DESIGN-SYSTEM-001, DS1): raw scales with no meaning.

Panels never use these directly; they read the semantic tokens (:mod:`.tokens`, through ``theme.current()``).

**Colour names.** ``<FAMILY>_<L>``: ``L`` is the colour's HSL lightness in thousandths (0 black, 1000 white),
so the names sort light to dark and a new step slots in without renaming the others. Families: ``GREY``
(neutral), ``SLATE`` (desaturated, under 20 % HSL saturation), ``BLUE``, ``VIOLET``, ``RED``, and for the CFA4 theme ``STEEL`` (cool blue-grey) and ``AMBER``. Near-duplicates
(``BLUE_633`` / ``BLUE_635``) are the parity themes' own values and stay until a later stage merges them.

**Sizes** are logical pixels (Qt scales them on high-DPI screens). The type, space and radius scales are the
target of the panel migration (DS2, DS3); values the inventory found off the scale
(``docs/plans/CFA4-DESIGN-SYSTEM-001/inventory.json``) move onto it there, or stay as listed exceptions.
"""

from __future__ import annotations

from typing import Final

# --- colour -------------------------------------------------------------------------------------------------

GREY_0: Final = "#000000"
GREY_55: Final = "#0e0e0e"
GREY_78: Final = "#141414"
GREY_94: Final = "#181818"
GREY_114: Final = "#1d1d1d"
GREY_129: Final = "#212121"
GREY_133: Final = "#222222"
GREY_141: Final = "#242424"
GREY_157: Final = "#282828"
GREY_165: Final = "#2a2a2a"
GREY_173: Final = "#2c2c2c"
GREY_188: Final = "#303030"
GREY_196: Final = "#323232"
GREY_200: Final = "#333333"
GREY_235: Final = "#3c3c3c"
GREY_247: Final = "#3f3f3f"
GREY_251: Final = "#404040"
GREY_267: Final = "#444444"
GREY_294: Final = "#4b4b4b"
GREY_314: Final = "#505050"
GREY_333: Final = "#555555"
GREY_353: Final = "#5a5a5a"
GREY_376: Final = "#606060"
GREY_416: Final = "#6a6a6a"
GREY_431: Final = "#6e6e6e"
GREY_439: Final = "#707070"
GREY_510: Final = "#828282"
GREY_549: Final = "#8c8c8c"
GREY_553: Final = "#8d8d8d"
GREY_588: Final = "#969696"
GREY_659: Final = "#a8a8a8"
GREY_667: Final = "#aaaaaa"
GREY_690: Final = "#b0b0b0"
GREY_706: Final = "#b4b4b4"
GREY_725: Final = "#b9b9b9"
GREY_753: Final = "#c0c0c0"
GREY_769: Final = "#c4c4c4"
GREY_784: Final = "#c8c8c8"
GREY_804: Final = "#cdcdcd"
GREY_820: Final = "#d1d1d1"
GREY_824: Final = "#d2d2d2"
GREY_839: Final = "#d6d6d6"
GREY_855: Final = "#dadada"
GREY_871: Final = "#dedede"
GREY_878: Final = "#e0e0e0"
GREY_886: Final = "#e2e2e2"
GREY_894: Final = "#e4e4e4"
GREY_910: Final = "#e8e8e8"
GREY_922: Final = "#ebebeb"
GREY_941: Final = "#f0f0f0"
GREY_961: Final = "#f5f5f5"
GREY_980: Final = "#fafafa"
GREY_1000: Final = "#ffffff"

SLATE_145: Final = "#23202a"
SLATE_251: Final = "#3a3a46"

BLUE_453: Final = "#265bc1"
BLUE_529: Final = "#2f6bdf"
BLUE_578: Final = "#3f7ce8"
BLUE_602: Final = "#4096f3"
BLUE_633: Final = "#5794ec"
BLUE_635: Final = "#5895ec"
BLUE_804: Final = "#aac8f0"
BLUE_812: Final = "#becbe0"

VIOLET_878: Final = "#ded7e9"

RED_551: Final = "#dc513d"

# DS5, the CFA4 theme: ``STEEL`` is a cool blue-grey (hue 232°, 13 % saturation) from the slate of the CFA4 logo,
# ``AMBER`` is the bronze of the logo's mark, the theme's one accent family.
STEEL_63: Final = "#0d0e13"
STEEL_84: Final = "#121319"
STEEL_116: Final = "#1a1b21"
STEEL_135: Final = "#1e1f27"
STEEL_145: Final = "#20212a"
STEEL_149: Final = "#21232b"
STEEL_175: Final = "#272832"
STEEL_184: Final = "#292b35"
STEEL_200: Final = "#2c2e3a"
STEEL_229: Final = "#333542"
STEEL_249: Final = "#373a48"
STEEL_290: Final = "#404354"
STEEL_300: Final = "#434556"
STEEL_420: Final = "#5d6179"
STEEL_600: Final = "#8c8fa6"
STEEL_729: Final = "#b1b4c3"
STEEL_851: Final = "#d4d5de"

AMBER_373: Final = "#8a5f34"
AMBER_424: Final = "#946c44"
AMBER_533: Final = "#b48c5c"
AMBER_675: Final = "#dcb47c"
AMBER_769: Final = "#f4cc94"

# DS8a (CFA4-DESIGN-SYSTEM-001 §11.12, D-DS17): the scales of the two further selectable themes, made for CFA4 (no value
# measured from another program). ``COAL`` is a warm grey (hue 32°, 16 % saturation) with the ``TEAL`` accent (Charcoal theme);
# the ``SLATE`` steps with hue 214° and the ``AZURE`` accent serve the Classic theme.

AZURE_800: Final = "#aaceee"
AZURE_780: Final = "#a2c9ec"
AZURE_661: Final = "#6face2"
AZURE_500: Final = "#2b85d4"
AZURE_439: Final = "#2675ba"
AZURE_380: Final = "#2165a1"

COAL_880: Final = "#e5e1dc"
COAL_720: Final = "#c3b8ac"
COAL_600: Final = "#a99a89"
COAL_400: Final = "#766756"
COAL_300: Final = "#594d40"
COAL_261: Final = "#4d4338"
COAL_251: Final = "#4a4036"
COAL_239: Final = "#473e33"
COAL_220: Final = "#41392f"
COAL_210: Final = "#3e362d"
COAL_190: Final = "#383129"
COAL_180: Final = "#352e27"
COAL_169: Final = "#322c24"
COAL_155: Final = "#2e2821"
COAL_129: Final = "#26221c"
COAL_90: Final = "#1b1713"
COAL_71: Final = "#15120f"

SLATE_878: Final = "#dce0e4"
SLATE_720: Final = "#aeb6c1"
SLATE_655: Final = "#9ca6b2"
SLATE_469: Final = "#687687"
SLATE_371: Final = "#525d6b"
SLATE_329: Final = "#49535f"
SLATE_320: Final = "#47505c"
SLATE_310: Final = "#454e59"
SLATE_290: Final = "#404954"
SLATE_280: Final = "#3e4651"
SLATE_261: Final = "#3a414b"
SLATE_249: Final = "#373f48"
SLATE_239: Final = "#353c45"
SLATE_225: Final = "#323841"
SLATE_200: Final = "#2c323a"
SLATE_159: Final = "#23282e"
SLATE_139: Final = "#1f2328"

TEAL_761: Final = "#9ce8e5"
TEAL_741: Final = "#94e6e3"
TEAL_620: Final = "#62dad6"
TEAL_500: Final = "#30cfc9"
TEAL_361: Final = "#239591"
TEAL_300: Final = "#1d7c79"


# --- type ---------------------------------------------------------------------------------------------------

FONT_UI: Final = "Inter"  # OFL, assets/fonts/
FONT_MONO: Final = "JetBrains Mono"  # OFL: timecodes, readouts
FONT_SERIF: Final = "Noto Serif"  # OFL: titles, credits

# Font sizes in pixels. 13 is the body size (egui's MENU_TEXT_SIZE).
TYPE_XS: Final = 10
TYPE_SM: Final = 11
TYPE_MD: Final = 12
TYPE_BASE: Final = 13
TYPE_LG: Final = 14
TYPE_XL: Final = 16
TYPE_XXL: Final = 20
TYPE_SCALE: Final = (TYPE_XS, TYPE_SM, TYPE_MD, TYPE_BASE, TYPE_LG, TYPE_XL, TYPE_XXL)

WEIGHT_REGULAR: Final = 400
WEIGHT_MEDIUM: Final = 500
WEIGHT_SEMIBOLD: Final = 600

# --- space, radius, size, motion ----------------------------------------------------------------------------

SPACE_XXS: Final = 2
SPACE_XS: Final = 4
SPACE_SM: Final = 6
SPACE_MD: Final = 8
SPACE_LG: Final = 12
SPACE_XL: Final = 16
SPACE_XXL: Final = 24
SPACE_SCALE: Final = (SPACE_XXS, SPACE_XS, SPACE_SM, SPACE_MD, SPACE_LG, SPACE_XL, SPACE_XXL)

RADIUS_NONE: Final = 0
RADIUS_XS: Final = 2
RADIUS_SM: Final = 3  # text fields
RADIUS_MD: Final = 4  # buttons, group boxes, scroll handles
RADIUS_LG: Final = 8
RADIUS_SCALE: Final = (RADIUS_NONE, RADIUS_XS, RADIUS_SM, RADIUS_MD, RADIUS_LG)

CONTROL_HEIGHT: Final = 24  # egui's interact_size.y

MOTION_FAST_MS: Final = 120  # egui's ANIMATION_TIME
MOTION_BASE_MS: Final = 200
