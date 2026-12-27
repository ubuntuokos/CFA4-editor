"""DS3e (CFA4-DESIGN-SYSTEM-001): the remaining panels name no colour of their own; their colours are in
``cfa4_qt/design/content_panels.py`` (the same values as the literals they replaced).

A separate test file, so the DS3c / DS3d panel PRs, which extend ``test_design_tokens.py``, do not collide with this
one; the DS4 guard (``check_design_tokens.py``) takes over for every file later.
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

import pytest

from cfa4_qt.design import content_panels as CP

SRC = Path(CP.__file__).resolve().parents[2]  # python/
PKG = SRC / "cfa4_qt"
HEX = re.compile(r"^#[0-9a-f]{6}$")
MIGRATED = (
    "panels/monitor.py", "panels/settings.py", "panels/multicam.py", "panels/expr_panel.py", "panels/shortcuts.py",
    "panels/essential_graphics.py", "panels/essential_sound.py", "panels/effect_controls.py", "panels/trim_monitor.py",
    "panels/time_bar.py", "panels/transport.py", "panels/qc.py", "panels/events.py", "panels/guides.py",
    "panels/program_overlay.py", "panels/program_graphics.py", "panels/live.py", "panels/live_studio.py",
    "panels/live_studio_workspace.py", "panels/media_dialogs.py", "panels/menu_dialogs.py", "panels/object_view.py",
    "panels/preset_manager.py", "panels/quick_export.py", "panels/text.py", "panels/tts.py", "panels/properties.py",
    "panels/transition_controls.py", "panels/voiceover.py", "panels/settings_gpu_unlock.py", "panels/template_dialogs.py",
    "panels/settings_memory.py", "panels/export_encryption.py", "panels/smart_cut.py", "panels/remix.py",
    "panels/segment_finder.py", "panels/clip_dialogs.py", "panels/sequence_profiles.py", "dialogs.py",
    "media_backends.py", "timecode_sync.py", "gesture_hud.py", "surface_images.py",
)
LITERAL_COLOUR = re.compile(
    r"""["']\#[0-9a-fA-F]{3,8}["']"""  # "#rrggbb"
    r"|(?<![\w(&])\#[0-9a-fA-F]{6}\b"  # #rrggbb inside a style sheet (not an issue number such as (#1029))
    r"|QColor\(\s*(?:0[xX][0-9a-fA-F]+|\d+)\s*,"  # QColor(r, g, b[, a]) with number literals
    r"|QColor\(\s*[\"'][A-Za-z#]"  # QColor("white")
    r"|\bgr[ae]y\(\s*\d|\brgba?\(\s*\d"  # grey(96); rgb(12, 12, 12) in a style sheet
    r"|Qt\.GlobalColor\.(?!transparent\b)\w+|Qt\.(?:white|black|red|green|blue|yellow|gray|darkGray|lightGray)\b"
    r"|\b(?:color|background(?:-color)?)\s*:\s*(?:white|black|red|green|blue|gray|grey|yellow)\b"  # named in a style sheet
)


@pytest.mark.parametrize("panel", MIGRATED)
def test_migrated_panels_have_no_literal_colours(panel: str) -> None:
    src = (PKG / panel).read_text(encoding="utf-8")
    hits = [(n, line.strip()) for n, line in enumerate(src.splitlines(), 1) if not line.lstrip().startswith("#") and LITERAL_COLOUR.search(line)]
    assert not hits, f"{panel} has literal colours (use cfa4_qt.design.content_panels): {hits[:5]}"


def test_content_panels_colours() -> None:
    hexes = {n: v for n, v in vars(CP).items() if isinstance(v, str) and v.startswith("#")}
    assert len(hexes) > 70 and all(HEX.match(v) for v in hexes.values()), [n for n, v in hexes.items() if not HEX.match(v)]
    rgba = {n: v for n, v in vars(CP).items() if isinstance(v, tuple) and len(v) in (3, 4)}
    assert rgba and all(all(isinstance(x, int) and 0 <= x <= 255 for x in v) for v in rgba.values())


def test_plain_colours_are_what_qt_calls_them() -> None:
    """The plain Qt colours that were written by name keep their exact value."""
    pytest.importorskip("PySide6")
    try:
        from PySide6.QtGui import QColor
    except ImportError as e:  # a PySide6 without its system libraries
        pytest.skip(f"Qt not loadable: {e}")
    for name, value in (
        ("white", CP.WHITE), ("black", CP.BLACK), ("red", CP.PURE_RED), ("lime", CP.PURE_GREEN),
        ("olive", CP.DARK_YELLOW), ("gray", CP.GREY_LABEL_FALLBACK),
    ):
        assert QColor(name) == QColor(value), name
    from PySide6.QtCore import Qt

    assert QColor(Qt.GlobalColor.green) == QColor(CP.PURE_GREEN) and QColor(Qt.GlobalColor.darkYellow) == QColor(CP.DARK_YELLOW)
    assert QColor(Qt.GlobalColor.red) == QColor(CP.PURE_RED) and QColor("#888") == QColor(CP.GREY_SWATCH_FALLBACK)


def test_content_panels_needs_no_qt() -> None:
    code = "import sys, cfa4_qt.design.content_panels; sys.exit('PySide6' in sys.modules)"
    assert subprocess.run([sys.executable, "-c", code], cwd=SRC, check=False).returncode == 0
