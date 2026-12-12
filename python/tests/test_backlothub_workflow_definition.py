"""BacklotHub step 4 (G2-04), WF-2: definition validation, the closed guard language and its fuzzing (no database)."""

from __future__ import annotations

import copy
import random
from datetime import date
from typing import Any

import pytest

from cfa4_backlothub.errors import WorkflowDefinitionInvalid, WorkflowGuardError
from cfa4_backlothub.workflow import definition as wd
from cfa4_backlothub.workflow import guards

SHOT: dict[str, Any] = {
    "schema": "cfa4.backlot.workflow/1",
    "target": {"kind": "entity", "entity_type": "shot"},
    "states": ["waiting", "wip", "pending_review", "approved", "retake", "omitted"],
    "initial": "waiting",
    "terminal": ["approved", "omitted"],
    "transitions": [
        {"code": "start", "command": "backlot.shot.start", "from": ["waiting", "retake"], "to": "wip"},
        {"code": "submit", "command": "backlot.shot.submit", "from": ["wip"], "to": "pending_review"},
        {"code": "approve", "command": "backlot.shot.approve", "from": ["pending_review"], "to": "approved", "roles": ["producer", "owner"]},
        {"code": "request_changes", "command": "backlot.shot.request_changes", "from": ["pending_review"], "to": "retake",
         "roles": ["producer", "owner"], "comment_required": True},
        {"code": "omit", "command": "backlot.shot.omit", "from": "*", "to": "omitted",
         "guard": {"not": {"has_children_in_state": {"category": "active"}}}},
    ],
    "deadlines": [{"state": "pending_review", "max_days": 3}],
}  # fmt: skip


def _bad(mutate: Any, fragment: str) -> None:
    raw = copy.deepcopy(SHOT)
    mutate(raw)
    with pytest.raises(WorkflowDefinitionInvalid) as err:
        wd.parse(raw)
    assert fragment in str(err.value), str(err.value)


def test_the_example_of_the_plan_parses_and_star_skips_terminal_states() -> None:
    d = wd.parse(SHOT)
    omit = next(t for t in d.transitions if t.code == "omit")
    assert omit.sources == ("waiting", "wip", "pending_review", "retake")
    assert d.deadlines == (("pending_review", 3),)
    assert next(t for t in d.transitions if t.code == "request_changes").comment_required
    assert "digraph workflow" in wd.diagram(d) and '"wip" -> "pending_review" [label="submit"]' in wd.diagram(d)


def test_digest_is_stable_and_key_order_free() -> None:
    reordered = dict(reversed(list(SHOT.items())))
    assert wd.digest(SHOT) == wd.digest(reordered) and len(wd.digest(SHOT)) == 32
    changed = copy.deepcopy(SHOT)
    changed["initial"] = "wip"
    assert wd.digest(changed) != wd.digest(SHOT)


@pytest.mark.parametrize(
    ("mutate", "fragment"),
    [
        (lambda r: r.update(schema="x"), "schema"),
        (lambda r: r.update(extra=1), "unknown keys"),
        (lambda r: r["target"].update(kind="nope"), "target"),
        (lambda r: r["target"].pop("entity_type"), "entity_type"),
        (lambda r: r.update(initial="ghost"), "initial"),
        (lambda r: r["states"].append("wip"), "duplicate state"),
        (lambda r: r["states"].append("Bad-Code"), "must match"),
        (lambda r: r.update(terminal=["approved", "ghost"]), "terminal"),
        (lambda r: r["transitions"][0].update(to="ghost"), "to is not"),
        (lambda r: r["transitions"][0].update({"from": ["approved"]}), "terminal state has no outgoing"),
        (lambda r: r["transitions"][0].update({"from": ["ghost"]}), "source"),
        (lambda r: r["transitions"][1].update(code="start"), "not unique"),
        (lambda r: r["transitions"][1].update(command="backlot.shot.start"), "not unique"),
        (lambda r: r["transitions"][0].update(command="shot.start"), "command"),
        (lambda r: r["transitions"][2].update(roles=["god"]), "roles"),
        (lambda r: r["transitions"][2].update(human_only="yes"), "true or false"),
        (lambda r: r["transitions"][0].update(guard={"has_approved_version": {}}), "unknown guard predicate"),
        (lambda r: r["transitions"][0].update(surprise=1), "known keys"),
        (lambda r: r["deadlines"][0].update(state="approved"), "deadline"),
        (lambda r: r["deadlines"][0].update(max_days=0), "deadline"),
        (lambda r: r["deadlines"].append({"state": "pending_review", "max_days": 2}), "one deadline per state"),
        (lambda r: r["transitions"].pop(0), "not reachable"),
    ],
)
def test_every_activation_rule_is_enforced(mutate: Any, fragment: str) -> None:
    _bad(mutate, fragment)


