"""Story links and the traceability chain (RS-G2 section 6, RS-R5 and RS-R9).

A link names something outside the story: a structural element, a media item (File Services id), an edit project (a UUID only), a QC
report (id + SHA-256) or a delivery package. What a link points at is checked by the *verifier of its kind*; a kind without a verifier
is unavailable (``RUNDOWN_LINK_KIND_UNAVAILABLE``), not guessed. A missing, changed or unreachable target is a state of the link
(``missing``, ``changed``, ``unverified``), never an exception of the query (RS-R9).
"""

from __future__ import annotations

import uuid
from collections.abc import Callable, Mapping
from typing import Any

from sqlalchemy import Connection, Engine, and_, func, insert, select, update
from sqlalchemy.exc import DBAPIError, IntegrityError

from cfa4_audit import uuid7

from ..db import schema as t
from ..db.uow import Actor, os_actor, uow
from ..errors import (
    InvalidInput,
    RundownLinkKindUnavailable,
    StoryLinkDuplicate,
    StoryLinkInvalid,
)
from ..production.service import _require_member
from . import service as svc

KINDS = ("structure_entity", "media_item", "edit_project", "qc_report", "delivery_package")
CHAIN = KINDS  # the order of the lookup: element, media, project, QC report, package (delivery follows the package)
STATES = ("ok", "missing", "changed", "unverified")
Verifier = Callable[[Connection, uuid.UUID, str, "bytes | None"], str]
_REF_MAX = 500

_VERIFIERS: dict[str, Verifier] = {}


def register_verifier(kind: str, verifier: Verifier) -> None:
    """Switch a link kind on. The step that owns the target (File Services, QC, delivery) registers its verifier."""
    if kind not in KINDS:
        raise InvalidInput(f"unknown link kind {kind!r}")
    _VERIFIERS[kind] = verifier


def available_kinds() -> list[str]:
    return [k for k in KINDS if k in _VERIFIERS]


def _structure_entity(conn: Connection, production_id: uuid.UUID, ref_id: str, sha: bytes | None) -> str:
    try:
        eid = uuid.UUID(ref_id)
    except ValueError:
        return "missing"
    found = conn.execute(select(t.production_entity.c.id).where(and_(t.production_entity.c.id == eid, t.production_entity.c.production_id == production_id))).first()
    return "ok" if found else "missing"


def _edit_project(conn: Connection, production_id: uuid.UUID, ref_id: str, sha: bytes | None) -> str:
    """Only the UUID is kept: the module does not read the ``cfa4-project`` (RS-G1: the sequence concept is not taken over)."""
    try:
        uuid.UUID(ref_id)
    except ValueError:
        return "missing"
    return "unverified"


register_verifier("structure_entity", _structure_entity)
register_verifier("edit_project", _edit_project)


def _state(conn: Connection, production_id: uuid.UUID, kind: str, ref_id: str, sha: bytes | None) -> str:
    verifier = _VERIFIERS.get(kind)
    if verifier is None:
        return "unverified"
    try:
        state = verifier(conn, production_id, ref_id, sha)
    except Exception:  # noqa: BLE001 - a broken or unreachable service is a state of the link, not a failure of the query (R2.5, RS-R9)
        return "unverified"
    return state if state in STATES else "unverified"


def _clean(params: Mapping[str, Any]) -> tuple[str, str, bytes | None]:
    bad = sorted(set(params) - {"kind", "ref_id", "ref_sha256"})
    if bad:
        raise InvalidInput(f"unknown parameter(s): {', '.join(bad)}")
    kind, ref = params.get("kind"), params.get("ref_id")
    if kind not in KINDS:
        raise InvalidInput(f"kind must be one of: {', '.join(KINDS)}")
    if not isinstance(ref, str) or not ref.strip() or len(ref) > _REF_MAX:
        raise StoryLinkInvalid(f"ref_id must be a text of 1..{_REF_MAX} characters")
    sha = params.get("ref_sha256")
    if kind == "qc_report":
        try:
            raw = bytes.fromhex(sha) if isinstance(sha, str) else None
        except ValueError:
            raw = None
        if raw is None or len(raw) != 32:
            raise StoryLinkInvalid("a QC report link needs ref_sha256: 64 hexadecimal characters")
        return kind, ref, raw
    if sha is not None:
        raise StoryLinkInvalid("ref_sha256 belongs to QC report links only")
    return kind, ref, None


def _view(r: Mapping[Any, Any], state: str) -> dict[str, Any]:
    return {"id": str(r["id"]), "kind": r["kind"], "ref_id": r["ref_id"], "ref_sha256": bytes(r["ref_sha256"]).hex() if r["ref_sha256"] else None, "state": state}


