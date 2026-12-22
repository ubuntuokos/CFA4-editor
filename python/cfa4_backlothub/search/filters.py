"""The closed filter language (G2-07 section 5): a bounded JSON tree compiled to SQL over the registry's expressions only.

``{"all": [...]}`` / ``{"any": [...]}`` nest up to ``MAX_DEPTH``; a leaf is ``{"field", "op", "value"}``. Field names and operators come from
the registry, values are bind parameters; nothing a caller sends becomes SQL text.
"""

from __future__ import annotations

import re
import uuid
from dataclasses import dataclass, field
from datetime import date
from typing import Any

from ..errors import SearchFieldUnknown, SearchFilterTooComplex, SearchOperatorInvalid, SearchQueryInvalid
from .registry import OPS, SORTABLE, Field, SearchType

MAX_DEPTH = 5
MAX_CONDITIONS = 50
MAX_IN = 100
MAX_TEXT = 500
MAX_SORT = 3
_CODE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9_.:-]{0,63}$")
_RELATIVE = re.compile(r"^today(?:([+-])(\d{1,5})d)?$")


@dataclass
class Binds:
    """Bind parameters of one statement; ``add`` returns the placeholder text."""

    values: dict[str, Any] = field(default_factory=dict)

    def add(self, value: Any) -> str:
        name = f"v{len(self.values)}"
        self.values[name] = value
        return f":{name}"


def like_escape(value: str) -> str:
    return value.replace("\\", "\\\\").replace("%", "\\%").replace("_", "\\_")


def _text(raw: Any) -> str:
    if not isinstance(raw, str) or len(raw) > MAX_TEXT:
        raise SearchQueryInvalid(f"a text value of at most {MAX_TEXT} characters is expected")
    return raw


def _scalar(kind: str, raw: Any, binds: Binds) -> str:
    """The SQL of one value of a field kind, as a typed placeholder."""
    if kind == "text":
        return f"backlot.f_norm(CAST({binds.add(_text(raw))} AS text))"
    if kind == "enum":
        if not isinstance(raw, str) or not _CODE.match(raw):
            raise SearchQueryInvalid("a code (letters, digits, _ . : -) is expected")
        return f"CAST({binds.add(raw)} AS text)"
    if kind == "int":
        if isinstance(raw, bool) or not isinstance(raw, int) or abs(raw) > 2**31 - 1:
            raise SearchQueryInvalid("an integer is expected")
        return f"CAST({binds.add(raw)} AS integer)"
    if kind == "date":
        return _date(raw, binds)
    if kind in ("uuid", "entity_ref", "link"):
        try:
            if not isinstance(raw, str | uuid.UUID):
                raise ValueError
            value = uuid.UUID(str(raw))
        except ValueError as exc:
            raise SearchQueryInvalid("an id is expected") from exc
        return f"CAST({binds.add(value)} AS uuid)"
    if kind == "bool":
        if not isinstance(raw, bool):
            raise SearchQueryInvalid("true or false is expected")
        return f"CAST({binds.add(raw)} AS boolean)"
    raise SearchQueryInvalid("unsupported field kind")  # pragma: no cover - the registry has no other kinds


def _date(raw: Any, binds: Binds) -> str:
    if isinstance(raw, str):
        rel = _RELATIVE.fullmatch(raw)
        if rel:
            days = int(rel.group(2) or 0) * (-1 if rel.group(1) == "-" else 1)
            return f"(current_date + CAST({binds.add(days)} AS integer))"  # the database's own "today", as the overdue view uses
        try:
            return f"CAST({binds.add(date.fromisoformat(raw))} AS date)"
        except ValueError as exc:
            raise SearchQueryInvalid("a date (YYYY-MM-DD, today, today+7d) is expected") from exc
    raise SearchQueryInvalid("a date (YYYY-MM-DD, today, today+7d) is expected")


def _column(f: Field) -> str:
    return f"backlot.f_norm({f.sql})" if f.kind == "text" else f.sql


