"""The Qt6 GUI's design tokens (CFA4-DESIGN-SYSTEM-001, DS1): the parity themes keep their values exactly,
every token is a primitive, and the primitives follow their naming rule and scales."""

from __future__ import annotations

import colorsys
import dataclasses
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

import pytest

from cfa4_qt.design import primitives as P
from cfa4_qt.design import tokens as T

# sha256 of the canonical JSON of each parity theme, recorded on main @ fc879c54 before the tokens moved into
# the design system. A change here is a visible change of the Darkest / Dark / Light look: it needs its stage
# in the plan (DS3 merges, D-DS3 contrast fixes), not a silent update of these numbers.
PARITY_TOKENS = {
    "darkest": "5aa22244ca364cdb2199ab265292139ca3774bbeffd422ae1a4f4d792b8ddd2b",
    "dark": "22ee7c2fa95c4df4fa4ac8161d801190ad892597ca3af1f645240243da1d0a28",
    "light": "5ba52c35b17c396b640d983926050ce27054df080e5fdb3efded9d802ad82e4f",
}
# sha256 of theme.style_sheet() for the same themes, on the same commit.
PARITY_STYLE_SHEET = {
    "darkest": "3cbde2e2c90c4fa9f9553d59eeb733c51ef3393dcf25ab6606a5572b35380843",
    "dark": "98cba6382870a2ce74d7e1460c983a96cd41948a64c487ae327e459c384d1210",
    "light": "3e2010bdae7ad23608bce6d85a074f98a74ea1d79c4508a8a7155cfef8dbeddc",
}

HEX = re.compile(r"^#[0-9a-f]{6}$")
NAME = re.compile(r"^(GREY|SLATE|BLUE|VIOLET|RED|STEEL|AMBER|COAL|TEAL|AZURE)_(\d{1,4})$")


def _colours() -> dict[str, str]:
    return {n: v for n, v in vars(P).items() if NAME.match(n)}


# Tokens added after the recorded commit (DS2 and later): the parity hash covers the fields that existed then,
# so a new token never forces the recorded numbers to be re-recorded; its own value is tested below.
ADDED_AFTER_PARITY = {"text_on_accent"}


def _digest(t: T.Tokens) -> str:
    data = {k: v for k, v in dataclasses.asdict(t).items() if k not in ADDED_AFTER_PARITY}
    return hashlib.sha256(json.dumps(data, sort_keys=True).encode()).hexdigest()


@pytest.mark.parametrize("kind", sorted(PARITY_TOKENS))
def test_parity_themes_keep_their_values(kind: str) -> None:
    assert _digest(T.BY_KIND[kind]) == PARITY_TOKENS[kind]


def test_every_token_is_a_primitive() -> None:
    primitives = set(_colours().values())
    for t in T.BY_KIND.values():
        for field in dataclasses.fields(t):
            if field.name == "kind":
                continue
            value = getattr(t, field.name)
            assert value in primitives, f"{t.kind}.{field.name} = {value} is no primitive"


def test_primitive_colour_names_follow_lightness_and_family() -> None:
    colours = _colours()
    assert len(set(colours.values())) == len(colours), "two primitives with one value"
    for name, value in colours.items():
        assert HEX.match(value), name
        family, lightness = NAME.match(name).groups()  # type: ignore[union-attr]
        r, g, b = (int(value[i : i + 2], 16) / 255 for i in (1, 3, 5))
        _h, light, sat = colorsys.rgb_to_hls(r, g, b)
        assert round(light * 1000) == int(lightness), f"{name}: lightness is {light * 1000:.0f}"
        grey = max(r, g, b) - min(r, g, b) < 0.02
        assert (family == "GREY") == grey, name
        if not grey:
            assert (family in ("SLATE", "STEEL", "COAL")) == (sat < 0.2), name  # STEEL: the CFA4 theme's cool grey (DS5)


@pytest.mark.parametrize("scale", [P.TYPE_SCALE, P.SPACE_SCALE, P.RADIUS_SCALE])
def test_scales_rise(scale: tuple[int, ...]) -> None:
    assert list(scale) == sorted(set(scale))


def test_text_on_accent_is_white_in_every_theme() -> None:
    for t in T.BY_KIND.values():
        assert t.text_on_accent == P.GREY_1000 == "#ffffff"


def test_style_sheet_source_has_no_literal_colours_or_scaled_values() -> None:
    """DS2: colours come from tokens, radii / paddings / the control height from the primitive scales; what
    stays literal is the short list in the module docstring."""
    src = (Path(T.__file__).parent / "qss.py").read_text(encoding="utf-8")
    sheet = src[src.index("def style_sheet") :]
    assert not re.findall(r"#[0-9a-fA-F]{3,8}\b", sheet), "a literal colour in the style sheet"
    assert not re.findall(r"border-radius:\s*\d", sheet)
    assert not re.findall(r"padding(?:-\w+)?:\s*\d+px", sheet), "a literal padding"
    assert "min-height: {z(P.CONTROL_HEIGHT)}px" in sheet  # DS6: every size goes through the interface-size scaling