def add_link(engine: Engine, story_id: uuid.UUID, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.story.link.add``: ``kind``, ``ref_id`` (+ ``ref_sha256`` for a QC report). The target must be there (state ``ok``;
    an edit project is kept as a UUID, state ``unverified``). A link is part of the story's content: it makes a new version."""
    actor = actor or os_actor()
    kind, ref, sha = _clean(params)
    try:
        with uow(engine, actor) as u:
            row = svc.load_story(u.conn, story_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, svc.WRITE_ROLES)
            if kind not in _VERIFIERS:
                raise RundownLinkKindUnavailable(f"the {kind} link is not switched on yet")
            state = _state(u.conn, row["production_id"], kind, ref, sha)
            if state in ("missing", "changed"):
                raise StoryLinkInvalid(f"the {kind} {ref!r} is {state}")
            lid = uuid7()
            u.conn.execute(
                insert(t.story_link).values(
                    id=lid, production_id=row["production_id"], story_id=story_id, kind=kind, ref_id=ref, ref_sha256=sha,
                    created_by=actor.ref, updated_by=actor.ref, row_version=1,
                )
            )  # fmt: skip
            u.audit("story.link.changed", "story", story_id, production_id=row["production_id"], change={f"link.{kind}": {"old": None, "new": ref}}, command_id="backlot.story.link.add")
            svc.new_version(u, story_id)
            return _view(u.conn.execute(select(t.story_link).where(t.story_link.c.id == lid)).mappings().one(), state)
    except IntegrityError as exc:
        if "story_link_key" in str(exc.orig):
            raise StoryLinkDuplicate(f"{kind} {ref}") from exc
        raise svc._db(exc) from exc  # noqa: SLF001
    except DBAPIError as exc:
        raise svc._db(exc) from exc  # noqa: SLF001


def remove_link(engine: Engine, story_id: uuid.UUID, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.story.link.remove``: by ``id``, or by ``kind`` + ``ref_id``. Logical; a new story version."""
    actor = actor or os_actor()
    try:
        with uow(engine, actor) as u:
            row = svc.load_story(u.conn, story_id, lock=True)
            _require_member(u.conn, row["production_id"], actor, svc.WRITE_ROLES)
            sl = t.story_link
            where = [sl.c.story_id == story_id, sl.c.deleted_at.is_(None)]
            if params.get("id") is not None:
                where.append(sl.c.id == svc._uuid("id", params["id"]))  # noqa: SLF001
            elif params.get("kind") is not None and params.get("ref_id") is not None:
                where += [sl.c.kind == params["kind"], sl.c.ref_id == params["ref_id"]]
            else:
                raise InvalidInput("give id, or kind and ref_id")
            link = u.conn.execute(select(sl).where(and_(*where)).with_for_update()).mappings().first()
            if link is None:
                raise StoryLinkInvalid("there is no such link")
            u.conn.execute(update(sl).where(sl.c.id == link["id"]).values(deleted_at=func.now(), updated_at=func.now(), updated_by=actor.ref, row_version=link["row_version"] + 1))
            u.audit("story.link.changed", "story", story_id, production_id=row["production_id"], change={f"link.{link['kind']}": {"old": link["ref_id"], "new": None}}, command_id="backlot.story.link.remove")
            svc.new_version(u, story_id)
            return {"id": str(link["id"]), "removed": True}
    except DBAPIError as exc:
        raise svc._db(exc) from exc  # noqa: SLF001


def _rows(conn: Connection, story_id: uuid.UUID) -> list[Mapping[Any, Any]]:
    sl = t.story_link
    rows = conn.execute(select(sl).where(and_(sl.c.story_id == story_id, sl.c.deleted_at.is_(None)))).mappings().all()
    return sorted(rows, key=lambda r: (CHAIN.index(r["kind"]), r["ref_id"]))


def list_links(engine: Engine, story_id: uuid.UUID, actor: Actor | None = None) -> list[dict[str, Any]]:
    """``backlot.story.link.list``: the links with their live state."""
    actor = actor or os_actor()
    try:
        with engine.connect() as conn:
            story = svc.load_story(conn, story_id)
            _require_member(conn, story["production_id"], actor, None)
            return [_view(r, _state(conn, story["production_id"], r["kind"], r["ref_id"], bytes(r["ref_sha256"]) if r["ref_sha256"] else None)) for r in _rows(conn, story_id)]
    except DBAPIError as exc:
        raise svc._db(exc) from exc  # noqa: SLF001


def trace(engine: Engine, story_id: uuid.UUID, actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.story.trace``: the chain forward, in the order of ``CHAIN``, every kind with its links and their states.
    Kinds that are not switched on are listed in ``unavailable`` so that the reader knows why a stage is empty."""
    actor = actor or os_actor()
    links = list_links(engine, story_id, actor)
    return {
        "story_id": str(story_id),
        "chain": [{"kind": k, "links": [x for x in links if x["kind"] == k]} for k in CHAIN],
        "unavailable": [k for k in KINDS if k not in _VERIFIERS],
    }


def by_ref(engine: Engine, production_id: uuid.UUID, params: Mapping[str, Any], actor: Actor | None = None) -> dict[str, Any]:
    """``backlot.trace.by_ref``: the stories of a production that point at ``kind`` + ``ref_id`` (one query, no recursion)."""
    actor = actor or os_actor()
    kind, ref = params.get("kind"), params.get("ref_id")
    if kind not in KINDS or not isinstance(ref, str) or not ref:
        raise InvalidInput("give kind and ref_id")
    try:
        with engine.connect() as conn:
            _require_member(conn, production_id, actor, None)
            sl = t.story_link
            rows = conn.execute(
                svc._story_select()  # noqa: SLF001
                .join(sl, sl.c.story_id == t.story.c.id)
                .where(and_(sl.c.production_id == production_id, sl.c.kind == kind, sl.c.ref_id == ref, sl.c.deleted_at.is_(None)))
                .order_by(t.story.c.code, t.story.c.id)
            ).mappings().all()
            return {"kind": kind, "ref_id": ref, "stories": [svc.story_view(r) for r in rows]}
    except DBAPIError as exc:
        raise svc._db(exc) from exc  # noqa: SLF001
