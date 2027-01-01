"""Search service (G2-07 sections 3-6): one query over one or several types, per-type counts, highlighted snippets, related objects.

Everything runs in one read-only transaction with a 5 s statement timeout. Visibility is part of the SQL: a row of a production only
appears for a member of that production, so no later step can forget the check.
"""

from __future__ import annotations

import base64
import binascii
import json
import uuid
from collections.abc import Mapping
from dataclasses import dataclass, field
from typing import Any

from sqlalchemy import Connection, Engine, text
from sqlalchemy.exc import DBAPIError

from ..db.uow import Actor, os_actor
from ..errors import SearchQueryInvalid, SearchTimeout, SearchTypeUnknown
from ..production.service import _guard_db, _require_member
from . import filters as fl
from .registry import TYPES, SearchType

PAGE_MAX = 100
OFFSET_MAX = 10_000
TEXT_MAX = 200
FACET_CAP = 1000
STATEMENT_TIMEOUT_MS = 5000
SHORT = 4  # shorter text is matched inside words, longer text by prefix and typo tolerance
WORD_SIMILARITY = "0.5"
_QUERY_KEYS = frozenset({"text", "types", "production_id", "where", "sort", "limit", "after", "include_retired", "facets"})
_STORED_KEYS = ("text", "types", "where", "sort", "include_retired")  # what a saved search keeps (paging and facets belong to the call)


@dataclass
class Query:
    text: str | None = None
    types: list[str] = field(default_factory=list)
    production_id: uuid.UUID | None = None
    where: Any = None
    sort: Any = None
    limit: int = 25
    offset: int = 0
    include_retired: bool = False
    facets: bool = False


def encode_cursor(offset: int) -> str:
    return base64.urlsafe_b64encode(json.dumps({"o": offset}).encode()).decode().rstrip("=")


def decode_cursor(raw: Any) -> int:
    if raw is None:
        return 0
    try:
        if not isinstance(raw, str) or len(raw) > 64:
            raise ValueError
        data = json.loads(base64.urlsafe_b64decode(raw + "=" * (-len(raw) % 4)))
        offset = data["o"]
        if isinstance(offset, bool) or not isinstance(offset, int) or not 0 <= offset <= OFFSET_MAX:
            raise ValueError
        return offset
    except (ValueError, KeyError, TypeError, binascii.Error) as exc:
        raise SearchQueryInvalid("after is not a cursor of this search") from exc


def parse_query(params: Mapping[str, Any]) -> Query:
    """The query as a clean object; ``SEARCH_QUERY_INVALID`` / ``SEARCH_TYPE_UNKNOWN`` for what is not allowed (the filter itself is checked at compile time)."""
    extra = set(params) - _QUERY_KEYS
    if extra:
        raise SearchQueryInvalid(f"unknown key(s): {', '.join(sorted(str(k)[:30] for k in extra))}")
    q = Query()
    raw_text = params.get("text")
    if raw_text is not None:
        if not isinstance(raw_text, str) or len(raw_text) > TEXT_MAX:
            raise SearchQueryInvalid(f"text is at most {TEXT_MAX} characters")
        q.text = raw_text.strip() or None
    types = params.get("types")
    if types is None:
        q.types = list(TYPES)
    else:
        if not isinstance(types, list) or not 1 <= len(types) <= len(TYPES) or len(set(map(str, types))) != len(types):
            raise SearchQueryInvalid("types is a list of distinct type names")
        for name in types:
            if not isinstance(name, str) or name not in TYPES:
                raise SearchTypeUnknown(str(name)[:60])
        q.types = list(types)
    pid = params.get("production_id")
    if pid is not None:
        try:
            q.production_id = pid if isinstance(pid, uuid.UUID) else uuid.UUID(str(pid))
        except ValueError as exc:
            raise SearchQueryInvalid("production_id is not an id") from exc
    q.where, q.sort = params.get("where"), params.get("sort")
    if (q.where not in (None, {}) or q.sort) and (types is None or len(q.types) != 1):
        raise SearchQueryInvalid("a filter or a sort needs exactly one type")
    limit = params.get("limit", 25)
    if isinstance(limit, bool) or not isinstance(limit, int) or not 1 <= limit <= PAGE_MAX:
        raise SearchQueryInvalid(f"limit is 1..{PAGE_MAX}")
    q.limit = limit
    q.offset = decode_cursor(params.get("after"))
    q.include_retired = bool(params.get("include_retired", False))
    q.facets = bool(params.get("facets", False))
    return q