def test_style_sheet_needs_no_qt() -> None:
    code = "import sys, cfa4_qt.design.qss; sys.exit('PySide6' in sys.modules)"
    src = Path(T.__file__).resolve().parents[2]
    assert subprocess.run([sys.executable, "-c", code], cwd=src, check=False).returncode == 0


def test_tokens_need_no_qt() -> None:
    code = "import sys, cfa4_qt.design.tokens; sys.exit('PySide6' in sys.modules)"
    src = Path(T.__file__).resolve().parents[2]
    assert subprocess.run([sys.executable, "-c", code], cwd=src, check=False).returncode == 0


@pytest.mark.parametrize("kind", sorted(PARITY_STYLE_SHEET))
def test_parity_style_sheets_are_unchanged(kind: str) -> None:
    pytest.importorskip("PySide6")
    try:
        from cfa4_qt import theme
    except ImportError as e:  # a PySide6 without its system libraries (libEGL)
        pytest.skip(f"Qt not loadable: {e}")
    digest = hashlib.sha256(theme.style_sheet(theme.BY_KIND[kind]).encode()).hexdigest()
    assert digest == PARITY_STYLE_SHEET[kind]


# DS3: panels already moved onto the design system's tokens. A panel is added here in the PR that migrates it, and
# the DS4 guard then takes over for every file; until then this keeps a migrated panel from slipping back.
MIGRATED_PANELS = (
    "panels/timeline.py", "panels/project.py", "panels/media_browser.py", "panels/info.py",
    "panels/mixer.py", "panels/meters.py", "panels/lumetri.py", "panels/fx_editor.py", "panels/scopes.py",
    "panels/credits_workspace.py", "panels/dcp_validation.py", "panels/smart_export.py", "panels/export_preview.py",
    "panels/vfx_graph.py",
)
LITERAL_COLOUR = re.compile(
    r"""["']\#[0-9a-fA-F]{3,8}["']"""  # "#rrggbb"
    r"|QColor\(\s*(?:0[xX][0-9a-fA-F]+|\d+)\s*,"  # QColor(r, g, b[, a]) with number literals (decimal or 0x..)
    r"|QColor\(\s*[\"'][A-Za-z#]"  # QColor("white")
    r"|\bgr[ae]y\(\s*\d"  # grey(96): a grey by number
    r"|Qt\.GlobalColor\.(?!transparent\b)\w+|Qt\.(?:white|black|red|green|blue|yellow|gray|darkGray|lightGray)\b"  # transparent is no colour
)


@pytest.mark.parametrize("panel", MIGRATED_PANELS)
def test_migrated_panels_have_no_literal_colours(panel: str) -> None:
    src = (Path(T.__file__).resolve().parents[1] / panel).read_text(encoding="utf-8")
    hits = [(n, line.strip()) for n, line in enumerate(src.splitlines(), 1) if not line.lstrip().startswith("#") and LITERAL_COLOUR.search(line)]
    assert not hits, f"{panel} has literal colours (use theme tokens or cfa4_qt.design.content): {hits[:5]}"


def test_content_colours() -> None:
    from cfa4_qt.design import content as C

    hexes = {n: v for n, v in vars(C).items() if isinstance(v, str) and v.startswith("#")}
    assert hexes and all(HEX.match(v) for v in hexes.values()), [n for n, v in hexes.items() if not HEX.match(v)]
    rgba = {n: v for n, v in vars(C).items() if isinstance(v, tuple) and len(v) == 4 and all(isinstance(x, int) for x in v)}
    assert rgba and all(all(0 <= x <= 255 for x in v) for v in rgba.values())
    pairs = [v for n, v in vars(C).items() if n.isupper() and isinstance(v, tuple) and len(v) == 2 and all(isinstance(x, str) for x in v)]
    assert pairs and all(HEX.match(x) for v in pairs for x in v)  # (dark, light) pairs
    assert C.pick(C.FADER_SLOT, True) != C.pick(C.FADER_SLOT, False) and len(C.EQ_BAND_COLOURS) == 4 and all(HEX.match(x) for x in C.EQ_BAND_COLOURS)
    assert len(C.LABEL_COLORS) == 16 and all(HEX.match(v) for v in C.LABEL_COLORS.values())
    assert len(C.DUPLICATE_FRAME_COLORS) == 10 and all(HEX.match(v) for v in C.DUPLICATE_FRAME_COLORS)


def test_content_needs_no_qt() -> None:
    code = "import sys, cfa4_qt.design.content; sys.exit('PySide6' in sys.modules)"
    src = Path(T.__file__).resolve().parents[2]
    assert subprocess.run([sys.executable, "-c", code], cwd=src, check=False).returncode == 0
