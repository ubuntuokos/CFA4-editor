"""F10-C25a: the credits and titles interface is translated into every finished language.

CFA4-TITLE-CREDITS-001 Q15 (owner decision 2026-11-14): every string of the credits and titles
work ships in all of CFA4's languages, and an untranslated string does not reach ``main``. The
general check (``test_qt_translations.py``) lets a catalog miss 2 % of the Qt GUI; this one does
not, for the credits project's own strings:

- every ``tr()``/``fmt()``/``N_()`` literal of the Credits panels and the Live Graphics window;
- the credits and titles strings the project added to shared panels (Essential Graphics, Effect
  Controls; listed in ``SHARED``);
- every template the credits engine's notes are shown with (``credits_messages.NOTES``), and every
  note the engine writes has one.

"Finished" is every language of ``cfa4_qt.i18n.LANGUAGES`` but the English source and the British
and Australian spelling catalogs (32 catalogs, 2026-12-20). No Qt import: this runs in the plain
Python CI job, so it blocks.
"""

from __future__ import annotations

import re
from pathlib import Path

import pytest
from cfa4_qt.i18n import LANGUAGES, Translator
from cfa4_qt.panels.credits_messages import NOTES

ROOT = Path(__file__).resolve().parents[2]
PANELS = ROOT / "python" / "cfa4_qt" / "panels"
PARTIAL = {"en", "en-gb", "en-au"}
FINISHED = sorted(set(LANGUAGES) - PARTIAL)
PLACEHOLDER = re.compile(r"\{\w+\}")
LITERAL = (
    re.compile(r'\b(?:tr|fmt|N_)\(\s*"((?:[^"\\]|\\.)*)"'),
    re.compile(r"\b(?:tr|fmt|N_)\(\s*'((?:[^'\\]|\\.)*)'"),
)

# The credits project's strings in panels it shares with other work (F10-C18a…C20c).
SHARED = (
    "Animate", "Arc", "Backward", "Blend Mode", "Blur", "Bottom to Top", "Camera",
    "Character Animation", "Corner Radius", "Create 4-point polygon mask", "Create ellipse mask",
    "Delete Mask", "Depth", "Expansion", "Feather", "Fill", "Fit", "Forward", "From Center", "Glow",
    "Group", "Invert Mask", "Inverted", "Left to Right", "Letters", "Lines", "Loop", "Mask",
    "Mask and Reveal", "Mask with Layer", "Media", "Media Start", "Missing", "New Media Layer",
    "Opacity", "Order", "Overlap", "Perspective Distance", "Perspective Tilt", "Perspective Turn",
    "Position", "Progress", "Random", "Reveal", "Right to Left", "Rotation", "Size", "Softness",
    "Source", "Stagger", "Start Offset", "Start Opacity", "Start Rotation", "Start Scale", "Stretch",
    "Text Warp", "Top to Bottom", "Ungroup", "Words", "Z Position",
)


def _own_files() -> list[Path]:
    return sorted(PANELS.glob("credits*.py")) + [PANELS / "live.py"]


def credits_strings() -> set[str]:
    """Every string of the credits and titles interface that must be in every catalog."""
    found: set[str] = set(SHARED)
    for path in _own_files():
        src = path.read_text(encoding="utf-8")
        for pattern in LITERAL:
            found.update(m.group(1) for m in pattern.finditer(src))
    found.update(template for _pattern, template in NOTES)
    return found


def engine_notes() -> set[str]:
    """The literal notes the credits engine writes (as test_qt_gui.py finds them)."""
    root = ROOT / "crates" / "credits" / "src"
    found: set[str] = set()
    for src in [*root.glob("*.rs"), ROOT / "crates" / "engine" / "src" / "credits.rs"]:
        # tests, and the checks (validate.rs: issues with codes, shown by issue_text) are not notes
        if "test" in src.name or src.name == "validate.rs":
            continue
        text = src.read_text(encoding="utf-8")
        pattern = r'(?:warn\([^,]+,\s*|message:\s*|notes\.(?:push|insert)\((?:0,\s*)?)(?:format!\(\s*)?"([^"]+)"'
        found.update(m.group(1) for m in re.finditer(pattern, text))
    return found


def test_there_are_credits_strings_to_check() -> None:
    assert len(_own_files()) >= 6
    assert len(credits_strings()) > 350


def test_there_are_32_finished_languages() -> None:
    assert len(FINISHED) == 32, FINISHED
    for code in FINISHED:
        assert (ROOT / "i18n" / f"{code}.tsv").is_file(), code


@pytest.mark.parametrize("code", FINISHED)
def test_every_credits_string_is_translated(code: str) -> None:
    tr = Translator(code)
    assert tr.language == code
    missing = sorted(s for s in credits_strings() if not tr.has(s))
    assert not missing, missing


@pytest.mark.parametrize("code", FINISHED)
def test_credits_translations_keep_their_placeholders(code: str) -> None:
    tr = Translator(code)
    bad = sorted(s for s in credits_strings() if sorted(PLACEHOLDER.findall(s)) != sorted(PLACEHOLDER.findall(tr.tr(s))))
    assert not bad, bad


def test_every_engine_note_has_a_template() -> None:
    """A note no template matches would be shown in English in every language."""
    notes = engine_notes()
    assert len(notes) >= 20, notes
    unmatched = []
    for literal in notes:
        filled = re.sub(r"\{[^}]*\}", "1", literal).replace("`1`", "`x`")
        # the three reasons and the three kinds of style each have their own pattern
        if "{why}" in literal or literal.startswith("{what} are"):
            continue
        if literal.startswith("{what}"):
            filled = "picture" + filled[1:]
        if not any(p.match(filled) for p, _t in NOTES):
            unmatched.append(literal)
    assert not unmatched, sorted(unmatched)
