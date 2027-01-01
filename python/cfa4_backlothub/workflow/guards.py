"""The closed guard language of the Workflow Engine (G2-04 section 5).

A guard is JSON: the combinators ``all`` / ``any`` / ``not`` and the predicates registered in :data:`PREDICATES`. There is no
loop, no arbitrary code and no outside call; evaluation only reads, through a :class:`GuardContext`. Depth and size are
bounded, so a hostile definition cannot exhaust the stack or the time (never-crash rule R2.4).
"""

from __future__ import annotations

from collections.abc import Callable, Mapping
from dataclasses import dataclass
from datetime import date
from typing import Any, Protocol

from cfa4_backlothub.errors import WorkflowDefinitionInvalid, WorkflowGuardError

MAX_DEPTH = 8
MAX_NODES = 64
CATEGORIES = frozenset({"planned", "active", "on_hold", "closed", "cancelled"})
_OPS = {
    "eq": lambda a, b: a == b,
    "ne": lambda a, b: a != b,
    "lt": lambda a, b: a < b,
    "le": lambda a, b: a <= b,
    "gt": lambda a, b: a > b,
    "ge": lambda a, b: a >= b,
}
# The fields a guard may read, per target kind (G2-04 section 5: "the fields the schema allows").
ALLOWED_FIELDS: dict[str, frozenset[str]] = {
    "production": frozenset({"description", "planned_start", "planned_end", "episode_count", "width", "height", "start_timecode"}),
    "entity": frozenset({"description", "frame_in", "frame_out", "handle_in", "handle_out"}),
    "task": frozenset({"description", "start_date", "due_date", "estimate_minutes", "priority"}),
}


class GuardContext(Protocol):
    """What the predicates may read about the subject (the SubjectAdapter provides it, inside the transaction)."""

    def child_categories(self) -> list[str]: ...
    def link_count(self, link_type: str) -> int: ...
    def field(self, name: str) -> Any: ...
    def today(self) -> date: ...
    def open_predecessors(self) -> int: ...


@dataclass(frozen=True)
class Predicate:
    params: Mapping[str, type | tuple[type, ...]]
    check: Callable[[Mapping[str, Any], str], None]  # extra validation of the parameters; raises WorkflowDefinitionInvalid
    run: Callable[[GuardContext, Mapping[str, Any]], bool]


def _category(params: Mapping[str, Any], _kind: str) -> None:
    if params["category"] not in CATEGORIES:
        raise WorkflowDefinitionInvalid(f"unknown status category {params['category']!r}")


def _field(params: Mapping[str, Any], kind: str) -> None:
    if params["field"] not in ALLOWED_FIELDS.get(kind, frozenset()):
        raise WorkflowDefinitionInvalid(f"field {params['field']!r} is not readable by a guard on {kind!r}")


def _linked(params: Mapping[str, Any], _kind: str) -> None:
    if params["op"] not in _OPS:
        raise WorkflowDefinitionInvalid(f"unknown comparison {params['op']!r}")
    if not 0 <= params["value"] <= 1_000_000:
        raise WorkflowDefinitionInvalid("linked_count value out of range")
    if not params["link_type"] or len(params["link_type"]) > 64:
        raise WorkflowDefinitionInvalid("linked_count link_type is empty or too long")


def _task_only(_params: Mapping[str, Any], kind: str) -> None:
    if kind != "task":
        raise WorkflowDefinitionInvalid(f"this predicate is for tasks, not {kind!r}")


def _task_category(params: Mapping[str, Any], kind: str) -> None:
    _task_only(params, kind)
    _category(params, kind)


def _timesheet_only(_params: Mapping[str, Any], kind: str) -> None:
    if kind != "timesheet":
        raise WorkflowDefinitionInvalid(f"this predicate is for timesheets, not {kind!r}")


def _is_set(value: Any) -> bool:
    return value is not None and value != ""


def _field_equals(ctx: GuardContext, p: Mapping[str, Any]) -> bool:
    return bool(ctx.field(p["field"]) == p["value"])


def _before_date(ctx: GuardContext, p: Mapping[str, Any]) -> bool:
    value = ctx.field(p["field"])
    if value is None:
        return False  # no date set: "not yet passed" cannot be shown
    if not isinstance(value, date):
        raise WorkflowGuardError(f"field {p['field']!r} is not a date")
    return ctx.today() <= value


# ``has_approved_version`` is not here on purpose: the 8th/13th step registers it (an unknown predicate is refused on activation).
PREDICATES: dict[str, Predicate] = {
    "has_children_in_state": Predicate({"category": str}, _category, lambda c, p: p["category"] in c.child_categories()),
    "all_children_in_state": Predicate(
        {"category": str}, _category, lambda c, p: all(x == p["category"] for x in c.child_categories())
    ),
    # step 5 (G2-05 section 5): the subtasks and the dependencies of a task
    "all_subtasks_in_state": Predicate(
        {"category": str}, _task_category, lambda c, p: all(x == p["category"] for x in c.child_categories())
    ),
    "predecessors_done": Predicate({}, _task_only, lambda c, p: c.open_predecessors() == 0),
    # step 16 (G2-16 section 4.3): a timesheet is submitted with the timer stopped and at least one entry
    "no_running_timer": Predicate({}, _timesheet_only, lambda c, p: not c.running_timer()),  # type: ignore[attr-defined]
    "has_entries": Predicate({}, _timesheet_only, lambda c, p: c.entry_count() > 0),  # type: ignore[attr-defined]
    "linked_count": Predicate(
        {"link_type": str, "op": str, "value": int}, _linked, lambda c, p: _OPS[p["op"]](c.link_count(p["link_type"]), p["value"])
    ),
    "field_set": Predicate({"field": str}, _field, lambda c, p: _is_set(c.field(p["field"]))),
    "field_equals": Predicate(
        {"field": str, "value": (str, int, bool)}, _field, _field_equals
    ),
    "before_date": Predicate({"field": str}, _field, _before_date),
}