def stored_form(params: Mapping[str, Any]) -> dict[str, Any]:
    """What a saved search keeps of a query, after the whole query has been compiled once (so a bad one is refused when it is saved)."""
    q = parse_query(params)
    compile_query(q, fl.Binds(), None)
    return {k: params[k] for k in _STORED_KEYS if params.get(k) not in (None, [], {}, False)}


# ---------------------------------------------------------------- SQL


def _tsquery(binds: fl.Binds) -> str:
    return (
        "(websearch_to_tsquery('backlot.backlot_hu', :q) || websearch_to_tsquery('backlot.backlot_en', :q) "
        "|| websearch_to_tsquery('backlot.backlot_fold', :q))"
    )


def _text_match(spec: SearchType, q: Query) -> tuple[str, str]:
    """(the match condition, the rank expression) of the free text for one type."""
    assert q.text is not None
    if not spec.text_search:
        return "false", "0::float8"
    ts = _tsquery(fl.Binds())
    folded = "backlot.f_norm(CAST(:q AS text))"
    like = "backlot.f_norm(CAST(:qlike AS text))"
    conds = [f"x.search_vector @@ {ts}"]
    sims: list[str] = []
    for col in spec.text_columns:
        norm = f"backlot.f_norm({col})"
        if len(q.text) < SHORT:
            conds.append(f"{norm} LIKE '%' || {like} || '%'")
        else:
            conds.append(f"{norm} LIKE {like} || '%'")
            conds.append(f"{folded} <% {norm}")
            sims.append(f"word_similarity({folded}, {norm})")
    rank = f"ts_rank_cd(x.search_vector, {ts})::float8"
    if sims:
        rank += f" + COALESCE(GREATEST({', '.join(sims)}), 0)::float8"
    return "(" + " OR ".join(conds) + ")", rank


def _conditions(spec: SearchType, q: Query, binds: fl.Binds) -> tuple[list[str], str]:
    where: list[str] = []
    if spec.production_sql:
        where.append(
            "EXISTS (SELECT 1 FROM backlot.production_member pm "
            f"WHERE pm.production_id = {spec.production_sql} AND pm.actor_kind = :actor_kind AND pm.actor_ref = :actor_ref)"
        )
    if spec.access_sql:  # an extra visibility rule of the type (the time entries: detail only for the person and the approvers)
        where.append(spec.access_sql)
    if q.production_id is not None:
        if spec.production_sql:
            where.append(f"{spec.production_sql} = :production_id")
        elif spec.scope_sql:
            where.append(spec.scope_sql)
        else:
            where.append("false")  # a type that belongs to no production cannot be listed for one
    if spec.retired_sql and not q.include_retired:
        where.append(f"{spec.retired_sql} IS NULL")
    rank = "0::float8"
    if q.text is not None:
        match, rank = _text_match(spec, q)
        where.append(match)
    flt = fl.compile_where(spec, q.where, binds) if len(q.types) == 1 else None
    if flt:
        where.append(flt)
    return where, rank


def _where(conditions: list[str]) -> str:
    return f" WHERE {' AND '.join(conditions)}" if conditions else ""


