"""The mask tracker menu offers every tracker the engine knows (crates/project/src/mask.rs)."""

from __future__ import annotations

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def menu_trackers() -> list[tuple[str, str]]:
    """TRACKERS of the effect-controls panel, read from the source (no Qt needed)."""
    text = (ROOT / "python/cfa4_qt/panels/effect_controls.py").read_text(encoding="utf-8")
    block = re.search(r"^TRACKERS = \((.*)\)$", text, re.MULTILINE)
    assert block, "TRACKERS not found"
    return re.findall(r'\("(\w+)", N_\("([^"]+)"\)\)', block.group(1))


def engine_labels() -> list[str]:
    text = (ROOT / "crates/project/src/mask.rs").read_text(encoding="utf-8")
    return re.findall(r'Tracker::\w+ => "(\w+)",', text)


def test_menu_offers_every_engine_tracker() -> None:
    assert [v for v, _ in menu_trackers()] == engine_labels()


def test_each_menu_text_has_a_hungarian_row() -> None:
    hu = (ROOT / "i18n/hu.tsv").read_text(encoding="utf-8")
    for _, text in menu_trackers():
        assert f"\t{text}\t" in hu, text
