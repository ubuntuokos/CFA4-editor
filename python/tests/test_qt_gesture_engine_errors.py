"""The engine's refusals of a gesture command in Hungarian (GESZTUS-FORDITASOK.md, group C).

The templates are read from the engine's source, so the test fails when the engine's text changes:
every bad(...) message of gesture_ui.rs (a literal, a format! with named values, the refusal constant,
the role-list messages) and the two GestureError texts of the surface model is one of ENGINE_ERRORS,
and every entry of it is one of them; every entry has a Hungarian row with the same values, and the
filled-in value shows in the translation.
"""

from __future__ import annotations

import re
import types
from pathlib import Path
from typing import Any

import pytest

from cfa4_qt.gesture_errors import CONTEXT, ENGINE_ERRORS, WRAPPER, engine_error_text
from cfa4_qt.i18n import TR

ROOT = Path(__file__).resolve().parents[2]
ENGINE = ROOT / "crates" / "engine" / "src"
PLACEHOLDER = re.compile(r"\{(\w+)\}")
STRING = r'"((?:[^"\\]|\\.)*)"'
# what the engine formats from a value it does not name: not translated, shown as the engine wrote it
DYNAMIC = {"&e.to_string()", '&format!("{e:?}")'}
SURFACE = "invalid parameters for `surface.gesture`: "


def _read(path: Path) -> str:
    if not path.is_file():
        pytest.skip(f"{path} is not in this checkout")
    return path.read_text(encoding="utf-8")


def _bad_arguments(source: str) -> list[str]:
    """The text between the parentheses of every bad(...) call."""
    source = source[: source.index("#[cfg(test)]\nmod tests")]
    out: list[str] = []
    for m in re.finditer(r"(?<!fn )\bbad\(", source):
        depth, k, in_string = 1, m.end(), False
        while depth:
            c = source[k]
            if in_string:
                if c == "\\":
                    k += 1
                elif c == '"':
                    in_string = False
            elif c == '"':
                in_string = True
            elif c == "(":
                depth += 1
            elif c == ")":
                depth -= 1
            k += 1
        out.append(source[m.end() : k - 1].strip())
    return out


def engine_templates() -> tuple[set[str], list[str]]:
    """Every translatable message of the gesture commands, and the arguments the test cannot read."""
    ui = _read(ENGINE / "gesture_ui.rs")
    found: set[str] = set()
    dynamic: list[str] = []
    for arg in _bad_arguments(ui):
        literal = re.fullmatch(STRING, arg)
        formatted = re.fullmatch(r"&format!\(" + STRING + r"\)", arg)
        if literal:
            found.add(literal.group(1))
        elif formatted and ":" not in formatted.group(1):
            found.add(formatted.group(1))
        elif arg == "crate::control_surfaces::GESTURE_COMMAND_REFUSAL":
            refusal = re.search(r"GESTURE_COMMAND_REFUSAL: &str = " + STRING, _read(ENGINE / "control_surfaces.rs"))
            assert refusal, "the refusal constant moved"
            found.add(refusal.group(1))
        elif arg == "message":
            # read_role_list(roles, min, message): the messages the callers pass
            callers = re.findall(r"read_role_list\([^;]*?, \d+, " + STRING + r"\)", ui)
            assert len(callers) == 2, callers
            found.update(callers)
        else:
            dynamic.append(arg)
    errors = _read(ROOT / "crates" / "surface-model" / "src" / "gesture.rs")
    display = errors[errors.index("impl fmt::Display for GestureError") :]
    display = display[: display.index("\n}\n")]
    found.update(re.findall(r"write!\(f, " + STRING + r"\)", display))
    return found, dynamic


def _sample(template: str) -> tuple[str, dict[str, str]]:
    values = {name: f"V{i}" for i, name in enumerate(PLACEHOLDER.findall(template), start=1)}
    return PLACEHOLDER.sub(lambda m: values[m.group(1)], template), values


@pytest.fixture()
def hu() -> Any:
    TR.set_language("hu")
    yield TR
    TR.set_language("en")


def test_the_catalog_templates_are_the_engines_messages() -> None:
    found, dynamic = engine_templates()
    assert not found.symmetric_difference(ENGINE_ERRORS), {
        "engine only": sorted(found - set(ENGINE_ERRORS)),
        "catalog only": sorted(set(ENGINE_ERRORS) - found),
    }
    assert len(ENGINE_ERRORS) == len(set(ENGINE_ERRORS))
    # a new message the test cannot read (a value the engine formats unnamed) must be looked at
    assert set(dynamic) == DYNAMIC, dynamic


def test_the_wrapper_is_the_engines() -> None:
    assert re.search(
        r"#\[error\(\"" + re.escape(WRAPPER).replace(r"\{", "{").replace(r"\}", "}") + r"\"\)\]",
        _read(ENGINE / "lib.rs"),
    )


def test_every_template_has_a_hungarian_row_with_the_same_values(hu: Any) -> None:
    for template in (*ENGINE_ERRORS, WRAPPER):
        translated = hu.tr_ctx(CONTEXT, template)
        assert translated != template, template
        assert sorted(PLACEHOLDER.findall(translated)) == sorted(PLACEHOLDER.findall(template)), template


def test_a_message_of_the_engine_is_translated_with_its_values_kept(hu: Any) -> None:
    for template in ENGINE_ERRORS:
        text, values = _sample(template)
        shown = engine_error_text(SURFACE + text)
        assert shown.startswith("érvénytelen paraméterek a(z) `surface.gesture` parancsnál: "), shown
        assert shown != SURFACE + text
        for value in values.values():
            assert value in shown, (template, shown)
        assert not PLACEHOLDER.search(shown), shown
        # the same message without the wrapper
        assert engine_error_text(text) != text, text


def test_an_unknown_message_and_other_text_show_unchanged(hu: Any) -> None:
    for text in (
        SURFACE + "a message the engine gets later",
        SURFACE + "ProfileError { line: 3 }",
        "unknown command `x`",
        "the engine stopped",
        "",
    ):
        assert engine_error_text(text) == text


def test_english_never_changes() -> None:
    TR.set_language("en")
    for template in ENGINE_ERRORS:
        text, _values = _sample(template)
        for shown in (text, SURFACE + text):
            assert engine_error_text(shown) == shown


def test_the_gesture_page_shows_the_translated_refusal(hu: Any) -> None:
    from cfa4_qt.panels.gesture_settings import GesturePage

    shown: list[str] = []
    fake: Any = types.SimpleNamespace(_status=types.SimpleNamespace(setText=shown.append))
    GesturePage._failed(fake, SURFACE + "unknown evdev device")
    assert shown == ["érvénytelen paraméterek a(z) `surface.gesture` parancsnál: ismeretlen evdev-eszköz"]