def test_size_limits_and_non_json() -> None:
    raw = copy.deepcopy(SHOT)
    raw["states"] = [f"s{i}" for i in range(wd.MAX_STATES + 1)]
    with pytest.raises(WorkflowDefinitionInvalid):
        wd.parse(raw)
    with pytest.raises(WorkflowDefinitionInvalid):
        wd.parse({"schema": float("nan")})
    with pytest.raises(WorkflowDefinitionInvalid):
        wd.parse([])
    with pytest.raises(WorkflowDefinitionInvalid):
        wd.parse({**SHOT, "pad": "x" * wd.MAX_BYTES})


def test_check_statuses_names_the_missing_ones() -> None:
    d = wd.parse(SHOT)
    wd.check_statuses(d, d.states)
    with pytest.raises(WorkflowDefinitionInvalid) as err:
        wd.check_statuses(d, ["waiting", "wip"])
    assert "approved" in str(err.value)


# ---------------------------------------------------------------- guards


class Ctx:
    def __init__(self, cats: list[str] | None = None, links: int = 0, fields: dict[str, Any] | None = None) -> None:
        self.cats, self.links, self.fields = cats or [], links, fields or {}

    def child_categories(self) -> list[str]:
        return self.cats

    def link_count(self, link_type: str) -> int:
        return self.links

    def field(self, name: str) -> Any:
        return self.fields.get(name)

    def today(self) -> date:
        return date(2026, 12, 8)

    def open_predecessors(self) -> int:
        return 0


def _run(guard: Any, ctx: Ctx, kind: str = "production") -> tuple[bool, str | None]:
    return guards.evaluate(guards.parse(guard, kind), ctx)


def test_predicates_and_combinators() -> None:
    active = {"has_children_in_state": {"category": "active"}}
    assert _run(active, Ctx(["active", "closed"])) == (True, None)
    assert _run(active, Ctx(["closed"])) == (False, "has_children_in_state")
    assert _run({"not": active}, Ctx(["active"])) == (False, "not:has_children_in_state")
    assert _run({"all_children_in_state": {"category": "closed"}}, Ctx(["closed", "closed"]))[0]
    assert _run({"linked_count": {"link_type": "casting", "op": "ge", "value": 1}}, Ctx(links=1))[0]
    assert not _run({"linked_count": {"link_type": "casting", "op": "ge", "value": 1}}, Ctx(links=0))[0]
    assert _run({"field_set": {"field": "description"}}, Ctx(fields={"description": "x"}))[0]
    assert not _run({"field_set": {"field": "description"}}, Ctx(fields={"description": ""}))[0]
    assert _run({"field_equals": {"field": "episode_count", "value": 3}}, Ctx(fields={"episode_count": 3}))[0]
    assert _run({"before_date": {"field": "planned_end"}}, Ctx(fields={"planned_end": date(2026, 12, 8)}))[0]
    assert not _run({"before_date": {"field": "planned_end"}}, Ctx(fields={"planned_end": date(2026, 12, 7)}))[0]
    assert _run({"any": [active, {"field_set": {"field": "description"}}]}, Ctx(fields={"description": "x"}))[0]
    ok, name = _run({"all": [active, {"field_set": {"field": "description"}}]}, Ctx(["active"]))
    assert (ok, name) == (False, "field_set")


def test_a_failing_predicate_is_an_error_not_false() -> None:
    node = guards.parse({"before_date": {"field": "planned_end"}}, "production")
    with pytest.raises(WorkflowGuardError):
        guards.evaluate(node, Ctx(fields={"planned_end": "not a date"}))

    class Broken(Ctx):
        def child_categories(self) -> list[str]:
            raise RuntimeError("boom")

    with pytest.raises(WorkflowGuardError):
        guards.evaluate(guards.parse({"has_children_in_state": {"category": "active"}}, "production"), Broken())


