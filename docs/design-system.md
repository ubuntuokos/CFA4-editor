# The design system of the Qt6 GUI

This is the developer guide to `python/cfa4_qt/design/` (CFA4-DESIGN-SYSTEM-001). It says where a colour, a size or a
spacing of the Qt6 GUI comes from, and what to do when a panel needs a new one. The plan, its decisions and its
status are in the `CFA4-Plans` repository (`CFA4-DESIGN-SYSTEM-001.md`); this file describes the code as it is.

Scope: the Qt6 GUI only (R5.7).

## 1. Three levels

| Level | Module | What it holds |
|---|---|---|
| Primitives | `design/primitives.py` | Raw scales with no meaning: colours (`GREY_165`, `STEEL_149`, `AMBER_373`: the number is the HSL lightness in thousandths), type sizes (`TYPE_XS` … `TYPE_XXL`), spacing (`SPACE_XXS` … `SPACE_XXL`), radii, the control height, motion times. |
| Semantic tokens | `design/tokens.py` | What a colour is for (`panel_bg`, `text`, `accent`, `playhead`, `meter_bg` …), one `Tokens` mapping per theme: `DARKEST`, `DARK`, `LIGHT`, `CFA4`, `CHARCOAL`, `CLASSIC`. `BY_KIND` maps a theme id to its tokens. |
| Components | `design/qss.py`, `theme.py` | `style_sheet(tokens, pt)` generates the application style sheet; `theme.py` is the thin facade (`current()`, `Tokens`, `palette()`, `style_sheet()`, `with_appearance()`, `tokens_from_prefs()`, `THEMES`). |

Colours of content (clip and label colours, meter and scope colours, drop markers, render-bar colours) are not theme
colours; they live in `design/content.py` and `design/content_panels.py` under names that say what they paint.

`design/` imports no Qt at module level (only `Tokens.c()` makes a `QColor`), so tests and tools read the tokens,
the style sheet and the contrast helper without a display.

## 2. Rules for panel code

- A panel reads `theme.current()` for theme colours and `design.content` / `design.content_panels` for content
  colours. It writes no `#rrggbb`, `rgb()`/`rgba()`, `QColor(r, g, b)`, `Qt.white`-style name or `color: white`.
- `scripts/ci/check_design_tokens.py` enforces this in `python/cfa4_qt/**/*.py` outside `design/` and `theme.py`. The
  allowlist `scripts/ci/design_tokens_allow.txt` is shrink-only and is empty; a new entry needs the owner's approval.
- A new colour: add a primitive if no primitive has the value, then a token (or a content constant) that names its job,
  and use that. Do not change the value of an existing token of Darkest, Dark or Light: those are the Premiere-parity
  themes and a test pins their style sheets (D-DS2). A theme-wide look change goes into the `CFA4` theme.
- A new text label of the design package uses `N_()` with an English source text, and its translation goes into
  `i18n/<code>.tsv` only (R5.8, R1.10; `docs/localization-parity.md`). `test_design_contrast.py` checks the labels
  against the `es` and `hu` catalogs.

## 3. Themes

`theme.THEMES` lists the themes the Appearance settings offer: Darkest, Dark, Light, CFA4, Charcoal and Classic. The CFA4 theme is its own
design (steel-blue greys, one amber accent); Charcoal (warm greys, teal accent) and Classic (blue-grey, blue accent; DS8a, D-DS17) are two more
own designs. None uses a value measured from another product, and neither carries a product name (`docs/rules/assets.md`). The engine accepts the
names in `appearance.colorTheme` (`crates/engine/src/settings.rs`); an unknown name falls back to today's theme.

`tokens_from_prefs()` picks the theme from the engine's `appearance` preferences (Appearance Mode, the light and the
dark theme), and `with_appearance()` applies the highlight colour and the accessible-contrast layer on top.

## 4. Contrast

`design/contrast.py` computes WCAG 2.x contrast. `python/tests/test_design_contrast.py` asserts, for every theme, that
text/background pairs reach 4.5:1 (large text and icons 3:1). The parity themes keep a short documented list of weak
pairs (D-DS3); the accessible-contrast layer (`appearance.accessibleContrast`, “Accessible color contrast”) lifts every weak pair, and the CFA4
theme has none.

## 5. The interface size (`appearance.uiFontSize`)

