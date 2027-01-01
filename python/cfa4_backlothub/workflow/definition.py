"""The workflow definition: JSON, checked against the schema and the activation rules (G2-04 section 4)."""

from __future__ import annotations

import hashlib
import json
import re
from collections import deque
from collections.abc import Collection, Mapping
from dataclasses import dataclass
from typing import Any

from cfa4_backlothub.errors import WorkflowDefinitionInvalid
from cfa4_backlothub.workflow import guards

SCHEMA = "cfa4.backlot.workflow/1"
TARGET_KINDS = ("production", "entity", "task", "version", "document", "delivery", "archive", "story", "timesheet")
ROLES = ("owner", "producer", "coordinator", "artist", "viewer")
MAX_STATES = 64
MAX_TRANSITIONS = 256
MAX_BYTES = 64 * 1024
_CODE = re.compile(r"^[a-z][a-z0-9_]{0,63}$")
_COMMAND = re.compile(r"^backlot(\.[a-z][a-z0-9_]{0,31}){2,5}$")
_TOP = {"schema", "target", "states", "initial", "terminal", "transitions", "deadlines"}
_TRANSITION = {"code", "command", "from", "to", "roles", "comment_required", "guard", "human_only"}


@dataclass(frozen=True)
class Transition:
    code: str
    command: str
    sources: tuple[str, ...]  # "*" already expanded to every non-terminal state
    to: str
    roles: tuple[str, ...]  # empty: any member
    comment_required: bool
    guard: guards.Node | None
    human_only: bool  # R5.12: only the GUI's own user-gesture path may run it


@dataclass(frozen=True)
class Definition:
    target_kind: str
    entity_type: str | None
    states: tuple[str, ...]
    initial: str
    terminal: frozenset[str]
    transitions: tuple[Transition, ...]
    deadlines: tuple[tuple[str, int], ...]


def _fail(message: str) -> WorkflowDefinitionInvalid:
    return WorkflowDefinitionInvalid(message)


def _code(value: Any, what: str) -> str:
    if not isinstance(value, str) or not _CODE.match(value):
        raise _fail(f"{what} must match {_CODE.pattern}")
    return value


def _bool(item: Mapping[str, Any], key: str) -> bool:
    value = item.get(key, False)
    if not isinstance(value, bool):
        raise _fail(f"{key!r} must be true or false")
    return value


def canonical_bytes(raw: Any) -> bytes:
    """Stable bytes of a definition (sorted keys, no whitespace, UTF-8); only integers, strings, booleans, lists, objects."""
    try:
        return json.dumps(raw, sort_keys=True, separators=(",", ":"), ensure_ascii=False, allow_nan=False).encode("utf-8")
    except (TypeError, ValueError, RecursionError) as err:
        raise _fail("the definition is not plain JSON") from err


def digest(raw: Any) -> bytes:
    """SHA-256 recorded on activation (the definition is immutable afterwards)."""
    return hashlib.sha256(b"cfa4-backlot-workflow/v1\x00" + canonical_bytes(raw)).digest()