def _select(spec: SearchType, q: Query, binds: fl.Binds, *, limit: int, offset: int, order: str | None) -> str:
    where, rank = _conditions(spec, q, binds)
    cols = (
        f"'{spec.name}' AS type, x.id AS id, {spec.production_sql or 'NULL::uuid'} AS production_id, {spec.title_sql} AS title, "
        f"{spec.code_sql or 'NULL::text'} AS code, {spec.status_sql or 'NULL::text'} AS status, {spec.path_sql or 'NULL::text'} AS path, {rank} AS rank"
    )
    sql = f"SELECT {cols} FROM {spec.from_sql}{_where(where)}"
    if order is not None:
        sql += f" ORDER BY {order} LIMIT {limit} OFFSET {offset}"
    return sql


def _single_order(spec: SearchType, q: Query) -> str:
    keys = fl.compile_sort(spec, q.sort, has_text=q.text is not None)
    parts = [f"{'rank' if sql == 'rank' else sql} {d}" for sql, d in keys]
    if not parts:
        parts = ["rank DESC"] if q.text is not None else [spec.default_order]
    parts.append("x.id")
    return ", ".join(parts)


def compile_query(q: Query, binds: fl.Binds, actor: Actor | None) -> tuple[str, dict[str, Any]]:
    """The hit statement of a query and its bind values (no database needed: a saved search is checked with this)."""
    binds.values.update(
        actor_kind=actor.kind if actor else "os_user", actor_ref=actor.ref if actor else "", production_id=q.production_id,
        q=q.text, qlike=fl.like_escape(q.text) if q.text else None,
    )  # fmt: skip
    window = q.offset + q.limit + 1  # one more than the page tells whether there is a next one
    if len(q.types) == 1:
        spec = TYPES[q.types[0]]
        return _select(spec, q, binds, limit=q.limit + 1, offset=q.offset, order=_single_order(spec, q)), binds.values
    parts = [f"({_select(TYPES[n], q, binds, limit=window, offset=0, order='rank DESC, title, id')})" for n in q.types]
    sql = f"SELECT * FROM ({' UNION ALL '.join(parts)}) u ORDER BY rank DESC, lower(title), id LIMIT {q.limit + 1} OFFSET {q.offset}"
    return sql, binds.values


# ---------------------------------------------------------------- run


def _readonly(conn: Connection) -> None:
    conn.execute(text("SET TRANSACTION READ ONLY"))
    conn.execute(text(f"SET LOCAL statement_timeout = {STATEMENT_TIMEOUT_MS}"))
    conn.execute(text(f"SET LOCAL pg_trgm.word_similarity_threshold = {WORD_SIMILARITY}"))


def _timeout_or_guard(exc: DBAPIError) -> Exception:
    if getattr(getattr(exc, "orig", None), "sqlstate", None) == "57014":
        return SearchTimeout(f"over {STATEMENT_TIMEOUT_MS // 1000} s")
    return _guard_db(exc)


def _snippets(conn: Connection, hits: list[dict[str, Any]], q: Query) -> dict[str, str]:
    """Highlighted snippets (``[[`` ``]]`` around the matches) of the page's hits, by id; only where the long text really contains a match."""
    found: dict[str, str] = {}
    if q.text is None:
        return found
    for name in dict.fromkeys(h["type"] for h in hits):
        spec = TYPES[name]
        if not spec.snippet_sql:
            continue
        ids = [uuid.UUID(h["id"]) for h in hits if h["type"] == name]
        options = "'StartSel=[[, StopSel=]], MaxFragments=1, MinWords=5, MaxWords=18'"
        rows = conn.execute(
            text(
                f"SELECT x.id, ts_headline('backlot.backlot_hu', {spec.snippet_sql}, websearch_to_tsquery('backlot.backlot_hu', :q), {options}), "
                f"ts_headline('backlot.backlot_fold', {spec.snippet_sql}, websearch_to_tsquery('backlot.backlot_fold', :q), {options}) FROM {spec.from_sql} "
                f"WHERE x.id = ANY(CAST(:ids AS uuid[])) AND {spec.snippet_sql} IS NOT NULL"
            ),
            {"q": q.text, "ids": ids},
        ).all()
        for row in rows:  # the stemmed match first; the accent-free exact match when the person typed without accents
            marked = next((h for h in (row[1], row[2]) if "[[" in h), None)
            if marked:
                found[str(row[0])] = marked
    return found