The setting is the base font size in whole points, 7 to 24, default 13 (today's size). It is stored in the engine
settings (`crates/engine/src/settings.rs`); a missing key, which an old settings file or an old engine gives, means 13.
`design/scale.py` turns it into one multiplier, `pt / 13` (54 % at 7 pt, 185 % at 24 pt):

- `scale.px(n)`: a logical size in pixels at the default size, scaled (at 13 pt it returns `n`);
- `scale.font_px(n)`: a font size, first raised to 10 px if smaller (D-DS6), then scaled; never below 7;
- `scale.factor()`, `scale.size()`, `scale.set_size()`: the multiplier, the size in effect, and the setter that
  `tokens_from_prefs()` calls.

Panel code writes `scale.px(24)` instead of `24` for a fixed size (control, icon, margin, column width, drawing
constant). `style_sheet(tokens, pt)` scales radii, paddings, margins and the control height, and `theme.apply` restyles
the running application, so a change takes effect without a restart. At 13 pt every size is the value it had before
the setting existed; tests compare the style sheets of the parity themes at 13 pt with the old ones.

Two sizes are deliberately not tied to the interface size because they are the user's own stored settings: the media
browser's thumbnail size and the Project panel's grid thumbnail size.

### Content colours are theme-independent (DS7(b), D-DS11)

The warning, error and label colours (`design/content.py`, `design/content_panels.py`) are named constants that do not
change with the theme; only the surface colours of `Tokens` do. Each warning and error colour is held to 3:1 on the
`panel_bg` of the six themes by `test_design_content_contrast.py`. The known weak pairs (Premiere-parity values, D-DS2,
D-DS3) are listed there by name: Dark has `QC_FAIL` and `EXPORT_ERROR_RED`; Light has `MARK_WARN`, `SWITCH_WARN`,
`OFFLINE_RED`, `KEY_WARN`, `EVENT_WARNING`, `QC_WARN` and the salmon/soft-red error labels (`ERROR_SALMON`,
`ERROR_SOFT_RED`, `ERROR_RED_CLIP`, `ERROR_RED_PROFILE`, `ERROR_TEMPLATE`) and the two amber warnings. A new weak pair
fails the test; the lists only shrink. A warning is never shown by its colour alone: an icon or text goes with it. In
the CFA4 theme the bronze accent and the amber warnings are close in hue and lightness, so this matters most there.

## 6. Tests and gates

| What | Where |
|---|---|
| Tokens exist, are primitives, parity themes unchanged | `python/tests/test_design_tokens.py` |
| Contrast, accessible layer, labels in `es`/`hu` | `python/tests/test_design_contrast.py` |
| Contrast of the content (warning, error) colours | `python/tests/test_design_content_contrast.py` |
| Interface-size multiplier and range | `python/tests/test_design_scale.py` |
| Migrated panels have no literal colours | `python/tests/test_design_ds3e.py`, `test_design_ds3f.py` |
| Guard script and its own tests | `scripts/ci/check_design_tokens.py`, `scripts/ci/test_check_design_tokens.py` |
| The installed package contains `cfa4_qt/design/` | `packaging/linux/test_install.py`, the smoke step of `packaging/linux/package.sh` |

Run them from the project environment: `.venv/bin/python -m pytest -q python/tests/test_design_*.py` and
`.venv/bin/python scripts/ci/check_design_tokens.py` (R6.6).

## 7. Packaging

The tar and `.deb` packages copy `python/cfa4_qt` as a whole, so `design/` ships without a file list. The
Linux x86_64 packages are the only target (R5.1).

## Workspace layouts (DS8b)

Besides egui's built-in layouts, Window ▸ Workspaces lists two of CFA4's own (D-DS17, CFA4-DESIGN-SYSTEM-001 §11.12),
made from the same dock system (`WORKSPACE_LAYOUTS` in `main_window.py`, names in `window_menu.PRESET_WORKSPACES`):
**Viewer Focus** (the Program monitor gets the room: the bins left, Effect Controls and Properties right, no Source monitor) and
**Bin and Monitors** (the project bin and the Source monitor side by side left of the Program monitor). They have no
shortcut (Alt+Shift+7 and 8 belong to the engine's Learning and Review presets); each is a command `window.workspace.<name>` like the
other built-in layouts. Only the arrangement changes: saved workspaces are untouched, Reset and Restore Original work as for
the others, and no function is added.