def parse(raw: Any, registry: Mapping[str, guards.Predicate] | None = None) -> Definition:
    """Check ``raw`` and build the :class:`Definition`; ``WF_DEFINITION_INVALID`` names the first violated rule."""
    if not isinstance(raw, dict):
        raise _fail("the definition must be an object")
    if len(canonical_bytes(raw)) > MAX_BYTES:
        raise _fail(f"the definition is larger than {MAX_BYTES} bytes")
    if set(raw) - _TOP:
        raise _fail(f"unknown keys: {sorted(set(raw) - _TOP)}")
    if raw.get("schema") != SCHEMA:
        raise _fail(f"schema must be {SCHEMA!r}")

    target = raw.get("target")
    if not isinstance(target, dict) or set(target) - {"kind", "entity_type"} or target.get("kind") not in TARGET_KINDS:
        raise _fail("target needs a known kind (and an entity_type for entities)")
    kind = str(target["kind"])
    etype = target.get("entity_type")
    if (kind == "entity") != (etype is not None):
        raise _fail("entity_type is required exactly for the entity kind")
    if etype is not None:
        _code(etype, "entity_type")

    states_raw = raw.get("states")
    if not isinstance(states_raw, list) or not 1 <= len(states_raw) <= MAX_STATES:
        raise _fail(f"states must be a list of 1..{MAX_STATES} codes")
    states = tuple(_code(s, "a state") for s in states_raw)
    if len(set(states)) != len(states):
        raise _fail("duplicate state")
    initial = _code(raw.get("initial"), "initial")
    if initial not in states:
        raise _fail("initial is not among the states")
    terminal_raw = raw.get("terminal", [])
    if not isinstance(terminal_raw, list):
        raise _fail("terminal must be a list")
    terminal = frozenset(_code(s, "a terminal state") for s in terminal_raw)
    if len(terminal) != len(terminal_raw):
        raise _fail("terminal must be a list without duplicates")
    if not terminal <= set(states):
        raise _fail("a terminal state is not among the states")
    open_states = tuple(s for s in states if s not in terminal)

    trans_raw = raw.get("transitions")
    if not isinstance(trans_raw, list) or len(trans_raw) > MAX_TRANSITIONS:
        raise _fail(f"transitions must be a list of at most {MAX_TRANSITIONS}")
    transitions: list[Transition] = []
    codes: set[str] = set()
    commands: set[str] = set()
    for item in trans_raw:
        if not isinstance(item, dict) or set(item) - _TRANSITION:
            raise _fail("a transition is an object with the known keys only")
        code = _code(item.get("code"), "a transition code")
        command = item.get("command")
        if not isinstance(command, str) or not _COMMAND.match(command):
            raise _fail(f"transition {code!r}: command must look like backlot.<area>.<action>")
        if code in codes or command in commands:
            raise _fail(f"transition {code!r}: code or command is not unique")
        codes.add(code)
        commands.add(command)
        src = item.get("from")
        if src == "*":
            sources = open_states  # a terminal state has no way out, so "*" never includes one
        elif isinstance(src, list) and src and all(isinstance(s, str) for s in src) and len(set(src)) == len(src):
            if not set(src) <= set(states):
                raise _fail(f"transition {code!r}: a source is not among the states")
            if set(src) & terminal:
                raise _fail(f"transition {code!r}: a terminal state has no outgoing transition")
            sources = tuple(src)
        else:
            raise _fail(f"transition {code!r}: from is '*' or a non-empty list of states")
        to = item.get("to")
        if to not in states:
            raise _fail(f"transition {code!r}: to is not among the states")
        roles_raw = item.get("roles", [])
        if not isinstance(roles_raw, list) or not all(r in ROLES for r in roles_raw):
            raise _fail(f"transition {code!r}: roles must be a list of {ROLES}")
        guard = guards.parse(item["guard"], kind, registry) if "guard" in item else None
        transitions.append(
            Transition(code, command, sources, str(to), tuple(roles_raw), _bool(item, "comment_required"), guard, _bool(item, "human_only"))
        )

    reachable = {initial}
    queue = deque([initial])
    while queue:
        here = queue.popleft()
        for tr in transitions:
            if here in tr.sources and tr.to not in reachable:
                reachable.add(tr.to)
                queue.append(tr.to)
    if unreachable := [s for s in states if s not in reachable]:
        raise _fail(f"states not reachable from the initial state: {unreachable}")

    deadlines_raw = raw.get("deadlines", [])
    if not isinstance(deadlines_raw, list) or len(deadlines_raw) > MAX_STATES:
        raise _fail("deadlines must be a list")
    deadlines: list[tuple[str, int]] = []
    for d in deadlines_raw:
        if not isinstance(d, dict) or set(d) != {"state", "max_days"}:
            raise _fail("a deadline is {state, max_days}")
        days = d["max_days"]
        if d["state"] not in open_states or isinstance(days, bool) or not isinstance(days, int) or not 1 <= days <= 3650:
            raise _fail("a deadline needs a non-terminal state and max_days of 1..3650")
        deadlines.append((d["state"], days))
    if len({s for s, _ in deadlines}) != len(deadlines):
        raise _fail("one deadline per state")

    return Definition(kind, str(etype) if etype is not None else None, states, initial, terminal, tuple(transitions), tuple(deadlines))


def check_statuses(defn: Definition, status_codes: Collection[str]) -> None:
    """Every state is a status code of the target's status list (so the UI shows one label)."""
    if missing := [s for s in defn.states if s not in set(status_codes)]:
        raise _fail(f"states not in the status list: {missing}")


def diagram(defn: Definition) -> str:
    """Graphviz DOT text of the definition (the UI renders it)."""
    lines = ["digraph workflow {", "  rankdir=LR;"]
    for s in defn.states:
        shape = "doublecircle" if s in defn.terminal else "ellipse"
        lines.append(f'  "{s}" [shape={shape}];')
    lines.append(f'  "__start" [shape=point]; "__start" -> "{defn.initial}";')
    for tr in defn.transitions:
        for src in tr.sources:
            lines.append(f'  "{src}" -> "{tr.to}" [label="{tr.code}"];')
    lines.append("}")
    return "\n".join(lines)