@dataclass(frozen=True)
class Node:
    """A parsed guard: ``op`` is ``all`` / ``any`` / ``not`` / ``pred``."""

    op: str
    name: str = ""
    params: Mapping[str, Any] | None = None
    children: tuple[Node, ...] = ()


def parse(guard: Any, kind: str, registry: Mapping[str, Predicate] | None = None) -> Node:
    """Check a guard against the grammar and build its tree; ``WF_DEFINITION_INVALID`` on any violation."""
    reg = PREDICATES if registry is None else registry
    budget = [MAX_NODES]
    return _parse(guard, kind, reg, 1, budget)


def _parse(guard: Any, kind: str, reg: Mapping[str, Predicate], depth: int, budget: list[int]) -> Node:
    if depth > MAX_DEPTH:
        raise WorkflowDefinitionInvalid(f"guard nested deeper than {MAX_DEPTH}")
    budget[0] -= 1
    if budget[0] < 0:
        raise WorkflowDefinitionInvalid(f"guard has more than {MAX_NODES} nodes")
    if not isinstance(guard, dict) or len(guard) != 1:
        raise WorkflowDefinitionInvalid("a guard is an object with exactly one key")
    ((key, value),) = guard.items()
    if key in ("all", "any"):
        if not isinstance(value, list) or not value:
            raise WorkflowDefinitionInvalid(f"{key!r} needs a non-empty list")
        return Node(key, children=tuple(_parse(v, kind, reg, depth + 1, budget) for v in value))
    if key == "not":
        return Node("not", children=(_parse(value, kind, reg, depth + 1, budget),))
    spec = reg.get(key) if isinstance(key, str) else None
    if spec is None:
        raise WorkflowDefinitionInvalid(f"unknown guard predicate {key!r}")
    params: Any = {} if value is None else value
    if not isinstance(params, dict) or set(params) != set(spec.params):
        raise WorkflowDefinitionInvalid(f"predicate {key!r} takes exactly the parameters {sorted(spec.params)}")
    for name, kinds in spec.params.items():
        v = params[name]
        if isinstance(v, bool) and kinds is int:  # bool is an int in Python; a count is not a flag
            raise WorkflowDefinitionInvalid(f"parameter {name!r} of {key!r} has the wrong type")
        if not isinstance(v, kinds):
            raise WorkflowDefinitionInvalid(f"parameter {name!r} of {key!r} has the wrong type")
        if isinstance(v, str) and len(v) > 200:
            raise WorkflowDefinitionInvalid(f"parameter {name!r} of {key!r} is too long")
    spec.check(params, kind)
    return Node("pred", name=key, params=dict(params))


def evaluate(node: Node, ctx: GuardContext, registry: Mapping[str, Predicate] | None = None) -> tuple[bool, str | None]:
    """``(True, None)`` if the guard holds, else ``(False, <name of the first predicate that failed>)``.

    A predicate that raises is not "false": it is ``WF_GUARD_ERROR`` and the caller refuses the transition.
    """
    reg = PREDICATES if registry is None else registry
    try:
        return _eval(node, ctx, reg)
    except WorkflowGuardError:
        raise
    except Exception as err:  # noqa: BLE001 - a predicate must never take the engine down (R2.5)
        raise WorkflowGuardError(f"{type(err).__name__} in a guard predicate") from err


def _eval(node: Node, ctx: GuardContext, reg: Mapping[str, Predicate]) -> tuple[bool, str | None]:
    if node.op == "pred":
        spec = reg.get(node.name)
        if spec is None:
            raise WorkflowGuardError(f"predicate {node.name!r} is not registered")
        return (True, None) if spec.run(ctx, node.params or {}) else (False, node.name)
    if node.op == "not":
        inner = node.children[0]
        ok, _ = _eval(inner, ctx, reg)
        return (False, f"not:{_label(inner)}") if ok else (True, None)
    results = [_eval(c, ctx, reg) for c in node.children]
    if node.op == "all":
        for ok, name in results:
            if not ok:
                return False, name
        return True, None
    if any(ok for ok, _ in results):  # any
        return True, None
    return False, "|".join(n or "condition" for _, n in results)


def _label(node: Node) -> str:
    """The name shown when a ``not`` fails: the predicate it negates (the first one, for a combinator)."""
    while node.op != "pred" and node.children:
        node = node.children[0]
    return node.name or "condition"