@pytest.mark.parametrize(
    "guard",
    [
        {}, {"all": []}, {"all": "x"}, {"a": 1, "b": 2}, {"nope": {}}, {"not": 1},
        {"has_children_in_state": {"category": "weird"}}, {"has_children_in_state": {}},
        {"has_children_in_state": {"category": "active", "extra": 1}},
        {"linked_count": {"link_type": "c", "op": "zz", "value": 1}},
        {"linked_count": {"link_type": "c", "op": "eq", "value": True}},
        {"linked_count": {"link_type": "c", "op": "eq", "value": -1}},
        {"field_set": {"field": "password"}}, {"field_set": {"field": 5}},
        {"field_equals": {"field": "description", "value": [1]}},
        {"field_set": {"field": "x" * 300}}, 5, None, [], "all",
    ],
)  # fmt: skip
def test_bad_guards_are_refused(guard: Any) -> None:
    with pytest.raises(WorkflowDefinitionInvalid):
        guards.parse(guard, "production")


def test_depth_and_node_limits() -> None:
    deep: Any = {"field_set": {"field": "description"}}
    for _ in range(guards.MAX_DEPTH):
        deep = {"not": deep}
    with pytest.raises(WorkflowDefinitionInvalid):
        guards.parse(deep, "production")
    wide = {"all": [{"field_set": {"field": "description"}}] * (guards.MAX_NODES + 1)}
    with pytest.raises(WorkflowDefinitionInvalid):
        guards.parse(wide, "production")
    absurd: Any = {"not": None}
    for _ in range(100_000):  # far past the interpreter's own recursion limit: refused, not crashed
        absurd = {"not": absurd}
    with pytest.raises(WorkflowDefinitionInvalid):
        wd.parse({**SHOT, "transitions": [{**SHOT["transitions"][0], "guard": absurd}]})


# ---------------------------------------------------------------- fuzz


def _junk(rng: random.Random, depth: int = 0) -> Any:
    pick = rng.randrange(9 if depth < 5 else 5)
    if pick == 0:
        return None
    if pick == 1:
        return rng.choice([True, False])
    if pick == 2:
        return rng.choice([0, 1, -1, 2**70, 3])
    if pick == 3:
        return rng.choice(["", "all", "any", "not", "approved", "backlot.a.b", "*", "x" * 70, "é"])
    if pick == 4:
        return rng.choice([1.5, float("inf")])
    if pick in (5, 6):
        return [_junk(rng, depth + 1) for _ in range(rng.randrange(4))]
    keys = ["all", "any", "not", "schema", "states", "from", "to", "category", "field", "value", "op", "link_type", "guard", "code"]
    return {rng.choice(keys): _junk(rng, depth + 1) for _ in range(rng.randrange(4))}


def _mutate(rng: random.Random, node: Any) -> Any:
    if isinstance(node, dict) and node:
        key = rng.choice(list(node))
        out = dict(node)
        r = rng.randrange(3)
        if r == 0:
            out[key] = _junk(rng)
        elif r == 1:
            del out[key]
        else:
            out[key] = _mutate(rng, node[key])
        return out
    if isinstance(node, list) and node:
        out_list = list(node)
        i = rng.randrange(len(out_list))
        out_list[i] = _junk(rng) if rng.randrange(2) else _mutate(rng, out_list[i])
        return out_list
    return _junk(rng)


def test_fuzz_never_raises_anything_but_the_defined_error() -> None:
    rng = random.Random(20261208)
    accepted = 0
    for _ in range(3000):
        raw = _mutate(rng, copy.deepcopy(SHOT)) if rng.randrange(4) else _junk(rng)
        try:
            d = wd.parse(raw)
        except WorkflowDefinitionInvalid:
            continue
        accepted += 1
        wd.diagram(d)  # an accepted definition is fully usable
        wd.digest(raw)
        for tr in d.transitions:
            if tr.guard is not None:
                try:
                    guards.evaluate(tr.guard, Ctx(["active"], fields={"description": "x"}))
                except WorkflowGuardError:
                    pass
    assert accepted > 0
