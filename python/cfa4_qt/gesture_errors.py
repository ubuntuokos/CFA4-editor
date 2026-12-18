"""The engine's refusals of a gesture command, shown in the user's language.

The engine writes its refusals of ``surface.gesture`` as English sentences: the wrapper
``invalid parameters for `surface.gesture`: <message>`` (``EngineError::BadParams``,
``crates/engine/src/lib.rs``) around one of the ``bad(...)`` messages of ``gesture_ui.rs``. The Qt
side translates them with the contextual rows ``gesture.error`` of the catalog: the source of a row is
the engine's own template, and a ``{name}`` in it is a value the engine filled in (a field name, a
number, an id) that stays as it was.

A message without a row, and any text that is not such a refusal, shows unchanged, and so does every
message in English. ``python/tests/test_qt_gesture_engine_errors.py`` reads the engine's source and
fails when a template here is no longer one of its messages, or one of its messages has no template here.
"""

from __future__ import annotations

import re

from .i18n import TR

CONTEXT = "gesture.error"
# the engine's wrapper (EngineError::BadParams); the message is translated by itself
WRAPPER = "invalid parameters for `{cmd}`: {msg}"
_WRAPPER_RE = re.compile(r"invalid parameters for `(?P<cmd>[^`]+)`: (?P<msg>.*)", re.DOTALL)
_PLACEHOLDER = re.compile(r"\{(\w+)\}")

ENGINE_ERRORS: tuple[str, ...] = (
    "a caption target needs caption",
    "a combination needs 2 roles",
    "a combination needs 2 to 8 roles",
    "a hold needs one role",
    "a keyframe target needs clip",
    "a keyframe target needs effect",
    "a keyframe target needs param",
    "a media asset target needs path",
    "a multi-button gesture needs a gesture id",
    "a point is not a pair",
    "a point is not an integer",
    "a point is out of range",
    "a project item target needs item",
    "a rocker needs two different roles, first then second",
    "a role is not a number",
    "a target has an unknown field",
    "a target is an object",
    "a threshold is out of range",
    "a timeline clip target needs clip",
    "a track keyframe target needs lane",
    "a track keyframe target needs strip",
    "a transition target needs transition",
    "a wheel delta is an integer of at most 100000",
    "a wheel takes 0 to 8 roles",
    "a wheel trigger needs wheel up, down, left or right, and only a wheel trigger takes one",
    "activation is press or release",
    "activation on release is for a rocker",
    "an applied effect target needs clip",
    "an applied effect target needs effect",
    "an applied effect target needs index",
    "an area selection runs no command; the panel applies it to its own selection",
    "an area selection takes 1 to 8 roles",
    "an area trigger needs area select, add or deselect, and only an area trigger takes one",
    "an effect target needs effect",
    "area is select, add or deselect",
    "button name is not usable",
    "code is required",
    "command is not playback, playhead, window or a V-19 gesture command",
    "context is not usable",
    "device is an evdev device id",
    "device is pointer:seat or an evdev device id",
    "document format is not a gesture profile",
    "document is required",
    "draw a gesture first",
    "enabled, swap or takeOver is required",
    "from is editor or window",
    "gesture belongs to a wheel, rocker or gesture trigger",
    "gesture has {samples} samples; the limit is {MAX_SAMPLES}",
    "gesture id is not usable",
    "gesture template `{id}` has {points} points; the limit is {MAX_TEMPLATE_POINTS}",
    "gesture template is not usable",
    "hand is follow, right or left",
    "hud is not an object",
    "learn mode or phase is not usable",
    "op is export, import, save, load or delete",
    "op is press, move, release, cancel, focus, activate, tick or wheel",
    "op is set or remove",
    "params are too long",
    "params is an object",
    "points are empty or too long",
    "points are required",
    "profile is missing",
    "roles are a list",
    "roles are required",
    "spatial is required",
    "state is required",
    "swap is auto, swaps or keeps",
    "takeOver is another evdev device id",
    "target kind is mediaAsset, timelineClip, keyframe, trackKeyframe, transition, caption, effect, projectItem or appliedEffect",
    "target path is not usable",
    "target {key} is a time below 2^62",
    "target {what} is an index of at most 4096",
    "target {what} is not usable",
    "the file is not a pointer profile",
    "the old device is still plugged in",
    "thresholds are out of range",
    "timeoutMs is at most 10000",
    "too many bindings on this device",
    "too many button names",
    "too many combinations",
    "too many evdev devices",
    "trigger is chord, hold, wheel, rocker, gesture or area",
    "unknown evdev device",
    "wheel is up, down, left or right",
    "widget is not usable",
    "{key} is out of range",
    "{key} is required",
)


def _pattern(template: str) -> re.Pattern[str]:
    out: list[str] = []
    last = 0
    for m in _PLACEHOLDER.finditer(template):
        out.append(re.escape(template[last : m.start()]))
        out.append(f"(?P<{m.group(1)}>.+)")
        last = m.end()
    out.append(re.escape(template[last:]))
    return re.compile("".join(out), re.DOTALL)


_EXACT = frozenset(t for t in ENGINE_ERRORS if not _PLACEHOLDER.search(t))
_PATTERNS = tuple((_pattern(t), t) for t in ENGINE_ERRORS if _PLACEHOLDER.search(t))


def _fill(text: str, values: dict[str, str]) -> str:
    return _PLACEHOLDER.sub(lambda m: values.get(m.group(1), m.group(0)), text)


def _message(text: str) -> str | None:
    """The message in the language; None when it is not one of the engine's."""
    if text in _EXACT:
        return TR.tr_ctx(CONTEXT, text)
    for pattern, template in _PATTERNS:
        m = pattern.fullmatch(text)
        if m is not None:
            return _fill(TR.tr_ctx(CONTEXT, template), m.groupdict())
    return None


def engine_error_text(text: str) -> str:
    """An engine refusal of a gesture command in the user's language; anything else unchanged."""
    wrapped = _WRAPPER_RE.fullmatch(text)
    if wrapped is None:
        return _message(text) or text
    body = _message(wrapped.group("msg"))
    if body is None:
        return text
    head = TR.tr_ctx(CONTEXT, WRAPPER)
    return _fill(head, {"cmd": wrapped.group("cmd"), "msg": body})