def _leaf(spec: SearchType, f: Field, op: str, raw: Any, binds: Binds) -> str:
    col = _column(f)
    if op == "is_null":
        flag = True if raw is None else raw
        if not isinstance(flag, bool):
            raise SearchQueryInvalid("is_null takes true or false")
        return f"({f.sql} IS NULL)" if flag else f"({f.sql} IS NOT NULL)"
    if op == "in":
        if not isinstance(raw, list) or not 1 <= len(raw) <= MAX_IN:
            raise SearchQueryInvalid(f"in takes a list of 1..{MAX_IN} values")
        return f"({col} IN ({', '.join(_scalar(f.kind, v, binds) for v in raw)}))"
    if op == "between":
        if not isinstance(raw, list) or len(raw) != 2:
            raise SearchQueryInvalid("between takes a list of two values")
        return f"({col} BETWEEN {_scalar(f.kind, raw[0], binds)} AND {_scalar(f.kind, raw[1], binds)})"
    if op == "contains":
        return f"({col} LIKE '%' || backlot.f_norm(CAST({binds.add(like_escape(_text(raw)))} AS text)) || '%')"
    if op == "under":
        top = _scalar("uuid", raw, binds)
        return (
            f"({f.sql} IN (SELECT sub.id FROM backlot.production_entity sub "
            f"WHERE sub.path <@ (SELECT root.path FROM backlot.production_entity root WHERE root.id = {top})))"
        )
    if op == "linked_to":
        other = _scalar("uuid", raw, binds)
        return (
            "EXISTS (SELECT 1 FROM backlot.entity_link lk WHERE lk.production_id = x.production_id AND "
            f"((lk.from_id = {f.sql} AND lk.to_id = {other}) OR (lk.to_id = {f.sql} AND lk.from_id = {other})))"
        )
    value = _scalar(f.kind, raw, binds)
    if f.kind == "bool":
        return f"(COALESCE({f.sql}, false) = {value})"
    sql_op = {"eq": "=", "lt": "<", "le": "<=", "gt": ">", "ge": ">="}.get(op)
    if op == "ne":
        return f"({col} IS DISTINCT FROM {value})"
    if sql_op is None:  # pragma: no cover - the operator sets are closed
        raise SearchOperatorInvalid(op)
    return f"({col} {sql_op} {value})"


def _node(spec: SearchType, fields: dict[str, Field], node: Any, binds: Binds, depth: int, count: list[int]) -> str:
    if depth > MAX_DEPTH:
        raise SearchFilterTooComplex(f"nested deeper than {MAX_DEPTH}")
    if not isinstance(node, dict):
        raise SearchQueryInvalid("a filter node is an object")
    group = [k for k in ("all", "any") if k in node]
    if group:
        if len(node) != 1:
            raise SearchQueryInvalid("a group has only all or any")
        items = node[group[0]]
        if not isinstance(items, list) or not 1 <= len(items) <= MAX_CONDITIONS:
            raise SearchQueryInvalid(f"{group[0]} takes a list of 1..{MAX_CONDITIONS} conditions")
        glue = " AND " if group[0] == "all" else " OR "
        return "(" + glue.join(_node(spec, fields, item, binds, depth + 1, count) for item in items) + ")"
    extra = set(node) - {"field", "op", "value"}
    if extra or "field" not in node or "op" not in node:
        raise SearchQueryInvalid("a condition has field, op and value")
    count[0] += 1
    if count[0] > MAX_CONDITIONS:
        raise SearchFilterTooComplex(f"more than {MAX_CONDITIONS} conditions")
    name, op = node["field"], node["op"]
    if not isinstance(name, str) or name not in fields:
        raise SearchFieldUnknown(str(name)[:100])
    f = fields[name]
    if not isinstance(op, str) or op not in OPS[f.kind]:
        raise SearchOperatorInvalid(f"{str(op)[:30]} on {name}")
    return _leaf(spec, f, op, node.get("value"), binds)


def compile_where(spec: SearchType, where: Any, binds: Binds) -> str | None:
    """The SQL condition of a filter tree, or ``None`` for no filter."""
    if where is None or where == {}:
        return None
    return _node(spec, spec.field_map(), where, binds, 1, [0])


def compile_sort(spec: SearchType, sort: Any, *, has_text: bool) -> list[tuple[str, str]]:
    """``[(expression, "ASC"|"DESC")]``; ``rank`` is only for a text search. The caller appends the id as the tie-break."""
    if sort is None:
        return []
    if not isinstance(sort, list) or len(sort) > MAX_SORT:
        raise SearchQueryInvalid(f"sort is a list of at most {MAX_SORT} keys")
    fields = spec.field_map()
    out: list[tuple[str, str]] = []
    for key in sort:
        if not isinstance(key, dict) or set(key) - {"field", "dir"} or "field" not in key:
            raise SearchQueryInvalid("a sort key has field and dir")
        direction = key.get("dir", "asc")
        if direction not in ("asc", "desc"):
            raise SearchQueryInvalid("dir is asc or desc")
        name = key["field"]
        if name == "rank":
            if not has_text:
                raise SearchQueryInvalid("rank needs a text")
            out.append(("rank", direction.upper()))
            continue
        f = fields.get(name) if isinstance(name, str) else None
        if f is None:
            raise SearchFieldUnknown(str(name)[:100])
        if f.kind not in SORTABLE or not f.sortable:
            raise SearchOperatorInvalid(f"sort on {name}")
        out.append((f.sql, direction.upper()))
    return out