def _facets(conn: Connection, q: Query, binds_base: Mapping[str, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for name in q.types:
        spec = TYPES[name]
        binds = fl.Binds(dict(binds_base))
        where, _ = _conditions(spec, q, binds)
        n = conn.execute(
            text(f"SELECT count(*) FROM (SELECT 1 FROM {spec.from_sql}{_where(where)} LIMIT {FACET_CAP + 1}) c"), binds.values
        ).scalar_one()
        out[name] = {"count": min(int(n), FACET_CAP), "capped": int(n) > FACET_CAP}
    return out


def run_query(engine: Engine, q: Query, actor: Actor) -> dict[str, Any]:
    sql, values = compile_query(q, fl.Binds(), actor)  # refused here when the filter is not valid, before any connection is used
    values = {**values, "actor_kind": actor.kind, "actor_ref": actor.ref}
    try:
        with engine.connect() as conn:
            _readonly(conn)
            if q.production_id is not None:
                _require_member(conn, q.production_id, actor, None)
            rows = [dict(r) for r in conn.execute(text(sql), values).mappings()]
            more = len(rows) > q.limit
            hits = rows[: q.limit]
            for h in hits:
                h["id"], h["rank"] = str(h["id"]), round(float(h["rank"]), 4)
                h["production_id"] = str(h["production_id"]) if h["production_id"] else None
            snippets = _snippets(conn, hits, q)
            for h in hits:
                h["snippet"] = snippets.get(h["id"])
            facets = _facets(conn, q, values) if q.facets else None
    except DBAPIError as exc:
        raise _timeout_or_guard(exc) from exc
    return {
        "hits": hits, "next": encode_cursor(q.offset + q.limit) if more and q.offset + q.limit <= OFFSET_MAX else None,
        "facets": facets, "limit": q.limit,
    }  # fmt: skip


def query(engine: Engine, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.search.query``."""
    return run_query(engine, parse_query(params), actor or os_actor())


def types() -> list[dict[str, Any]]:
    """``backlot.search.types``: the searchable types and, for each, the fields a filter may name with their operators."""
    from .registry import OPS

    return [
        {
            "type": s.name,
            "fields": [{"name": f.name, "kind": f.kind, "ops": sorted(OPS[f.kind]), "sortable": f.sortable and f.kind in ("text", "enum", "int", "date")} for f in s.fields],
        }
        for s in TYPES.values()
    ]  # fmt: skip


# ---------------------------------------------------------------- related objects


_LIMIT = 100


def _related_sql(kind: str) -> list[tuple[str, str]] | None:
    """(relation, statement over :id) per type; every statement returns type, id, title, code, status, extra."""
    if kind == "entity":
        return [
            ("parent", "SELECT 'entity' AS type, p.id, p.name AS title, p.code, NULL::text AS status, NULL::text AS extra FROM backlot.production_entity c JOIN backlot.production_entity p ON p.id = c.parent_id WHERE c.id = :id"),
            ("children", "SELECT 'entity', c.id, c.name, c.code, NULL, NULL FROM backlot.production_entity c WHERE c.parent_id = :id AND c.retired_at IS NULL ORDER BY c.ordinal LIMIT 100"),
            ("links", "SELECT 'entity', o.id, o.name, o.code, NULL, lk.link_type FROM backlot.entity_link lk JOIN backlot.production_entity o ON o.id = CASE WHEN lk.from_id = :id THEN lk.to_id ELSE lk.from_id END WHERE :id IN (lk.from_id, lk.to_id) ORDER BY o.path LIMIT 100"),
            ("tasks", "SELECT 'task', t.id, t.title, NULL, s.code, NULL FROM backlot.task t JOIN backlot.status s ON s.id = t.status_id WHERE t.entity_id = :id AND t.retired_at IS NULL ORDER BY t.due_date NULLS LAST, t.created_at LIMIT 100"),
            ("comments", "SELECT 'comment', c.id, left(c.body, 120), NULL, NULL, NULL FROM backlot.comment c WHERE c.subject_kind = 'entity' AND c.subject_id = :id AND c.retired_at IS NULL ORDER BY c.created_at DESC LIMIT 100"),
        ]
    if kind == "task":
        return [
            ("entity", "SELECT 'entity', e.id, e.name, e.code, NULL, NULL FROM backlot.task t JOIN backlot.production_entity e ON e.id = t.entity_id WHERE t.id = :id"),
            ("parent", "SELECT 'task', p.id, p.title, NULL, s.code, NULL FROM backlot.task t JOIN backlot.task p ON p.id = t.parent_task_id JOIN backlot.status s ON s.id = p.status_id WHERE t.id = :id"),
            ("subtasks", "SELECT 'task', c.id, c.title, NULL, s.code, NULL FROM backlot.task c JOIN backlot.status s ON s.id = c.status_id WHERE c.parent_task_id = :id AND c.retired_at IS NULL ORDER BY c.created_at LIMIT 100"),
            ("depends_on", "SELECT 'task', p.id, p.title, NULL, s.code, d.kind FROM backlot.task_dependency d JOIN backlot.task p ON p.id = d.predecessor_id JOIN backlot.status s ON s.id = p.status_id WHERE d.successor_id = :id LIMIT 100"),
            ("blocks", "SELECT 'task', n.id, n.title, NULL, s.code, d.kind FROM backlot.task_dependency d JOIN backlot.task n ON n.id = d.successor_id JOIN backlot.status s ON s.id = n.status_id WHERE d.predecessor_id = :id LIMIT 100"),
            ("comments", "SELECT 'comment', c.id, left(c.body, 120), NULL, NULL, NULL FROM backlot.comment c WHERE c.subject_kind = 'task' AND c.subject_id = :id AND c.retired_at IS NULL ORDER BY c.created_at DESC LIMIT 100"),
        ]
    if kind == "production":
        return [("top_level", "SELECT 'entity', e.id, e.name, e.code, NULL, NULL FROM backlot.production_entity e WHERE e.production_id = :id AND e.parent_id IS NULL AND e.retired_at IS NULL ORDER BY e.ordinal LIMIT 100")]
    if kind == "comment":
        return [("subject", "SELECT c.subject_kind, c.subject_id, NULL, NULL, NULL, NULL FROM backlot.comment c WHERE c.id = :id")]
    return None


def related(engine: Engine, kind: str, object_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.search.related``: the objects next to one (parent, children, links, tasks, comments)."""
    actor = actor or os_actor()
    spec = TYPES.get(kind)
    if spec is None:
        raise SearchTypeUnknown(str(kind)[:60])
    statements = _related_sql(kind)
    try:
        with engine.connect() as conn:
            _readonly(conn)
            if spec.production_sql:
                row = conn.execute(text(f"SELECT {spec.production_sql} FROM {spec.from_sql} WHERE x.id = :id"), {"id": object_id}).first()
                if row is None:
                    raise SearchQueryInvalid(f"no such {kind}")
                _require_member(conn, row[0], actor, None)
            out: dict[str, list[dict[str, Any]]] = {}
            for name, sql in statements or []:
                items = [
                    {"type": r[0], "id": str(r[1]), "title": r[2], "code": r[3], "status": r[4], "extra": r[5]}
                    for r in conn.execute(text(sql), {"id": object_id}).all()
                ]
                out[name] = items
    except DBAPIError as exc:
        raise _timeout_or_guard(exc) from exc
    return {"type": kind, "id": str(object_id), "relations": out}
